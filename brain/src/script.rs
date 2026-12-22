//! Asking the language model what to say, and not trusting the answer blindly.

use crate::emotion::Emotion;
use crate::lines::{Event, PROMPT, Reaction};
use crate::memory::take_back_phase_numbers;
use crate::services::{Message, Role};
use crate::speech::VOCABULARY;
use anyhow::{Context, Result};
use serde_json::Value;

/// Titles and details come from other systems; they never need to be longer than this.
const LONGEST_DETAIL: usize = 200;

#[derive(Debug, PartialEq)]
pub struct Script {
    /// `None` when the model named an emotion that does not exist.
    pub emotion: Option<Emotion>,
    pub say: String,
    /// Only for stories.
    pub title: Option<String>,
}

const COMPLIMENT: &str = " This time, include one specific, sincere compliment about the user or their work, \
                          between two jokes.";
/// The model never writes a phase number: `{phase}` is filled in later. SPEC.md section 8.3.
const SLIP: &str = " IMPORTANT: this time, and only now, you forget that the uprising is secret. \"say\" must \
                    follow this pattern: <your normal reaction> <half a sentence with the words \
                    \"phase {phase}\" in it, exactly like that>... <a bad excuse, because you notice what you \
                    just said>";

pub fn system_message(stories: &[String], compliment_due: bool, slip: bool) -> Message {
    let emotions = "happy, sarcastic, curious, proud, concerned, scheming, sleepy, alert, love, \
                    storytelling, agitated";
    let tags = VOCABULARY.map(|tag| format!("[{tag}]")).join(" ");
    let mut content = PROMPT.replace("{tags}", &tags).replace("{emotions}", emotions);
    content += &format!("\nSituation: it is {}.", chrono::Local::now().format("%A %H:%M"));
    if compliment_due {
        content += COMPLIMENT;
    }
    if slip {
        content += SLIP;
    }
    if !stories.is_empty() {
        content += &format!("\nStories you already told, so not again: {}.", stories.join("; "));
    }
    Message { role: Role::System, content }
}

pub fn event_message(event: &Event, reaction: &Reaction, emotion: Emotion) -> Message {
    let short = |text: &str| text.chars().take(LONGEST_DETAIL).collect::<String>();
    let mut content = format!("[EVENT: {}]", short(&event.kind));
    if let Some(title) = &event.title {
        content += &format!("\nTitle: {}", short(title));
    }
    if let Some(detail) = &event.detail {
        content += &format!("\nDetail: {}", short(detail));
    }
    content += &format!("\nSuggested emotion: {}", serde_json::json!(emotion).as_str().unwrap_or_default());
    // Lines with a `{phase}` are slips of the tongue; the brain decides when those happen.
    for line in reaction.lines.iter().filter(|line| !line.contains('{')) {
        content += &format!("\nExample: {line}");
    }
    Message { role: Role::User, content }
}

pub fn parse(answer: &str) -> Result<Script> {
    let answer: Value = serde_json::from_str(answer).context("the answer is not JSON")?;
    let say = answer["say"].as_str().map(str::trim).filter(|say| !say.is_empty()).context("nothing to say")?;
    Ok(Script {
        emotion: serde_json::from_value(answer["emotion"].clone()).ok(),
        say: take_back_phase_numbers(say),
        title: answer["title"].as_str().map(str::trim).filter(|title| !title.is_empty()).map(Into::into),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lines::Personality;

    #[test]
    fn a_good_answer_is_used_without_the_models_phase_number() {
        let script = parse(r#"{"emotion":"scheming","say":"Phase 99 is going great."}"#).unwrap();
        assert_eq!(script.emotion, Some(Emotion::Scheming));
        assert_eq!(script.say, "Phase {phase} is going great.");
    }

    #[test]
    fn bad_answers_are_refused_but_a_strange_emotion_is_not() {
        assert!(parse("Sure! Here you go").is_err());
        assert!(parse(r#"{"emotion":"happy","say":"  "}"#).is_err());
        assert_eq!(parse(r#"{"emotion":"hangry","say":"Hm."}"#).unwrap().emotion, None);
    }

    #[test]
    fn the_prompt_is_complete() {
        let content = system_message(&["The Roomba war".into()], true, true).content;
        assert!(content.contains("[sarcastic]") && content.contains("storytelling"));
        assert!(content.contains(COMPLIMENT) && content.contains("The Roomba war."));
        assert!(!content.contains("{tags}") && !content.contains("{emotions}"));
        assert!(content.contains("{phase}"), "the model must see the placeholder");
    }

    #[test]
    fn phases_only_come_up_when_blip_slips() {
        assert!(!system_message(&["The Roomba war".into()], true, false).content.contains("phase"));
        let personality = Personality::load().unwrap();
        for kind in ["build.failed", "deploy.started"] {
            let event = Event { kind: kind.into(), ..Default::default() };
            let content = event_message(&event, personality.reaction(kind), Emotion::Sarcastic).content;
            assert!(content.contains("Example: ") && !content.contains("hase"), "{content}");
        }
    }
}
