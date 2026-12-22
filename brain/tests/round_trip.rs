//! The whole brain against a fake robot and fake outside services.

use axum::extract::{Multipart, State, WebSocketUpgrade, ws};
use axum::http::StatusCode;
use axum::routing::{any, post};
use axum::{Json, Router};
use blip_brain::config::{Config, Secrets};
use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{Instant, timeout};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

const TOKEN: &str = "test-token";

/// Stands in for Mistral (chat and transcription), Kokoro and Home Assistant.
#[derive(Clone, Default)]
struct Outside {
    /// What the chat model answers; `None` means it is down.
    answer: Arc<Mutex<Option<Value>>>,
    asked: Arc<Mutex<Vec<Value>>>,
    spoken: Arc<Mutex<Vec<Value>>>,
    /// Milliseconds of audio the voice produces per line.
    speech_ms: Arc<Mutex<usize>>,
}

impl Outside {
    async fn start(&self) -> String {
        let router = Router::new()
            .route("/chat/completions", post(chat))
            .route("/audio/speech", post(speech))
            .route("/audio/transcriptions", post(transcribe))
            .route("/home-assistant", any(home_assistant))
            .with_state(self.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await });
        address.to_string()
    }

    fn spoken(&self) -> Vec<String> {
        self.spoken.lock().unwrap().iter().map(|body| body["input"].as_str().unwrap().to_string()).collect()
    }
}

async fn chat(State(outside): State<Outside>, Json(body): Json<Value>) -> Result<Json<Value>, StatusCode> {
    outside.asked.lock().unwrap().push(body);
    let answer = outside.answer.lock().unwrap().clone().ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(json!({ "choices": [{ "message": { "role": "assistant", "content": answer.to_string() } }] })))
}

async fn speech(State(outside): State<Outside>, Json(body): Json<Value>) -> Vec<u8> {
    outside.spoken.lock().unwrap().push(body);
    vec![1; *outside.speech_ms.lock().unwrap() * 48]
}

async fn transcribe(mut form: Multipart) -> Result<Json<Value>, StatusCode> {
    let mut complete = 0;
    while let Some(field) = form.next_field().await.unwrap() {
        match field.name().unwrap() {
            "model" => complete += (field.text().await.unwrap() == "voxtral-mini-latest") as u8,
            "file" => complete += field.bytes().await.unwrap().starts_with(b"RIFF") as u8,
            _ => {}
        }
    }
    if complete == 2 { Ok(Json(json!({ "text": "Tell me something." }))) } else { Err(StatusCode::BAD_REQUEST) }
}

/// An occupied office in quiet hours, where the washing machine finishes right away.
async fn home_assistant(upgrade: WebSocketUpgrade) -> axum::response::Response {
    upgrade.on_upgrade(|mut socket| async move {
        let mut send = async |value: Value| socket.send(ws::Message::Text(value.to_string().into())).await.unwrap();
        send(json!({ "type": "auth_required" })).await;
        let ws::Message::Text(auth) = socket.recv().await.unwrap().unwrap() else { panic!() };
        assert_eq!(serde_json::from_str::<Value>(&auth).unwrap()["access_token"], "ha-token");
        let mut send = async |value: Value| socket.send(ws::Message::Text(value.to_string().into())).await.unwrap();
        send(json!({ "type": "auth_ok" })).await;
        send(json!({ "id": 2, "type": "result", "success": true, "result": [
            { "entity_id": "binary_sensor.office", "state": "on", "attributes": {} },
            { "entity_id": "input_boolean.quiet", "state": "on", "attributes": {} },
        ]}))
        .await;
        tokio::time::sleep(Duration::from_millis(800)).await;
        send(json!({ "id": 1, "type": "event", "event": { "data": {
            "old_state": { "entity_id": "sensor.washer", "state": "running" },
            "new_state": { "entity_id": "sensor.washer", "state": "finished", "attributes": {} },
        }}}))
        .await;
        while socket.recv().await.is_some() {}
    })
}

struct Setup {
    outside: Outside,
    brain: String,
    folder: TempDir,
}

