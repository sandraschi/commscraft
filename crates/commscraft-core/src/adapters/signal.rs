use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, Message};

/// Signal bridge over `signal-cli-rest-api` (`POST /v2/send`, `GET /v1/receive/{number}`).
#[derive(Debug, Clone)]
pub struct SignalClient {
    http: Client,
    rest_url: String,
    sender_number: String,
}

impl SignalClient {
    pub fn new(rest_url: impl Into<String>, sender_number: impl Into<String>) -> CommsResult<Self> {
        let url = rest_url.into().trim().trim_end_matches('/').to_string();
        let num = sender_number.into().trim().to_string();
        if url.is_empty() || num.is_empty() {
            return Err(CommsError::NotConfigured(
                "SIGNAL_REST_URL and SIGNAL_SENDER_NUMBER must be configured".to_string(),
            ));
        }
        let http = Client::builder().timeout(Duration::from_secs(20)).build()?;
        Ok(Self {
            http,
            rest_url: url,
            sender_number: num,
        })
    }

    pub fn from_config(cfg: &CommsConfig) -> CommsResult<Self> {
        let url = cfg.signal_rest_url.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("SIGNAL_REST_URL is not configured".to_string())
        })?;
        let num = cfg.signal_sender_number.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("SIGNAL_SENDER_NUMBER is not configured".to_string())
        })?;
        Self::new(url, num)
    }

    pub async fn send_message(&self, recipient: &str, text: &str) -> CommsResult<Value> {
        let target = recipient.trim();
        if target.is_empty() {
            return Err(CommsError::InvalidInput(
                "Signal recipient number or group ID must not be empty".to_string(),
            ));
        }
        let url = format!("{}/v2/send", self.rest_url);
        let resp = self
            .http
            .post(&url)
            .json(&json!({
                "message": text,
                "number": self.sender_number,
                "recipients": [target],
            }))
            .send()
            .await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(CommsError::Http(format!(
                "Signal HTTP {}: {body}",
                status.as_u16()
            )));
        }
        if body.trim().is_empty() {
            return Ok(json!({ "ok": true }));
        }
        Ok(serde_json::from_str(&body)?)
    }

    pub async fn receive(&self, limit: usize) -> CommsResult<Vec<Message>> {
        let url = format!("{}/v1/receive/{}", self.rest_url, self.sender_number);
        let resp = self.http.get(&url).send().await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(CommsError::Http(format!(
                "Signal receive HTTP {}: {body}",
                status.as_u16()
            )));
        }
        let arr: Vec<Value> = serde_json::from_str(&body).unwrap_or_default();
        let mut out = Vec::new();
        for item in arr.into_iter().take(limit.clamp(1, 100)) {
            let env = item.get("envelope").unwrap_or(&Value::Null);
            let data = env.get("dataMessage").unwrap_or(&Value::Null);
            let text = data
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if text.is_empty() {
                continue;
            }
            out.push(Message {
                id: env
                    .get("timestamp")
                    .map(Value::to_string)
                    .unwrap_or_default(),
                adapter: AdapterKind::Signal,
                channel_id: self.sender_number.clone(),
                author: env
                    .get("sourceNumber")
                    .or_else(|| env.get("source"))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
                content: text,
                timestamp: env
                    .get("timestamp")
                    .map(Value::to_string)
                    .unwrap_or_default(),
                thread_id: None,
            });
        }
        Ok(out)
    }
}
