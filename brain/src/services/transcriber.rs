//! Speech to text through the `/audio/transcriptions` API shared by Mistral and local Whisper servers.

use super::{Transcriber, checked};
use crate::protocol::MIC_HZ;
use anyhow::Result;
use async_trait::async_trait;
use reqwest::multipart::{Form, Part};
use serde::Deserialize;

pub struct OpenAiStyle {
    pub http: reqwest::Client,
    pub url: String,
    pub model: String,
    pub key: Option<String>,
}

#[derive(Deserialize)]
struct Transcription {
    text: String,
}

#[async_trait]
impl Transcriber for OpenAiStyle {
    async fn transcribe(&self, pcm: &[u8]) -> Result<String> {
        let recording = Part::bytes(wav(pcm)).file_name("speech.wav").mime_str("audio/wav")?;
        let form = Form::new().text("model", self.model.clone()).part("file", recording);
        let mut request = self.http.post(format!("{}/audio/transcriptions", self.url)).multipart(form);
        if let Some(key) = &self.key {
            request = request.bearer_auth(key);
        }
        let transcription: Transcription = checked(request.send().await?).await?.json().await?;
        Ok(transcription.text.trim().to_string())
    }
}

/// Wraps microphone audio in a WAV header.
fn wav(pcm: &[u8]) -> Vec<u8> {
    let size = pcm.len() as u32;
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend(b"RIFF");
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes()); // PCM
    wav.extend(1u16.to_le_bytes()); // mono
    wav.extend(MIC_HZ.to_le_bytes());
    wav.extend((MIC_HZ * 2).to_le_bytes()); // bytes per second
    wav.extend(2u16.to_le_bytes()); // bytes per sample
    wav.extend(16u16.to_le_bytes()); // bits per sample
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());
    wav.extend(pcm);
    wav
}