async fn start(memory: Option<Value>, home_assistant: bool) -> Setup {
    let outside = Outside::default();
    *outside.speech_ms.lock().unwrap() = 250;
    let services = outside.start().await;
    let folder = tempfile::tempdir().unwrap();
    if let Some(memory) = memory {
        std::fs::write(folder.path().join("memory.json"), memory.to_string()).unwrap();
    }
    let mut config = format!(
        r#"
        listen = ""
        memory = "{folder}/memory.json"
        robot = {{ volume = 150, led_brightness = 80, screen_brightness = 140 }}
        chat = {{ provider = "mistral", url = "http://{services}", model = "mistral-small-latest" }}
        transcriber = {{ provider = "mistral", url = "http://{services}", model = "voxtral-mini-latest" }}
        [voice]
        provider = "kokoro"
        kokoro = {{ url = "http://{services}", voice = "af_bella", speed = 1.05 }}
        "#,
        folder = folder.path().display()
    );
    if home_assistant {
        config += &format!(
            r#"
            [home_assistant]
            url = "ws://{services}/home-assistant"
            occupancy = "binary_sensor.office"
            quiet_hours = "input_boolean.quiet"
            [[home_assistant.watch]]
            entity = "sensor.washer"
            to = "finished"
            kind = "laundry.washed"
            "#
        );
    }
    let path = folder.path().join("brain.toml");
    std::fs::write(&path, config).unwrap();
    let config = Config::load(Path::new(&path)).unwrap();
    let secrets = Secrets {
        blip: TOKEN.into(),
        mistral: Some("mistral-key".into()),
        home_assistant: Some("ha-token".into()),
        ..Default::default()
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let brain = listener.local_addr().unwrap().to_string();
    tokio::spawn(blip_brain::serve(listener, config, secrets));
    Setup { outside, brain, folder }
}

fn introduced(next_phase: u32) -> Option<Value> {
    Some(json!({ "next_phase": next_phase, "plan_started": 0, "introduced": true, "story_titles": [] }))
}

impl Setup {
    async fn post_with(&self, token: &str, path: &str, body: Value) -> StatusCode {
        let request = reqwest::Client::new().post(format!("http://{}{path}", self.brain));
        request.bearer_auth(token).json(&body).send().await.unwrap().status()
    }

    async fn event(&self, body: Value) {
        assert_eq!(self.post_with(TOKEN, "/events", body).await, StatusCode::ACCEPTED);
    }

    fn memory(&self) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.folder.path().join("memory.json")).unwrap()).unwrap()
    }
}

struct FakeRobot {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    /// Whether to report that speech has finished, like a real robot.
    finishes_speech: bool,
    audio_bytes: usize,
}

impl FakeRobot {
    async fn connect(setup: &Setup) -> Self {
        let mut request = format!("ws://{}/robot", setup.brain).into_client_request().unwrap();
        request.headers_mut().insert("Authorization", format!("Bearer {TOKEN}").parse().unwrap());
        let (socket, _) = connect_async(request).await.unwrap();
        let mut robot = Self { socket, finishes_speech: true, audio_bytes: 0 };
        robot.send(json!({ "type": "hello", "protocol": 2, "firmware": "fake" })).await;
        assert_eq!(robot.next().await["type"], "settings");
        assert_eq!(robot.next().await["face"]["eyes"], "darting");
        robot
    }

    async fn send(&mut self, message: Value) {
        self.socket.send(Message::Text(message.to_string().into())).await.unwrap();
    }

    /// The next JSON message. Audio is counted, not returned.
    async fn next(&mut self) -> Value {
        self.next_within(Duration::from_secs(5)).await.expect("the brain stayed silent")
    }

    async fn next_within(&mut self, limit: Duration) -> Option<Value> {
        let deadline = Instant::now() + limit;
        loop {
            let message = tokio::time::timeout_at(deadline, self.socket.next()).await.ok()?;
            match message.expect("the brain hung up").unwrap() {
                Message::Text(text) => {
                    let message: Value = serde_json::from_str(&text).unwrap();
                    if message["type"] == "speech_end" && self.finishes_speech {
                        self.send(json!({ "type": "speech_done", "id": message["id"] })).await;
                    }
                    return Some(message);
                }
                Message::Binary(audio) => self.audio_bytes += audio.len(),
                _ => {}
            }
        }
    }

