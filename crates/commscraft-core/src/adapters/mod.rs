pub mod bluesky;
pub mod discord;
pub mod discord_ws;
pub mod mastodon;
pub mod matrix;
pub mod signal;
pub mod slack;
pub mod slack_ws;
pub mod stubs;
pub mod teams;
pub mod telegram;
pub mod whatsapp;

use serde_json::Value;

use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterHealth, AdapterKind, Message};

pub fn list_adapter_health(cfg: &CommsConfig) -> Vec<AdapterHealth> {
    AdapterKind::ALL
        .iter()
        .map(|&kind| {
            let (configured, detail) = match kind {
                AdapterKind::Discord => (
                    cfg.discord_token.is_some(),
                    if cfg.discord_token.is_some() {
                        format!("REST + Gateway WS ({})", cfg.discord_api_base)
                    } else {
                        "Set DISCORD_BOT_TOKEN in .env".to_string()
                    },
                ),
                AdapterKind::Telegram => (
                    cfg.telegram_token.is_some(),
                    if cfg.telegram_token.is_some() {
                        format!("Bot API ({})", cfg.telegram_api_base)
                    } else {
                        "Set TELEGRAM_BOT_TOKEN in .env".to_string()
                    },
                ),
                AdapterKind::Slack => (
                    cfg.slack_bot_token.is_some() || cfg.slack_webhook_url.is_some(),
                    if cfg.slack_bot_token.is_some() {
                        format!("Web API ({})", cfg.slack_api_base)
                    } else if cfg.slack_webhook_url.is_some() {
                        "Incoming webhook configured".to_string()
                    } else {
                        "Set SLACK_BOT_TOKEN or SLACK_WEBHOOK_URL in .env".to_string()
                    },
                ),
                AdapterKind::Matrix => (
                    cfg.matrix_homeserver.is_some() && cfg.matrix_access_token.is_some(),
                    if let Some(hs) = cfg.matrix_homeserver.as_deref() {
                        format!("Client-Server v3 ({hs})")
                    } else {
                        "Set MATRIX_HOMESERVER + MATRIX_ACCESS_TOKEN in .env".to_string()
                    },
                ),
                AdapterKind::Bluesky => (
                    cfg.bluesky_handle.is_some() && cfg.bluesky_app_password.is_some(),
                    if let Some(h) = cfg.bluesky_handle.as_deref() {
                        format!("AT Protocol ({h} @ {})", cfg.bluesky_pds_url)
                    } else {
                        "Set BLUESKY_HANDLE + BLUESKY_APP_PASSWORD in .env".to_string()
                    },
                ),
                AdapterKind::Mastodon => (
                    cfg.mastodon_instance_url.is_some() && cfg.mastodon_access_token.is_some(),
                    if let Some(inst) = cfg.mastodon_instance_url.as_deref() {
                        format!("Mastodon REST v1 ({inst})")
                    } else {
                        "Set MASTODON_INSTANCE_URL + MASTODON_ACCESS_TOKEN in .env".to_string()
                    },
                ),
                AdapterKind::Teams => (
                    cfg.teams_webhook_url.is_some(),
                    if cfg.teams_webhook_url.is_some() {
                        "Adaptive Card webhook configured (outbound)".to_string()
                    } else {
                        "Set TEAMS_WEBHOOK_URL in .env".to_string()
                    },
                ),
                AdapterKind::WhatsApp => (
                    cfg.whatsapp_phone_number_id.is_some() && cfg.whatsapp_access_token.is_some(),
                    if cfg.whatsapp_phone_number_id.is_some() {
                        format!("WhatsApp Cloud API ({})", cfg.whatsapp_api_base)
                    } else {
                        "Set WHATSAPP_PHONE_NUMBER_ID + WHATSAPP_ACCESS_TOKEN in .env".to_string()
                    },
                ),
                AdapterKind::Signal => (
                    cfg.signal_rest_url.is_some() && cfg.signal_sender_number.is_some(),
                    if let Some(url) = cfg.signal_rest_url.as_deref() {
                        format!("signal-cli-rest-api ({url})")
                    } else {
                        "Set SIGNAL_REST_URL + SIGNAL_SENDER_NUMBER in .env".to_string()
                    },
                ),
            };
            AdapterHealth {
                adapter: kind,
                tier: kind.tier().to_string(),
                status: kind.implementation_status().to_string(),
                configured,
                detail,
            }
        })
        .collect()
}

