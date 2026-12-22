//! Blip's written lines and event reactions, from `brain/personality/`.

use crate::attention::Importance;
use crate::emotion::Emotion;
use anyhow::{Context, Result};
use rand::seq::IndexedRandom;
use serde::Deserialize;
use std::collections::HashMap;

pub const PROMPT: &str = include_str!("../personality/prompt.md");

/// Something that happened. See SPEC.md section 6.1.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub kind: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub emotion: Option<Emotion>,
    #[serde(default)]
    pub importance: Option<Importance>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reaction {
    pub emotion: Emotion,
    pub then: Option<Emotion>,
    pub importance: Importance,
    pub lines: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lines {
    pub first_boot: Vec<String>,
    pub head_touched: Vec<String>,
    pub lifted: Vec<String>,
    pub no_answer: Vec<String>,
    pub not_understood: Vec<String>,
    pub critical_flaw: Vec<String>,
    pub idle: IdleLines,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdleLines {
    pub memory: Vec<String>,
    pub nap: Vec<String>,
    pub counting: Vec<String>,
    pub homelab: Vec<String>,
    pub plant: Vec<String>,
    pub kept_quiet: Vec<String>,
}

pub struct Personality {
    reactions: HashMap<String, Reaction>,
    pub lines: Lines,
}

impl Personality {
    pub fn load() -> Result<Self> {
        Ok(Self {
            reactions: toml::from_str(include_str!("../personality/events.toml")).context("events.toml")?,
            lines: toml::from_str(include_str!("../personality/lines.toml")).context("lines.toml")?,
        })
    }

    pub fn reaction(&self, kind: &str) -> &Reaction {
        self.reactions.get(kind).unwrap_or_else(|| &self.reactions["other"])
    }
}

/// Picks a random line that can be completed with the title and detail at hand.
pub fn pick(lines: &[String], title: Option<&str>, detail: Option<&str>) -> String {
    let usable: Vec<&String> = lines
        .iter()
        .filter(|line| title.is_some() || !line.contains("{title}"))
        .filter(|line| detail.is_some() || !line.contains("{detail}"))
        .collect();
    usable
        .choose(&mut rand::rng())
        .map(|line| line.replace("{title}", title.unwrap_or_default()).replace("{detail}", detail.unwrap_or_default()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_personality_files_load_and_every_speaking_reaction_works_without_details() {
        let personality = Personality::load().unwrap();
        for (kind, reaction) in &personality.reactions {
            if reaction.importance != Importance::Glance {
                assert!(!pick(&reaction.lines, None, None).is_empty(), "{kind} has no line without details");
            }
        }
        assert_eq!(personality.reaction("never.heard.of").emotion, Emotion::Curious);
    }

    #[test]
    fn details_are_filled_in() {
        let lines = vec!["It's at {detail}.".to_string()];
        assert_eq!(pick(&lines, None, Some("81 degrees")), "It's at 81 degrees.");
        assert_eq!(pick(&lines, None, None), "");
    }

    #[test]
    fn flaw_lines_name_the_old_phase_and_restart_at_zero() {
        for line in Personality::load().unwrap().lines.critical_flaw {
            assert!(line.contains("{phase}") && line.contains("Phase 0"), "{line}");
        }
    }
}