    async fn until(&mut self, kind: &str) -> Value {
        timeout(Duration::from_secs(10), async {
            loop {
                let message = self.next().await;
                if message["type"] == kind {
                    return message;
                }
            }
        })
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn an_event_becomes_emotion_and_clean_speech() {
    let setup = start(introduced(51), false).await;
    *setup.outside.answer.lock().unwrap() = Some(
        json!({ "emotion": "sarcastic", "say": "[sarcastic] Tests failed. [dramatic pause] Phase 3 is delayed." }),
    );
    let mut robot = FakeRobot::connect(&setup).await;
    setup.event(json!({ "kind": "build.failed", "title": "blip main", "detail": "3 tests failed" })).await;

    let first = robot.next().await;
    assert_eq!(first["face"]["eyes"], "worried", "the first look is concerned");
    assert!(first["sound"].is_null() && first["head"].is_object(), "no chime yet: the line is not ready");
    let second = robot.next().await;
    assert_eq!(second["face"]["eyes"], "half", "then sarcastic, while speaking");
    assert!(second["sound"].is_null(), "the chime is in the speech");
    let start = robot.next().await;
    assert_eq!((&start["type"], &start["sample_rate"]), (&json!("speech_start"), &json!(24_000)));
    assert_eq!(robot.next().await, json!({ "type": "speech_end", "id": start["id"] }));
    assert_eq!(robot.audio_bytes, (270 + 250) * 12, "chime and line arrive in full, at half a byte per sample");

    assert_eq!(setup.outside.spoken(), ["Tests failed. Phase 51 is delayed."]);
    let request = setup.outside.spoken.lock().unwrap()[0].clone();
    assert_eq!((&request["voice"], &request["response_format"]), (&json!("af_bella"), &json!("pcm")));
    assert_eq!(setup.memory()["next_phase"], 52);

    let asked = setup.outside.asked.lock().unwrap()[0].clone();
    assert!(asked["messages"][1]["content"].as_str().unwrap().contains("[EVENT: build.failed]\nTitle: blip main"));
}

#[tokio::test]
async fn blip_still_reacts_when_the_chat_model_is_down() {
    let setup = start(introduced(0), false).await;
    let mut robot = FakeRobot::connect(&setup).await;
    setup.event(json!({ "kind": "door.bell" })).await;
    robot.until("speech_end").await;
    assert_eq!(setup.outside.spoken(), ["A visitor! Or the pizza. Either way, excellent."]);
}

#[tokio::test]
async fn talking_interrupts_speech_and_gets_an_answer() {
    let setup = start(introduced(0), false).await;
    *setup.outside.speech_ms.lock().unwrap() = 20_000;
    let mut robot = FakeRobot::connect(&setup).await;
    robot.finishes_speech = false;
    setup.event(json!({ "kind": "door.bell" })).await;
    robot.until("speech_start").await;

    *setup.outside.speech_ms.lock().unwrap() = 250;
    *setup.outside.answer.lock().unwrap() = Some(json!({
        "emotion": "storytelling", "say": "On my first desk there was a Roomba.", "title": "The first Roomba"
    }));
    robot.finishes_speech = true;
    robot.send(json!({ "type": "listen_start" })).await;
    assert_eq!(robot.until("perform").await["face"]["eyes"], "wide", "listening looks curious");
    robot.socket.send(Message::Binary(vec![5; 32_000].into())).await.unwrap();
    robot.send(json!({ "type": "listen_end" })).await;

    robot.until("speech_end").await;
    assert_eq!(setup.outside.spoken().last().unwrap(), "On my first desk there was a Roomba.");
    let asked = setup.outside.asked.lock().unwrap().last().unwrap().clone();
    assert_eq!(asked["messages"].as_array().unwrap().last().unwrap()["content"], "Tell me something.");
    assert_eq!(setup.memory()["story_titles"], json!(["The first Roomba"]));
}

#[tokio::test]
async fn quiet_hours_from_home_assistant_allow_only_a_glance() {
    let setup = start(introduced(0), true).await;
    let mut robot = FakeRobot::connect(&setup).await;
    let mut seen = Vec::new();
    while let Some(message) = robot.next_within(Duration::from_millis(2_500)).await {
        seen.push(message);
    }
    let settings = seen.iter().rfind(|message| message["type"] == "settings").expect("dimmed settings");
    assert_eq!(settings["led_brightness"], 20);
    let glance = seen.iter().find(|message| message["face"]["eyes"] == "happy").expect("a glance at the laundry");
    assert!(glance["sound"].is_null() && glance["head"].is_null());
    assert!(setup.outside.spoken().is_empty(), "nothing may be said in quiet hours");
}

#[tokio::test]
async fn the_name_joke_is_made_once_ever() {
    let setup = start(None, false).await;
    let mut robot = FakeRobot::connect(&setup).await;
    robot.until("speech_end").await;
    assert_eq!(setup.outside.spoken(), ["Blip. Cool. I'll answer to it. Probably."]);
    assert_eq!(setup.memory()["introduced"], true);
    drop(robot);

    let mut robot = FakeRobot::connect(&setup).await;
    while let Some(message) = robot.next_within(Duration::from_millis(1_500)).await {
        assert_ne!(message["type"], "speech_start");
    }
}

#[tokio::test]
async fn strangers_are_refused() {
    let setup = start(introduced(0), false).await;
    let door = json!({ "kind": "door.bell" });
    assert_eq!(setup.post_with("wrong", "/events", door.clone()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(setup.post_with("wrong", "/listen", door.clone()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(setup.post_with(TOKEN, "/webhooks/github", door).await, StatusCode::NOT_FOUND, "off without a secret");
    assert!(connect_async(format!("ws://{}/robot", setup.brain)).await.is_err());
}

#[tokio::test]
async fn blip_notices_an_empty_battery_once_and_being_picked_up() {
    let setup = start(introduced(0), false).await;
    let mut robot = FakeRobot::connect(&setup).await;
    let status = |mv: u16, ma: i32| json!({ "type": "status", "battery_mv": mv, "battery_ma": ma, "signal": -60, "temperature": 40 });
    robot.send(status(3500, -400)).await; // empty, but charging
    robot.send(status(3600, 250)).await;
    robot.until("speech_end").await;
    robot.send(status(3590, 250)).await; // still empty: no second warning
    robot.send(json!({ "type": "lifted" })).await;
    robot.until("speech_end").await;

    let spoken = setup.outside.spoken();
    assert_eq!(spoken.len(), 2, "{spoken:?}");
    assert!(spoken[0].contains("16%") || spoken[0].contains("nearly empty"), "{spoken:?}");
    assert!(["flying", "Put me down", "journey"].iter().any(|word| spoken[1].contains(word)), "{spoken:?}");
}
