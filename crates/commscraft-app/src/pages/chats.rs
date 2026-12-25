//! State and actions of the messenger; `chats_view` draws it.

use std::collections::HashMap;

use commscraft_core::store::chats::{ChatLine, ChatSummary};
use commscraft_core::AdapterKind;
use serde_json::json;

use crate::state::{AppState, AsyncReply, Page};

type ChatKey = (AdapterKind, String);

const HISTORY_LIMIT: usize = 100;

#[derive(Default)]
pub struct ChatsUi {
    pub list: Vec<ChatSummary>,
    pub open: Option<ChatKey>,
    pub lines: Vec<ChatLine>,
    pub(super) filter: String,
    pub(super) drafts: HashMap<ChatKey, String>,
    /// Text on its way out; put back into the draft if sending fails.
    pub(super) sending: Option<(ChatKey, String)>,
    pub(super) loading: bool,
    pub(super) syncing: bool,
    /// Shown above the reply box: why sending or loading failed.
    pub(super) problem: Option<String>,
    last_inbound_id: i64,
}

impl ChatsUi {
    pub fn unread(&self) -> i64 {
        self.list.iter().map(|c| c.unread).sum()
    }

    #[cfg(test)]
    pub fn problem_text(&self) -> &str {
        self.problem.as_deref().unwrap_or_default()
    }

    #[cfg(test)]
    pub fn open_draft(&self) -> &str {
        self.open
            .as_ref()
            .and_then(|k| self.drafts.get(k))
            .map(String::as_str)
            .unwrap_or_default()
    }

    pub(super) fn open_summary(&self) -> Option<&ChatSummary> {
        let (kind, id) = self.open.as_ref()?;
        self.list
            .iter()
            .find(|c| c.adapter == *kind && c.channel_id == *id)
    }
}

impl AppState {
    pub fn sync_chats(&mut self) {
        self.chats.syncing = true;
        self.spawn_ops("chat_sync", "chat_sync", json!({}));
    }

    pub fn open_chat(&mut self, kind: AdapterKind, channel_id: &str) {
        self.page = Page::Chats;
        self.chats.open = Some((kind, channel_id.to_string()));
        self.chats.lines.clear();
        self.chats.problem = None;
        self.load_history();
        self.mark_open_read();
    }

    pub(super) fn load_history(&mut self) {
        let Some((kind, id)) = self.chats.open.clone() else {
            return;
        };
        self.chats.loading = true;
        self.chats.last_inbound_id = self.engine.store.last_inbound_id().unwrap_or_default();
        self.spawn_ops(
            format!("chat_history:{}:{id}", kind.as_str()),
            "chat_history",
            json!({ "adapter": kind, "channel_id": id, "limit": HISTORY_LIMIT }),
        );
    }

    fn mark_open_read(&mut self) {
        if let Some((kind, id)) = &self.chats.open {
            let _ = self.engine.store.mark_chat_read(*kind, id);
        }
        self.refresh_chats();
    }

    pub fn refresh_chats(&mut self) {
        self.chats.list = self.engine.store.list_chats().unwrap_or_default();
        // Reading a conversation also settles its mentions.
        self.refresh_needs();
    }

    /// New messages arrived in the background.
    pub fn on_live_messages(&mut self, focused: bool) {
        let Some((kind, id)) = self.chats.open.clone() else {
            return;
        };
        let after = self.chats.last_inbound_id;
        let own = self
            .engine
            .store
            .get_setting(&commscraft_core::store::chats::self_id_key(kind))
            .ok()
            .flatten()
            .unwrap_or_default();
        for m in self
            .engine
            .store
            .inbound_since(after, 200)
            .unwrap_or_default()
        {
            self.chats.last_inbound_id = m.id;
            let known =
                !m.message_id.is_empty() && self.chats.lines.iter().any(|l| l.id == m.message_id);
            if m.adapter == kind && m.channel_id == id && !known {
                self.chats.lines.push(ChatLine {
                    id: m.message_id,
                    author: m.author_name,
                    text: m.text,
                    at: m.received_at,
                    mine: !own.is_empty() && m.author_id == own,
                    error: None,
                });
            }
        }
        if self.page == Page::Chats && focused {
            self.mark_open_read();
        }
    }

    /// Handles replies to the messenger's own operations; returns `false` for all others.
    pub fn on_chat_reply(&mut self, reply: &AsyncReply) -> bool {
        let ok = reply.payload["success"].as_bool().unwrap_or(false);
        let error = reply.payload["error"]
            .as_str()
            .filter(|e| !e.is_empty())
            .map(str::to_string);
        if reply.tag == "chat_sync" {
            self.chats.syncing = false;
            if !ok {
                self.chats.problem = error;
            }
            self.refresh_chats();
            return true;
        }
        let Some((what, key)) = reply.tag.split_once(':') else {
            return false;
        };
        let is_open = self
            .chats
            .open
            .as_ref()
            .is_some_and(|(k, id)| key == format!("{}:{id}", k.as_str()));
        match what {
            "chat_history" => {
                // The person may have moved on to another conversation meanwhile.
                if is_open {
                    self.chats.loading = false;
                    self.chats.problem = error.or_else(|| {
                        reply.payload["offline"]
                            .as_str()
                            .map(|e| tlf!("Showing the local copy only. {e}", "e" => e))
                    });
                    if let Ok(lines) = serde_json::from_value(reply.payload["lines"].clone()) {
                        self.chats.lines = lines;
                    }
                    self.on_live_messages(true);
                }
                true
            }
            "chat_send" => {
                if let Some((chat, text)) = self.chats.sending.take() {
                    if !ok {
                        self.chats.drafts.insert(chat, text);
                    }
                }
                if is_open {
                    self.chats.problem = error.map(|e| tlf!("Not sent. {e}", "e" => e));
                    if ok {
                        self.load_history();
                    }
                }
                true
            }
            _ => false,
        }
    }

    pub(super) fn send_draft(&mut self) {
        let Some(key) = self.chats.open.clone() else {
            return;
        };
        let text = self.chats.drafts.get(&key).cloned().unwrap_or_default();
        if text.trim().is_empty() || self.chats.sending.is_some() {
            return;
        }
        self.chats.drafts.remove(&key);
        self.chats.problem = None;
        self.chats.sending = Some((key.clone(), text.clone()));
        self.spawn_ops(
            format!("chat_send:{}:{}", key.0.as_str(), key.1),
            "send",
            json!({ "adapter": key.0, "target_id": key.1, "text": text.trim() }),
        );
    }
}
