use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};

/// Microsoft Teams Incoming Webhook / Power Automate Workflow bridge.
#[derive(Debug, Clone)]
pub struct TeamsClient {
    http: Client,
    webhook_url: String,
}

impl TeamsClient {
    pub fn new(webhook_url: impl Into<String>) -> CommsResult<Self> {
        let url = webhook_url.into().trim().to_string();
        if url.is_empty() {
            return Err(CommsError::NotConfigured(
                "TEAMS_WEBHOOK_URL is not configured".to_string(),
            ));
        }
        let http = Client::builder().timeout(Duration::from_secs(20)).build()?;
        Ok(Self {
            http,
            webhook_url: url,
        })
    }

    pub fn from_config(cfg: &CommsConfig) -> CommsResult<Self> {
        let url = cfg.teams_webhook_url.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("TEAMS_WEBHOOK_URL is not configured".to_string())
        })?;
        Self::new(url)
    }

    /// Post an Adaptive Card message to a Teams webhook/workflow URL.
    pub async fn send_message(&self, title: &str, text: &str) -> CommsResult<Value> {
        let payload = json!({
            "type": "message",
            "attachments": [{
                "contentType": "application/vnd.microsoft.card.adaptive",
                "content": {
                    "$schema": "http://adaptivecards.io/schemas/adaptive-card.json",
                    "type": "AdaptiveCard",
                    "version": "1.4",
                    "body": [
                        { "type": "TextBlock", "text": title, "weight": "Bolder", "size": "Medium" },
                        { "type": "TextBlock", "text": text, "wrap": true }
                    ]
                }
            }]
        });
        let resp = self
            .http
            .post(&self.webhook_url)
            .json(&payload)
            .send()
            .await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(CommsError::Http(format!(
                "Teams webhook HTTP {}: {body}",
                status.as_u16()
            )));
        }
        Ok(json!({ "ok": true, "status": status.as_u16(), "response": body }))
    }
}
