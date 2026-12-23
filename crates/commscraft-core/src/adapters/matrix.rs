use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::incoming::{IncomingMessage, IncomingReaction};
use crate::model::{AdapterKind, Message};

#[derive(Debug, Clone)]
pub enum MatrixSyncEvent {
    Message(IncomingMessage),
    Reaction(IncomingReaction),
}

#[derive(Debug, Clone)]
pub struct MatrixSyncBatch {
    pub next_batch: String,
    pub room_names: Vec<(String, String)>,
    pub events: Vec<MatrixSyncEvent>,
}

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

    pub async fn room_name(&self, room_id: &str) -> CommsResult<Option<String>> {
        validate_room_id(room_id)?;
        let encoded = encode_path_segment(room_id);
        let path = format!("/_matrix/client/v3/rooms/{encoded}/state/m.room.name");
        match self.get(&path).await {
            Ok(v) => Ok(v
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)),
            Err(CommsError::Http(m)) if m.contains("HTTP 404") => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Long-poll `/_matrix/client/v3/sync` once and return `next_batch`, room names,
    /// and normalized timeline message / reaction events.
    pub async fn sync_once(
        &self,
        since: Option<&str>,
        timeout_ms: u64,
        own_user_id: &str,
    ) -> CommsResult<MatrixSyncBatch> {
        let mut path = format!("/_matrix/client/v3/sync?timeout={timeout_ms}");
        if let Some(tok) = since.map(str::trim).filter(|s| !s.is_empty()) {
            path.push_str("&since=");
            path.push_str(&encode_path_segment(tok));
        }
        let url = format!("{}{path}", self.homeserver);
        let req_timeout = Duration::from_millis(timeout_ms).saturating_add(Duration::from_secs(15));
        let resp = self
            .http
            .get(&url)
            .timeout(req_timeout)
            .header("Authorization", format!("Bearer {}", self.access_token))
            .send()
            .await?;
        let v = parse_matrix_response(&path, resp).await?;
        let next_batch = v
            .get("next_batch")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let mut room_names = Vec::new();
        let mut events = Vec::new();

        if let Some(joined) = v
            .get("rooms")
            .and_then(|r| r.get("join"))
            .and_then(Value::as_object)
        {
            for (room_id, room_val) in joined {
                let mut resolved_name = String::new();
                if let Some(state_evs) = room_val
                    .get("state")
                    .and_then(|s| s.get("events"))
                    .and_then(Value::as_array)
                {
                    for sev in state_evs {
                        if sev.get("type").and_then(Value::as_str) == Some("m.room.name") {
                            if let Some(n) = sev
                                .get("content")
                                .and_then(|c| c.get("name"))
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                            {
                                resolved_name = n.to_string();
                                room_names.push((room_id.clone(), resolved_name.clone()));
                            }
                        }
                    }
                }
                if let Some(timeline) = room_val
                    .get("timeline")
                    .and_then(|t| t.get("events"))
                    .and_then(Value::as_array)
                {
                    for ev in timeline {
                        let ev_type = ev.get("type").and_then(Value::as_str).unwrap_or("");
                        let sender = ev
                            .get("sender")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown");
                        let event_id = ev
                            .get("event_id")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        match ev_type {
                            "m.room.message" => {
                                let body = ev
                                    .get("content")
                                    .and_then(|c| c.get("body"))
                                    .and_then(Value::as_str)
                                    .map(str::trim)
                                    .unwrap_or("");
                                if body.is_empty() {
                                    continue;
                                }
                                let age_secs = ev
                                    .get("unsigned")
                                    .and_then(|u| u.get("age"))
                                    .and_then(Value::as_i64)
                                    .map(|ms| ms / 1000)
                                    .unwrap_or(0);
                                let mentions = ev
                                    .get("content")
                                    .and_then(|c| c.get("m.mentions"))
                                    .and_then(|m| m.get("user_ids"))
                                    .and_then(Value::as_array)
                                    .map(|arr| {
                                        arr.iter()
                                            .filter_map(Value::as_str)
                                            .map(str::to_string)
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                events.push(MatrixSyncEvent::Message(IncomingMessage {
                                    adapter: AdapterKind::Matrix,
                                    channel_id: room_id.clone(),
                                    channel_name: resolved_name.clone(),
                                    message_id: event_id.to_string(),
                                    author_id: sender.to_string(),
                                    author_name: sender.to_string(),
                                    text: body.to_string(),
                                    is_bot: !own_user_id.is_empty() && sender == own_user_id,
                                    age_secs,
                                    direct: false,
                                    mentions,
                                }));
                            }
                            "m.reaction" => {
                                let rel = ev.get("content").and_then(|c| c.get("m.relates_to"));
                                let target_id = rel
                                    .and_then(|r| r.get("event_id"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                let key = rel
                                    .and_then(|r| r.get("key"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                if !target_id.is_empty() && !key.is_empty() {
                                    events.push(MatrixSyncEvent::Reaction(IncomingReaction {
                                        adapter: AdapterKind::Matrix,
                                        channel_id: room_id.clone(),
                                        message_id: target_id.to_string(),
                                        user_id: sender.to_string(),
                                        emoji: key.to_string(),
                                    }));
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        Ok(MatrixSyncBatch {
            next_batch,
            room_names,
            events,
        })
    }

    /// Upload media bytes to `/_matrix/media/v3/upload` and return the `mxc://` content URI.
    pub async fn upload_media(
        &self,
        filename: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> CommsResult<String> {
        let fname = filename.trim();
        if fname.is_empty() {
            return Err(CommsError::InvalidInput(
                "filename must be non-empty".to_string(),
            ));
        }
        let path = format!(
            "/_matrix/media/v3/upload?filename={}",
            encode_path_segment(fname)
        );
        let url = format!("{}{path}", self.homeserver);
        let resp = self
            .http
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.access_token))
            .header("Content-Type", content_type)
            .body(bytes)
            .send()
            .await?;
        let v = parse_matrix_response(&path, resp).await?;
        v.get("content_uri")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| {
                CommsError::Http("Matrix media upload response missing 'content_uri'".to_string())
            })
    }

    /// Send an `m.image`, `m.file`, `m.audio`, or `m.video` message referencing an `mxc://` URI.
    pub async fn send_media_message(
        &self,
        room_id: &str,
        msgtype: &str,
        body: &str,
        content_uri: &str,
        content_type: &str,
        size_bytes: usize,
    ) -> CommsResult<Value> {
        validate_room_id(room_id)?;
        let encoded = encode_path_segment(room_id);
        let txn_id = Uuid::new_v4().simple().to_string();
        let path = format!("/_matrix/client/v3/rooms/{encoded}/send/m.room.message/{txn_id}");
        self.put(
            &path,
            json!({
                "msgtype": msgtype,
                "body": body,
                "url": content_uri,
                "info": {
                    "mimetype": content_type,
                    "size": size_bytes,
                }
            }),
        )
        .await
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
