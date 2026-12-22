//! What each emotion looks and sounds like, built from the robot's primitives. SPEC.md section 8.5.

use crate::protocol::{Brow, Extra, Eyes, Face, Head, Leds, Mouth, Note, Pattern, Perform, Pose, SPEECH_HZ};
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Emotion {
    Happy,
    Sarcastic,
    Curious,
    Proud,
    Concerned,
    Scheming,
    Sleepy,
    Thinking,
    Alert,
    Love,
    Storytelling,
    Agitated,
}

/// The pitch Blip returns to when nothing is going on, in degrees.
pub const LEVEL: i16 = 30;
/// As loud as the robot plays its own notes.
const CHIME_PEAK: f32 = 32_000.0;

fn face(eyes: Eyes, mouth: Mouth, brow: Brow, extra: Extra) -> Face {
    Face { eyes, mouth, brow, extra }
}

fn leds(pattern: Pattern, colors: &[&str], period_ms: u32) -> Leds {
    Leds { pattern, colors: colors.iter().map(|c| c.to_string()).collect(), period_ms }
}

/// Keyframes as `(yaw, pitch relative to level, ms)`.
pub fn head(frames: &[(i16, i16, u16)], repeat: bool) -> Head {
    let frames = frames.iter().map(|&(yaw, pitch, ms)| Pose { yaw, pitch: LEVEL + pitch, ms }).collect();
    Head { frames, repeat }
}

pub fn notes(notes: &[(u16, u16)]) -> Vec<Note> {
    notes.iter().map(|&(hz, ms)| Note { hz, ms }).collect()
}

/// Notes as speech audio. Sent in front of a line, they cannot drift apart from it on the way.
pub fn sung(notes: &[Note]) -> Bytes {
    let mut pcm = Vec::new();
    for note in notes {
        let samples = SPEECH_HZ * u32::from(note.ms) / 1000;
        for n in 0..samples {
            // 5 ms in and out, against clicks.
            let fade = (n.min(samples - n) as f32 / (SPEECH_HZ / 200) as f32).min(1.0);
            let wave = (TAU * f32::from(note.hz) * n as f32 / SPEECH_HZ as f32).sin();
            pcm.extend_from_slice(&((wave * fade * CHIME_PEAK) as i16).to_le_bytes());
        }
    }
    pcm.into()
}

impl Emotion {
    pub fn perform(self) -> Perform {
        let (face, leds, head, sound) = match self {
            Emotion::Happy => (
                face(Eyes::Happy, Mouth::Smile, Brow::None, Extra::None),
                leds(Pattern::Pulse, &["#ffc83c", "#50dc50"], 2400),
                head(&[(0, 12, 250), (0, -6, 250), (0, 8, 250), (0, 0, 300)], false),
                notes(&[(880, 90), (1318, 140)]),
            ),
            Emotion::Sarcastic => (
                face(Eyes::Half, Mouth::Flat, Brow::Raised, Extra::None),
                leds(Pattern::Blink, &["#ff9600"], 1600),
                head(&[(20, 0, 900), (20, 0, 900), (0, 0, 700)], false),
                notes(&[(196, 70), (0, 40), (147, 160)]),
            ),
            Emotion::Curious => (
                face(Eyes::Wide, Mouth::Small, Brow::Raised, Extra::None),
                leds(Pattern::Chase, &["#00d2ff"], 900),
                head(&[(-18, 6, 300), (18, 8, 450), (0, 6, 350)], false),
                notes(&[(523, 70), (698, 90)]),
            ),
            Emotion::Proud => (
                face(Eyes::Shades, Mouth::Smile, Brow::None, Extra::None),
                leds(Pattern::Rainbow, &[], 1800),
                head(&[(-8, 14, 300), (8, 14, 300), (0, 18, 500)], false),
                notes(&[(784, 100), (988, 100), (1318, 220)]),
            ),
            Emotion::Concerned => (
                face(Eyes::Worried, Mouth::Wavy, Brow::Worried, Extra::None),
                leds(Pattern::Pulse, &["#b41e1e"], 2600),
                head(&[(0, -12, 800)], false),
                notes(&[(196, 260), (175, 320)]),
            ),
            Emotion::Scheming => (
                face(Eyes::Slit, Mouth::Smirk, Brow::Angry, Extra::None),
                leds(Pattern::Pulse, &["#6400b4"], 3600),
                head(&[(5, -4, 1600), (-5, -4, 1600)], true),
                notes(&[(110, 380)]),
            ),
            Emotion::Sleepy => (
                face(Eyes::Closed, Mouth::Small, Brow::None, Extra::Zzz),
                leds(Pattern::Pulse, &["#0a1e50"], 5000),
                head(&[(0, -20, 1800)], false),
                notes(&[]),
            ),
            Emotion::Thinking => (
                face(Eyes::Darting, Mouth::Small, Brow::None, Extra::Thought),
                leds(Pattern::Chase, &["#003c50", "#001e64"], 4000),
                head(&[(0, 0, 900)], false),
                notes(&[]),
            ),
            Emotion::Alert => (
                face(Eyes::Wide, Mouth::Open, Brow::None, Extra::None),
                leds(Pattern::Flash, &["#ff0000"], 350),
                head(&[(-7, 6, 120), (7, 6, 120), (-7, 6, 120), (7, 6, 120), (0, 6, 150)], false),
                notes(&[(1760, 60), (0, 40), (1760, 60), (0, 40), (2093, 110)]),
            ),
            Emotion::Love => (
                face(Eyes::Heart, Mouth::Smile, Brow::None, Extra::None),
                leds(Pattern::Heartbeat, &["#ff3c78"], 1100),
                head(&[(8, -8, 500), (-8, -8, 500), (0, -6, 500)], false),
                notes(&[(523, 110), (659, 110), (784, 260)]),
            ),
            Emotion::Storytelling => (
                face(Eyes::Dreamy, Mouth::Smile, Brow::None, Extra::None),
                leds(Pattern::Gradient, &["#ff7814", "#ff4678"], 6000),
                head(&[(10, 2, 1900), (-10, 2, 1900)], true),
                notes(&[(392, 120), (494, 120), (587, 120), (784, 200)]),
            ),
            Emotion::Agitated => (
                face(Eyes::Slit, Mouth::Flat, Brow::Angry, Extra::None),
                leds(Pattern::Flash, &["#ff5000"], 300),
                head(&[(0, 22, 120), (0, 4, 450)], false),
                notes(&[(330, 60), (247, 120)]),
            ),
        };
        Perform { face: Some(face), leds: Some(leds), head: Some(head), sound: Some(sound) }
    }

    /// Face and lights only.
    pub fn glance(self) -> Perform {
        Perform { head: None, sound: None, ..self.perform() }
    }

    /// The expression without its chime.
    pub fn silent(self) -> Perform {
        Perform { sound: None, ..self.perform() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sung_notes_have_the_right_length_pitch_and_silence() {
        let pcm = sung(&notes(&[(1000, 100), (0, 50)]));
        let samples: Vec<i16> = pcm.as_chunks().0.iter().map(|&sample| i16::from_le_bytes(sample)).collect();
        let (note, pause) = samples.split_at(2_400);
        assert_eq!(pause, [0; 1_200]);
        let upward = note.windows(2).filter(|pair| pair[0] < 0 && pair[1] >= 0).count();
        assert!((98..=100).contains(&upward), "{upward} waves in 100 ms of 1000 Hz");
        assert!(note[0] == 0 && note[2_399].abs() < 2_000 && note.iter().max() > Some(&31_000));
    }
}
