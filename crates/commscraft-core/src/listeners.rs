//! Supervised live listeners: Discord Gateway, Slack Socket Mode and Telegram long polling.
//!
//! Each listener reconnects with backoff for as long as it runs, stops only on errors that
//! retrying cannot fix (bad token, missing Discord intent), and reports its real state on a
//! shared [`StatusBoard`] so the UI never claims "running" for a dead connection.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::adapters::discord_ws::{run_gateway_session, GatewayEvent, DEFAULT_GATEWAY_INTENTS};
use crate::adapters::matrix::{MatrixClient, MatrixSyncEvent};
use crate::adapters::slack_ws::{open_socket_mode_url, run_slack_socket_session, SlackSocketEvent};
use crate::adapters::telegram::{TelegramClient, TelegramUpdate};
use crate::bus::CommsEngine;
use crate::config::CommsConfig;
use crate::error::{CommsError, CommsResult};
use crate::incoming::{handle_message, handle_reaction, IncomingCtx};
use crate::model::AdapterKind;
use crate::watcher::{process_gateway_event, process_slack_socket_event};

/// Platforms with a live listener.
pub const LIVE_KINDS: [AdapterKind; 4] = [
    AdapterKind::Discord,
    AdapterKind::Telegram,
    AdapterKind::Slack,
    AdapterKind::Matrix,
];

