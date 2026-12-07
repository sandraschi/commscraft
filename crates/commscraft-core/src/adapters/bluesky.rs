use std::time::Duration;

use chrono::Utc;
use reqwest::Client;
use serde_json::{json, Value};

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, Message};

/// Direct Bluesky / AT Protocol XRPC client (`com.atproto.*` + `app.bsky.*`).
#[derive(Debug, Clone)]
pub struct BlueskyClient {
    http: Client,
    pds_url: String,
    handle: String,
    app_password: String,
}

#[derive(Debug, Clone)]
pub struct BlueskySession {
    pub did: String,
    pub access_jwt: String,
    pub handle: String,
}

impl BlueskyClient {
    pub fn new(
        pds_url: impl Into<String>,
        handle: impl Into<String>,
        app_password: impl Into<String>,
    ) -> CommsResult<Self> {
        let pds = pds_url.into().trim().trim_end_matches('/').to_string();
        let h = handle.into().trim().to_string();
        let pw = app_password.into().trim().to_string();
        if pds.is_empty() || h.is_empty() || pw.is_empty() {
            return Err(CommsError::NotConfigured(
                "BLUESKY_HANDLE and BLUESKY_APP_PASSWORD must be configured".to_string(),
            ));
        }
        let http = Client::builder().timeout(Duration::from_secs(20)).build()?;
        Ok(Self {
            http,
            pds_url: pds,
            handle: h,
            app_password: pw,
        })
    }

    pub fn from_config(cfg: &CommsConfig) -> CommsResult<Self> {
        let handle = cfg.bluesky_handle.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("BLUESKY_HANDLE is not configured".to_string())
        })?;
        let pw = cfg.bluesky_app_password.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("BLUESKY_APP_PASSWORD is not configured".to_string())
        })?;
        Self::new(&cfg.bluesky_pds_url, handle, pw)
    }

    pub async fn create_session(&self) -> CommsResult<BlueskySession> {
        let url = format!("{}/xrpc/com.atproto.server.createSession", self.pds_url);
        let resp = self
            .http
            .post(&url)
            .json(&json!({
                "identifier": self.handle,
                "password": self.app_password,
            }))
            .send()
            .await?;
        let v = parse_xrpc("createSession", resp).await?;
        let did = v
            .get("did")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let access_jwt = v
            .get("accessJwt")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if did.is_empty() || access_jwt.is_empty() {
            return Err(CommsError::Http(
                "Bluesky createSession response missing did or accessJwt".to_string(),
            ));
        }
        Ok(BlueskySession {
            did,
            access_jwt,
            handle: v
                .get("handle")
                .and_then(Value::as_str)
                .unwrap_or(&self.handle)
                .to_string(),
        })
    }

    pub async fn create_post(&self, text: &str) -> CommsResult<Value> {
        let session = self.create_session().await?;
        let url = format!("{}/xrpc/com.atproto.repo.createRecord", self.pds_url);
        let resp = self
            .http
            .post(&url)
            .header("Authorization", format!("Bearer {}", session.access_jwt))
            .json(&json!({
                "repo": session.did,
                "collection": "app.bsky.feed.post",
                "record": {
                    "$type": "app.bsky.feed.post",
                    "text": text,
                    "createdAt": Utc::now().to_rfc3339(),
                }
            }))
            .send()
            .await?;
        parse_xrpc("createRecord", resp).await
    }

    pub async fn get_author_feed(&self, actor: &str, limit: usize) -> CommsResult<Vec<Message>> {
        let session = self.create_session().await?;
        let target = if actor.trim().is_empty() || actor.trim() == "me" {
            session.handle.as_str()
        } else {
            actor.trim()
        };
        let lim = limit.clamp(1, 100);
        let url = format!(
            "{}/xrpc/app.bsky.feed.getAuthorFeed?actor={target}&limit={lim}",
            self.pds_url
        );
        let resp = self
            .http
            .get(&url)
            .header("Authorization", format!("Bearer {}", session.access_jwt))
            .send()
            .await?;
        let v = parse_xrpc("getAuthorFeed", resp).await?;
        let feed = v
            .get("feed")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut out = Vec::new();
        for item in feed {
            let post = item.get("post").unwrap_or(&Value::Null);
            let record = post.get("record").unwrap_or(&Value::Null);
            out.push(Message {
                id: post
                    .get("uri")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                adapter: AdapterKind::Bluesky,
                channel_id: target.to_string(),
                author: post
                    .get("author")
                    .and_then(|a| a.get("handle"))
                    .and_then(Value::as_str)
                    .unwrap_or(target)
                    .to_string(),
                content: record
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                timestamp: record
                    .get("createdAt")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                thread_id: None,
            });
        }
        Ok(out)
    }

    pub async fn list_notifications(&self, limit: usize) -> CommsResult<Value> {
        let session = self.create_session().await?;
        let lim = limit.clamp(1, 100);
        let url = format!(
            "{}/xrpc/app.bsky.notification.listNotifications?limit={lim}",
            self.pds_url
        );
        let resp = self
            .http
            .get(&url)
            .header("Authorization", format!("Bearer {}", session.access_jwt))
            .send()
            .await?;
        parse_xrpc("listNotifications", resp).await
    }
}

async fn parse_xrpc(method: &str, resp: reqwest::Response) -> CommsResult<Value> {
    let status = resp.status();
    let text = resp.text().await?;
    if status.as_u16() == 429 {
        return Err(CommsError::RateLimited(format!(
            "Bluesky 429 on {method}: {text}"
        )));
    }
    if !status.is_success() {
        return Err(CommsError::Http(format!(
            "Bluesky HTTP {} on {method}: {text}",
            status.as_u16()
        )));
    }
    Ok(serde_json::from_str(&text)?)
}
