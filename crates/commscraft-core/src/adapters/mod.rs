pub mod discord;
pub mod discord_ws;
pub mod slack;
pub mod stubs;
pub mod telegram;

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
                other => (
                    false,
                    format!(
                        "{} adapter stub (returns explicit not_implemented)",
                        other.as_str()
                    ),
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
        other => stubs::StubAdapter::new(other).send(target_id, text),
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
        other => stubs::StubAdapter::new(other).fetch_recent(channel_id, limit),
    }
}
