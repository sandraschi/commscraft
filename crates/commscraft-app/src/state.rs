use std::sync::{mpsc, Arc};

use commscraft_core::model::{
    AdapterHealth, AdapterKind, AllowlistRule, ApprovalRecord, AutomationRule, InboundEntry,
    NotifyHistoryEntry, NotifyRoute, OutboxEntry,
};
use commscraft_core::store::{ContactRecord, ScheduledJob, TemplateRecord};
use commscraft_core::CommsEngine;
use serde_json::{json, Value};

use crate::chat_dock::ChatDock;
use crate::help_center::HelpTab;
use crate::pages::directory::DirectoryUiState;
use crate::skins::SkinKind;
use crate::ui_prefs::UiPrefs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpDialog {
    HelpCenter,
    Shortcuts,
    Licenses,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Today,
    Outbox,
    Fleet,
    Bridge,
    AiBiz,
    Discord,
    Telegram,
    Slack,
    Social,
    Settings,
}

impl Page {
    pub const ALL: [Self; 10] = [
        Self::Today,
        Self::Outbox,
        Self::Fleet,
        Self::Bridge,
        Self::AiBiz,
        Self::Discord,
        Self::Telegram,
        Self::Slack,
        Self::Social,
        Self::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Today => "Today / Inbox",
            Self::Outbox => "Outbox & Allowlist",
            Self::Fleet => "Fleet Notify & DevCraft",
            Self::Bridge => "Bridge & Rules",
            Self::AiBiz => "AI & Craft-Biz",
            Self::Discord => "Discord",
            Self::Telegram => "Telegram",
            Self::Slack => "Slack",
            Self::Social => "Matrix & Social",
            Self::Settings => "Adapters & Settings",
        }
    }
}

pub struct AsyncReply {
    pub tag: String,
    pub payload: Value,
}

pub struct AppState {
    pub engine: Arc<CommsEngine>,
    pub runtime: Arc<tokio::runtime::Runtime>,
    pub tx: mpsc::Sender<AsyncReply>,
    pub rx: mpsc::Receiver<AsyncReply>,

    pub page: Page,
    pub skin: SkinKind,
    pub prefs: UiPrefs,
    pub show_sidebar: bool,
    pub help_dialog: Option<HelpDialog>,
    pub help_tab: HelpTab,
    pub palette_open: bool,
    pub palette_query: String,
    pub status_line: String,
    pub last_json: String,

    // Cached local snapshots
    pub adapters: Vec<AdapterHealth>,
    pub inbound: Vec<InboundEntry>,
    pub outbox: Vec<OutboxEntry>,
    pub allowlist: Vec<AllowlistRule>,
    pub routes: Vec<NotifyRoute>,
    pub notify_history: Vec<NotifyHistoryEntry>,
    pub approvals: Vec<ApprovalRecord>,
    pub rules: Vec<AutomationRule>,
    pub scheduled_jobs: Vec<ScheduledJob>,
    pub contacts: Vec<ContactRecord>,
    pub templates: Vec<TemplateRecord>,
    pub hourly_telemetry: Vec<(String, i64)>,
    pub watcher_handle: Option<tokio::task::JoinHandle<()>>,
    pub slack_watcher_handle: Option<tokio::task::JoinHandle<()>>,
    pub sched_name: String,
    pub sched_target: String,
    pub sched_payload: String,
    pub sched_interval: String,

    // Today / Inbox form
    pub inbox_filter_adapter: Option<AdapterKind>,
    pub inbox_search: String,
    pub quick_reply_adapter: AdapterKind,
    pub quick_reply_target: String,
    pub quick_reply_text: String,

    // Allowlist form
    pub allow_adapter: AdapterKind,
    pub allow_target: String,
    pub allow_label: String,

