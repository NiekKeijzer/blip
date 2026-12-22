use super::{ChatModel, Message, checked};
use anyhow::{Context, Result};
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::json;

pub struct Mistral {
    pub http: reqwest::Client,
    pub url: String,
    pub model: String,
    pub key: String,
}

#[derive(Deserialize)]
struct Completion {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: Content,
}

#[derive(Deserialize)]
struct Content {
    content: String,
}

#[async_trait]
impl ChatModel for Mistral {
    async fn answer(&self, messages: &[Message]) -> Result<String> {
        let response = self
            .http
            .post(format!("{}/chat/completions", self.url))
            .bearer_auth(&self.key)
            .json(&json!({
                "model": self.model,
                "messages": messages,
                "temperature": 0.8,
                "max_tokens": 400,
                "response_format": { "type": "json_object" },
            }))
            .send()
            .await?;
        let completion: Completion = checked(response).await?.json().await?;
        let choice = completion.choices.into_iter().next().context("Mistral returned no choices")?;
        Ok(choice.message.content)
    }
}
