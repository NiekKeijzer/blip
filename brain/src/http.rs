//! Everything the brain offers over HTTP.

use crate::config::Secrets;
use crate::lines::Event;
use crate::mind::Input;
use crate::robot;
use crate::sources::github;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Json, Request, State, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{any, post};
use subtle::ConstantTimeEq;
use tokio::sync::mpsc;

#[derive(Clone)]
struct App {
    inputs: mpsc::Sender<Input>,
    token: String,
    github_secret: Option<String>,
}

pub fn router(inputs: mpsc::Sender<Input>, secrets: &Secrets) -> Router {
    let app = App { inputs, token: format!("Bearer {}", secrets.blip), github_secret: secrets.github_webhook.clone() };
    Router::new()
        .route("/robot", any(connect_robot))
        .route("/events", post(event))
        .route("/listen", post(listen))
        .route_layer(middleware::from_fn_with_state(app.clone(), require_token))
        .route("/webhooks/github", post(github_webhook))
        .with_state(app)
}

async fn require_token(State(app): State<App>, request: Request, next: Next) -> Result<Response, StatusCode> {
    let given = request.headers().get(header::AUTHORIZATION).map(|value| value.as_bytes()).unwrap_or_default();
    if given.ct_eq(app.token.as_bytes()).into() { Ok(next.run(request).await) } else { Err(StatusCode::UNAUTHORIZED) }
}

async fn connect_robot(State(app): State<App>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(|socket| robot::session(socket, app.inputs))
}

async fn event(State(app): State<App>, Json(event): Json<Event>) -> StatusCode {
    pass_on(&app, Input::Event(event))
}

async fn listen(State(app): State<App>) -> StatusCode {
    pass_on(&app, Input::OpenMicrophone)
}

async fn github_webhook(State(app): State<App>, headers: HeaderMap, body: Bytes) -> StatusCode {
    let Some(secret) = &app.github_secret else {
        return StatusCode::NOT_FOUND;
    };
    let signature = headers.get("x-hub-signature-256").and_then(|value| value.to_str().ok()).unwrap_or_default();
    if !github::signed(secret, &body, signature) {
        return StatusCode::UNAUTHORIZED;
    }
    let name = headers.get("x-github-event").and_then(|value| value.to_str().ok()).unwrap_or_default();
    match github::event(name, &body) {
        Some(event) => pass_on(&app, Input::Event(event)),
        None => StatusCode::NO_CONTENT,
    }
}

fn pass_on(app: &App, input: Input) -> StatusCode {
    match app.inputs.try_send(input) {
        Ok(()) => StatusCode::ACCEPTED,
        Err(_) => StatusCode::SERVICE_UNAVAILABLE,
    }
}