    // Fleet Notify & DevCraft form
    pub notify_title: String,
    pub notify_body: String,
    pub notify_severity: String,
    pub notify_topic: String,
    pub notify_repo: String,
    pub notify_dedupe: String,
    pub notify_channel: String,
    pub route_key: String,
    pub route_channel: String,
    pub route_label: String,
    pub approval_title: String,
    pub approval_action: String,
    pub distill_channel: String,
    pub distill_title: String,

    // Bridge & Rules form
    pub mobile_cmd: String,
    pub rule_name: String,
    pub rule_trigger: String,
    pub rule_pattern: String,
    pub rule_action: String,

    // Discord studio form
    pub discord_guild_id: String,
    pub discord_channel_id: String,
    pub discord_draft: String,
    pub discord_forum_title: String,
    pub discord_mod_user_id: String,
    pub discord_messages: Vec<Value>,

    // Telegram & Slack forms
    pub tg_chat_id: String,
    pub tg_text: String,
    pub slack_channel_id: String,
    pub slack_text: String,

    // Matrix & Social forms
    pub matrix_room_id: String,
    pub matrix_text: String,
    pub bsky_actor: String,
    pub bsky_text: String,
    pub masto_visibility: String,
    pub masto_text: String,
    pub bridge_adapter: AdapterKind,
    pub bridge_target: String,
    pub bridge_text: String,

    // AI Workflows & Craft-Biz forms + Chat Dock
    pub chat: ChatDock,
    pub ai_reply_context: String,
    pub ai_reply_instruction: String,
    pub ai_reply_tone: String,
    pub biz_event_kind: String,
    pub biz_entity_id: String,
    pub biz_title: String,
    pub biz_summary: String,
    pub dir: DirectoryUiState,
}

impl AppState {
    pub fn new(engine: Arc<CommsEngine>, runtime: Arc<tokio::runtime::Runtime>) -> Self {
        let (tx, rx) = mpsc::channel();
        let prefs = UiPrefs::load();
        let skin = prefs.skin_kind();
        let chat = ChatDock::new(
            engine.config.ollama_base_url.clone(),
            engine.config.ollama_model.clone(),
        );
        let guild_default = engine.config.discord_guild_id.clone().unwrap_or_default();
        let ch_default = engine
            .config
            .discord_notify_channel_id
            .clone()
            .unwrap_or_default();
        let mut s = Self {
            engine,
            runtime,
            tx,
            rx,
            page: Page::Today,
            skin,
            prefs,
            show_sidebar: true,
            help_dialog: None,
            help_tab: HelpTab::GetStarted,
            palette_open: false,
            palette_query: String::new(),
            status_line: "Ready (in-process L1 engine, zero localhost ports)".to_string(),
            last_json: String::new(),
            adapters: Vec::new(),
            inbound: Vec::new(),
            outbox: Vec::new(),
            allowlist: Vec::new(),
            routes: Vec::new(),
            notify_history: Vec::new(),
            approvals: Vec::new(),
            rules: Vec::new(),
            scheduled_jobs: Vec::new(),
            contacts: Vec::new(),
            templates: Vec::new(),
            hourly_telemetry: Vec::new(),
            watcher_handle: None,
            slack_watcher_handle: None,
            sched_name: String::new(),
            sched_target: ch_default.clone(),
            sched_payload: String::new(),
            sched_interval: "60".to_string(),
            inbox_filter_adapter: None,
            inbox_search: String::new(),
            quick_reply_adapter: AdapterKind::Discord,
            quick_reply_target: ch_default.clone(),
            quick_reply_text: String::new(),
            allow_adapter: AdapterKind::Discord,
            allow_target: String::new(),
            allow_label: String::new(),
            notify_title: String::new(),
            notify_body: String::new(),
            notify_severity: "info".to_string(),
            notify_topic: "general".to_string(),
            notify_repo: String::new(),
            notify_dedupe: String::new(),
            notify_channel: ch_default.clone(),
            route_key: "topic:general".to_string(),
            route_channel: ch_default.clone(),
            route_label: String::new(),
            approval_title: String::new(),
            approval_action: String::new(),
            distill_channel: ch_default.clone(),
            distill_title: String::new(),
            mobile_cmd: "!status".to_string(),
            rule_name: String::new(),
            rule_trigger: "reaction".to_string(),
            rule_pattern: "brain".to_string(),
            rule_action: "memops_distill".to_string(),
            discord_guild_id: guild_default,
            discord_channel_id: ch_default,
            discord_draft: String::new(),
            discord_forum_title: String::new(),
            discord_mod_user_id: String::new(),
            discord_messages: Vec::new(),
            tg_chat_id: String::new(),
            tg_text: String::new(),
            slack_channel_id: String::new(),
            slack_text: String::new(),
            matrix_room_id: String::new(),
            matrix_text: String::new(),
            bsky_actor: "me".to_string(),
            bsky_text: String::new(),
            masto_visibility: "public".to_string(),
            masto_text: String::new(),
            bridge_adapter: AdapterKind::Signal,
            bridge_target: String::new(),
            bridge_text: String::new(),
            chat,
            ai_reply_context: String::new(),
            ai_reply_instruction: String::new(),
            ai_reply_tone: "concise".to_string(),
            biz_event_kind: "invoice_overdue".to_string(),
            biz_entity_id: String::new(),
            biz_title: String::new(),
            biz_summary: String::new(),
            dir: DirectoryUiState::default(),
        };
        s.refresh_local();
        s
    }

