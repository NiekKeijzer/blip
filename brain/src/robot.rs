//! One connected robot: a WebSocket session on one side, a handle for the mind on the other.

use crate::adpcm;
use crate::mind::Input;
use crate::protocol::{FromRobot, MIC_HZ, SPEECH_HZ, ToRobot, VERSION};
use anyhow::{Context, Result, bail};
use axum::extract::ws::{Message, WebSocket};
use bytes::{Bytes, BytesMut};
use futures::{SinkExt, StreamExt};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep_until, timeout};
use tracing::{info, warn};

use crate::services::Pcm;

const PING_EVERY: Duration = Duration::from_secs(10);
const SILENT_FOR_TOO_LONG: Duration = Duration::from_secs(30);
/// How far ahead of playback speech is sent. The robot can hold 10 seconds.
const LEAD: Duration = Duration::from_secs(5);
/// 100 ms of speech.
const FRAME: usize = (SPEECH_HZ as usize * 2) / 10;
const MIC_BYTES_PER_MS: usize = (MIC_HZ as usize * 2) / 1000;
const SHORTEST_RECORDING: usize = 400 * MIC_BYTES_PER_MS;
const LONGEST_RECORDING: usize = 30_000 * MIC_BYTES_PER_MS;

static NEXT_ID: AtomicU32 = AtomicU32::new(1);

enum Outgoing {
    Message(ToRobot),
    Audio(Bytes),
}

/// The mind's handle on a connected robot. Sending to a robot that has left does nothing; the
/// mind hears about it through [`Input::Disconnected`].
#[derive(Clone)]
pub struct Robot {
    pub id: u32,
    out: mpsc::Sender<Outgoing>,
    talking: watch::Receiver<bool>,
    spoken: watch::Receiver<u32>,
    opened_remotely: Arc<AtomicBool>,
}

impl Robot {
    pub async fn send(&self, message: ToRobot) {
        let _ = self.out.send(Outgoing::Message(message)).await;
    }

    /// Opens the microphone; it closes by itself once the user stops talking.
    pub async fn open_microphone(&self) {
        self.opened_remotely.store(true, Ordering::Relaxed);
        self.send(ToRobot::Listen { open: true }).await;
    }

    pub fn user_is_talking(&self) -> bool {
        *self.talking.borrow()
    }

    /// Resolves when the user starts talking or the robot disconnects.
    pub async fn interrupted(&self) {
        let _ = self.talking.clone().wait_for(|talking| *talking).await;
    }

    /// A robot that only notes what it was sent, and when.
    #[cfg(test)]
    pub fn fake() -> (Self, mpsc::UnboundedReceiver<(Instant, ToRobot)>) {
        let (out, mut outgoing) = mpsc::channel(32);
        let (note, noted) = mpsc::unbounded_channel();
        let (talking, spoken) = (watch::channel(false), watch::channel(0));
        tokio::spawn(async move {
            let _open = (talking.0, spoken.0);
            while let Some(sent) = outgoing.recv().await {
                if let Outgoing::Message(message) = sent {
                    let _ = note.send((Instant::now(), message));
                }
            }
        });
        let opened_remotely = Arc::default();
        (Self { id: 0, out, talking: talking.1, spoken: spoken.1, opened_remotely }, noted)
    }