const TELEGRAM_OFFSET_KEY: &str = "telegram_update_offset";
const TELEGRAM_POLL_SECS: u64 = 25;
const MATRIX_SYNC_TOKEN_KEY: &str = "matrix_sync_next_batch";
const MATRIX_POLL_MS: u64 = 25_000;
/// A connection that held this long counts as healthy and resets the backoff.
const HEALTHY_AFTER: Duration = Duration::from_secs(60);
const SCHEDULER_TICK: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ListenerState {
    Off,
    NotConfigured { hint: String },
    Connecting,
    Connected,
    Retrying { in_secs: u64, error: String },
    Failed { error: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListenerStatus {
    #[serde(flatten)]
    pub state: ListenerState,
    pub reconnects: u32,
    pub events: u64,
    pub last_event_at: Option<DateTime<Utc>>,
}

impl Default for ListenerStatus {
    fn default() -> Self {
        Self {
            state: ListenerState::Off,
            reconnects: 0,
            events: 0,
            last_event_at: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct StatusBoard(Arc<Mutex<BTreeMap<AdapterKind, ListenerStatus>>>);

impl StatusBoard {
    pub fn get(&self, kind: AdapterKind) -> ListenerStatus {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&kind)
            .cloned()
            .unwrap_or_default()
    }

    pub fn set_state(&self, kind: AdapterKind, state: ListenerState) {
        self.update(kind, |s| s.state = state);
    }

    fn update(&self, kind: AdapterKind, f: impl FnOnce(&mut ListenerStatus)) {
        f(self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(kind)
            .or_default());
    }
}

/// Called whenever a listener changed state or stored something; the UI repaints on it.
pub type OnChange = Arc<dyn Fn() + Send + Sync>;

/// What is missing before this listener can start, if anything.
pub fn missing_config(cfg: &CommsConfig, kind: AdapterKind) -> Option<&'static str> {
    match kind {
        AdapterKind::Discord if cfg.discord_token.is_none() => Some("Set DISCORD_BOT_TOKEN"),
        AdapterKind::Telegram if cfg.telegram_token.is_none() => Some("Set TELEGRAM_BOT_TOKEN"),
        AdapterKind::Slack if cfg.slack_app_token.is_none() => {
            Some("Set SLACK_APP_TOKEN (xapp-...)")
        }
        AdapterKind::Matrix
            if cfg.matrix_homeserver.is_none() || cfg.matrix_access_token.is_none() =>
        {
            Some("Set MATRIX_HOMESERVER and MATRIX_ACCESS_TOKEN")
        }
        AdapterKind::Discord | AdapterKind::Telegram | AdapterKind::Slack | AdapterKind::Matrix => {
            None
        }
        _ => Some("No live listener for this platform yet"),
    }
}

/// Seconds to wait before reconnect attempt `attempt` (0-based): 1, 2, 4 ... capped at 5 minutes.
pub fn backoff_secs(attempt: u32) -> u64 {
    (1_u64 << attempt.min(9)).min(300)
}

/// Errors that a reconnect cannot fix.
fn is_fatal(err: &CommsError) -> bool {
    match err {
        CommsError::NotConfigured(_) => true,
        CommsError::Http(m) => [
            "invalid_auth",
            "not_authed",
            "account_inactive",
            "token_revoked",
            "Telegram HTTP 401",
            "Telegram HTTP 404",
            "Matrix HTTP 401",
            "M_UNKNOWN_TOKEN",
        ]
        .iter()
        .any(|p| m.contains(p)),
        _ => false,
    }
}

struct Live {
    engine: Arc<CommsEngine>,
    kind: AdapterKind,
    board: StatusBoard,
    on_change: OnChange,
}

impl Live {
    fn state(&self, state: ListenerState) {
        self.board.set_state(self.kind, state);
        (self.on_change)();
    }

    fn event(&self) {
        self.board.update(self.kind, |s| {
            s.events += 1;
            s.last_event_at = Some(Utc::now());
        });
        (self.on_change)();
    }

    fn ctx(&self) -> IncomingCtx<'_> {
        IncomingCtx {
            store: &self.engine.store,
            cfg: &self.engine.config,
            limiter: &self.engine.limiter,
        }
    }
}

/// Run one listener until it is aborted or hits an error that retrying cannot fix.
pub async fn run_listener(
    engine: Arc<CommsEngine>,
    kind: AdapterKind,
    board: StatusBoard,
    on_change: OnChange,
) {
    let live = Live {
        engine,
        kind,
        board,
        on_change,
    };
    if let Some(hint) = missing_config(&live.engine.config, kind) {
        live.state(ListenerState::NotConfigured {
            hint: hint.to_string(),
        });
        return;
    }
    let mut attempt = 0;
    loop {
        live.state(ListenerState::Connecting);
        let started = Instant::now();
        let ended = match kind {
            AdapterKind::Discord => discord_session(&live).await,
            AdapterKind::Slack => slack_session(&live).await,
            AdapterKind::Matrix => matrix_session(&live).await,
            _ => telegram_session(&live).await,
        };
        let error = match ended {
            Ok(()) => "server asked for a reconnect".to_string(),
            Err(e) if is_fatal(&e) => {
                live.state(ListenerState::Failed {
                    error: e.to_string(),
                });
                return;
            }
            Err(e) => e.to_string(),
        };
        if started.elapsed() >= HEALTHY_AFTER {
            attempt = 0;
        }
        let in_secs = backoff_secs(attempt);
        attempt = attempt.saturating_add(1);
        live.board.update(kind, |s| s.reconnects += 1);
        live.state(ListenerState::Retrying { in_secs, error });
        tokio::time::sleep(Duration::from_secs(in_secs)).await;
    }
}

/// Wait for the socket task and translate a crash into an ordinary, retryable error.
async fn finish(mut socket: JoinSet<CommsResult<()>>) -> CommsResult<()> {
    match socket.join_next().await {
        Some(Ok(res)) => res,
        Some(Err(e)) => Err(CommsError::WebSocket(format!("listener task ended: {e}"))),
        None => Ok(()),
    }
}

// The socket runs in its own task so that a slow command (DevCraft, a local LLM) cannot
// delay heartbeats. `JoinSet` aborts it when the listener itself is aborted.

async fn discord_session(live: &Live) -> CommsResult<()> {
    let cfg = &live.engine.config;
    let token = cfg.discord_token.clone().unwrap_or_default();
    let url = cfg.discord_gateway_url.clone();
    let (tx, mut rx) = mpsc::channel(1024);
    let mut socket = JoinSet::new();
    socket
        .spawn(async move { run_gateway_session(&url, &token, DEFAULT_GATEWAY_INTENTS, tx).await });
    while let Some(ev) = rx.recv().await {
        match &ev {
            GatewayEvent::Ready { .. } => live.state(ListenerState::Connected),
            GatewayEvent::MessageCreate { .. } | GatewayEvent::ReactionAdd { .. } => {
                let _ = process_gateway_event(live.ctx(), &ev, false).await;
                live.event();
            }
            _ => {}
        }
    }
    finish(socket).await
}

async fn slack_session(live: &Live) -> CommsResult<()> {
    let cfg = &live.engine.config;
    let app_token = cfg.slack_app_token.as_deref().unwrap_or_default();
    let url = open_socket_mode_url(&cfg.slack_api_base, app_token).await?;
    let (tx, mut rx) = mpsc::channel(1024);
    let mut socket = JoinSet::new();
    socket.spawn(async move { run_slack_socket_session(&url, tx).await });
    while let Some(ev) = rx.recv().await {
        match &ev {
            SlackSocketEvent::Hello => live.state(ListenerState::Connected),
            SlackSocketEvent::Message { .. } | SlackSocketEvent::ReactionAdded { .. } => {
                let _ = process_slack_socket_event(live.ctx(), &ev, false).await;
                live.event();
            }
            _ => {}
        }
    }
    finish(socket).await
}

async fn telegram_session(live: &Live) -> CommsResult<()> {
    let client = TelegramClient::from_config(&live.engine.config)?;
    let me = client.get_me().await?;
    live.state(ListenerState::Connected);
    let store = &live.engine.store;
    if let Some(id) = me.get("id").and_then(serde_json::Value::as_i64) {
        let key = crate::store::chats::self_id_key(AdapterKind::Telegram);
        store.set_setting(&key, &id.to_string())?;
    }
    let mut offset = store
        .get_setting(TELEGRAM_OFFSET_KEY)?
        .and_then(|s| s.parse::<i64>().ok());
    loop {
        let batch = client.poll_updates(offset, TELEGRAM_POLL_SECS).await?;
        for (update_id, update) in batch {
            match &update {
                TelegramUpdate::Message(m) => {
                    let _ = handle_message(live.ctx(), m, false).await;
                    live.event();
                }
                TelegramUpdate::Reactions(list) => {
                    for r in list {
                        let _ = handle_reaction(live.ctx(), r, false).await;
                    }
                    live.event();
                }
                TelegramUpdate::Button(press) => {
                    let _ = crate::approvals::handle_button(live.ctx(), press).await;
                    live.event();
                }
                TelegramUpdate::Other => {}
            }
            // Saved after each update, so a restart resumes exactly here.
            offset = Some(update_id + 1);
            store.set_setting(TELEGRAM_OFFSET_KEY, &(update_id + 1).to_string())?;
        }
    }
}

async fn matrix_session(live: &Live) -> CommsResult<()> {
    let client = MatrixClient::from_config(&live.engine.config)?;
    let me = client.whoami().await?;
    let own_id = me
        .get("user_id")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    live.state(ListenerState::Connected);
    let store = &live.engine.store;
    if !own_id.is_empty() {
        let key = crate::store::chats::self_id_key(AdapterKind::Matrix);
        store.set_setting(&key, &own_id)?;
    }
    let mut since = store
        .get_setting(MATRIX_SYNC_TOKEN_KEY)?
        .filter(|s| !s.is_empty());
    loop {
        let batch = client
            .sync_once(since.as_deref(), MATRIX_POLL_MS, &own_id)
            .await?;
        for (room_id, name) in &batch.room_names {
            let _ = store.upsert_chat(AdapterKind::Matrix, room_id, name, "Matrix", 0);
        }
        for ev in &batch.events {
            match ev {
                MatrixSyncEvent::Message(m) => {
                    let _ = handle_message(live.ctx(), m, false).await;
                    live.event();
                }
                MatrixSyncEvent::Reaction(r) => {
                    let _ = handle_reaction(live.ctx(), r, false).await;
                    live.event();
                }
            }
        }
        if !batch.next_batch.is_empty() {
            store.set_setting(MATRIX_SYNC_TOKEN_KEY, &batch.next_batch)?;
            since = Some(batch.next_batch);
        }
    }
}

/// Fire due scheduled jobs for as long as the app runs.
pub async fn run_scheduler(engine: Arc<CommsEngine>, on_change: OnChange) {
    let mut tick = tokio::time::interval(SCHEDULER_TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let res = engine
            .dispatch_ops("schedule_run_due", &serde_json::json!({}))
            .await;
        if res["due_count"].as_u64().unwrap_or(0) > 0 {
            on_change();
        }
    }
}
