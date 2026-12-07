use serde_json::Value;

use crate::error::{CommsError, CommsResult};
use crate::model::{AdapterKind, Message};

/// Explicit, honest stub for planned Tier-1 (`Matrix`, `Bluesky`, `Mastodon`)
/// and opt-in Tier-2 bridge adapters (`Teams`, `WhatsApp`, `Signal`).
/// Never fakes success; always returns `CommsError::NotImplemented`.
#[derive(Debug, Clone, Copy)]
pub struct StubAdapter {
    kind: AdapterKind,
}

impl StubAdapter {
    pub const fn new(kind: AdapterKind) -> Self {
        Self { kind }
    }

    pub fn send(&self, _target_id: &str, _text: &str) -> CommsResult<Value> {
        Err(CommsError::NotImplemented(format!(
            "adapter '{}' ({}) is planned and not yet implemented in v0.1",
            self.kind.as_str(),
            self.kind.tier()
        )))
    }

    pub fn fetch_recent(&self, _channel_id: &str, _limit: usize) -> CommsResult<Vec<Message>> {
        Err(CommsError::NotImplemented(format!(
            "adapter '{}' ({}) history fetch is not yet implemented in v0.1",
            self.kind.as_str(),
            self.kind.tier()
        )))
    }
}
