use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message as WsMessage;

use crate::error::{CommsError, CommsResult};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlackSocketEvent {
    Hello,
    Disconnect {
        reason: String,
    },
    Message {
        envelope_id: String,
        channel_id: String,
        user_id: String,
        text: String,
        ts: String,
        is_bot: bool,
    },
    ReactionAdded {
        envelope_id: String,
        channel_id: String,
        item_ts: String,
        user_id: String,
        reaction: String,
    },
    Other {
        envelope_id: Option<String>,
        kind: String,
    },
}

/// Request a Slack Socket Mode WSS URL via `apps.connections.open` using an App-Level Token (`xapp-...`).
pub async fn open_socket_mode_url(api_base: &str, app_token: &str) -> CommsResult<String> {
    if app_token.trim().is_empty() {
        return Err(CommsError::NotConfigured(
            "SLACK_APP_TOKEN is required for Slack Socket Mode".to_string(),
        ));
    }
    let client = Client::builder().timeout(Duration::from_secs(15)).build()?;
    let url = format!("{}/apps.connections.open", api_base.trim_end_matches('/'));
    let resp = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", app_token.trim()))
        .send()
        .await?;
    let status = resp.status();
    let text = resp.text().await?;
    if !status.is_success() {
        return Err(CommsError::Http(format!(
            "Slack apps.connections.open HTTP {}: {text}",
            status.as_u16()
        )));
    }
    let v: Value = serde_json::from_str(&text)?;
    if v.get("ok").and_then(Value::as_bool) != Some(true) {
        let err = v
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("unknown_error");
        return Err(CommsError::Http(format!(
            "Slack apps.connections.open: {err}"
        )));
    }
    v.get("url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| {
            CommsError::Http("Slack apps.connections.open missing url field".to_string())
        })
}

/// Build an envelope ACK payload required by Slack Socket Mode.
pub fn build_socket_ack(envelope_id: &str) -> Value {
    json!({ "envelope_id": envelope_id })
}

fn is_new_slack_message(event: &Value) -> bool {
    matches!(
        event.get("subtype").and_then(Value::as_str),
        None | Some("bot_message" | "file_share" | "thread_broadcast" | "me_message")
    )
}

/// Pure-function parser for a Slack Socket Mode JSON frame.
pub fn parse_socket_frame(raw: &str) -> CommsResult<(Option<String>, SlackSocketEvent)> {
    let v: Value = serde_json::from_str(raw)?;
    let kind = v
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();
    let envelope_id = v
        .get("envelope_id")
        .and_then(Value::as_str)
        .map(str::to_string);

    let ev = match kind.as_str() {
        "hello" => SlackSocketEvent::Hello,
        "disconnect" => SlackSocketEvent::Disconnect {
            reason: v
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
        },
        "events_api" => {
            let inner = v
                .get("payload")
                .and_then(|p| p.get("event"))
                .unwrap_or(&Value::Null);
            let inner_type = inner.get("type").and_then(Value::as_str).unwrap_or("");
            let env_id = envelope_id.clone().unwrap_or_default();
            match inner_type {
                // Edits, deletions and joins carry a subtype and are not new messages.
                "message" if !is_new_slack_message(inner) => SlackSocketEvent::Other {
                    envelope_id: envelope_id.clone(),
                    kind: "events_api:message_change".to_string(),
                },
                "message" => SlackSocketEvent::Message {
                    is_bot: inner.get("bot_id").is_some_and(|b| !b.is_null()),
                    envelope_id: env_id,
                    channel_id: inner
                        .get("channel")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    user_id: inner
                        .get("user")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    text: inner
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    ts: inner
                        .get("ts")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                },
                "reaction_added" => SlackSocketEvent::ReactionAdded {
                    envelope_id: env_id,
                    channel_id: inner
                        .get("item")
                        .and_then(|i| i.get("channel"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    item_ts: inner
                        .get("item")
                        .and_then(|i| i.get("ts"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    user_id: inner
                        .get("user")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    reaction: inner
                        .get("reaction")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                },
                _ => SlackSocketEvent::Other {
                    envelope_id: envelope_id.clone(),
                    kind: format!("events_api:{inner_type}"),
                },
            }
        }
        _ => SlackSocketEvent::Other {
            envelope_id: envelope_id.clone(),
            kind,
        },
    };

    Ok((envelope_id, ev))
}

/// Connect to a Slack Socket Mode WSS URL, ACK every envelope, and stream parsed events.
pub async fn run_slack_socket_session(
    ws_url: &str,
    tx: mpsc::Sender<SlackSocketEvent>,
) -> CommsResult<()> {
    let (ws_stream, _) = tokio_tungstenite::connect_async(ws_url)
        .await
        .map_err(|e| CommsError::WebSocket(e.to_string()))?;
    let (mut write, mut read) = ws_stream.split();

    // Slack pings every few seconds; a long silence means the connection is dead.
    while let Some(frame_res) = tokio::time::timeout(Duration::from_secs(120), read.next())
        .await
        .map_err(|_| CommsError::WebSocket("no traffic from Slack for 2 minutes".to_string()))?
    {
        let frame = frame_res.map_err(|e| CommsError::WebSocket(e.to_string()))?;
        if let WsMessage::Text(text) = frame {
            let (env_id, ev) = parse_socket_frame(text.as_str())?;
            if let Some(eid) = env_id {
                let ack = build_socket_ack(&eid);
                write
                    .send(WsMessage::Text(ack.to_string().into()))
                    .await
                    .map_err(|e| CommsError::WebSocket(e.to_string()))?;
            }
            let disconnect = matches!(ev, SlackSocketEvent::Disconnect { .. });
            if tx.send(ev).await.is_err() || disconnect {
                return Ok(());
            }
        }
    }
    Err(CommsError::WebSocket("connection lost".to_string()))
}
