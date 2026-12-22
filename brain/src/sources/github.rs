//! GitHub Actions, through a repository webhook for "Workflow runs".

use crate::lines::Event;
use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use sha2::Sha256;

pub fn signed(secret: &str, body: &[u8], header: &str) -> bool {
    let Some(signature) = header.strip_prefix("sha256=").and_then(|hex| hex::decode(hex).ok()) else {
        return false;
    };
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("any key length works");
    mac.update(body);
    mac.verify_slice(&signature).is_ok()
}

#[derive(Deserialize)]
struct Payload {
    action: String,
    workflow_run: Run,
    repository: Repository,
}

#[derive(Deserialize)]
struct Run {
    name: Option<String>,
    head_branch: Option<String>,
    conclusion: Option<String>,
}

#[derive(Deserialize)]
struct Repository {
    name: String,
}

pub fn event(name: &str, body: &[u8]) -> Option<Event> {
    if name != "workflow_run" {
        return None;
    }
    let payload: Payload = serde_json::from_slice(body).ok()?;
    let kind = match (payload.action.as_str(), payload.workflow_run.conclusion.as_deref()) {
        ("requested", _) => "build.started",
        ("completed", Some("success")) => "build.passed",
        ("completed", Some("failure" | "timed_out" | "startup_failure")) => "build.failed",
        _ => return None,
    };
    let branch = payload.workflow_run.head_branch.unwrap_or_default();
    Some(Event {
        kind: kind.into(),
        title: Some(format!("{} {branch}", payload.repository.name).trim().into()),
        detail: payload.workflow_run.name,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(action: &str, conclusion: &str) -> Option<String> {
        let body = format!(
            r#"{{"action":"{action}","repository":{{"name":"blip"}},
                "workflow_run":{{"name":"CI","head_branch":"main","conclusion":{conclusion}}}}}"#
        );
        event("workflow_run", body.as_bytes()).map(|event| event.kind)
    }

    #[test]
    fn workflow_runs_become_build_events() {
        assert_eq!(kind("requested", "null").as_deref(), Some("build.started"));
        assert_eq!(kind("completed", "\"success\"").as_deref(), Some("build.passed"));
        assert_eq!(kind("completed", "\"failure\"").as_deref(), Some("build.failed"));
        assert_eq!(kind("completed", "\"cancelled\""), None);
        assert!(event("push", b"{}").is_none());
    }

    #[test]
    fn only_the_right_signature_is_accepted() {
        // The example from GitHub's documentation.
        let signature = "sha256=757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17";
        assert!(signed("It's a Secret to Everybody", b"Hello, World!", signature));
        assert!(!signed("It's a Secret to Everybody", b"Hello, World?", signature));
        assert!(!signed("wrong", b"Hello, World!", signature));
        assert!(!signed("wrong", b"Hello, World!", ""));
    }
}