    /// Plays speech and waits until the robot has finished it.
    pub async fn play(&self, mut pcm: Pcm) -> Result<()> {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        self.send(ToRobot::SpeechStart { id, sample_rate: SPEECH_HZ }).await;
        let started = Instant::now();
        let mut sent = Duration::ZERO;
        let mut buffer = BytesMut::new();
        let mut encoder = adpcm::Encoder::default();
        let mut result = Ok(());
        loop {
            let ended = match pcm.next().await {
                Some(Ok(chunk)) => {
                    buffer.extend_from_slice(&chunk);
                    false
                }
                Some(Err(error)) => {
                    result = Err(error).context("the voice stopped halfway");
                    true
                }
                None => true,
            };
            while buffer.len() >= FRAME || (ended && buffer.len() >= 2) {
                // Whole samples only.
                let frame = buffer.split_to(buffer.len().min(FRAME) & !1);
                sleep_until(started + sent.saturating_sub(LEAD)).await;
                sent += Duration::from_secs_f64(frame.len() as f64 / (SPEECH_HZ * 2) as f64);
                let _ = self.out.send(Outgoing::Audio(encoder.encode(&frame).into())).await;
            }
            if ended {
                break;
            }
        }
        self.send(ToRobot::SpeechEnd { id }).await;
        let remaining = sent.saturating_sub(started.elapsed()) + Duration::from_secs(5);
        match timeout(remaining, self.spoken.clone().wait_for(|spoken| *spoken == id)).await {
            Ok(Ok(_)) => {}
            Ok(Err(_)) => bail!("the robot disconnected"),
            Err(_) => warn!("the robot did not confirm that it finished speaking"),
        }
        result
    }
}

/// Runs until the robot disconnects.
pub async fn session(socket: WebSocket, inputs: mpsc::Sender<Input>) {
    let (mut sink, mut stream) = socket.split();

    let hello = timeout(Duration::from_secs(5), stream.next()).await;
    let Ok(Some(Ok(Message::Text(text)))) = hello else {
        return warn!("a robot connected but did not say hello");
    };
    match serde_json::from_str(&text) {
        Ok(FromRobot::Hello { protocol: VERSION, firmware, signal }) => info!(%firmware, signal, "robot connected"),
        other => {
            warn!(?other, "a robot with a different protocol was turned away; this brain speaks {VERSION}");
            let _ = sink.close().await;
            return;
        }
    }

    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (out, mut outgoing) = mpsc::channel(32);
    let (talking, talking_seen) = watch::channel(false);
    let (spoken, spoken_seen) = watch::channel(0);
    let opened_remotely = Arc::new(AtomicBool::new(false));

    let writer = tokio::spawn(async move {
        let mut ping = tokio::time::interval(PING_EVERY);
        loop {
            let message = tokio::select! {
                next = outgoing.recv() => match next {
                    Some(Outgoing::Message(message)) => match serde_json::to_string(&message) {
                        Ok(text) => Message::Text(text.into()),
                        Err(_) => continue,
                    },
                    Some(Outgoing::Audio(audio)) => Message::Binary(audio),
                    None => break,
                },
                _ = ping.tick() => Message::Ping(Bytes::new()),
            };
            if sink.send(message).await.is_err() {
                break;
            }
        }
    });

    let robot = Robot { id, out, talking: talking_seen, spoken: spoken_seen, opened_remotely: opened_remotely.clone() };
    if inputs.send(Input::Connected(robot.clone())).await.is_err() {
        return;
    }

    let mut recording: Option<Recording> = None;
    while let Ok(Some(Ok(message))) = timeout(SILENT_FOR_TOO_LONG, stream.next()).await {
        let input = match message {
            Message::Binary(audio) => {
                if let Some(recording) = &mut recording
                    && recording.add(&audio)
                {
                    robot.send(ToRobot::Listen { open: false }).await;
                }
                continue;
            }
            Message::Text(text) => match serde_json::from_str(&text) {
                Ok(FromRobot::ListenStart) => {
                    recording = Some(Recording::new(opened_remotely.swap(false, Ordering::Relaxed)));
                    talking.send_replace(true);
                    Input::ListenStarted
                }
                Ok(FromRobot::ListenEnd) => {
                    talking.send_replace(false);
                    match recording.take().and_then(Recording::finish) {
                        Some(audio) => Input::Heard(audio),
                        None => Input::HeardNothing,
                    }
                }
                Ok(FromRobot::Touched { .. }) => Input::Touched(Instant::now()),
                Ok(FromRobot::Lifted) => Input::Lifted(Instant::now()),
                Ok(FromRobot::Status(status)) => Input::Status(status),
                Ok(FromRobot::SpeechDone { id }) => {
                    spoken.send_replace(id);
                    continue;
                }
                Ok(FromRobot::Hello { .. }) => continue,
                Err(error) => {
                    warn!(%error, "the robot sent something unreadable");
                    continue;
                }
            },
            Message::Close(_) => break,
            Message::Ping(_) | Message::Pong(_) => continue,
        };
        if inputs.send(input).await.is_err() {
            break;
        }
    }
    info!("robot disconnected");
    writer.abort();
    let _ = inputs.send(Input::Disconnected(id)).await;
}

