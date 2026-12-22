//! Tells Home Assistant how the robot is doing, over MQTT. SPEC.md section 6.8.
//!
//! Home Assistant creates the device and its sensors from the description published here.

use crate::config::MqttConfig;
use crate::protocol::Status;
use rumqttc::{AsyncClient, ClientError, Event, LastWill, MqttOptions, Packet, QoS};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Notify, watch};
use tracing::{info, warn};

const DESCRIPTION: &str = "homeassistant/device/blip/config";
const STATE: &str = "blip/state";
const AVAILABLE: &str = "blip/available";
const RETRY: Duration = Duration::from_secs(15);

/// `status` is `None` while the robot is away.
pub async fn run(config: MqttConfig, password: String, status: watch::Receiver<Option<Status>>) {
    let mut options = MqttOptions::new("blip-brain", config.host, config.port);
    options.set_credentials(config.username, password);
    options.set_keep_alive(Duration::from_secs(30));
    // When the brain disappears, the broker says so.
    options.set_last_will(LastWill::new(AVAILABLE, "offline", QoS::AtLeastOnce, true));
    let (client, mut connection) = AsyncClient::new(options, 16);

    let connected = Arc::new(Notify::new());
    tokio::spawn(publish(client, status, connected.clone()));
    loop {
        match connection.poll().await {
            Ok(Event::Incoming(Packet::ConnAck(_))) => {
                info!("connected to MQTT");
                connected.notify_one();
            }
            Ok(_) => {}
            Err(error) => {
                warn!("MQTT: {error}; retrying in {} s", RETRY.as_secs());
                tokio::time::sleep(RETRY).await;
            }
        }
    }
}

async fn publish(
    client: AsyncClient,
    mut status: watch::Receiver<Option<Status>>,
    connected: Arc<Notify>,
) -> Result<(), ClientError> {
    let send = async |topic, payload: String| client.publish(topic, QoS::AtLeastOnce, true, payload).await;
    connected.notified().await;
    loop {
        // After a lost connection the last will has spoken, and the broker may have forgotten the rest.
        send(DESCRIPTION, description().to_string()).await?;
        loop {
            let now = status.borrow_and_update().clone();
            if let Some(status) = &now {
                send(STATE, state(status).to_string()).await?;
            }
            send(AVAILABLE, if now.is_some() { "online" } else { "offline" }.into()).await?;
            tokio::select! {
                () = connected.notified() => break,
                changed = status.changed() => if changed.is_err() { return Ok(()) },
            }
        }
    }
}

fn state(status: &Status) -> Value {
    let battery = status.battery_level();
    json!({
        "battery": battery,
        "voltage": battery.map(|_| f64::from(status.battery_mv) / 1000.0),
        "current": battery.map(|_| status.battery_ma),
        "charging": battery.map(|_| if status.charging() { "ON" } else { "OFF" }),
        "signal": status.signal,
        "temperature": status.temperature,
    })
}

fn description() -> Value {
    let sensor = |field: &str, name: &str, class: &str, unit: &str| {
        json!({
            "platform": "sensor",
            "unique_id": format!("blip_{field}"),
            "name": name,
            "device_class": class,
            "unit_of_measurement": unit,
            "state_class": "measurement",
            "entity_category": "diagnostic",
            "value_template": format!("{{{{ value_json.{field} }}}}"),
        })
    };
    json!({
        "device": { "identifiers": ["blip"], "name": "Blip", "manufacturer": "M5Stack", "model": "StackChan" },
        "origin": { "name": "blip-brain", "sw_version": env!("CARGO_PKG_VERSION") },
        "state_topic": STATE,
        "availability_topic": AVAILABLE,
        "components": {
            "battery": sensor("battery", "Battery", "battery", "%"),
            "voltage": sensor("voltage", "Battery voltage", "voltage", "V"),
            "current": sensor("current", "Battery current", "current", "mA"),
            "signal": sensor("signal", "Wi-Fi signal", "signal_strength", "dBm"),
            "temperature": sensor("temperature", "Chip temperature", "temperature", "°C"),
            "charging": {
                "platform": "binary_sensor",
                "unique_id": "blip_charging",
                "name": "Charging",
                "device_class": "battery_charging",
                "entity_category": "diagnostic",
                "value_template": "{{ value_json.charging }}",
            },
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sensor_reads_a_field_that_exists() {
        let state = state(&Status { battery_mv: 3920, battery_ma: -310, signal: -74, temperature: 47 });
        assert_eq!((&state["voltage"], &state["charging"]), (&json!(3.92), &json!("ON")));
        for (name, component) in description()["components"].as_object().unwrap() {
            assert_eq!(component["value_template"], format!("{{{{ value_json.{name} }}}}"));
            assert!(!state[name].is_null(), "{name}");
        }
    }

    #[test]
    fn a_missing_battery_is_unknown_and_not_empty() {
        let state = state(&Status { battery_mv: 0, battery_ma: 0, signal: -74, temperature: 47 });
        assert!(state["battery"].is_null() && state["voltage"].is_null() && state["charging"].is_null());
        assert_eq!(state["signal"], -74);
    }
}
