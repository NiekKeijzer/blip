//! Home Assistant's WebSocket API: room state, and entity changes that become events.

use crate::config::{HomeAssistantConfig, Watch};
use crate::lines::Event;
use crate::mind::Input;
use anyhow::{Context, Result, bail};
use futures::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tracing::{info, warn};

const RETRY: Duration = Duration::from_secs(15);

/// `chattiness` is the entity that sets it, if there is one.
pub async fn run(config: HomeAssistantConfig, chattiness: Option<String>, token: String, inputs: mpsc::Sender<Input>) {
    loop {
        if let Err(error) = follow(&config, chattiness.as_deref(), &token, &inputs).await {
            warn!("Home Assistant: {error:#}; retrying in {} s", RETRY.as_secs());
        }
        tokio::time::sleep(RETRY).await;
    }
}

#[derive(Deserialize)]
struct EntityState {
    entity_id: String,
    state: String,
    #[serde(default)]
    attributes: Value,
}

async fn follow(
    config: &HomeAssistantConfig,
    chattiness: Option<&str>,
    token: &str,
    inputs: &mpsc::Sender<Input>,
) -> Result<()> {
    let (mut socket, _) = connect_async(&config.url).await.context("cannot connect")?;
    while let Some(message) = socket.next().await {
        let Message::Text(text) = message? else { continue };
        let message: Value = serde_json::from_str(&text)?;
        match message["type"].as_str() {
            Some("auth_required") => {
                let auth = json!({ "type": "auth", "access_token": token });
                socket.send(Message::Text(auth.to_string().into())).await?;
            }
            Some("auth_invalid") => bail!("the token was refused"),
            Some("auth_ok") => {
                info!("connected to Home Assistant");
                for request in [
                    json!({ "id": 1, "type": "subscribe_events", "event_type": "state_changed" }),
                    json!({ "id": 2, "type": "get_states" }),
                ] {
                    socket.send(Message::Text(request.to_string().into())).await?;
                }
            }
            Some("event") => {
                let data = &message["event"]["data"];
                let Ok(new) = EntityState::deserialize(&data["new_state"]) else { continue };
                let old = data["old_state"]["state"].as_str();
                for input in level(chattiness, &new).into_iter().chain(changed(config, old, &new)) {
                    inputs.send(input).await?;
                }
            }
            Some("result") if message["id"] == 2 => {
                let states: Vec<EntityState> = serde_json::from_value(message["result"].clone())?;
                for input in states.iter().filter_map(|state| level(chattiness, state).or_else(|| room(config, state)))
                {
                    inputs.send(input).await?;
                }
            }
            _ => {}
        }
    }
    bail!("connection closed")
}

fn known(state: &str) -> bool {
    !matches!(state, "unavailable" | "unknown" | "")
}

/// The chattiness, if this is the entity that sets it.
fn level(chattiness: Option<&str>, state: &EntityState) -> Option<Input> {
    if chattiness != Some(state.entity_id.as_str()) || !known(&state.state) {
        return None;
    }
    match state.state.parse::<f64>() {
        Ok(level) => Some(Input::Chattiness(level.round().clamp(1.0, 10.0) as u8)),
        Err(_) => {
            warn!("chattiness: {} is {:?}, which is not a number", state.entity_id, state.state);
            None
        }
    }
}

/// What an entity says about the office, if it is one of the configured ones.
fn room(config: &HomeAssistantConfig, state: &EntityState) -> Option<Input> {
    let is = |configured: &Option<String>| configured.as_deref() == Some(state.entity_id.as_str());
    if !known(&state.state) {
        None
    } else if is(&config.occupancy) {
        Some(Input::Occupied(state.state == "on"))
    } else if is(&config.quiet_hours) {
        Some(Input::QuietHours(state.state == "on"))
    } else if is(&config.cpu) {
        state.state.parse().ok().map(Input::Cpu)
    } else {
        None
    }
}

