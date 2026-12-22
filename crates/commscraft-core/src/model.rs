use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use crate::error::{CommsError, CommsResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AdapterKind {
    Discord,
    Telegram,
    Slack,
    Matrix,
    Bluesky,
    Mastodon,
    Teams,
    WhatsApp,
    Signal,
}

impl AdapterKind {
    pub const ALL: [Self; 9] = [
        Self::Discord,
        Self::Telegram,
        Self::Slack,
        Self::Matrix,
        Self::Bluesky,
        Self::Mastodon,
        Self::Teams,
        Self::WhatsApp,
        Self::Signal,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Discord => "discord",
            Self::Telegram => "telegram",
            Self::Slack => "slack",
            Self::Matrix => "matrix",
            Self::Bluesky => "bluesky",
            Self::Mastodon => "mastodon",
            Self::Teams => "teams",
            Self::WhatsApp => "whatsapp",
            Self::Signal => "signal",
        }
    }

    /// The service's own spelling, for text people read.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Discord => "Discord",
            Self::Telegram => "Telegram",
            Self::Slack => "Slack",
            Self::Matrix => "Matrix",
            Self::Bluesky => "Bluesky",
            Self::Mastodon => "Mastodon",
            Self::Teams => "Teams",
            Self::WhatsApp => "WhatsApp",
            Self::Signal => "Signal",
        }
    }

    pub fn tier(self) -> &'static str {
        match self {
            Self::Discord
            | Self::Telegram
            | Self::Slack
            | Self::Matrix
            | Self::Bluesky
            | Self::Mastodon => "tier1-native",
            Self::Teams | Self::WhatsApp | Self::Signal => "tier2-bridge",
        }
    }

    pub fn implementation_status(self) -> &'static str {
        match self {
            Self::Discord
            | Self::Telegram
            | Self::Slack
            | Self::Matrix
            | Self::Bluesky
            | Self::Mastodon
            | Self::Signal => "Implemented",
            Self::Teams | Self::WhatsApp => "Partial",
        }
    }
}

impl fmt::Display for AdapterKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AdapterKind {
    type Err = CommsError;

    fn from_str(s: &str) -> CommsResult<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "discord" => Ok(Self::Discord),
            "telegram" | "tg" => Ok(Self::Telegram),
            "slack" => Ok(Self::Slack),
            "matrix" => Ok(Self::Matrix),
            "bluesky" | "bsky" => Ok(Self::Bluesky),
            "mastodon" | "masto" => Ok(Self::Mastodon),
            "teams" => Ok(Self::Teams),
            "whatsapp" | "wa" => Ok(Self::WhatsApp),
            "signal" => Ok(Self::Signal),
            other => Err(CommsError::InvalidInput(format!(
                "unknown adapter '{other}'"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdapterHealth {
    pub adapter: AdapterKind,
    pub tier: String,
    pub status: String,
    pub configured: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub adapter: AdapterKind,
    pub name: String,
    pub kind: String,
    pub parent_id: Option<String>,
    pub topic: Option<String>,
    /// Sort order the platform shows it in.
    #[serde(default)]
    pub position: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub adapter: AdapterKind,
    pub channel_id: String,
    pub author: String,
    pub content: String,
    pub timestamp: String,
    pub thread_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Thread {
    pub id: String,
    pub adapter: AdapterKind,
    pub parent_channel_id: String,
    pub name: String,
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reaction {
    pub adapter: AdapterKind,
    pub channel_id: String,
    pub message_id: String,
    pub emoji: String,
    pub user_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboxEntry {
    pub id: i64,
    pub adapter: AdapterKind,
    pub target_id: String,
    pub text: String,
    pub status: String,
    pub created_at: String,
    pub sent_at: Option<String>,
    pub error: Option<String>,
    pub thread_ts: Option<String>,
    pub parse_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboundEntry {
    pub id: i64,
    pub adapter: AdapterKind,
    pub channel_id: String,
    pub author_id: String,
    pub author_name: String,
    pub text: String,
    /// Platform message id; empty for rows that did not come from a live listener.
    #[serde(default)]
    pub message_id: String,
    pub received_at: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AllowlistRule {
    pub adapter: AdapterKind,
    pub target_id: String,
    pub label: String,
    pub enabled: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotifyRoute {
    pub route_key: String,
    pub adapter: AdapterKind,
    pub channel_id: String,
    pub label: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotifyThreadRecord {
    pub dedupe_key: String,
    pub adapter: AdapterKind,
    pub channel_id: String,
    pub thread_id: String,
    pub message_id: String,
    pub hit_count: i64,
    pub last_title: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotifyHistoryEntry {
    pub id: i64,
    pub topic: String,
    pub repo: String,
    pub severity: String,
    pub title: String,
    pub adapter: AdapterKind,
    pub channel_id: String,
    pub message_id: String,
    pub thread_id: String,
    pub dedupe_key: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRecord {
    pub id: String,
    pub title: String,
    pub action: String,
    pub details: String,
    pub adapter: AdapterKind,
    pub channel_id: String,
    pub message_id: String,
    pub status: String,
    pub resolved_by: String,
    pub created_at: String,
    pub resolved_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationRule {
    pub id: String,
    pub name: String,
    pub adapter: AdapterKind,
    pub trigger_kind: String,
    pub pattern: String,
    pub action: String,
    pub enabled: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    pub counters: BTreeMap<String, f64>,
    pub hourly: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotifyField {
    pub name: String,
    pub value: String,
    #[serde(default = "default_true")]
    pub inline: bool,
}

fn default_true() -> bool {
    true
}
