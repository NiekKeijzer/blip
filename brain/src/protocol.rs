//! Messages exchanged with the robot. See SPEC.md section 5.
//!
//! `protocol/fixtures/` holds one example of each message. The tests at the bottom keep this file
//! and the fixtures identical; the firmware tests parse the same files.

use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 2;
/// Sample rate of speech sent to the robot.
pub const SPEECH_HZ: u32 = 24_000;
/// Sample rate of microphone audio sent by the robot.
pub const MIC_HZ: u32 = 16_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToRobot {
    Settings { volume: u8, led_brightness: u8, screen_brightness: u8 },
    Perform(Perform),
    SpeechStart { id: u32, sample_rate: u32 },
    SpeechEnd { id: u32 },
    Listen { open: bool },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromRobot {
    /// `signal` is the strength of the robot's Wi-Fi in dBm: -50 is excellent, below -70 is poor.
    Hello {
        protocol: u32,
        firmware: String,
        #[serde(default)]
        signal: i32,
    },
    Touched {
        zone: Zone,
    },
    /// Somebody picked the robot up or shook it.
    Lifted,
    Status(Status),
    ListenStart,
    ListenEnd,
    SpeechDone {
        id: u32,
    },
}

/// Sent every minute, and at once when the power cable goes in or out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub battery_mv: u16,
    /// Positive while the battery is being used, negative while it charges.
    pub battery_ma: i32,
    pub signal: i32,
    /// Of the chip, in °C.
    pub temperature: i32,
}

impl Status {
    /// An estimate in percent, from the voltage. `None` when no battery is measured.
    pub fn battery_level(&self) -> Option<u8> {
        const CURVE: [(u16, u16); 7] =
            [(3300, 0), (3500, 8), (3650, 20), (3750, 45), (3850, 65), (4000, 85), (4150, 100)];
        if self.battery_mv < 2500 {
            return None;
        }
        let mv = self.battery_mv.clamp(3300, 4150);
        let part = CURVE.windows(2).find(|part| mv <= part[1].0)?;
        let ((low, from), (high, to)) = (part[0], part[1]);
        Some((from + (mv - low) * (to - from) / (high - low)) as u8)
    }

    pub fn charging(&self) -> bool {
        self.battery_ma < -20
    }

    pub fn on_battery(&self) -> bool {
        self.battery_ma > 20
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Front,
    Middle,
    Back,
}

/// A change of expression. Missing parts stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Perform {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<Face>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leds: Option<Leds>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<Head>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<Vec<Note>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub eyes: Eyes,
    pub mouth: Mouth,
    pub brow: Brow,
    pub extra: Extra,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Eyes {
    Open,
    Wide,
    Half,
    Slit,
    Closed,
    Happy,
    Heart,
    Shades,
    Dreamy,
    Worried,
    Darting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mouth {
    Smile,
    Flat,
    Open,
    Wavy,
    Smirk,
    Small,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Brow {
    None,
    Raised,
    Angry,
    Worried,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extra {
    None,
    Zzz,
    Thought,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Leds {
    pub pattern: Pattern,
    pub colors: Vec<String>,
    pub period_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    Off,
    Solid,
    Pulse,
    Blink,
    Chase,
    Rainbow,
    Heartbeat,
    Flash,
    Gradient,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub frames: Vec<Pose>,
    pub repeat: bool,
}

/// Degrees. Yaw 0 is straight ahead, positive is Blip's left. `ms` is how long the move takes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub yaw: i16,
    pub pitch: i16,
    pub ms: u16,
}

/// `hz: 0` is a pause.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub hz: u16,
    pub ms: u16,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn fixture(name: &str) -> Value {
        let path = format!("{}/../protocol/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(&path).expect(&path)).unwrap()
    }

    #[test]
    fn messages_to_the_robot_match_the_fixtures() {
        let perform = ToRobot::Perform(Perform {
            face: Some(Face { eyes: Eyes::Half, mouth: Mouth::Flat, brow: Brow::Raised, extra: Extra::None }),
            leds: Some(Leds {
                pattern: Pattern::Blink,
                colors: vec!["#ffaa00".into(), "#201000".into()],
                period_ms: 1200,
            }),
            head: Some(Head {
                frames: vec![Pose { yaw: 20, pitch: 25, ms: 900 }, Pose { yaw: -5, pitch: 40, ms: 400 }],
                repeat: true,
            }),
            sound: Some(vec![Note { hz: 220, ms: 80 }, Note { hz: 0, ms: 60 }]),
        });
        let lights_only = ToRobot::Perform(Perform {
            leds: Some(Leds { pattern: Pattern::Off, colors: vec![], period_ms: 0 }),
            ..Default::default()
        });
        let cases = [
            ("settings", ToRobot::Settings { volume: 160, led_brightness: 80, screen_brightness: 140 }),
            ("perform", perform),
            ("perform_lights_only", lights_only),
            ("speech_start", ToRobot::SpeechStart { id: 7, sample_rate: SPEECH_HZ }),
            ("speech_end", ToRobot::SpeechEnd { id: 7 }),
            ("listen", ToRobot::Listen { open: true }),
        ];
        for (name, message) in cases {
            assert_eq!(serde_json::to_value(&message).unwrap(), fixture(name), "{name}");
        }
    }

    #[test]
    fn the_battery_level_follows_the_voltage() {
        let level = |battery_mv| Status { battery_mv, battery_ma: 0, signal: 0, temperature: 0 }.battery_level();
        assert_eq!([level(0), level(3000), level(3650), level(3700)], [None, Some(0), Some(20), Some(32)]);
        assert_eq!([level(4150), level(4300)], [Some(100), Some(100)]);
        assert!((3300..4150).all(|mv| level(mv) <= level(mv + 1)), "never goes the wrong way");
    }

    #[test]
    fn messages_from_the_robot_match_the_fixtures() {
        let cases = [
            ("hello", FromRobot::Hello { protocol: VERSION, firmware: "0.1.0".into(), signal: -58 }),
            ("touched", FromRobot::Touched { zone: Zone::Middle }),
            ("lifted", FromRobot::Lifted),
            ("status", FromRobot::Status(Status { battery_mv: 3920, battery_ma: -310, signal: -74, temperature: 47 })),
            ("listen_start", FromRobot::ListenStart),
            ("listen_end", FromRobot::ListenEnd),
            ("speech_done", FromRobot::SpeechDone { id: 7 }),
        ];
        for (name, message) in cases {
            let parsed: FromRobot = serde_json::from_value(fixture(name)).unwrap();
            assert_eq!(parsed, message, "{name}");
        }
    }
}
