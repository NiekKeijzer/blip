//! The outside services Blip can use. SPEC.md section 6.4.
//!
//! To add one: implement the trait in a new file and add it to the matching function below and to
//! `config.rs`.

mod elevenlabs;
mod kokoro;
mod mistral;
mod transcriber;

use crate::config::{ChatConfig, Secrets, TranscriberConfig, VoiceConfig, VoiceProvider};
use crate::speech::Tags;
use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use bytes::Bytes;
use futures::stream::BoxStream;
use serde::Serialize;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

#[async_trait]
pub trait ChatModel: Send + Sync {
    /// Returns a JSON object as text; the system message says which.
    async fn answer(&self, messages: &[Message]) -> Result<String>;
}

/// 24 kHz, signed 16-bit little-endian, mono. Chunks may have any size.
pub type Pcm = BoxStream<'static, Result<Bytes>>;

#[async_trait]
pub trait Voice: Send + Sync {
    /// The speech tags this voice understands, and how it writes them.
    fn tags(&self) -> &Tags;
    /// `text` has already been prepared with [`crate::speech::render`].
    async fn speak(&self, text: &str) -> Result<Pcm>;
}

#[async_trait]
pub trait Transcriber: Send + Sync {
    /// `pcm` is microphone audio: 16 kHz, signed 16-bit little-endian, mono.
    async fn transcribe(&self, pcm: &[u8]) -> Result<String>;
}

pub struct Services {
    pub chat: Option<Arc<dyn ChatModel>>,
    pub voice: Arc<dyn Voice>,
    pub transcriber: Option<Arc<dyn Transcriber>>,
}

pub fn chat(config: &ChatConfig, secrets: &Secrets, http: &reqwest::Client) -> Result<Arc<dyn ChatModel>> {
    let ChatConfig::Mistral { url, model } = config;
    let key = secrets.mistral.clone().context("MISTRAL_API_KEY is not set")?;
    Ok(Arc::new(mistral::Mistral { http: http.clone(), url: url.clone(), model: model.clone(), key }))
}

pub fn voice(config: &VoiceConfig, secrets: &Secrets, http: &reqwest::Client) -> Result<Arc<dyn Voice>> {
    Ok(match config.provider {
        VoiceProvider::Kokoro => {
            let config = config.kokoro.clone().context("[voice.kokoro] is missing")?;
            Arc::new(kokoro::Kokoro::original(http.clone(), config))
        }
        VoiceProvider::Voxi => {
            let config = config.voxi.clone().context("[voice.voxi] is missing")?;
            Arc::new(kokoro::Kokoro::voxi(http.clone(), config))
        }
        VoiceProvider::Elevenlabs => {
            let config = config.elevenlabs.clone().context("[voice.elevenlabs] is missing")?;
            let key = secrets.elevenlabs.clone().context("ELEVENLABS_API_KEY is not set")?;
            Arc::new(elevenlabs::ElevenLabs::new(http.clone(), config, key))
        }
    })
}

pub fn transcriber(
    config: &TranscriberConfig,
    secrets: &Secrets,
    http: &reqwest::Client,
) -> Result<Arc<dyn Transcriber>> {
    let (url, model, key) = match config {
        TranscriberConfig::Mistral { url, model } => {
            (url, model, Some(secrets.mistral.clone().context("MISTRAL_API_KEY is not set")?))
        }
        TranscriberConfig::Whisper { url, model } => (url, model, None),
    };
    Ok(Arc::new(transcriber::OpenAiStyle { http: http.clone(), url: url.clone(), model: model.clone(), key }))
}

/// Turns a failed response into an error that includes what the service said.
async fn checked(response: reqwest::Response) -> Result<reqwest::Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let body: String = response.text().await.unwrap_or_default().chars().take(300).collect();
    bail!("{status}: {body}")
}
