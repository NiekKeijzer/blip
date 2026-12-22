use anyhow::{Context, Result};
use blip_brain::config::{Config, Secrets};
use std::path::PathBuf;
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tracing_subscriber::EnvFilter;

/// Usage: blip-brain [brain.toml]
#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    dotenvy::dotenv().ok();

    let path = std::env::args().nth(1).map_or_else(|| PathBuf::from("brain.toml"), PathBuf::from);
    let config = Config::load(&path)?;
    let listener =
        TcpListener::bind(&config.listen).await.with_context(|| format!("cannot listen on {}", config.listen))?;
    tracing::info!("listening on {}", config.listen);
    // In a container nothing else reacts to a request to stop.
    let mut stop = signal(SignalKind::terminate())?;
    tokio::select! {
        result = blip_brain::serve(listener, config, Secrets::from_environment()?) => result,
        _ = stop.recv() => Ok(()),
    }
}
