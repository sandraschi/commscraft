use std::sync::{mpsc, Arc};

use commscraft_core::model::{
    AdapterHealth, AdapterKind, AllowlistRule, ApprovalRecord, AutomationRule, InboundEntry,
    NotifyHistoryEntry, NotifyRoute, OutboxEntry,
};
use commscraft_core::store::{ContactRecord, OwnerRecord, ScheduledJob, TemplateRecord};
use commscraft_core::{CommsConfig, CommsEngine, CommsResult};
use serde_json::{json, Value};

use crate::chat_dock::ChatDock;
use crate::help_center::HelpTab;
use crate::live::LiveHub;
use crate::pages::calls::Calls;
use crate::pages::chats::ChatsUi;
use crate::pages::directory::DirectoryUiState;
use crate::pages::needs::NeedsUi;
use crate::pages::setup::SetupUi;
use crate::skins::SkinState;
use crate::ui_prefs::UiPrefs;
use crate::welcome::Welcome;
use craft_biz_ui::i18n::{AppLocale, LocaleState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpDialog {
    HelpCenter,
    Shortcuts,
    Licenses,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Chats,
    Calls,
    Needs,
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
    pub const ALL: [Self; 13] = [
        Self::Chats,
        Self::Calls,
        Self::Needs,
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

    /// The name in the language in use; `label` is the English one, for ids and results.
    pub fn title(self) -> String {
        crate::i18n::text(self.label())
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Chats => "Chats",
            Self::Calls => "Calls",
            Self::Needs => "Needs me",
            Self::Today => "Overview",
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
    pub skin: SkinState,
    pub locale: LocaleState,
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
    pub owners: Vec<OwnerRecord>,
    pub live: LiveHub,
    pub calls: Calls,
    pub welcome: Welcome,
    pub owner_adapter: AdapterKind,
    pub owner_id: String,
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
    pub chats: ChatsUi,
    pub needs: NeedsUi,
    pub setup: SetupUi,
}

impl AppState {
    pub fn new(engine: Arc<CommsEngine>, runtime: Arc<tokio::runtime::Runtime>) -> Self {
        let (tx, rx) = mpsc::channel();
        let prefs = UiPrefs::load();
        let skin = if cfg!(test) {
            SkinState::default()
        } else {
            SkinState::load("commscraft")
        };
        let locale = if cfg!(test) {
            LocaleState::default()
        } else {
            LocaleState::load("commscraft")
        };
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
            page: Page::Chats,
            skin,
            locale,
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
            owners: Vec::new(),
            live: LiveHub::default(),
            calls: Calls::default(),
            welcome: Welcome::default(),
            owner_adapter: AdapterKind::Discord,
            owner_id: String::new(),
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
            chats: ChatsUi::default(),
            needs: NeedsUi::default(),
            setup: SetupUi::default(),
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
        self.refresh_chats();
        self.refresh_needs();
        self.owners = self.engine.store.list_owners().unwrap_or_default();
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
        self.skin.save();
        self.prefs.skin = format!("{:?}", self.skin.skin);
        self.prefs.zoom_factor = zoom.clamp(0.6, 2.5);
        self.prefs.save();
    }

    pub fn choose_language(&mut self, code: &str) {
        crate::i18n::set_active(code);
        if !code.is_empty() {
            self.locale.select(AppLocale::from_code(code));
            self.locale.save();
        }
        self.prefs.language = code.to_string();
        self.prefs.save();
    }

    pub fn open_help_tab(&mut self, tab: HelpTab) {
        self.help_tab = tab;
        self.help_dialog = Some(HelpDialog::HelpCenter);
    }

    /// Start the scheduler and, unless switched off, every configured listener.
    pub fn go_live(&mut self, ctx: egui::Context) {
        self.live.attach(ctx);
        self.live.start_scheduler(&self.engine, &self.runtime);
        if self.prefs.autostart_listeners {
            self.live.start_configured(&self.engine, &self.runtime);
        }
        if commscraft_core::chats::SYNCED_KINDS
            .iter()
            .any(|k| commscraft_core::chats::can_sync(&self.engine, *k))
        {
            self.sync_chats();
        }
    }

    /// Read the configuration again and reconnect, after a token or the model changed.
    pub fn reload_engine(&mut self) -> CommsResult<()> {
        self.engine = Arc::new(CommsEngine::open(CommsConfig::load())?);
        let config = &self.engine.config;
        self.chat.settings.model.clone_from(&config.ollama_model);
        if let Some(ctx) = self.live.repaint_handle() {
            self.live.shutdown();
            self.go_live(ctx);
        }
        self.refresh_local();
        Ok(())
    }

    pub fn spawn_ops(&mut self, tag: impl Into<String>, op: impl Into<String>, params: Value) {
        let engine = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let ctx = self.live.repaint_handle();
        let tag_s = tag.into();
        let op_s = op.into();
        self.status_line = format!("Running {tag_s}...");
        self.runtime.spawn(async move {
            let payload = engine.dispatch_ops(&op_s, &params).await;
            let _ = tx.send(AsyncReply {
                tag: tag_s,
                payload,
            });
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
    }

    pub fn spawn_discord(&mut self, tag: impl Into<String>, op: impl Into<String>, params: Value) {
        let engine = Arc::clone(&self.engine);
        let tx = self.tx.clone();
        let ctx = self.live.repaint_handle();
        let tag_s = tag.into();
        let op_s = op.into();
        self.status_line = format!("Running discord:{tag_s}...");
        self.runtime.spawn(async move {
            let payload = engine.dispatch_discord(&op_s, &params).await;
            let _ = tx.send(AsyncReply {
                tag: tag_s,
                payload,
            });
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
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

    pub fn poll_replies(&mut self, focused: bool) {
        use std::sync::atomic::Ordering::Relaxed;
        let flags = &self.live.flags;
        flags
            .enabled
            .store(self.prefs.desktop_notifications, Relaxed);
        let regained = !flags.focused.swap(focused, Relaxed) && focused;
        let mut needs_refresh = self.live.take_dirty();
        if needs_refresh || regained {
            self.on_live_messages(focused);
        }
        if focused {
            self.refresh_ci(false);
        }
        while let Ok(reply) = self.rx.try_recv() {
            if self.on_chat_reply(&reply)
                || self.on_needs_reply(&reply)
                || self.on_setup_reply(&reply)
            {
                self.status_line = "Ready".to_string();
                continue;
            }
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
