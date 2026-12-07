use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::error::CommsResult;
use crate::model::{
    AdapterKind, AllowlistRule, ApprovalRecord, AutomationRule, InboundEntry, NotifyHistoryEntry,
    NotifyRoute, NotifyThreadRecord, OutboxEntry, TelemetrySnapshot,
};
use crate::sanitize::{sanitize_inbound, truncate_chars};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS inbound (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    adapter TEXT NOT NULL,
    channel_id TEXT NOT NULL,
    author_id TEXT NOT NULL,
    author_name TEXT NOT NULL DEFAULT '',
    text TEXT NOT NULL,
    received_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_inbound_adapter_chan ON inbound(adapter, channel_id, id);

CREATE TABLE IF NOT EXISTS outbox (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    adapter TEXT NOT NULL,
    target_id TEXT NOT NULL,
    text TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    created_at TEXT NOT NULL,
    sent_at TEXT,
    error TEXT,
    thread_ts TEXT,
    parse_mode TEXT
);
CREATE INDEX IF NOT EXISTS idx_outbox_status ON outbox(status, id);

CREATE TABLE IF NOT EXISTS allowlist (
    adapter TEXT NOT NULL,
    target_id TEXT NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    enabled INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (adapter, target_id)
);

CREATE TABLE IF NOT EXISTS notify_routes (
    route_key TEXT PRIMARY KEY,
    adapter TEXT NOT NULL DEFAULT 'discord',
    channel_id TEXT NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS notify_threads (
    dedupe_key TEXT PRIMARY KEY,
    adapter TEXT NOT NULL DEFAULT 'discord',
    channel_id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    message_id TEXT NOT NULL,
    hit_count INTEGER NOT NULL DEFAULT 1,
    last_title TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS notify_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    topic TEXT NOT NULL DEFAULT '',
    repo TEXT NOT NULL DEFAULT '',
    severity TEXT NOT NULL DEFAULT 'info',
    title TEXT NOT NULL DEFAULT '',
    adapter TEXT NOT NULL DEFAULT 'discord',
    channel_id TEXT NOT NULL DEFAULT '',
    message_id TEXT NOT NULL DEFAULT '',
    thread_id TEXT NOT NULL DEFAULT '',
    dedupe_key TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS approvals (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    action TEXT NOT NULL,
    details TEXT NOT NULL DEFAULT '',
    adapter TEXT NOT NULL DEFAULT 'discord',
    channel_id TEXT NOT NULL DEFAULT '',
    message_id TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending',
    resolved_by TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    resolved_at TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS rules (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    adapter TEXT NOT NULL,
    trigger_kind TEXT NOT NULL,
    pattern TEXT NOT NULL,
    action TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS analytics_counters (
    key TEXT PRIMARY KEY,
    value REAL NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS analytics_hourly (
    hour_bucket TEXT PRIMARY KEY,
    messages INTEGER NOT NULL DEFAULT 0
);
"#;

pub struct CommsStore {
    path: PathBuf,
    conn: Mutex<Connection>,
}

impl CommsStore {
    pub fn open(path: &Path) -> CommsResult<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        configure_connection(&conn)?;
        Ok(Self {
            path: path.to_path_buf(),
            conn: Mutex::new(conn),
        })
    }

    pub fn open_in_memory() -> CommsResult<Self> {
        let conn = Connection::open_in_memory()?;
        configure_connection(&conn)?;
        Ok(Self {
            path: PathBuf::from(":memory:"),
            conn: Mutex::new(conn),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock_conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    // ---- Inbound ----

    pub fn store_inbound(
        &self,
        adapter: AdapterKind,
        channel_id: &str,
        author_id: &str,
        author_name: &str,
        raw_text: &str,
        retention_days: i64,
    ) -> CommsResult<InboundEntry> {
        let now = Utc::now();
        let expires = now + Duration::days(retention_days.clamp(1, 365));
        let sanitized = sanitize_inbound(raw_text, 4000);
        let received_at = now.to_rfc3339();
        let expires_at = expires.to_rfc3339();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO inbound(adapter, channel_id, author_id, author_name, text, received_at, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                adapter.as_str(),
                channel_id,
                author_id,
                author_name,
                sanitized,
                received_at,
                expires_at
            ],
        )?;
        let id = conn.last_insert_rowid();
        let hour_bucket = now.format("%Y-%m-%dT%H").to_string();
        conn.execute(
            "INSERT INTO analytics_hourly(hour_bucket, messages) VALUES (?1, 1)
             ON CONFLICT(hour_bucket) DO UPDATE SET messages = messages + 1",
            params![hour_bucket],
        )?;
        Ok(InboundEntry {
            id,
            adapter,
            channel_id: channel_id.to_string(),
            author_id: author_id.to_string(),
            author_name: author_name.to_string(),
            text: sanitized,
            received_at,
            expires_at,
        })
    }

    pub fn list_inbound(
        &self,
        adapter: Option<AdapterKind>,
        channel_id: Option<&str>,
        limit: usize,
    ) -> CommsResult<Vec<InboundEntry>> {
        let conn = self.lock_conn();
        let lim = i64::try_from(limit.clamp(1, 200)).unwrap_or(50);
        let mut stmt = conn.prepare(
            "SELECT id, adapter, channel_id, author_id, author_name, text, received_at, expires_at
             FROM inbound
             WHERE (?1 IS NULL OR adapter = ?1)
               AND (?2 IS NULL OR channel_id = ?2)
             ORDER BY id DESC LIMIT ?3",
        )?;
        let rows = stmt.query_map(
            params![adapter.map(AdapterKind::as_str), channel_id, lim],
            |r| {
                let adapter_s: String = r.get(1)?;
                Ok(InboundEntry {
                    id: r.get(0)?,
                    adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
                    channel_id: r.get(2)?,
                    author_id: r.get(3)?,
                    author_name: r.get(4)?,
                    text: r.get(5)?,
                    received_at: r.get(6)?,
                    expires_at: r.get(7)?,
                })
            },
        )?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn prune_expired_inbound(&self) -> CommsResult<usize> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn();
        let deleted = conn.execute("DELETE FROM inbound WHERE expires_at <= ?1", params![now])?;
        Ok(deleted)
    }

    // ---- Outbox ----

    pub fn enqueue_outbox(
        &self,
        adapter: AdapterKind,
        target_id: &str,
        text: &str,
        thread_ts: Option<&str>,
        parse_mode: Option<&str>,
    ) -> CommsResult<OutboxEntry> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO outbox(adapter, target_id, text, status, created_at, thread_ts, parse_mode)
             VALUES (?1, ?2, ?3, 'pending', ?4, ?5, ?6)",
            params![adapter.as_str(), target_id, text, now, thread_ts, parse_mode],
        )?;
        Ok(OutboxEntry {
            id: conn.last_insert_rowid(),
            adapter,
            target_id: target_id.to_string(),
            text: text.to_string(),
            status: "pending".to_string(),
            created_at: now,
            sent_at: None,
            error: None,
            thread_ts: thread_ts.map(str::to_string),
            parse_mode: parse_mode.map(str::to_string),
        })
    }

    pub fn mark_outbox_sent(&self, outbox_id: i64) -> CommsResult<bool> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn();
        let changed = conn.execute(
            "UPDATE outbox SET status = 'sent', sent_at = ?1, error = NULL WHERE id = ?2",
            params![now, outbox_id],
        )?;
        Ok(changed > 0)
    }

    pub fn mark_outbox_failed(&self, outbox_id: i64, reason: &str) -> CommsResult<bool> {
        let now = Utc::now().to_rfc3339();
        let clipped = truncate_chars(reason, 500);
        let conn = self.lock_conn();
        let changed = conn.execute(
            "UPDATE outbox SET status = 'failed', sent_at = ?1, error = ?2 WHERE id = ?3",
            params![now, clipped, outbox_id],
        )?;
        Ok(changed > 0)
    }

    pub fn list_outbox(&self, status: Option<&str>, limit: usize) -> CommsResult<Vec<OutboxEntry>> {
        let conn = self.lock_conn();
        let lim = i64::try_from(limit.clamp(1, 200)).unwrap_or(50);
        let mut stmt = conn.prepare(
            "SELECT id, adapter, target_id, text, status, created_at, sent_at, error, thread_ts, parse_mode
             FROM outbox
             WHERE (?1 IS NULL OR status = ?1)
             ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![status, lim], |r| {
            let adapter_s: String = r.get(1)?;
            Ok(OutboxEntry {
                id: r.get(0)?,
                adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
                target_id: r.get(2)?,
                text: r.get(3)?,
                status: r.get(4)?,
                created_at: r.get(5)?,
                sent_at: r.get(6)?,
                error: r.get(7)?,
                thread_ts: r.get(8)?,
                parse_mode: r.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    // ---- Allowlist ----

    pub fn upsert_allowlist(
        &self,
        adapter: AdapterKind,
        target_id: &str,
        label: &str,
        enabled: bool,
    ) -> CommsResult<AllowlistRule> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO allowlist(adapter, target_id, label, enabled, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(adapter, target_id) DO UPDATE SET
               label = excluded.label,
               enabled = excluded.enabled,
               updated_at = excluded.updated_at",
            params![adapter.as_str(), target_id, label, i64::from(enabled), now],
        )?;
        Ok(AllowlistRule {
            adapter,
            target_id: target_id.to_string(),
            label: label.to_string(),
            enabled,
            updated_at: now,
        })
    }

    pub fn remove_allowlist(&self, adapter: AdapterKind, target_id: &str) -> CommsResult<bool> {
        let conn = self.lock_conn();
        let changed = conn.execute(
            "DELETE FROM allowlist WHERE adapter = ?1 AND target_id = ?2",
            params![adapter.as_str(), target_id],
        )?;
        Ok(changed > 0)
    }

    pub fn list_allowlist(&self, adapter: Option<AdapterKind>) -> CommsResult<Vec<AllowlistRule>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT adapter, target_id, label, enabled, updated_at
             FROM allowlist
             WHERE (?1 IS NULL OR adapter = ?1)
             ORDER BY adapter, target_id",
        )?;
        let rows = stmt.query_map(params![adapter.map(AdapterKind::as_str)], |r| {
            let adapter_s: String = r.get(0)?;
            let enabled_i: i64 = r.get(3)?;
            Ok(AllowlistRule {
                adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
                target_id: r.get(1)?,
                label: r.get(2)?,
                enabled: enabled_i != 0,
                updated_at: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    /// If an adapter has at least one allowlist entry, the target must match an enabled rule
    /// (or wildcard `*`). If an adapter has zero allowlist entries, all targets are allowed.
    pub fn is_target_allowed(&self, adapter: AdapterKind, target_id: &str) -> CommsResult<bool> {
        let conn = self.lock_conn();
        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM allowlist WHERE adapter = ?1",
            params![adapter.as_str()],
            |r| r.get(0),
        )?;
        if total == 0 {
            return Ok(true);
        }
        let matched: i64 = conn.query_row(
            "SELECT COUNT(*) FROM allowlist
             WHERE adapter = ?1 AND enabled = 1 AND (target_id = ?2 OR target_id = '*')",
            params![adapter.as_str(), target_id],
            |r| r.get(0),
        )?;
        Ok(matched > 0)
    }

    // ---- Notify Routes, Threads & History ----

    pub fn upsert_notify_route(
        &self,
        route_key: &str,
        adapter: AdapterKind,
        channel_id: &str,
        label: &str,
    ) -> CommsResult<NotifyRoute> {
        let key = route_key.trim().to_ascii_lowercase();
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO notify_routes(route_key, adapter, channel_id, label, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(route_key) DO UPDATE SET
               adapter = excluded.adapter,
               channel_id = excluded.channel_id,
               label = excluded.label,
               updated_at = excluded.updated_at",
            params![key, adapter.as_str(), channel_id, label, now],
        )?;
        Ok(NotifyRoute {
            route_key: key,
            adapter,
            channel_id: channel_id.to_string(),
            label: label.to_string(),
            updated_at: now,
        })
    }

    pub fn get_notify_route(&self, route_key: &str) -> CommsResult<Option<NotifyRoute>> {
        let key = route_key.trim().to_ascii_lowercase();
        let conn = self.lock_conn();
        let row = conn
            .query_row(
                "SELECT route_key, adapter, channel_id, label, updated_at
                 FROM notify_routes WHERE route_key = ?1",
                params![key],
                |r| {
                    let adapter_s: String = r.get(1)?;
                    Ok(NotifyRoute {
                        route_key: r.get(0)?,
                        adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
                        channel_id: r.get(2)?,
                        label: r.get(3)?,
                        updated_at: r.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_notify_routes(&self) -> CommsResult<Vec<NotifyRoute>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT route_key, adapter, channel_id, label, updated_at
             FROM notify_routes ORDER BY route_key",
        )?;
        let rows = stmt.query_map([], |r| {
            let adapter_s: String = r.get(1)?;
            Ok(NotifyRoute {
                route_key: r.get(0)?,
                adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
                channel_id: r.get(2)?,
                label: r.get(3)?,
                updated_at: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn get_notify_thread(&self, dedupe_key: &str) -> CommsResult<Option<NotifyThreadRecord>> {
        let conn = self.lock_conn();
        let row = conn
            .query_row(
                "SELECT dedupe_key, adapter, channel_id, thread_id, message_id, hit_count, last_title, updated_at
                 FROM notify_threads WHERE dedupe_key = ?1",
                params![dedupe_key],
                |r| {
                    let adapter_s: String = r.get(1)?;
                    Ok(NotifyThreadRecord {
                        dedupe_key: r.get(0)?,
                        adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
                        channel_id: r.get(2)?,
                        thread_id: r.get(3)?,
                        message_id: r.get(4)?,
                        hit_count: r.get(5)?,
                        last_title: r.get(6)?,
                        updated_at: r.get(7)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn upsert_notify_thread(
        &self,
        dedupe_key: &str,
        adapter: AdapterKind,
        channel_id: &str,
        thread_id: &str,
        message_id: &str,
        title: &str,
    ) -> CommsResult<NotifyThreadRecord> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO notify_threads(dedupe_key, adapter, channel_id, thread_id, message_id, hit_count, last_title, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7)
             ON CONFLICT(dedupe_key) DO UPDATE SET
               hit_count = hit_count + 1,
               last_title = excluded.last_title,
               updated_at = excluded.updated_at",
            params![dedupe_key, adapter.as_str(), channel_id, thread_id, message_id, title, now],
        )?;
        drop(conn);
        Ok(self
            .get_notify_thread(dedupe_key)?
            .unwrap_or(NotifyThreadRecord {
                dedupe_key: dedupe_key.to_string(),
                adapter,
                channel_id: channel_id.to_string(),
                thread_id: thread_id.to_string(),
                message_id: message_id.to_string(),
                hit_count: 1,
                last_title: title.to_string(),
                updated_at: now,
            }))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_notify_history(
        &self,
        topic: &str,
        repo: &str,
        severity: &str,
        title: &str,
        adapter: AdapterKind,
        channel_id: &str,
        message_id: &str,
        thread_id: &str,
        dedupe_key: &str,
    ) -> CommsResult<i64> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO notify_history(topic, repo, severity, title, adapter, channel_id, message_id, thread_id, dedupe_key, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                topic,
                repo,
                severity,
                title,
                adapter.as_str(),
                channel_id,
                message_id,
                thread_id,
                dedupe_key,
                now
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_notify_history(&self, limit: usize) -> CommsResult<Vec<NotifyHistoryEntry>> {
        let conn = self.lock_conn();
        let lim = i64::try_from(limit.clamp(1, 200)).unwrap_or(50);
        let mut stmt = conn.prepare(
            "SELECT id, topic, repo, severity, title, adapter, channel_id, message_id, thread_id, dedupe_key, created_at
             FROM notify_history ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![lim], |r| {
            let adapter_s: String = r.get(5)?;
            Ok(NotifyHistoryEntry {
                id: r.get(0)?,
                topic: r.get(1)?,
                repo: r.get(2)?,
                severity: r.get(3)?,
                title: r.get(4)?,
                adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
                channel_id: r.get(6)?,
                message_id: r.get(7)?,
                thread_id: r.get(8)?,
                dedupe_key: r.get(9)?,
                created_at: r.get(10)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    // ---- Remote Approvals ----

    pub fn create_approval(
        &self,
        title: &str,
        action: &str,
        details: &str,
        adapter: AdapterKind,
        channel_id: &str,
        message_id: &str,
    ) -> CommsResult<ApprovalRecord> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO approvals(id, title, action, details, adapter, channel_id, message_id, status, resolved_by, created_at, resolved_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', '', ?8, '')",
            params![id, title, action, details, adapter.as_str(), channel_id, message_id, now],
        )?;
        Ok(ApprovalRecord {
            id,
            title: title.to_string(),
            action: action.to_string(),
            details: details.to_string(),
            adapter,
            channel_id: channel_id.to_string(),
            message_id: message_id.to_string(),
            status: "pending".to_string(),
            resolved_by: String::new(),
            created_at: now,
            resolved_at: String::new(),
        })
    }

    pub fn resolve_approval(
        &self,
        id: &str,
        approved: bool,
        resolved_by: &str,
    ) -> CommsResult<Option<ApprovalRecord>> {
        let status = if approved { "approved" } else { "rejected" };
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn();
        let changed = conn.execute(
            "UPDATE approvals SET status = ?1, resolved_by = ?2, resolved_at = ?3 WHERE id = ?4",
            params![status, resolved_by, now, id],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        let rec = conn
            .query_row(
                "SELECT id, title, action, details, adapter, channel_id, message_id, status, resolved_by, created_at, resolved_at
                 FROM approvals WHERE id = ?1",
                params![id],
                row_to_approval,
            )
            .optional()?;
        Ok(rec)
    }

    pub fn list_approvals(&self, status: Option<&str>) -> CommsResult<Vec<ApprovalRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, title, action, details, adapter, channel_id, message_id, status, resolved_by, created_at, resolved_at
             FROM approvals
             WHERE (?1 IS NULL OR status = ?1)
             ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![status], row_to_approval)?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    // ---- Rules ----

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_rule(
        &self,
        id: Option<&str>,
        name: &str,
        adapter: AdapterKind,
        trigger_kind: &str,
        pattern: &str,
        action: &str,
        enabled: bool,
    ) -> CommsResult<AutomationRule> {
        let rule_id = id
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO rules(id, name, adapter, trigger_kind, pattern, action, enabled, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               adapter = excluded.adapter,
               trigger_kind = excluded.trigger_kind,
               pattern = excluded.pattern,
               action = excluded.action,
               enabled = excluded.enabled,
               updated_at = excluded.updated_at",
            params![
                rule_id,
                name,
                adapter.as_str(),
                trigger_kind,
                pattern,
                action,
                i64::from(enabled),
                now
            ],
        )?;
        Ok(AutomationRule {
            id: rule_id,
            name: name.to_string(),
            adapter,
            trigger_kind: trigger_kind.to_string(),
            pattern: pattern.to_string(),
            action: action.to_string(),
            enabled,
            updated_at: now,
        })
    }

    pub fn list_rules(&self) -> CommsResult<Vec<AutomationRule>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, adapter, trigger_kind, pattern, action, enabled, updated_at
             FROM rules ORDER BY name",
        )?;
        let rows = stmt.query_map([], |r| {
            let adapter_s: String = r.get(2)?;
            let enabled_i: i64 = r.get(6)?;
            Ok(AutomationRule {
                id: r.get(0)?,
                name: r.get(1)?,
                adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
                trigger_kind: r.get(3)?,
                pattern: r.get(4)?,
                action: r.get(5)?,
                enabled: enabled_i != 0,
                updated_at: r.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    // ---- Telemetry ----

    pub fn increment_counter(&self, key: &str, delta: f64) -> CommsResult<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO analytics_counters(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = value + excluded.value",
            params![key, delta],
        )?;
        Ok(())
    }

    pub fn load_telemetry(&self) -> CommsResult<TelemetrySnapshot> {
        let conn = self.lock_conn();
        let mut counters = BTreeMap::new();
        {
            let mut stmt = conn.prepare("SELECT key, value FROM analytics_counters")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))?;
            for item in rows {
                let (k, v) = item?;
                counters.insert(k, v);
            }
        }
        let mut hourly = BTreeMap::new();
        {
            let mut stmt = conn.prepare("SELECT hour_bucket, messages FROM analytics_hourly")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
            for item in rows {
                let (k, v) = item?;
                hourly.insert(k, v);
            }
        }
        Ok(TelemetrySnapshot { counters, hourly })
    }
}

fn configure_connection(conn: &Connection) -> CommsResult<()> {
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         PRAGMA busy_timeout=5000;",
    )?;
    conn.execute_batch(SCHEMA)?;
    Ok(())
}

fn row_to_approval(r: &rusqlite::Row<'_>) -> rusqlite::Result<ApprovalRecord> {
    let adapter_s: String = r.get(4)?;
    Ok(ApprovalRecord {
        id: r.get(0)?,
        title: r.get(1)?,
        action: r.get(2)?,
        details: r.get(3)?,
        adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
        channel_id: r.get(5)?,
        message_id: r.get(6)?,
        status: r.get(7)?,
        resolved_by: r.get(8)?,
        created_at: r.get(9)?,
        resolved_at: r.get(10)?,
    })
}