struct Recording {
    pcm: Vec<u8>,
    /// Present when nobody is holding the screen, so silence has to end the recording.
    silence: Option<Silence>,
}

impl Recording {
    fn new(opened_remotely: bool) -> Self {
        Self { pcm: Vec::new(), silence: opened_remotely.then(Silence::default) }
    }

    /// Returns true, once, when the microphone should be closed.
    fn add(&mut self, audio: &[u8]) -> bool {
        if self.pcm.len() < LONGEST_RECORDING {
            self.pcm.extend_from_slice(audio);
        }
        self.silence.as_mut().is_some_and(|silence| silence.ended(audio))
    }

    fn finish(self) -> Option<Vec<u8>> {
        let nobody_spoke = self.silence.is_some_and(|silence| !silence.heard_speech);
        (self.pcm.len() >= SHORTEST_RECORDING && !nobody_spoke).then_some(self.pcm)
    }
}

/// Notices when someone has stopped talking, by loudness.
#[derive(Default)]
struct Silence {
    heard_speech: bool,
    quiet_ms: usize,
    total_ms: usize,
    background: Option<f64>,
    done: bool,
}

impl Silence {
    const ENDS_AFTER_MS: usize = 1_200;
    const GIVES_UP_AFTER_MS: usize = 10_000;
    const QUIETEST_SPEECH: f64 = 300.0;

    fn ended(&mut self, audio: &[u8]) -> bool {
        let ms = audio.len() / MIC_BYTES_PER_MS;
        if self.done || ms == 0 {
            return false;
        }
        let energy: f64 = audio.as_chunks().0.iter().map(|&sample| f64::from(i16::from_le_bytes(sample)).powi(2)).sum();
        let loudness = (energy / (audio.len() / 2) as f64).sqrt();
        let background = self.background.map_or(loudness, |quietest| quietest.min(loudness));
        self.background = Some(background);

        self.total_ms += ms;
        if loudness > Self::QUIETEST_SPEECH.max(background * 2.5) {
            self.heard_speech = true;
            self.quiet_ms = 0;
        } else {
            self.quiet_ms += ms;
        }
        self.done =
            (self.heard_speech && self.quiet_ms >= Self::ENDS_AFTER_MS) || self.total_ms >= Self::GIVES_UP_AFTER_MS;
        self.done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 100 ms of a square wave.
    fn sound(loudness: i16) -> Vec<u8> {
        (0..MIC_HZ / 10).flat_map(|n| if n % 40 < 20 { loudness } else { -loudness }.to_le_bytes()).collect()
    }

    fn close_after(recording: &mut Recording, loudness: i16, limit: usize) -> Option<usize> {
        (1..=limit).find(|_| recording.add(&sound(loudness)))
    }

    #[test]
    fn a_remote_recording_ends_after_silence() {
        let mut recording = Recording::new(true);
        assert_eq!(close_after(&mut recording, 40, 5), None);
        assert_eq!(close_after(&mut recording, 4000, 20), None);
        assert_eq!(close_after(&mut recording, 40, 50), Some(12));
        assert!(!recording.add(&sound(40)), "closes only once");
        assert!(recording.finish().is_some());
    }

    #[test]
    fn a_remote_recording_without_speech_is_dropped() {
        let mut recording = Recording::new(true);
        assert_eq!(close_after(&mut recording, 40, 200), Some(100));
        assert!(recording.finish().is_none());
    }

    #[test]
    fn a_held_recording_only_ends_when_released() {
        let mut recording = Recording::new(false);
        assert_eq!(close_after(&mut recording, 40, 200), None);
        assert!(recording.finish().is_some());
    }

    #[test]
    fn an_accidental_tap_is_dropped() {
        let mut recording = Recording::new(false);
        recording.add(&sound(4000));
        assert!(recording.finish().is_none());
    }
}
