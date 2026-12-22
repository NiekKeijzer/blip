//! Blip's brain. SPEC.md describes what it does and why.

pub mod adpcm;
pub mod attention;
pub mod config;
pub mod emotion;
pub mod http;
pub mod lines;
pub mod memory;
pub mod mind;
pub mod mqtt;
pub mod protocol;
pub mod robot;
pub mod script;
pub mod services;
pub mod sources;
pub mod speech;

use anyhow::{Context, Result};
use config::{Config, Secrets};
use services::Services;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};

pub async fn serve(listener: TcpListener, config: Config, secrets: Secrets) -> Result<()> {
    let client = reqwest::Client::builder().connect_timeout(Duration::from_secs(5)).build()?;
    let services = Services {
        chat: config.chat.as_ref().map(|chat| services::chat(chat, &secrets, &client)).transpose()?,
        voice: services::voice(&config.voice, &secrets, &client)?,
        transcriber: config
            .transcriber
            .as_ref()
            .map(|transcriber| services::transcriber(transcriber, &secrets, &client))
            .transpose()?,
    };
    let chattiness = config.robot.chattiness.entity().map(str::to_string);
    let memory = memory::Memory::open(&config.memory)?;
    let (status, status_seen) = watch::channel(None);
    let mind = mind::Mind::new(lines::Personality::load()?, services, memory, config.robot, status);
    if let Some(mqtt) = config.mqtt {
        let password = secrets.mqtt.clone().context("MQTT_PASSWORD is not set")?;
        tokio::spawn(mqtt::run(mqtt, password, status_seen));
    }

    let (inputs, received) = mpsc::channel(64);
    if let Some(home_assistant) = config.home_assistant {
        let token = secrets.home_assistant.clone().context("HOME_ASSISTANT_TOKEN is not set")?;
        tokio::spawn(sources::home_assistant::run(home_assistant, chattiness, token, inputs.clone()));
    }
    let router = http::router(inputs, &secrets);
    tokio::select! {
        () = mind.run(received) => Ok(()),
        result = async { axum::serve(listener, router).await } => result.context("the server stopped"),
    }
}
