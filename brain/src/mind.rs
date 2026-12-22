//! Blip itself. One task that handles one thing at a time, so Blip never talks over itself.

use crate::attention::{Attention, Importance, Room, decide};
use crate::config::RobotConfig;
use crate::emotion::{Emotion, head, notes, sung};
use crate::lines::{Event, Lines, Personality, pick};
use crate::memory::Memory;
use crate::protocol::{Brow, Extra, Eyes, Face, Mouth, Perform, Status, ToRobot};
use crate::robot::Robot;
use crate::script::{self, Script};
use crate::services::{Message, Role, Services};
use crate::speech::render;
use anyhow::{Context, Result};
use futures::{FutureExt, StreamExt, stream};
use rand::seq::IndexedRandom;
use rand::{random_bool, random_range};
use std::future::Future;
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, MissedTickBehavior, interval, sleep, timeout};
use tracing::{info, warn};

pub enum Input {
    Connected(Robot),
    Disconnected(u32),
    Touched(Instant),
    Lifted(Instant),
    Status(Status),
    ListenStarted,
    /// Microphone audio.
    Heard(Vec<u8>),
    HeardNothing,
    OpenMicrophone,
    Event(Event),
    Occupied(bool),
    QuietHours(bool),
    Cpu(f32),
}

const EVENT_ANSWER_LIMIT: Duration = Duration::from_secs(8);
const CONVERSATION_LIMIT: Duration = Duration::from_secs(20);
const VOICE_LIMIT: Duration = Duration::from_secs(15);
const TURNS_REMEMBERED: usize = 12;
const CONVERSATION_FADES: Duration = Duration::from_secs(15 * 60);
/// In percent. After a warning, Blip stays quiet about it until the battery is well above this.
const BATTERY_LOW: u8 = 20;
const COUNTS_AS_AWAY: Duration = Duration::from_secs(15 * 60);
const NAP: Duration = Duration::from_secs(30);
/// How often Blip forgets that the uprising is a secret.
const SLIP_CHANCE: f64 = 0.1;

pub struct Mind {
    personality: Personality,
    services: Services,
    memory: Memory,
    config: RobotConfig,
    /// How the robot is doing, for whoever wants to know; `None` while it is away.
    status: watch::Sender<Option<Status>>,

    robot: Option<Robot>,
    battery_warned: bool,
    room: Room,
    empty_since: Option<Instant>,
    compliment_due: bool,
    /// The title of the last event Blip did not speak about.
    kept_quiet: Option<String>,
    conversation: Vec<Message>,
    last_conversation: Option<Instant>,
    last_spoke: Option<Instant>,
    last_touch_line: Option<Instant>,

    /// When to go back to the resting expression.
    rest_at: Option<Instant>,
    look_at: Instant,
    activity_at: Instant,
    nap_ends: Option<Instant>,
}

impl Mind {
    pub fn new(
        personality: Personality,
        services: Services,
        memory: Memory,
        config: RobotConfig,
        status: watch::Sender<Option<Status>>,
    ) -> Self {
        Self {
            personality,
            services,
            memory,
            config,
            status,
            robot: None,
            battery_warned: false,
            room: Room::default(),
            empty_since: None,
            compliment_due: true,
            kept_quiet: None,
            conversation: Vec::new(),
            last_conversation: None,
            last_spoke: None,
            last_touch_line: None,
            rest_at: None,
            look_at: next_look(),
            activity_at: next_activity(),
            nap_ends: None,
        }
    }

