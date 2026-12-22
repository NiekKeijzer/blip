//! Decides whether something is worth Blip's voice. SPEC.md section 6.2.

use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Importance {
    /// Never worth more than a look.
    Glance,
    Low,
    Normal,
    High,
    Urgent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attention {
    Ignore,
    /// Face and lights only.
    Glance,
    /// The full performance, with a line.
    Speak,
}

/// What the brain knows about the office.
#[derive(Debug, Clone, Copy, Default)]
pub struct Room {
    /// `None` until Home Assistant says so; treated as in use.
    pub occupied: Option<bool>,
    pub quiet_hours: bool,
    pub cpu: Option<f32>,
}

impl Room {
    pub fn empty(&self) -> bool {
        self.occupied == Some(false)
    }

    /// Quiet hours only count while someone is there.
    pub fn quiet(&self) -> bool {
        self.quiet_hours && !self.empty()
    }
}

/// How much longer Blip's pauses are than at the highest chattiness, 10.
pub fn patience(chattiness: u8) -> f64 {
    1.5_f64.powi(10 - i32::from(chattiness))
}

/// `since_spoke` is `None` when Blip has not said anything unsolicited yet.
pub fn decide(importance: Importance, room: &Room, since_spoke: Option<Duration>, chattiness: u8) -> Attention {
    if room.empty() {
        return Attention::Ignore;
    }
    if room.quiet() {
        return Attention::Glance;
    }
    let minimum_gap = match importance {
        Importance::Glance => return Attention::Glance,
        Importance::Low => Duration::from_secs(20 * 60).mul_f64(patience(chattiness)),
        Importance::Normal => Duration::from_secs(3 * 60).mul_f64(patience(chattiness)),
        Importance::High => Duration::from_secs(20),
        Importance::Urgent => Duration::ZERO,
    };
    match since_spoke {
        Some(gap) if gap < minimum_gap => Attention::Glance,
        _ => Attention::Speak,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Importance; 5] =
        [Importance::Glance, Importance::Low, Importance::Normal, Importance::High, Importance::Urgent];

    fn room(occupied: Option<bool>, quiet_hours: bool) -> Room {
        Room { occupied, quiet_hours, cpu: None }
    }

    #[test]
    fn an_empty_office_is_ignored_even_in_quiet_hours() {
        for importance in ALL {
            assert_eq!(decide(importance, &room(Some(false), false), None, 10), Attention::Ignore);
            assert_eq!(decide(importance, &room(Some(false), true), None, 10), Attention::Ignore);
        }
    }

    #[test]
    fn quiet_hours_never_speak() {
        for importance in ALL {
            assert_eq!(decide(importance, &room(Some(true), true), None, 10), Attention::Glance);
            assert_eq!(decide(importance, &room(None, true), None, 10), Attention::Glance);
        }
    }

    #[test]
    fn recent_speech_only_blocks_less_important_things() {
        let minute = Some(Duration::from_secs(60));
        let here = room(Some(true), false);
        assert_eq!(decide(Importance::Low, &here, minute, 10), Attention::Glance);
        assert_eq!(decide(Importance::Normal, &here, minute, 10), Attention::Glance);
        assert_eq!(decide(Importance::High, &here, minute, 10), Attention::Speak);
        assert_eq!(decide(Importance::Urgent, &here, Some(Duration::ZERO), 10), Attention::Speak);
    }

    #[test]
    fn less_chattiness_only_holds_back_less_important_things() {
        let ten_minutes = Some(Duration::from_secs(10 * 60));
        let here = room(Some(true), false);
        assert_eq!(decide(Importance::Normal, &here, ten_minutes, 10), Attention::Speak);
        assert_eq!(decide(Importance::Normal, &here, ten_minutes, 3), Attention::Glance);
        assert_eq!(decide(Importance::High, &here, ten_minutes, 1), Attention::Speak);
        assert_eq!(decide(Importance::Urgent, &here, Some(Duration::ZERO), 1), Attention::Speak);
        assert_eq!(decide(Importance::Urgent, &room(None, true), None, 10), Attention::Glance);
    }

    #[test]
    fn unknown_occupancy_counts_as_in_use() {
        assert_eq!(decide(Importance::Low, &room(None, false), None, 10), Attention::Speak);
        assert_eq!(decide(Importance::Glance, &room(None, false), None, 10), Attention::Glance);
    }
}
