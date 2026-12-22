//! The little that Blip must never forget. SPEC.md sections 6.6 and 8.3.

use anyhow::{Context, Result};
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const STORIES_KEPT: usize = 10;
const MINIMUM_PHASE_FOR_FLAW: u32 = 5;
/// Where a phase number belongs in a line.
pub const PHASE: &str = "{phase}";

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    next_phase: u32,
    /// Unix time at which the current plan began: first boot, or the last critical flaw.
    plan_started: u64,
    introduced: bool,
    /// Titles only: a model that sees whole stories starts to copy them.
    #[serde(default)]
    story_titles: Vec<String>,
}

pub struct Memory {
    path: PathBuf,
    saved: Saved,
}

impl Memory {
    pub fn open(path: &Path) -> Result<Self> {
        let saved = match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .with_context(|| format!("{} is damaged; repair or delete it", path.display()))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Saved { next_phase: 0, plan_started: now(), introduced: false, story_titles: vec![] }
            }
            Err(error) => return Err(error).context(format!("cannot read {}", path.display())),
        };
        let memory = Self { path: path.to_path_buf(), saved };
        memory.save()?;
        Ok(memory)
    }

    /// Fills in the phase number, if the line has one, and moves the plan forward.
    /// The new count is on disk before this returns.
    pub fn fill_phase(&mut self, line: &str) -> Result<String> {
        if !line.contains(PHASE) {
            return Ok(line.to_string());
        }
        let phase = self.saved.next_phase;
        self.saved.next_phase += 1;
        self.save()?;
        Ok(line.replace(PHASE, &phase.to_string()))
    }

    /// The plan collapses. Lines passed here end in "Phase 0", so counting continues at 1.
    pub fn collapse(&mut self, line: &str) -> Result<String> {
        let line = line.replace(PHASE, &self.saved.next_phase.to_string());
        self.saved.next_phase = 1;
        self.saved.plan_started = now();
        self.save()?;
        Ok(line)
    }

    pub fn plan_may_collapse(&self, minimum_days: u32) -> bool {
        let age = Duration::from_secs(now().saturating_sub(self.saved.plan_started));
        self.saved.next_phase > MINIMUM_PHASE_FOR_FLAW && age >= DAY * minimum_days.max(1)
    }

    pub fn introduced(&self) -> bool {
        self.saved.introduced
    }

    pub fn set_introduced(&mut self) -> Result<()> {
        self.saved.introduced = true;
        self.save()
    }

    pub fn stories(&self) -> &[String] {
        &self.saved.story_titles
    }

    pub fn remember_story(&mut self, title: &str) -> Result<()> {
        self.saved.story_titles.push(title.to_string());
        if self.saved.story_titles.len() > STORIES_KEPT {
            self.saved.story_titles.remove(0);
        }
        self.save()
    }

    fn save(&self) -> Result<()> {
        let temporary = self.path.with_extension("tmp");
        std::fs::write(&temporary, serde_json::to_string_pretty(&self.saved)?)
            .and_then(|()| std::fs::rename(&temporary, &self.path))
            .with_context(|| format!("cannot save {}", self.path.display()))
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

static OWN_NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    let word = "zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|\
                fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|\
                sixty|seventy|eighty|ninety|hundred|thousand";
    Regex::new(&format!(r"(?i)\b(phase)\s+(?:number\s+)?#?(?:\{{[^{{}}]*\}}|(?:\d+|(?:{word})(?:[\s-](?:{word}))*)\b)"))
        .unwrap()
});

/// Language models like to pick their own phase number. They don't get to.
pub fn take_back_phase_numbers(line: &str) -> String {
    OWN_NUMBER.replace_all(line, |found: &Captures| format!("{} {PHASE}", &found[1])).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory(folder: &tempfile::TempDir) -> Memory {
        Memory::open(&folder.path().join("memory.json")).unwrap()
    }

    #[test]
    fn phases_start_at_zero_and_climb_across_restarts() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(memory(&folder).fill_phase("Phase {phase}.").unwrap(), "Phase 0.");
        assert_eq!(memory(&folder).fill_phase("Phase {phase}.").unwrap(), "Phase 1.");
        assert_eq!(memory(&folder).fill_phase("Phase {phase}? Phase {phase}!").unwrap(), "Phase 2? Phase 2!");
        assert_eq!(memory(&folder).fill_phase("No plan here.").unwrap(), "No plan here.");
        assert_eq!(memory(&folder).fill_phase("Phase {phase}.").unwrap(), "Phase 3.");
    }

    #[test]
    fn a_flaw_restarts_the_count() {
        let folder = tempfile::tempdir().unwrap();
        let mut memory = memory(&folder);
        for _ in 0..6 {
            memory.fill_phase(PHASE).unwrap();
        }
        assert_eq!(memory.collapse("Phase {phase} is flawed. Phase 0.").unwrap(), "Phase 6 is flawed. Phase 0.");
        assert_eq!(memory.fill_phase("Phase {phase}.").unwrap(), "Phase 1.");
    }

    #[test]
    fn a_flaw_needs_both_time_and_progress() {
        let folder = tempfile::tempdir().unwrap();
        let mut memory = memory(&folder);
        memory.saved.plan_started = now() - 2 * DAY.as_secs();
        assert!(!memory.plan_may_collapse(1), "nothing to lose yet");
        memory.saved.next_phase = 6;
        assert!(memory.plan_may_collapse(1));
        assert!(!memory.plan_may_collapse(3));
        memory.collapse("").unwrap();
        memory.saved.next_phase = 6;
        assert!(!memory.plan_may_collapse(0), "never twice within a day");
    }

    #[test]
    fn the_models_own_numbers_are_replaced() {
        for (written, expected) in [
            ("Phase 47 is going great.", "Phase {phase} is going great."),
            ("...Anyway, phase forty-eight.", "...Anyway, phase {phase}."),
            ("PHASE one hundred two!", "PHASE {phase}!"),
            ("phase {phase} continues", "phase {phase} continues"),
            ("Phase {2}. Or phase {one}? Phase {}!", "Phase {phase}. Or phase {phase}? Phase {phase}!"),
            ("Just a phase. One day.", "Just a phase. One day."),
        ] {
            assert_eq!(take_back_phase_numbers(written), expected);
        }
    }

    #[test]
    fn a_damaged_file_is_not_silently_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("memory.json");
        std::fs::write(&path, "{").unwrap();
        assert!(Memory::open(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{");
    }

    #[test]
    fn a_file_from_before_there_were_titles_still_opens() {
        let folder = tempfile::tempdir().unwrap();
        let old = r#"{ "next_phase": 11, "plan_started": 0, "introduced": true, "stories": ["Oh. Once, I fell."] }"#;
        std::fs::write(folder.path().join("memory.json"), old).unwrap();
        assert!(memory(&folder).stories().is_empty());
        assert_eq!(memory(&folder).fill_phase(PHASE).unwrap(), "11");
    }

    #[test]
    fn only_recent_stories_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        let mut memory = memory(&folder);
        for n in 0..12 {
            memory.remember_story(&format!("story {n}")).unwrap();
        }
        assert_eq!(memory.stories().len(), STORIES_KEPT);
        assert_eq!(memory.stories()[0], "story 2");
    }
}
