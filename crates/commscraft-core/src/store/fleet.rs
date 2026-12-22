use std::collections::BTreeMap;

use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

use crate::error::CommsResult;
use crate::model::{
    AdapterKind, ApprovalRecord, AutomationRule, NotifyHistoryEntry, NotifyRoute,
    NotifyThreadRecord, TelemetrySnapshot,
};

use super::CommsStore;

impl CommsStore {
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

    /// Decide an open approval. `None` when there is none, or when it was already decided.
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
            "UPDATE approvals SET status = ?1, resolved_by = ?2, resolved_at = ?3
             WHERE id = ?4 AND status = 'pending'",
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
