use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::incoming::{IncomingMessage, IncomingReaction};
use crate::model::{AdapterKind, Message};

#[derive(Debug, Clone)]
pub struct TelegramClient {
    http: Client,
    api_base: String,
    token: String,
}

impl TelegramClient {
    pub fn new(token: impl Into<String>, api_base: impl Into<String>) -> CommsResult<Self> {
        let tok = token.into();
        if tok.trim().is_empty() {
            return Err(CommsError::NotConfigured(
                "TELEGRAM_BOT_TOKEN is not set".to_string(),
            ));
        }
        let http = Client::builder().timeout(Duration::from_secs(20)).build()?;
        Ok(Self {
            http,
            api_base: api_base.into().trim_end_matches('/').to_string(),
            token: tok,
        })
    }

    pub fn from_config(cfg: &CommsConfig) -> CommsResult<Self> {
        let token = cfg.telegram_token.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("TELEGRAM_BOT_TOKEN is not configured".to_string())
        })?;
        Self::new(token, &cfg.telegram_api_base)
    }

    fn endpoint(&self, method: &str) -> String {
        format!("{}/bot{}/{}", self.api_base, self.token, method)
    }

    async fn call(&self, method: &str, body: Value) -> CommsResult<Value> {
        self.call_within(method, body, Duration::from_secs(20))
            .await
    }

    async fn call_within(&self, method: &str, body: Value, limit: Duration) -> CommsResult<Value> {
        let resp = self
            .http
            .post(self.endpoint(method))
            .timeout(limit)
            .json(&body)
            .send()
            .await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(CommsError::Http(format!(
                "Telegram HTTP {} on {method}: {text}",
                status.as_u16()
            )));
        }
        let parsed: Value = serde_json::from_str(&text)?;
        if parsed.get("ok").and_then(Value::as_bool) != Some(true) {
            let desc = parsed
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("unknown Telegram API error");
            return Err(CommsError::Http(format!("Telegram {method}: {desc}")));
        }
        Ok(parsed.get("result").cloned().unwrap_or(Value::Null))
    }

    pub async fn get_me(&self) -> CommsResult<Value> {
        self.call("getMe", json!({})).await
    }

    pub async fn get_updates(
        &self,
        offset: Option<i64>,
        limit: usize,
    ) -> CommsResult<Vec<Message>> {
        let mut payload = json!({ "limit": limit.clamp(1, 100) });
        if let Some(off) = offset {
            payload["offset"] = json!(off);
        }
        let res = self.call("getUpdates", payload).await?;
        let arr = res.as_array().cloned().unwrap_or_default();
        let mut out = Vec::new();
        for upd in arr {
            if let Some(msg) = upd.get("message") {
                let chat_id = msg
                    .get("chat")
                    .and_then(|c| c.get("id"))
                    .map(Value::to_string)
                    .unwrap_or_default();
                let author = msg
                    .get("from")
                    .and_then(|u| u.get("username").or_else(|| u.get("first_name")))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string();
                let text = msg
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let msg_id = msg
                    .get("message_id")
                    .map(Value::to_string)
                    .unwrap_or_default();
                let ts = msg.get("date").map(Value::to_string).unwrap_or_default();
                out.push(Message {
                    id: msg_id,
                    adapter: AdapterKind::Telegram,
                    channel_id: chat_id,
                    author,
                    content: text,
                    timestamp: ts,
                    thread_id: None,
                });
            }
        }
        Ok(out)
    }

    /// Long-poll for new updates; returns `(update_id, update)` pairs in order.
    pub async fn poll_updates(
        &self,
        offset: Option<i64>,
        wait_secs: u64,
    ) -> CommsResult<Vec<(i64, TelegramUpdate)>> {
        let mut payload = json!({
            "timeout": wait_secs,
            "limit": 100,
            "allowed_updates": ["message", "message_reaction"],
        });
        if let Some(off) = offset {
            payload["offset"] = json!(off);
        }
        let res = self
            .call_within("getUpdates", payload, Duration::from_secs(wait_secs + 15))
            .await?;
        let now = chrono::Utc::now().timestamp();
        Ok(res
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|u| Some((u.get("update_id")?.as_i64()?, parse_update(u, now))))
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn send_message(
        &self,
        chat_id: &str,
        text: &str,
        reply_to_message_id: Option<i64>,
        parse_mode: Option<&str>,
    ) -> CommsResult<Value> {
        let mut payload = json!({
            "chat_id": chat_id,
            "text": text,
        });
        if let Some(reply_id) = reply_to_message_id {
            payload["reply_to_message_id"] = json!(reply_id);
        }
        if let Some(pm) = parse_mode {
            if !pm.trim().is_empty() {
                payload["parse_mode"] = json!(pm);
            }
        }
        self.call("sendMessage", payload).await
    }

    pub async fn set_reaction(
        &self,
        chat_id: &str,
        message_id: i64,
        emoji: &str,
    ) -> CommsResult<Value> {
        self.call(
            "setMessageReaction",
            json!({
                "chat_id": chat_id,
                "message_id": message_id,
                "reaction": [{ "type": "emoji", "emoji": emoji }]
            }),
        )
        .await
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TelegramUpdate {
    Message(IncomingMessage),
    /// Emoji newly added in one update (removed ones are dropped).
    Reactions(Vec<IncomingReaction>),
    Other,
}

/// Parse one entry of a `getUpdates` result. `now` is Unix time, for the message age.
pub fn parse_update(u: &Value, now: i64) -> TelegramUpdate {
    let id_of = |v: Option<&Value>| {
        v.and_then(|x| x.get("id"))
            .and_then(Value::as_i64)
            .map(|n| n.to_string())
            .unwrap_or_default()
    };
    let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_i64);

    if let Some(m) = u.get("message") {
        let from = m.get("from");
        let text = m
            .get("text")
            .or_else(|| m.get("caption"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        if text.is_empty() {
            return TelegramUpdate::Other;
        }
        return TelegramUpdate::Message(IncomingMessage {
            adapter: AdapterKind::Telegram,
            channel_id: id_of(m.get("chat")),
            channel_name: m
                .get("chat")
                .and_then(|c| {
                    ["title", "username", "first_name"]
                        .iter()
                        .find_map(|k| c.get(k).and_then(Value::as_str))
                })
                .unwrap_or_default()
                .to_string(),
            message_id: number(m, "message_id").unwrap_or_default().to_string(),
            author_id: id_of(from),
            author_name: from
                .and_then(|f| f.get("username").or_else(|| f.get("first_name")))
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
            text: text.to_string(),
            is_bot: from
                .and_then(|f| f.get("is_bot"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
            age_secs: number(m, "date").map_or(0, |d| now - d),
        });
    }
    if let Some(r) = u.get("message_reaction") {
        let emojis = |key: &str| -> Vec<String> {
            r.get(key)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|e| e.get("emoji").and_then(Value::as_str))
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };
        let old = emojis("old_reaction");
        return TelegramUpdate::Reactions(
            emojis("new_reaction")
                .into_iter()
                .filter(|e| !old.contains(e))
                .map(|emoji| IncomingReaction {
                    adapter: AdapterKind::Telegram,
                    channel_id: id_of(r.get("chat")),
                    message_id: number(r, "message_id").unwrap_or_default().to_string(),
                    user_id: id_of(r.get("user")),
                    emoji,
                })
                .collect(),
        );
    }
    TelegramUpdate::Other
}
