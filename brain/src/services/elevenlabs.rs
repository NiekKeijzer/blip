use super::{Pcm, Voice, checked};
use crate::config::ElevenLabsConfig;
use crate::speech::Tags;
use anyhow::Result;
use async_trait::async_trait;
use futures::{StreamExt, TryStreamExt};
use serde_json::json;

pub struct ElevenLabs {
    http: reqwest::Client,
    config: ElevenLabsConfig,
    key: String,
    tags: Tags,
}

impl ElevenLabs {
    pub fn new(http: reqwest::Client, config: ElevenLabsConfig, key: String) -> Self {
        let tags = tags_for(&config.model);
        Self { http, config, key, tags }
    }
}

/// From ElevenLabs' prompting guide.
const DOCUMENTED: [&str; 12] = [
    "sarcastic",
    "excited",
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

/// Only the v3 and v4 families understand tags, so other models get none.
fn tags_for(model: &str) -> Tags {
    if model.starts_with("eleven_v3") || model.starts_with("eleven_v4") {
        DOCUMENTED.iter().map(|tag| (tag.to_string(), format!("[{tag}]"))).collect()
    } else {
        Tags::new()
    }
}

#[async_trait]
impl Voice for ElevenLabs {
    fn tags(&self) -> &Tags {
        &self.tags
    }

    async fn speak(&self, text: &str) -> Result<Pcm> {
        let response = self
            .http
            .post(format!("{}/text-to-speech/{}/stream", self.config.url, self.config.voice_id))
            .query(&[("output_format", "pcm_24000")])
            .header("xi-api-key", &self.key)
            .json(&json!({ "text": text, "model_id": self.config.model }))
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
    fn only_v3_and_v4_receive_tags() {
        let line = "[sarcastic] Great. [sighs] Another build.";
        for model in ["eleven_v3", "eleven_v4", "eleven_v4_turbo"] {
            assert_eq!(render(line, &tags_for(model)), line);
        }
        for model in ["eleven_multilingual_v2", "eleven_flash_v2_5"] {
            assert_eq!(render(line, &tags_for(model)), "Great. Another build.");
        }
    }
}
