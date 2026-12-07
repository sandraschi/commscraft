use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message as WsMessage;

use crate::error::{CommsError, CommsResult};

pub const DISCORD_GATEWAY_URL: &str = "wss://gateway.discord.gg/?v=10&encoding=json";

/// Intents: GUILDS (1<<0) | GUILD_MESSAGES (1<<9) | GUILD_MESSAGE_REACTIONS (1<<10) | MESSAGE_CONTENT (1<<15)
pub const DEFAULT_GATEWAY_INTENTS: u64 = (1 << 0) | (1 << 9) | (1 << 10) | (1 << 15);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GatewayEvent {
    Hello {
        heartbeat_interval_ms: u64,
    },
    HeartbeatAck,
    Ready {
        session_id: String,
        username: String,
    },
    MessageCreate {
        id: String,
        channel_id: String,
        author_id: String,
        author_name: String,
        content: String,
    },
    ReactionAdd {
        channel_id: String,
        message_id: String,
        user_id: String,
        emoji: String,
    },
    Unknown {
        op: u64,
        event_name: Option<String>,
    },
}

/// Build an IDENTIFY payload (op=2) for Discord Gateway v10.
pub fn build_identify_payload(token: &str, intents: u64) -> Value {
    json!({
        "op": 2,
        "d": {
            "token": token,
            "intents": intents,
            "properties": {
                "os": std::env::consts::OS,
                "browser": "commscraft",
                "device": "commscraft"
            }
        }
    })
}

/// Build a HEARTBEAT payload (op=1).
pub fn build_heartbeat_payload(seq: Option<u64>) -> Value {
    json!({ "op": 1, "d": seq })
}

/// Pure-function parser for a Discord Gateway JSON frame.
pub fn parse_gateway_frame(raw: &str) -> CommsResult<(Option<u64>, GatewayEvent)> {
    let v: Value = serde_json::from_str(raw)?;
    let op = v.get("op").and_then(Value::as_u64).unwrap_or(99);
    let seq = v.get("s").and_then(Value::as_u64);
    let event_name = v.get("t").and_then(Value::as_str).map(str::to_string);
    let d = v.get("d").unwrap_or(&Value::Null);

    let event = match op {
        10 => {
            let interval = d
                .get("heartbeat_interval")
                .and_then(Value::as_u64)
                .unwrap_or(41_250);
            GatewayEvent::Hello {
                heartbeat_interval_ms: interval,
            }
        }
        11 => GatewayEvent::HeartbeatAck,
        0 => match event_name.as_deref() {
            Some("READY") => GatewayEvent::Ready {
                session_id: d
                    .get("session_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                username: d
                    .get("user")
                    .and_then(|u| u.get("username"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            },
            Some("MESSAGE_CREATE") => GatewayEvent::MessageCreate {
                id: d
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                channel_id: d
                    .get("channel_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                author_id: d
                    .get("author")
                    .and_then(|a| a.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                author_name: d
                    .get("author")
                    .and_then(|a| a.get("username"))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
                content: d
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            },
            Some("MESSAGE_REACTION_ADD") => GatewayEvent::ReactionAdd {
                channel_id: d
                    .get("channel_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                message_id: d
                    .get("message_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                user_id: d
                    .get("user_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                emoji: d
                    .get("emoji")
                    .and_then(|e| e.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            },
            _ => GatewayEvent::Unknown { op, event_name },
        },
        _ => GatewayEvent::Unknown { op, event_name },
    };

    Ok((seq, event))
}

/// Connect to Discord Gateway WS and forward parsed events until the channel closes
/// or the socket terminates.
pub async fn run_gateway_session(
    ws_url: &str,
    token: &str,
    intents: u64,
    tx: mpsc::Sender<GatewayEvent>,
) -> CommsResult<()> {
    let (ws_stream, _) = tokio_tungstenite::connect_async(ws_url)
        .await
        .map_err(|e| CommsError::WebSocket(e.to_string()))?;
    let (mut write, mut read) = ws_stream.split();

    let mut identified = false;
    while let Some(frame_res) = read.next().await {
        let frame = frame_res.map_err(|e| CommsError::WebSocket(e.to_string()))?;
        if let WsMessage::Text(text) = frame {
            let (_seq, ev) = parse_gateway_frame(text.as_str())?;
            if let GatewayEvent::Hello { .. } = ev {
                if !identified {
                    let identify = build_identify_payload(token, intents);
                    write
                        .send(WsMessage::Text(identify.to_string().into()))
                        .await
                        .map_err(|e| CommsError::WebSocket(e.to_string()))?;
                    identified = true;
                }
            }
            if tx.send(ev).await.is_err() {
                break;
            }
        }
    }
    Ok(())
}