    pub fn refresh_local(&mut self) {
        self.adapters = commscraft_core::adapters::list_adapter_health(&self.engine.config);
        self.inbound = self
            .engine
            .store
            .list_inbound(self.inbox_filter_adapter, None, 100)
            .unwrap_or_default();
        self.outbox = self.engine.store.list_outbox(None, 100).unwrap_or_default();
        self.allowlist = self.engine.store.list_allowlist(None).unwrap_or_default();
        self.routes = self.engine.store.list_notify_routes().unwrap_or_default();
        self.notify_history = self
            .engine
            .store
            .list_notify_history(50)
            .unwrap_or_default();
        self.approvals = self.engine.store.list_approvals(None).unwrap_or_default();
        self.rules = self.engine.store.list_rules().unwrap_or_default();
        self.scheduled_jobs = self.engine.store.list_scheduled_jobs().unwrap_or_default();
        self.contacts = self.engine.store.list_contacts(None).unwrap_or_default();
        self.templates = self.engine.store.list_templates().unwrap_or_default();
        self.hourly_telemetry = self
            .engine
            .store
            .load_telemetry()
            .map(|t| t.hourly.into_iter().collect())
            .unwrap_or_default();
    }

    pub fn save_prefs(&mut self, zoom: f32) {
        self.prefs.set_skin_kind(self.skin);
        self.prefs.zoom_factor = zoom.clamp(0.6, 2.5);
        self.prefs.save();
    }

    pub fn open_help_tab(&mut self, tab: HelpTab) {
        self.help_tab = tab;
        self.help_dialog = Some(HelpDialog::HelpCenter);
    }

    pub fn toggle_gateway_watcher(&mut self) {
        if let Some(handle) = self.watcher_handle.take() {
            handle.abort();
            self.status_line = "Discord Gateway watcher stopped.".to_string();
            return;
        }
        let Some(token) = self.engine.config.discord_token.clone() else {
            self.status_line =
                "[ERR] DISCORD_BOT_TOKEN not configured for live watcher".to_string();
            return;
        };
        let engine = Arc::clone(&self.engine);
        let handle = self.runtime.spawn(async move {
            let (tx, mut rx) = tokio::sync::mpsc::channel(64);
            let ws_task = tokio::spawn(async move {
                let _ = commscraft_core::adapters::discord_ws::run_gateway_with_reconnect(
                    commscraft_core::adapters::discord_ws::DISCORD_GATEWAY_URL,
                    &token,
                    commscraft_core::adapters::discord_ws::DEFAULT_GATEWAY_INTENTS,
                    tx,
                    5,
                )
                .await;
            });
            while let Some(ev) = rx.recv().await {
                let _ = commscraft_core::watcher::process_gateway_event(
                    &engine.store,
                    &engine.config,
                    &ev,
                    false,
                )
                .await;
            }
            ws_task.abort();
        });
        self.watcher_handle = Some(handle);
        self.status_line = "Discord Gateway watcher running in background.".to_string();
    }

