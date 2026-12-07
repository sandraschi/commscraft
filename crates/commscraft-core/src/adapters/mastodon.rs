use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, Message};

/// Direct Mastodon REST API v1 client.
#[derive(Debug, Clone)]
pub struct MastodonClient {
    http: Client,
    instance_url: String,
    access_token: String,
}

impl MastodonClient {
    pub fn new(
        instance_url: impl Into<String>,
        access_token: impl Into<String>,
    ) -> CommsResult<Self> {
        let inst = instance_url.into().trim().trim_end_matches('/').to_string();
        let tok = access_token.into().trim().to_string();
        if inst.is_empty() || tok.is_empty() {
            return Err(CommsError::NotConfigured(
                "MASTODON_INSTANCE_URL and MASTODON_ACCESS_TOKEN must be configured".to_string(),
            ));
        }
        let http = Client::builder().timeout(Duration::from_secs(20)).build()?;
        Ok(Self {
            http,
            instance_url: inst,
            access_token: tok,
        })
    }

    pub fn from_config(cfg: &CommsConfig) -> CommsResult<Self> {
        let inst = cfg.mastodon_instance_url.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("MASTODON_INSTANCE_URL is not configured".to_string())
        })?;
        let tok = cfg.mastodon_access_token.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("MASTODON_ACCESS_TOKEN is not configured".to_string())
        })?;
        Self::new(inst, tok)
    }

    async fn get(&self, path: &str) -> CommsResult<Value> {
        let url = format!("{}{path}", self.instance_url);
        let resp = self
            .http
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.access_token))
            .send()
            .await?;
        parse_mastodon_response(path, resp).await
    }

    async fn post(&self, path: &str, body: Value) -> CommsResult<Value> {
        let url = format!("{}{path}", self.instance_url);
        let resp = self
            .http
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.access_token))
            .json(&body)
            .send()
            .await?;
        parse_mastodon_response(path, resp).await
    }

    pub async fn verify_credentials(&self) -> CommsResult<Value> {
        self.get("/api/v1/accounts/verify_credentials").await
    }

    pub async fn post_status(
        &self,
        status: &str,
        visibility: Option<&str>,
        in_reply_to_id: Option<&str>,
    ) -> CommsResult<Value> {
        let mut payload = json!({
            "status": status,
            "visibility": visibility.unwrap_or("public"),
        });
        if let Some(reply_id) = in_reply_to_id {
            if !reply_id.trim().is_empty() {
                payload["in_reply_to_id"] = json!(reply_id.trim());
            }
        }
        self.post("/api/v1/statuses", payload).await
    }

    pub async fn home_timeline(&self, limit: usize) -> CommsResult<Vec<Message>> {
        let lim = limit.clamp(1, 40);
        let v = self
            .get(&format!("/api/v1/timelines/home?limit={lim}"))
            .await?;
        let arr = v.as_array().cloned().unwrap_or_default();
        Ok(arr
            .into_iter()
            .map(|s| Message {
                id: s
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                adapter: AdapterKind::Mastodon,
                channel_id: "home".to_string(),
                author: s
                    .get("account")
                    .and_then(|a| a.get("acct"))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
                content: s
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                timestamp: s
                    .get("created_at")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                thread_id: s
                    .get("in_reply_to_id")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            })
            .collect())
    }

    pub async fn notifications(&self, limit: usize) -> CommsResult<Value> {
        let lim = limit.clamp(1, 40);
        self.get(&format!("/api/v1/notifications?limit={lim}"))
            .await
    }

    pub async fn favourite(&self, status_id: &str) -> CommsResult<Value> {
        self.post(
            &format!("/api/v1/statuses/{status_id}/favourite"),
            json!({}),
        )
        .await
    }
}

async fn parse_mastodon_response(path: &str, resp: reqwest::Response) -> CommsResult<Value> {
    let status = resp.status();
    let text = resp.text().await?;
    if status.as_u16() == 429 {
        return Err(CommsError::RateLimited(format!(
            "Mastodon 429 on {path}: {text}"
        )));
    }
    if !status.is_success() {
        return Err(CommsError::Http(format!(
            "Mastodon HTTP {} on {path}: {text}",
            status.as_u16()
        )));
    }
    Ok(serde_json::from_str(&text)?)
}
