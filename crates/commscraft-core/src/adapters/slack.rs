use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, Channel, Message};

#[derive(Debug, Clone)]
pub struct SlackClient {
    http: Client,
    api_base: String,
    bot_token: Option<String>,
    webhook_url: Option<String>,
}

impl SlackClient {
    pub fn new(
        bot_token: Option<String>,
        webhook_url: Option<String>,
        api_base: impl Into<String>,
    ) -> CommsResult<Self> {
        if bot_token.is_none() && webhook_url.is_none() {
            return Err(CommsError::NotConfigured(
                "SLACK_BOT_TOKEN or SLACK_WEBHOOK_URL must be configured".to_string(),
            ));
        }
        let http = Client::builder().timeout(Duration::from_secs(20)).build()?;
        Ok(Self {
            http,
            api_base: api_base.into().trim_end_matches('/').to_string(),
            bot_token,
            webhook_url,
        })
    }

    pub fn from_config(cfg: &CommsConfig) -> CommsResult<Self> {
        Self::new(
            cfg.slack_bot_token.clone(),
            cfg.slack_webhook_url.clone(),
            &cfg.slack_api_base,
        )
    }

    async fn web_api(&self, method: &str, body: Value) -> CommsResult<Value> {
        let token = self.bot_token.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("SLACK_BOT_TOKEN is required for Slack Web API".to_string())
        })?;
        let url = format!("{}/{method}", self.api_base);
        let resp = self
            .http
            .post(&url)
            .header("Authorization", format!("Bearer {token}"))
            .json(&body)
            .send()
            .await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(CommsError::Http(format!(
                "Slack HTTP {} on {method}: {text}",
                status.as_u16()
            )));
        }
        let parsed: Value = serde_json::from_str(&text)?;
        if parsed.get("ok").and_then(Value::as_bool) != Some(true) {
            let err = parsed
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown_slack_error");
            return Err(CommsError::Http(format!("Slack {method}: {err}")));
        }
        Ok(parsed)
    }

    pub async fn auth_test(&self) -> CommsResult<Value> {
        self.web_api("auth.test", json!({})).await
    }

    pub async fn list_channels(&self, limit: usize) -> CommsResult<Vec<Channel>> {
        let res = self
            .web_api(
                "conversations.list",
                json!({ "limit": limit.clamp(1, 200) }),
            )
            .await?;
        let arr = res
            .get("channels")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(arr
            .into_iter()
            .map(|c| Channel {
                id: c
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                adapter: AdapterKind::Slack,
                name: c
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                kind: "channel".to_string(),
                parent_id: None,
                topic: c
                    .get("topic")
                    .and_then(|t| t.get("value"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                position: 0,
            })
            .collect())
    }

    pub async fn conversations_history(
        &self,
        channel_id: &str,
        limit: usize,
    ) -> CommsResult<Vec<Message>> {
        let res = self
            .web_api(
                "conversations.history",
                json!({ "channel": channel_id, "limit": limit.clamp(1, 100) }),
            )
            .await?;
        let arr = res
            .get("messages")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(arr
            .into_iter()
            .map(|m| Message {
                id: m
                    .get("ts")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                adapter: AdapterKind::Slack,
                channel_id: channel_id.to_string(),
                author: m
                    .get("user")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
                content: m
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                timestamp: m
                    .get("ts")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                thread_id: m
                    .get("thread_ts")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            })
            .collect())
    }

    pub async fn send_message(
        &self,
        channel_id: &str,
        text: &str,
        thread_ts: Option<&str>,
    ) -> CommsResult<Value> {
        if self.bot_token.is_some() {
            let mut payload = json!({ "channel": channel_id, "text": text });
            if let Some(ts) = thread_ts {
                if !ts.trim().is_empty() {
                    payload["thread_ts"] = json!(ts);
                }
            }
            return self.web_api("chat.postMessage", payload).await;
        }
        if let Some(webhook) = self.webhook_url.as_deref() {
            let resp = self
                .http
                .post(webhook)
                .json(&json!({ "text": text }))
                .send()
                .await?;
            let status = resp.status();
            let body = resp.text().await?;
            if !status.is_success() {
                return Err(CommsError::Http(format!(
                    "Slack webhook HTTP {}: {body}",
                    status.as_u16()
                )));
            }
            return Ok(json!({ "ok": true, "via": "webhook", "response": body }));
        }
        Err(CommsError::NotConfigured(
            "No Slack credentials configured".to_string(),
        ))
    }

    pub async fn add_reaction(
        &self,
        channel_id: &str,
        timestamp: &str,
        emoji_name: &str,
    ) -> CommsResult<Value> {
        self.web_api(
            "reactions.add",
            json!({
                "channel": channel_id,
                "timestamp": timestamp,
                "name": emoji_name
            }),
        )
        .await
    }
}