/// Dispatch a unified outbound send across any adapter.
pub async fn send_unified(
    cfg: &CommsConfig,
    adapter: AdapterKind,
    target_id: &str,
    text: &str,
    thread_ts: Option<&str>,
    parse_mode: Option<&str>,
) -> CommsResult<Value> {
    if target_id.trim().is_empty() {
        return Err(CommsError::InvalidInput(
            "target_id must not be empty".to_string(),
        ));
    }
    if text.trim().is_empty() {
        return Err(CommsError::InvalidInput(
            "text must not be empty".to_string(),
        ));
    }
    match adapter {
        AdapterKind::Discord => {
            let client = discord::DiscordClient::from_config(cfg)?;
            client.send_message(target_id, text, None).await
        }
        AdapterKind::Telegram => {
            let client = telegram::TelegramClient::from_config(cfg)?;
            let reply_id = thread_ts.and_then(|s| s.parse::<i64>().ok());
            client
                .send_message(target_id, text, reply_id, parse_mode)
                .await
        }
        AdapterKind::Slack => {
            let client = slack::SlackClient::from_config(cfg)?;
            client.send_message(target_id, text, thread_ts).await
        }
        AdapterKind::Matrix => {
            let client = matrix::MatrixClient::from_config(cfg)?;
            client.send_message(target_id, text).await
        }
        AdapterKind::Bluesky => {
            let client = bluesky::BlueskyClient::from_config(cfg)?;
            client.create_post(text).await
        }
        AdapterKind::Mastodon => {
            let client = mastodon::MastodonClient::from_config(cfg)?;
            client.post_status(text, parse_mode, thread_ts).await
        }
        AdapterKind::Teams => {
            let client = teams::TeamsClient::from_config(cfg)?;
            client.send_message(target_id, text).await
        }
        AdapterKind::WhatsApp => {
            let client = whatsapp::WhatsAppClient::from_config(cfg)?;
            client.send_text(target_id, text).await
        }
        AdapterKind::Signal => {
            let client = signal::SignalClient::from_config(cfg)?;
            client.send_message(target_id, text).await
        }
    }
}

/// Fetch recent messages for an adapter/channel where supported.
pub async fn fetch_recent(
    cfg: &CommsConfig,
    adapter: AdapterKind,
    channel_id: &str,
    limit: usize,
) -> CommsResult<Vec<Message>> {
    match adapter {
        AdapterKind::Discord => {
            let client = discord::DiscordClient::from_config(cfg)?;
            client.get_messages(channel_id, limit).await
        }
        AdapterKind::Telegram => {
            let client = telegram::TelegramClient::from_config(cfg)?;
            client.get_updates(None, limit).await
        }
        AdapterKind::Slack => {
            let client = slack::SlackClient::from_config(cfg)?;
            client.conversations_history(channel_id, limit).await
        }
        AdapterKind::Matrix => {
            let client = matrix::MatrixClient::from_config(cfg)?;
            client.room_messages(channel_id, limit).await
        }
        AdapterKind::Bluesky => {
            let client = bluesky::BlueskyClient::from_config(cfg)?;
            client.get_author_feed(channel_id, limit).await
        }
        AdapterKind::Mastodon => {
            let client = mastodon::MastodonClient::from_config(cfg)?;
            client.home_timeline(limit).await
        }
        AdapterKind::Signal => {
            let client = signal::SignalClient::from_config(cfg)?;
            client.receive(limit).await
        }
        AdapterKind::Teams | AdapterKind::WhatsApp => Err(CommsError::NotImplemented(format!(
            "{} is outbound-only via webhook/Cloud API; history pull is not supported",
            adapter.as_str()
        ))),
    }
}
