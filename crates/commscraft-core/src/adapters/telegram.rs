use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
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
        let resp = self
            .http
            .post(self.endpoint(method))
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