    pub fn toggle_slack_watcher(&mut self) {
        if let Some(handle) = self.slack_watcher_handle.take() {
            handle.abort();
            self.status_line = "Slack Socket Mode watcher stopped.".to_string();
            return;
        }
        let Some(app_token) = self.engine.config.slack_app_token.clone() else {
            self.status_line = "[ERR] SLACK_APP_TOKEN not configured for Socket Mode".to_string();
            return;
        };
        let api_base = self.engine.config.slack_api_base.clone();
        let engine = Arc::clone(&self.engine);
        let handle = self.runtime.spawn(async move {
            let Ok(ws_url) =
                commscraft_core::adapters::slack_ws::open_socket_mode_url(&api_base, &app_token)
                    .await
            else {
                return;
            };
            let (tx, mut rx) = tokio::sync::mpsc::channel(64);
            let ws_task = tokio::spawn(async move {
                let _ = commscraft_core::adapters::slack_ws::run_slack_socket_session(&ws_url, tx)
                    .await;
            });
            while let Some(ev) = rx.recv().await {
                let _ = commscraft_core::watcher::process_slack_socket_event(
                    &engine.store,
                    &engine.config,
                    &ev,
                    false,
                )
                .await;
            }
            ws_task.abort();
        });
        self.slack_watcher_handle = Some(handle);
        self.status_line = "Slack Socket Mode watcher running in background.".to_string();
    }

    pub fn spawn_ops(&mut self, tag: impl Into<String>, op: impl Into<String>, params: Value) {
        let engine = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let tag_s = tag.into();
        let op_s = op.into();
        self.status_line = format!("Running {tag_s}...");
        self.runtime.spawn(async move {
            let payload = engine.dispatch_ops(&op_s, &params).await;
            let _ = tx.send(AsyncReply {
                tag: tag_s,
                payload,
            });
        });
    }

    pub fn spawn_discord(&mut self, tag: impl Into<String>, op: impl Into<String>, params: Value) {
        let engine = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let tag_s = tag.into();
        let op_s = op.into();
        self.status_line = format!("Running discord:{tag_s}...");
        self.runtime.spawn(async move {
            let payload = engine.dispatch_discord(&op_s, &params).await;
            let _ = tx.send(AsyncReply {
                tag: tag_s,
                payload,
            });
        });
    }

    pub fn trigger_digest(&mut self, dry_run: bool) {
        let ch = self.notify_channel.clone();
        self.spawn_ops(
            "devcraft_digest",
            "devcraft_digest",
            json!({ "channel_id": ch, "dry_run": dry_run }),
        );
    }

    pub fn poll_replies(&mut self) {
        let mut needs_refresh = false;
        while let Ok(reply) = self.rx.try_recv() {
            let ok = reply
                .payload
                .get("success")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if reply.tag == "discord_messages" && ok {
                if let Some(arr) = reply.payload.get("messages").and_then(Value::as_array) {
                    self.discord_messages = arr.clone();
                }
            }
            self.status_line = if ok {
                format!("[OK] {}", reply.tag)
            } else {
                let err = reply
                    .payload
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("operation failed");
                format!("[ERR] {}: {err}", reply.tag)
            };
            self.last_json = serde_json::to_string_pretty(&reply.payload).unwrap_or_default();
            needs_refresh = true;
        }
        if needs_refresh {
            self.refresh_local();
        }
    }
}