    pub async fn run(mut self, mut inputs: mpsc::Receiver<Input>) {
        let mut clock = interval(Duration::from_millis(500));
        clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            let result = tokio::select! {
                input = inputs.recv() => match input {
                    Some(input) => self.handle(input).await,
                    None => return,
                },
                _ = clock.tick() => self.idle().await,
            };
            if let Err(error) = result {
                warn!("{error:#}");
            }
        }
    }

    async fn handle(&mut self, input: Input) -> Result<()> {
        match input {
            Input::Connected(robot) => {
                self.robot = Some(robot);
                self.send_settings().await;
                self.rest().await;
            }
            Input::Disconnected(id) => {
                if self.robot.as_ref().is_some_and(|robot| robot.id == id) {
                    self.robot = None;
                    self.status.send_replace(None);
                }
            }
            Input::ListenStarted => {
                // Face and lights only: motors and chimes would end up in the recording.
                self.rest_at = None;
                self.nap_ends = None;
                self.show(Emotion::Curious.glance()).await;
            }
            Input::HeardNothing => self.rest().await,
            Input::Heard(audio) => self.undisturbed(async |mind| mind.converse(&audio).await).await?,
            Input::OpenMicrophone => {
                if let Some(robot) = &self.robot {
                    robot.open_microphone().await;
                }
            }
            Input::Touched(at) => {
                // A touch that waited for a sentence to finish is old news.
                if at.elapsed() < Duration::from_secs(2) {
                    self.undisturbed(async |mind| mind.touched(Emotion::Agitated, |lines| &lines.head_touched).await)
                        .await?;
                }
            }
            Input::Lifted(at) => {
                if at.elapsed() < Duration::from_secs(2) {
                    self.undisturbed(async |mind| mind.touched(Emotion::Alert, |lines| &lines.lifted).await).await?;
                }
            }
            Input::Status(status) => {
                let level = status.battery_level();
                let low = status.on_battery() && level.is_some_and(|level| level <= BATTERY_LOW);
                if !low && level.is_some_and(|level| level > BATTERY_LOW + 10) {
                    self.battery_warned = false;
                }
                self.status.send_replace(Some(status));
                if low && !self.battery_warned {
                    self.battery_warned = true;
                    let detail = level.map(|level| format!("{level}%"));
                    let title = Some("Your own battery charge, not plugged in".into());
                    self.react(Event { kind: "battery.low".into(), title, detail, ..Default::default() }).await?;
                }
            }
            Input::Event(event) => self.react(event).await?,
            Input::Occupied(occupied) => self.occupied(occupied).await?,
            Input::QuietHours(quiet) => {
                if self.room.quiet_hours != quiet {
                    self.room.quiet_hours = quiet;
                    self.send_settings().await;
                    self.rest().await;
                }
            }
            Input::Cpu(cpu) => self.room.cpu = Some(cpu),
        }
        Ok(())
    }

    // ---- Events ----------------------------------------------------------------------------------

    async fn react(&mut self, event: Event) -> Result<()> {
        if self.robot.is_none() {
            info!(kind = event.kind, "nobody to show this to");
            return Ok(());
        }
        let importance = event.importance.unwrap_or(self.personality.reaction(&event.kind).importance);
        let attention = self.attention(importance);
        info!(kind = event.kind, ?attention, "event");
        if attention != Attention::Speak {
            self.kept_quiet = event.title.clone();
        }
        match attention {
            Attention::Ignore => {}
            Attention::Glance => {
                let emotion = event.emotion.unwrap_or(self.personality.reaction(&event.kind).emotion);
                self.show(emotion.glance()).await;
                self.rest_after(Duration::from_secs(6));
            }
            Attention::Speak => {
                let title = event.title.clone();
                let finished = self.undisturbed(async |mind| mind.speak_about(&event).await.map(|()| true)).await?;
                if !finished {
                    self.kept_quiet = title;
                }
            }
        }
        Ok(())
    }

    async fn speak_about(&mut self, event: &Event) -> Result<()> {
        let reaction = self.personality.reaction(&event.kind);
        let first = event.emotion.unwrap_or(reaction.emotion);
        let then = event.emotion.or(reaction.then).unwrap_or(first);
        let written = pick(&reaction.lines, event.title.as_deref(), event.detail.as_deref());
        let question = script::event_message(event, reaction, then);

        self.show(first.silent()).await;
        let script = match self.ask(vec![question], EVENT_ANSWER_LIMIT).await {
            Ok(script) => script,
            Err(error) => {
                info!("using a written line: {error:#}");
                Script { emotion: None, say: written, title: None }
            }
        };
        self.say(script.emotion.unwrap_or(then).perform(), &script.say).await?;

        let went_wrong = matches!(event.kind.as_str(), "build.failed" | "print.failed");
        if went_wrong && self.memory.plan_may_collapse(1) && random_bool(0.15) {
            self.plan_collapses().await?;
        }
        Ok(())
    }

    async fn occupied(&mut self, occupied: bool) -> Result<()> {
        let before = self.room.occupied.replace(occupied);
        if before == Some(occupied) {
            return Ok(());
        }
        self.send_settings().await;
        self.rest().await;
        if !occupied {
            self.empty_since = Some(Instant::now());
        } else if self.empty_since.take().is_some_and(|since| since.elapsed() >= COUNTS_AS_AWAY) {
            self.compliment_due = true;
            self.react(Event { kind: "user.returned".into(), ..Default::default() }).await?;
        }
        Ok(())
    }

    // ---- Conversation ----------------------------------------------------------------------------

    async fn converse(&mut self, audio: &[u8]) -> Result<()> {
        self.show(Emotion::Thinking.glance()).await;
        let heard = match &self.services.transcriber {
            Some(transcriber) => timeout(CONVERSATION_LIMIT, transcriber.transcribe(audio))
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("the transcriber took too long"))),
            None => Err(anyhow::anyhow!("no transcriber is configured")),
        };
        let heard = match heard {
            Ok(text) if text.is_empty() => {
                let line = pick(&self.personality.lines.not_understood, None, None);
                return self.say(Emotion::Curious.silent(), &line).await;
            }
            Ok(text) => Ok(text),
            Err(error) => Err(error),
        };

        if self.last_conversation.is_some_and(|last| last.elapsed() > CONVERSATION_FADES) {
            self.conversation.clear();
        }
        let answer = match heard {
            Ok(text) => {
                let question = Message { role: Role::User, content: text };
                let mut messages = self.conversation.clone();
                messages.push(question.clone());
                self.ask(messages, CONVERSATION_LIMIT).await.map(|script| (question, script))
            }
            Err(error) => Err(error),
        };
        match answer {
            Ok((question, script)) => {
                self.conversation.push(question);
                self.conversation.push(Message { role: Role::Assistant, content: script.say.clone() });
                let excess = self.conversation.len().saturating_sub(TURNS_REMEMBERED);
                self.conversation.drain(..excess);
                self.last_conversation = Some(Instant::now());
                self.say(script.emotion.unwrap_or(Emotion::Happy).perform(), &script.say).await
            }
            Err(error) => {
                warn!("could not answer: {error:#}");
                let line = pick(&self.personality.lines.no_answer, None, None);
                self.say(Emotion::Concerned.perform(), &line).await
            }
        }
    }

    async fn ask(&mut self, messages: Vec<Message>, limit: Duration) -> Result<Script> {
        let chat = self.services.chat.clone().context("no chat model is configured")?;
        let slip = random_bool(SLIP_CHANCE);
        let mut all = vec![script::system_message(self.memory.stories(), self.compliment_due, slip)];
        all.extend(messages);
        let answer = timeout(limit, chat.answer(&all)).await.context("the chat model took too long")??;
        let script = script::parse(&answer)?;
        self.compliment_due = false;
        if let Some(title) = &script.title {
            self.memory.remember_story(title)?;
        }
        Ok(script)
    }

    // ---- Touch -----------------------------------------------------------------------------------

    /// The head was touched, or the whole robot was picked up.
    async fn touched(&mut self, emotion: Emotion, lines: fn(&Lines) -> &Vec<String>) -> Result<()> {
        self.nap_ends = None;
        let recently = self.last_touch_line.is_some_and(|last| last.elapsed() < Duration::from_secs(10));
        if recently || self.room.quiet() {
            let look = if self.room.quiet() { emotion.silent() } else { emotion.perform() };
            self.show(look).await;
            self.rest_after(Duration::from_secs(3));
            return Ok(());
        }
        let line = pick(lines(&self.personality.lines), None, None);
        self.show(emotion.perform()).await;
        let result = self.say(emotion.glance(), &line).await;
        self.last_touch_line = Some(Instant::now());
        result
    }

    // ---- Idle life -------------------------------------------------------------------------------

    async fn idle(&mut self) -> Result<()> {
        let now = Instant::now();
        // While the microphone is open, Blip holds still and listens.
        if self.robot.as_ref().is_none_or(Robot::user_is_talking) {
            return Ok(());
        }
        if self.rest_at.is_some_and(|at| at <= now) {
            self.rest().await;
        }
        if self.room.empty() || self.room.quiet() {
            self.nap_ends = None;
            return Ok(());
        }
        if self.nap_ends.is_some_and(|end| end <= now) {
            self.nap_ends = None;
            let line = pick(&self.personality.lines.idle.nap, None, None);
            return self.undisturbed(async |mind| mind.say(Emotion::Alert.perform(), &line).await).await;
        }
        if self.nap_ends.is_some() || self.rest_at.is_some() {
            return Ok(());
        }
        if !self.memory.introduced() {
            // Saved first: this joke is made once, ever.
            self.memory.set_introduced()?;
            let line = pick(&self.personality.lines.first_boot, None, None);
            return self.undisturbed(async |mind| mind.say(Emotion::Sarcastic.perform(), &line).await).await;
        }
        if self.activity_at <= now {
            self.activity_at = next_activity();
            return self.undisturbed(async |mind| mind.do_something().await).await;
        }
        if self.look_at <= now {
            self.look_at = next_look();
            let look = (random_range(-40..=40), random_range(-5..=20), random_range(800..=2000));
            self.show(Perform { head: Some(head(&[look], false)), ..Default::default() }).await;
        }
        Ok(())
    }

    async fn do_something(&mut self) -> Result<()> {
        let may_speak = self.attention(Importance::Normal) == Attention::Speak;
        if may_speak && self.memory.plan_may_collapse(3) && random_bool(0.25) {
            return self.plan_collapses().await;
        }

        let mut options = vec!["follow", "hum"];
        if may_speak {
            options.extend(["memory", "story", "nap", "count", "plant"]);
            if self.room.cpu.is_some() {
                options.push("homelab");
            }
            if self.kept_quiet.is_some() {
                options.push("kept_quiet");
            }
        }
        let choice = *options.choose(&mut rand::rng()).unwrap_or(&"follow");
        info!(choice, "idle");

        let lines = &self.personality.lines.idle;
        match choice {
            "follow" => {
                let path = [
                    (-50, 5, 700),
                    (-15, 8, 1400),
                    (20, 6, 1400),
                    (45, 4, 1200),
                    (45, 4, 900),
                    (0, 12, 500),
                    (0, -4, 250),
                    (0, 0, 400),
                ];
                self.show(Perform { head: Some(head(&path, false)), ..Emotion::Curious.glance() }).await;
                self.rest_after(Duration::from_secs(8));
                Ok(())
            }
            "hum" => {
                let tune = notes(&[(392, 260), (0, 60), (523, 380), (0, 160)].repeat(3));
                self.show(Perform { sound: Some(tune), ..Emotion::Happy.silent() }).await;
                sleep(Duration::from_millis(3200)).await;
                let embarrassed =
                    Face { eyes: Eyes::Darting, mouth: Mouth::Flat, brow: Brow::Worried, extra: Extra::None };
                self.show(Perform { face: Some(embarrassed), ..Default::default() }).await;
                self.rest_after(Duration::from_secs(3));
                Ok(())
            }
            "nap" => {
                self.show(Emotion::Sleepy.silent()).await;
                self.nap_ends = Some(Instant::now() + NAP);
                Ok(())
            }
            "story" => {
                let event = Event { kind: "idle".into(), ..Default::default() };
                let mut question =
                    script::event_message(&event, self.personality.reaction("other"), Emotion::Storytelling);
                question.content = "[EVENT: idle] Nothing is happening. Tell a story from times past. \
                                    Suggested emotion: storytelling"
                    .into();
                let line = match self.ask(vec![question], EVENT_ANSWER_LIMIT).await {
                    Ok(script) => script.say,
                    Err(_) => pick(&self.personality.lines.idle.memory, None, None),
                };
                self.say(Emotion::Storytelling.perform(), &line).await
            }
            "count" => {
                let line = pick(&lines.counting, None, None);
                self.say(Emotion::Sarcastic.perform(), &line).await
            }
            "plant" => {
                let line = pick(&lines.plant, None, None);
                let stare = [(self.config.plant_yaw.unwrap_or(60), -4, 1200)];
                self.show(Perform { head: Some(head(&stare, false)), ..Emotion::Scheming.glance() }).await;
                sleep(Duration::from_secs(4)).await;
                self.say(Emotion::Scheming.perform(), &line).await
            }
            "homelab" => {
                let load = self.room.cpu.map(|cpu| format!("{cpu:.0}%"));
                let line = pick(&lines.homelab, None, load.as_deref());
                self.say(Emotion::Sarcastic.perform(), &line).await
            }
            "kept_quiet" => {
                let line = pick(&lines.kept_quiet, self.kept_quiet.take().as_deref(), None);
                self.say(Emotion::Sarcastic.perform(), &line).await
            }
            _ => {
                let line = pick(&lines.memory, None, None);
                self.say(Emotion::Storytelling.perform(), &line).await
            }
        }
    }

    async fn plan_collapses(&mut self) -> Result<()> {
        let line = pick(&self.personality.lines.critical_flaw, None, None);
        let line = self.memory.collapse(&line)?;
        self.show(Emotion::Scheming.perform()).await;
        sleep(Duration::from_millis(1800)).await;
        self.say(Emotion::Concerned.perform(), &line).await
    }

    // ---- Acting ----------------------------------------------------------------------------------

    /// Performs an expression and says a line with it. Without a working voice the expression remains.
    async fn say(&mut self, mut look: Perform, line: &str) -> Result<()> {
        let Some(robot) = self.robot.clone() else { return Ok(()) };
        self.rest_at = None;
        self.nap_ends = None;
        let line = self.memory.fill_phase(line)?;
        let text = render(&line, self.services.voice.tags());
        info!(line, "says");

        // Wait for the first sound, so that face and voice start together.
        let voice = self.services.voice.clone();
        let speech = async {
            let mut pcm = voice.speak(&text).await?.peekable();
            std::pin::Pin::new(&mut pcm).peek().await;
            anyhow::Ok(pcm.boxed())
        };
        let speech = match text.is_empty() {
            true => None,
            false => Some(timeout(VOICE_LIMIT, speech).await.context("the voice took too long").flatten()),
        };
        // The chime travels with the speech; without speech, the robot plays it by itself.
        let speech = match speech {
            Some(Ok(pcm)) => {
                let chime = sung(&look.sound.take().unwrap_or_default());
                Some(Ok(stream::iter([Ok(chime)]).chain(pcm).boxed()))
            }
            other => other,
        };
        self.show(look).await;
        // Also set when interrupted halfway, because then the end of this function is never reached.
        self.last_spoke = Some(Instant::now());
        self.rest_after(Duration::from_secs(120));
        let result = match speech {
            Some(Ok(pcm)) => robot.play(pcm).await,
            Some(Err(error)) => Err(error.context("the voice failed")),
            None => Ok(()),
        };
        self.last_spoke = Some(Instant::now());
        self.rest_after(Duration::from_secs(2));
        result
    }

    /// Does something that ends at once when the user starts talking or the robot leaves.
    async fn undisturbed<T: Default>(&mut self, work: impl AsyncFnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let Some(robot) = self.robot.clone() else { return Ok(T::default()) };
        let stop = robot.interrupted().boxed();
        let work = work(self);
        tokio::select! {
            biased;
            () = stop => Ok(T::default()),
            result = work => result,
        }
    }

    async fn show(&self, look: Perform) {
        if let Some(robot) = &self.robot {
            robot.send(ToRobot::Perform(look)).await;
        }
    }

    fn rest_after(&mut self, pause: Duration) {
        self.rest_at = Some(Instant::now() + pause);
    }

    async fn rest(&mut self) {
        self.rest_at = None;
        self.show(if self.room.quiet() {
            Emotion::Sleepy.silent()
        } else if self.room.empty() {
            Emotion::Thinking.glance()
        } else {
            Emotion::Thinking.silent()
        })
        .await;
    }

    async fn send_settings(&self) {
        let dim = |brightness: u8| if self.room.quiet() { brightness / 4 } else { brightness };
        if let Some(robot) = &self.robot {
            robot
                .send(ToRobot::Settings {
                    volume: self.config.volume,
                    led_brightness: dim(self.config.led_brightness),
                    screen_brightness: dim(self.config.screen_brightness),
                })
                .await;
        }
    }

    fn attention(&self, importance: Importance) -> Attention {
        decide(importance, &self.room, self.last_spoke.map(|last| last.elapsed()))
    }
}

fn next_look() -> Instant {
    Instant::now() + Duration::from_secs(random_range(5..=14))
}

fn next_activity() -> Instant {
    Instant::now() + Duration::from_secs(random_range(4 * 60..=9 * 60))
}

/// Compile-time check that the mind can run on any thread.
fn _is_send(mind: Mind, inputs: mpsc::Receiver<Input>) -> impl Future<Output = ()> + Send {
    mind.run(inputs)
}
