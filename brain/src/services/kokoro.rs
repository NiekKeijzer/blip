//! Kokoro and Voxi, both served by Kokoro-FastAPI.
//!
//! [Voxi](https://huggingface.co/IOTEverythin/voxi-tts) is a retrained Kokoro with one voice per
//! emotion. It does not know tags itself, so a tag becomes a switch to the matching voice, using the
//! server's `[voice:...]` notation. The switch lasts until the next one.

use super::{Pcm, Voice, checked};
use crate::config::KokoroConfig;
use crate::speech::Tags;
use anyhow::Result;
use async_trait::async_trait;
use futures::{StreamExt, TryStreamExt};
use serde_json::json;

pub struct Kokoro {
    http: reqwest::Client,
    config: KokoroConfig,
    tags: Tags,
}

const VOXI_VOICES: [(&str, &str); 8] = [
    ("neutral", "bf_neutral"),
    ("happy", "bf_happy"),
    ("sad", "bf_sad"),
    ("angry", "bf_angry"),
    ("excited", "bf_excited"),
    ("disgusted", "bf_disgust"),
    ("sarcastic", "bf_sarcastic"),
    ("surprised", "bf_surprised"),
];

impl Kokoro {
    pub fn original(http: reqwest::Client, config: KokoroConfig) -> Self {
        Self { http, config, tags: Tags::new() }
    }

    pub fn voxi(http: reqwest::Client, config: KokoroConfig) -> Self {
        let tags = VOXI_VOICES.map(|(tag, voice)| (tag.to_string(), format!("[voice:{voice}]"))).into();
        Self { http, config, tags }
    }
}

#[async_trait]
impl Voice for Kokoro {
    fn tags(&self) -> &Tags {
        &self.tags
    }

    async fn speak(&self, text: &str) -> Result<Pcm> {
        let response = self
            .http
            .post(format!("{}/audio/speech", self.config.url))
            .json(&json!({
                "model": "kokoro",
                "input": text,
                "voice": self.config.voice,
                "speed": self.config.speed,
                "response_format": "pcm",
                "stream": true,
                "allow_voice_tags": !self.tags.is_empty(),
            }))
            .send()
            .await?;
        Ok(checked(response).await?.bytes_stream().map_err(Into::into).boxed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::render;

    #[test]
    fn voxi_turns_emotions_into_voices_and_kokoro_gets_plain_text() {
        let config = KokoroConfig { url: String::new(), voice: String::new(), speed: 1.0 };
        let line = "[sarcastic] Great. [sighs] Another build. [happy] I missed those!";
        let voxi = Kokoro::voxi(reqwest::Client::new(), config.clone());
        assert_eq!(
            render(line, voxi.tags()),
            "[voice:bf_sarcastic] Great. Another build. [voice:bf_happy] I missed those!"
        );
        let kokoro = Kokoro::original(reqwest::Client::new(), config);
        assert_eq!(render(line, kokoro.tags()), "Great. Another build. I missed those!");
    }
}
