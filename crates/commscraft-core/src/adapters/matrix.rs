use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, Message};

/// Direct Matrix Client-Server API v3 client (zero third-party wrapper crates).
#[derive(Debug, Clone)]
pub struct MatrixClient {
    http: Client,
    homeserver: String,
    access_token: String,
}

impl MatrixClient {
    pub fn new(
        homeserver: impl Into<String>,
        access_token: impl Into<String>,
    ) -> CommsResult<Self> {
        let hs = homeserver.into().trim().trim_end_matches('/').to_string();
        let tok = access_token.into().trim().to_string();
        if hs.is_empty() || tok.is_empty() {
            return Err(CommsError::NotConfigured(
                "MATRIX_HOMESERVER and MATRIX_ACCESS_TOKEN must be configured".to_string(),
            ));
        }
        let http = Client::builder().timeout(Duration::from_secs(20)).build()?;
        Ok(Self {
            http,
            homeserver: hs,
            access_token: tok,
        })
    }

    pub fn from_config(cfg: &CommsConfig) -> CommsResult<Self> {
        let hs = cfg.matrix_homeserver.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("MATRIX_HOMESERVER is not configured".to_string())
        })?;
        let tok = cfg.matrix_access_token.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("MATRIX_ACCESS_TOKEN is not configured".to_string())
        })?;
        Self::new(hs, tok)
    }

    async fn get(&self, path: &str) -> CommsResult<Value> {
        let url = format!("{}{path}", self.homeserver);
        let resp = self
            .http
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.access_token))
            .send()
            .await?;
        parse_matrix_response(path, resp).await
    }

    async fn put(&self, path: &str, body: Value) -> CommsResult<Value> {
        let url = format!("{}{path}", self.homeserver);
        let resp = self
            .http
            .put(&url)
            .header("Authorization", format!("Bearer {}", self.access_token))
            .json(&body)
            .send()
            .await?;
        parse_matrix_response(path, resp).await
    }

    pub async fn whoami(&self) -> CommsResult<Value> {
        self.get("/_matrix/client/v3/account/whoami").await
    }

    pub async fn joined_rooms(&self) -> CommsResult<Vec<String>> {
        let v = self.get("/_matrix/client/v3/joined_rooms").await?;
        let rooms = v
            .get("joined_rooms")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        Ok(rooms)
    }

    pub async fn send_message(&self, room_id: &str, text: &str) -> CommsResult<Value> {
        validate_room_id(room_id)?;
        let encoded = encode_path_segment(room_id);
        let txn_id = Uuid::new_v4().simple().to_string();
        let path = format!("/_matrix/client/v3/rooms/{encoded}/send/m.room.message/{txn_id}");
        self.put(
            &path,
            json!({
                "msgtype": "m.text",
                "body": text,
            }),
        )
        .await
    }

    pub async fn send_reaction(
        &self,
        room_id: &str,
        event_id: &str,
        emoji: &str,
    ) -> CommsResult<Value> {
        validate_room_id(room_id)?;
        let encoded = encode_path_segment(room_id);
        let txn_id = Uuid::new_v4().simple().to_string();
        let path = format!("/_matrix/client/v3/rooms/{encoded}/send/m.reaction/{txn_id}");
        self.put(
            &path,
            json!({
                "m.relates_to": {
                    "rel_type": "m.annotation",
                    "event_id": event_id,
                    "key": emoji
                }
            }),
        )
        .await
    }

    pub async fn room_messages(&self, room_id: &str, limit: usize) -> CommsResult<Vec<Message>> {
        validate_room_id(room_id)?;
        let encoded = encode_path_segment(room_id);
        let lim = limit.clamp(1, 100);
        let path = format!("/_matrix/client/v3/rooms/{encoded}/messages?dir=b&limit={lim}");
        let v = self.get(&path).await?;
        let arr = v
            .get("chunk")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut out = Vec::new();
        for ev in arr {
            if ev.get("type").and_then(Value::as_str) != Some("m.room.message") {
                continue;
            }
            let body = ev
                .get("content")
                .and_then(|c| c.get("body"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            out.push(Message {
                id: ev
                    .get("event_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                adapter: AdapterKind::Matrix,
                channel_id: room_id.to_string(),
                author: ev
                    .get("sender")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
                content: body,
                timestamp: ev
                    .get("origin_server_ts")
                    .map(Value::to_string)
                    .unwrap_or_default(),
                thread_id: None,
            });
        }
        Ok(out)
    }
}

async fn parse_matrix_response(path: &str, resp: reqwest::Response) -> CommsResult<Value> {
    let status = resp.status();
    let text = resp.text().await?;
    if status.as_u16() == 429 {
        return Err(CommsError::RateLimited(format!(
            "Matrix 429 on {path}: {text}"
        )));
    }
    if !status.is_success() {
        return Err(CommsError::Http(format!(
            "Matrix HTTP {} on {path}: {text}",
            status.as_u16()
        )));
    }
    if text.trim().is_empty() {
        return Ok(json!({ "ok": true }));
    }
    Ok(serde_json::from_str(&text)?)
}

fn validate_room_id(room_id: &str) -> CommsResult<()> {
    let t = room_id.trim();
    if t.is_empty() || t.len() > 255 {
        return Err(CommsError::InvalidInput(
            "Matrix room_id must be non-empty (<= 255 chars)".to_string(),
        ));
    }
    Ok(())
}

fn encode_path_segment(seg: &str) -> String {
    let mut out = String::new();
    for b in seg.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(*b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
