//! Desktop notifications for messages that arrive while the window is not in use.
//!
//! Runs as a background task rather than from the paint loop, because a minimized window
//! may not paint at all.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use commscraft_core::model::InboundEntry;
use commscraft_core::store::chats::self_id_key;
use commscraft_core::CommsEngine;
use tokio::sync::Notify;

#[derive(Default)]
pub struct Flags {
    pub enabled: AtomicBool,
    pub focused: AtomicBool,
}

pub async fn run_notifier(engine: Arc<CommsEngine>, flags: Arc<Flags>, wake: Arc<Notify>) {
    let mut last = engine.store.last_inbound_id().unwrap_or_default();
    loop {
        wake.notified().await;
        let new = engine.store.inbound_since(last, 200).unwrap_or_default();
        let Some(newest) = new.last() else { continue };
        last = newest.id;
        if !flags.enabled.load(Ordering::Relaxed) || flags.focused.load(Ordering::Relaxed) {
            continue;
        }
        let from_others: Vec<InboundEntry> =
            new.into_iter().filter(|m| !is_own(&engine, m)).collect();
        if let Some((title, body)) = compose(&engine, &from_others) {
            // Showing a notification can block on the platform's notification service.
            let _ = tokio::task::spawn_blocking(move || {
                let _ = notify_rust::Notification::new()
                    .appname("CommsCraft")
                    .summary(&title)
                    .body(&body)
                    .show();
            })
            .await;
        }
    }
}

fn is_own(engine: &CommsEngine, m: &InboundEntry) -> bool {
    engine
        .store
        .get_setting(&self_id_key(m.adapter))
        .ok()
        .flatten()
        .is_some_and(|id| !id.is_empty() && id == m.author_id)
}

/// One notification per burst: the message itself, or a count when several arrived.
pub fn compose(engine: &CommsEngine, new: &[InboundEntry]) -> Option<(String, String)> {
    let latest = new.last()?;
    let chat = engine
        .store
        .list_chats()
        .unwrap_or_default()
        .into_iter()
        .find(|c| c.adapter == latest.adapter && c.channel_id == latest.channel_id)
        .map(|c| c.name)
        .filter(|n| !n.is_empty() && *n != latest.author_name);
    let title = match chat {
        Some(chat) => format!("{} in {chat}", latest.author_name),
        None => latest.author_name.clone(),
    };
    let mut body: String = latest.text.chars().take(200).collect();
    if new.len() > 1 {
        body = format!("{body}\n+{} more", new.len() - 1);
    }
    Some((title, body))
}
