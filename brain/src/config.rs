//! `brain.toml` and the secrets from the environment. SPEC.md section 6.7.

use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub listen: String,
    pub memory: PathBuf,
    pub robot: RobotConfig,
    /// Without it, Blip only uses its written lines and cannot hold a conversation.
    pub chat: Option<ChatConfig>,
    pub voice: VoiceConfig,
    /// Without it, Blip cannot hear.
    pub transcriber: Option<TranscriberConfig>,
    pub home_assistant: Option<HomeAssistantConfig>,
    /// Shows the robot as a device in Home Assistant.
    pub mqtt: Option<MqttConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RobotConfig {
    pub volume: u8,
    pub led_brightness: u8,
    pub screen_brightness: u8,
    /// Where the suspicious plant is, in degrees; positive is Blip's left.
    pub plant_yaw: Option<i16>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "provider", rename_all = "lowercase", deny_unknown_fields)]
pub enum ChatConfig {
    Mistral {
        #[serde(default = "mistral_url")]
        url: String,
        model: String,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "provider", rename_all = "lowercase", deny_unknown_fields)]
pub enum TranscriberConfig {
    Mistral {
        #[serde(default = "mistral_url")]
        url: String,
        model: String,
    },
    Whisper {
        url: String,
        model: String,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceConfig {
    pub provider: VoiceProvider,
    pub kokoro: Option<KokoroConfig>,
    pub voxi: Option<KokoroConfig>,
    pub elevenlabs: Option<ElevenLabsConfig>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceProvider {
    Kokoro,
    Voxi,
    Elevenlabs,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KokoroConfig {
    pub url: String,
    pub voice: String,
    pub speed: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElevenLabsConfig {
    #[serde(default = "elevenlabs_url")]
    pub url: String,
    pub voice_id: String,
    pub model: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HomeAssistantConfig {
    pub url: String,
    pub occupancy: Option<String>,
    pub quiet_hours: Option<String>,
    pub cpu: Option<String>,
    #[serde(default)]
    pub watch: Vec<Watch>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MqttConfig {
    pub host: String,
    #[serde(default = "mqtt_port")]
    pub port: u16,
    pub username: String,
}

/// Turns a state change into an event. Without `to`, `above` or `below`, every change counts.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Watch {
    pub entity: String,
    pub kind: String,
    pub to: Option<String>,
    pub above: Option<f64>,
    pub below: Option<f64>,
}

fn mqtt_port() -> u16 {
    1883
}

fn mistral_url() -> String {
    "https://api.mistral.ai/v1".into()
}

fn elevenlabs_url() -> String {
    "https://api.elevenlabs.io/v1".into()
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("mistake in {}", path.display()))
    }
}

#[derive(Clone, Default)]
pub struct Secrets {
    /// Shared by the robot and by everything that posts events.
    pub blip: String,
    pub mistral: Option<String>,
    pub elevenlabs: Option<String>,
    pub home_assistant: Option<String>,
    pub github_webhook: Option<String>,
    pub mqtt: Option<String>,
}

impl Secrets {
    pub fn from_environment() -> Result<Self> {
        let read = |name| std::env::var(name).ok().filter(|value: &String| !value.is_empty());
        Ok(Self {
            blip: read("BLIP_TOKEN").context("BLIP_TOKEN is not set")?,
            mistral: read("MISTRAL_API_KEY"),
            elevenlabs: read("ELEVENLABS_API_KEY"),
            home_assistant: read("HOME_ASSISTANT_TOKEN"),
            github_webhook: read("GITHUB_WEBHOOK_SECRET"),
            mqtt: read("MQTT_PASSWORD"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_configuration_is_valid() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("brain.example.toml");
        let config = Config::load(&path).unwrap();
        assert!(config.voice.kokoro.is_some() && config.voice.voxi.is_some() && config.voice.elevenlabs.is_some());
    }
}