fn changed(config: &HomeAssistantConfig, old: Option<&str>, new: &EntityState) -> Vec<Input> {
    let mut inputs: Vec<Input> = room(config, new).into_iter().collect();
    // Coming back from "unavailable" is not news.
    if let Some(old) = old.filter(|old| known(old) && *old != new.state && known(&new.state)) {
        let watches = config.watch.iter().filter(|watch| watch.entity == new.entity_id);
        inputs.extend(
            watches.filter(|watch| matches(watch, &new.state) && (always(watch) || !matches(watch, old))).map(
                |watch| {
                    let unit = new.attributes["unit_of_measurement"].as_str().unwrap_or_default();
                    Input::Event(Event {
                        kind: watch.kind.clone(),
                        title: new.attributes["friendly_name"].as_str().map(str::to_string),
                        detail: Some(format!("{} {unit}", new.state).trim().to_string()),
                        ..Default::default()
                    })
                },
            ),
        );
    }
    inputs
}

fn always(watch: &Watch) -> bool {
    watch.to.is_none() && watch.above.is_none() && watch.below.is_none()
}

fn matches(watch: &Watch, state: &str) -> bool {
    let number = state.parse::<f64>().ok();
    watch.to.as_deref().is_none_or(|to| to == state)
        && watch.above.is_none_or(|limit| number.is_some_and(|n| n > limit))
        && watch.below.is_none_or(|limit| number.is_some_and(|n| n < limit))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(watch: Watch, old: Option<&str>, new: &str) -> Vec<Event> {
        let config = HomeAssistantConfig {
            url: String::new(),
            occupancy: Some("binary_sensor.office".into()),
            quiet_hours: None,
            cpu: None,
            watch: vec![Watch { entity: "sensor.x".into(), kind: "it.happened".into(), ..watch }],
        };
        let attributes = json!({ "friendly_name": "Server", "unit_of_measurement": "°C" });
        let new = EntityState { entity_id: "sensor.x".into(), state: new.into(), attributes };
        changed(&config, old, &new)
            .into_iter()
            .map(|input| match input {
                Input::Event(event) => event,
                _ => panic!("only events expected"),
            })
            .collect()
    }

    #[test]
    fn a_threshold_fires_once_when_crossed() {
        let hot = || Watch { above: Some(80.0), ..Default::default() };
        let fired = events(hot(), Some("79"), "81");
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].title.as_deref(), Some("Server"));
        assert_eq!(fired[0].detail.as_deref(), Some("81 °C"));
        assert!(events(hot(), Some("81"), "82").is_empty());
        assert!(events(hot(), Some("82"), "70").is_empty());
    }

    #[test]
    fn a_target_state_fires_on_arrival_only() {
        let done = || Watch { to: Some("finished".into()), ..Default::default() };
        assert_eq!(events(done(), Some("running"), "finished").len(), 1);
        assert!(events(done(), Some("unavailable"), "finished").is_empty());
        assert!(events(done(), None, "finished").is_empty());
        assert!(events(done(), Some("finished"), "idle").is_empty());
    }

    #[test]
    fn without_a_condition_every_change_fires() {
        assert_eq!(events(Watch::default(), Some("2026-01-01T10:00"), "2026-01-01T11:00").len(), 1);
        assert!(events(Watch::default(), Some("a"), "unavailable").is_empty());
    }

    #[test]
    fn chattiness_is_read_from_a_number() {
        let read = |state: &str| {
            let entity_id = "input_number.blip".into();
            let state = EntityState { entity_id, state: state.into(), attributes: Value::Null };
            assert!(level(None, &state).is_none() && level(Some("input_number.other"), &state).is_none());
            level(Some("input_number.blip"), &state).map(|input| match input {
                Input::Chattiness(level) => level,
                _ => panic!("only chattiness expected"),
            })
        };
        // Home Assistant writes whole numbers with a decimal.
        assert_eq!([read("7.0"), read("0"), read("50")], [Some(7), Some(1), Some(10)]);
        assert_eq!([read("unavailable"), read("on")], [None, None]);
    }

    #[test]
    fn occupancy_is_read_from_the_configured_sensor() {
        let config = HomeAssistantConfig {
            url: String::new(),
            occupancy: Some("binary_sensor.office".into()),
            quiet_hours: None,
            cpu: None,
            watch: vec![],
        };
        let state = |state: &str| EntityState {
            entity_id: "binary_sensor.office".into(),
            state: state.into(),
            attributes: Value::Null,
        };
        assert!(matches!(room(&config, &state("on")), Some(Input::Occupied(true))));
        assert!(matches!(room(&config, &state("off")), Some(Input::Occupied(false))));
        assert!(room(&config, &state("unavailable")).is_none());
    }
}
