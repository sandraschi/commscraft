use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};

/// Direct WhatsApp Cloud API (Meta Graph API) client.
#[derive(Debug, Clone)]
pub struct WhatsAppClient {
    http: Client,
    api_base: String,
    phone_number_id: String,
    access_token: String,
}

impl WhatsAppClient {
    pub fn new(
        api_base: impl Into<String>,
        phone_number_id: impl Into<String>,
        access_token: impl Into<String>,
    ) -> CommsResult<Self> {
        let base = api_base.into().trim().trim_end_matches('/').to_string();
        let phone = phone_number_id.into().trim().to_string();
        let tok = access_token.into().trim().to_string();
        if base.is_empty() || phone.is_empty() || tok.is_empty() {
            return Err(CommsError::NotConfigured(
                "WHATSAPP_PHONE_NUMBER_ID and WHATSAPP_ACCESS_TOKEN must be configured".to_string(),
            ));
        }
        let http = Client::builder().timeout(Duration::from_secs(20)).build()?;
        Ok(Self {
            http,
            api_base: base,
            phone_number_id: phone,
            access_token: tok,
        })
    }

    pub fn from_config(cfg: &CommsConfig) -> CommsResult<Self> {
        let phone = cfg.whatsapp_phone_number_id.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("WHATSAPP_PHONE_NUMBER_ID is not configured".to_string())
        })?;
        let tok = cfg.whatsapp_access_token.as_deref().ok_or_else(|| {
            CommsError::NotConfigured("WHATSAPP_ACCESS_TOKEN is not configured".to_string())
        })?;
        Self::new(&cfg.whatsapp_api_base, phone, tok)
    }

    pub async fn send_text(&self, to_e164: &str, text: &str) -> CommsResult<Value> {
        let recipient = to_e164.trim();
        if recipient.is_empty() {
            return Err(CommsError::InvalidInput(
                "WhatsApp recipient phone number must not be empty".to_string(),
            ));
        }
        let url = format!("{}/{}/messages", self.api_base, self.phone_number_id);
        let resp = self
            .http
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.access_token))
            .json(&json!({
                "messaging_product": "whatsapp",
                "recipient_type": "individual",
                "to": recipient,
                "type": "text",
                "text": { "preview_url": false, "body": text }
            }))
            .send()
            .await?;
        let status = resp.status();
        let body = resp.text().await?;
        if status.as_u16() == 429 {
            return Err(CommsError::RateLimited(format!("WhatsApp 429: {body}")));
        }
        if !status.is_success() {
            return Err(CommsError::Http(format!(
                "WhatsApp HTTP {}: {body}",
                status.as_u16()
            )));
        }
        Ok(serde_json::from_str(&body)?)
    }
}
