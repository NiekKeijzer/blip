//! Speech tags such as `[sarcastic]`: each voice gets what it understands, nothing else.
//! SPEC.md section 6.5.

use regex::{Captures, Regex};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// The tags Blip is told to use. No voice understands all of them.
pub const VOCABULARY: [&str; 18] = [
    "sarcastic",
    "excited",
    "happy",
    "sad",
    "angry",
    "disgusted",
    "surprised",
    "neutral",
    "whispers",
    "sighs",
    "laughs",
    "curious",
    "mischievously",
    "clears throat",
    "exhales",
    "snorts",
    "sings",
    "crying",
];

/// Maps a tag from the vocabulary to a voice's own syntax. Empty means: no tag support.
pub type Tags = BTreeMap<String, String>;

static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\s*(\p{L}[^\[\]]*?)\s*\]").unwrap());
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static SPACE_BEFORE_PUNCTUATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" +([,.!?;:])").unwrap());

/// Prepares a line for a voice: supported tags are translated, all others are removed.
pub fn render(line: &str, tags: &Tags) -> String {
    let text =
        TAG.replace_all(line, |found: &Captures| tags.get(&found[1].to_lowercase()).cloned().unwrap_or_default());
    let text = SPACES.replace_all(&text, " ");
    SPACE_BEFORE_PUNCTUATION.replace_all(&text, "$1").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = "[sarcastic] Great. Another build. [sighs] Phase 12.";

    fn tags(pairs: &[(&str, &str)]) -> Tags {
        pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn a_voice_without_tags_gets_plain_text() {
        assert_eq!(render(LINE, &Tags::new()), "Great. Another build. Phase 12.");
    }

    #[test]
    fn supported_tags_are_translated_and_the_rest_removed() {
        let voice = tags(&[("sarcastic", "<sarcasm>")]);
        assert_eq!(render(LINE, &voice), "<sarcasm> Great. Another build. Phase 12.");
    }

    #[test]
    fn invented_tags_never_reach_a_voice() {
        let all = tags(&[("sighs", "[sighs]")]);
        assert_eq!(render("[in a robot voice] Hello [Sighs] [très fier].", &all), "Hello [sighs].");
    }

    #[test]
    fn a_line_cannot_smuggle_in_a_voices_own_syntax() {
        assert_eq!(render("Hi. [voice:af_sky] [pause:9s] Bye.", &Tags::new()), "Hi. Bye.");
    }

    #[test]
    fn punctuation_is_tidied_after_removal() {
        assert_eq!(render("Well [sighs], fine [laughs] .", &Tags::new()), "Well, fine.");
    }

    #[test]
    fn numbers_in_brackets_are_not_tags() {
        assert_eq!(render("Step [3/4] of [1].", &Tags::new()), "Step [3/4] of [1].");
    }

    #[test]
    fn a_line_of_only_tags_is_empty() {
        assert_eq!(render("[sighs] [laughs]", &Tags::new()), "");
    }
}
