use chrono::{Duration, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::CommsResult;
use crate::model::AdapterKind;

use super::CommsStore;

pub(super) const SCHEDULE_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS scheduled_jobs (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'message',
    adapter TEXT NOT NULL DEFAULT 'discord',
    target_id TEXT NOT NULL DEFAULT '',
    payload TEXT NOT NULL DEFAULT '',
    interval_minutes INTEGER NOT NULL DEFAULT 60,
    next_run_at TEXT NOT NULL,
    last_run_at TEXT NOT NULL DEFAULT '',
    enabled INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sched_due ON scheduled_jobs(enabled, next_run_at);
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledJob {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub adapter: AdapterKind,
    pub target_id: String,
    pub payload: String,
    pub interval_minutes: i64,
    pub next_run_at: String,
    pub last_run_at: String,
    pub enabled: bool,
    pub updated_at: String,
}

impl CommsStore {
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_scheduled_job(
        &self,
        id: Option<&str>,
        name: &str,
        kind: &str,
        adapter: AdapterKind,
        target_id: &str,
        payload: &str,
        interval_minutes: i64,
        next_run_at: Option<&str>,
        enabled: bool,
    ) -> CommsResult<ScheduledJob> {
        let job_id = id
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let now = Utc::now();
        let interval = interval_minutes.clamp(1, 43_200);
        let next_run = next_run_at
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| (now + Duration::minutes(interval)).to_rfc3339());
        let updated_at = now.to_rfc3339();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO scheduled_jobs(id, name, kind, adapter, target_id, payload, interval_minutes, next_run_at, last_run_at, enabled, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, '', ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               kind = excluded.kind,
               adapter = excluded.adapter,
               target_id = excluded.target_id,
               payload = excluded.payload,
               interval_minutes = excluded.interval_minutes,
               next_run_at = excluded.next_run_at,
               enabled = excluded.enabled,
               updated_at = excluded.updated_at",
            params![
                job_id,
                name,
                kind,
                adapter.as_str(),
                target_id,
                payload,
                interval,
                next_run,
                i64::from(enabled),
                updated_at
            ],
        )?;
        Ok(ScheduledJob {
            id: job_id,
            name: name.to_string(),
            kind: kind.to_string(),
            adapter,
            target_id: target_id.to_string(),
            payload: payload.to_string(),
            interval_minutes: interval,
            next_run_at: next_run,
            last_run_at: String::new(),
            enabled,
            updated_at,
        })
    }

    pub fn list_scheduled_jobs(&self) -> CommsResult<Vec<ScheduledJob>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, kind, adapter, target_id, payload, interval_minutes, next_run_at, last_run_at, enabled, updated_at
             FROM scheduled_jobs ORDER BY next_run_at ASC",
        )?;
        let rows = stmt.query_map([], row_to_job)?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn due_scheduled_jobs(&self) -> CommsResult<Vec<ScheduledJob>> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, kind, adapter, target_id, payload, interval_minutes, next_run_at, last_run_at, enabled, updated_at
             FROM scheduled_jobs
             WHERE enabled = 1 AND next_run_at <= ?1
             ORDER BY next_run_at ASC",
        )?;
        let rows = stmt.query_map(params![now], row_to_job)?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn mark_scheduled_job_ran(&self, id: &str, interval_minutes: i64) -> CommsResult<bool> {
        let now = Utc::now();
        let next = (now + Duration::minutes(interval_minutes.clamp(1, 43_200))).to_rfc3339();
        let now_s = now.to_rfc3339();
        let conn = self.lock_conn();
        let changed = conn.execute(
            "UPDATE scheduled_jobs SET last_run_at = ?1, next_run_at = ?2, updated_at = ?1 WHERE id = ?3",
            params![now_s, next, id],
        )?;
        Ok(changed > 0)
    }

    pub fn delete_scheduled_job(&self, id: &str) -> CommsResult<bool> {
        let conn = self.lock_conn();
        let changed = conn.execute("DELETE FROM scheduled_jobs WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }
}

fn row_to_job(r: &rusqlite::Row<'_>) -> rusqlite::Result<ScheduledJob> {
    let adapter_s: String = r.get(3)?;
    let enabled_i: i64 = r.get(9)?;
    Ok(ScheduledJob {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: r.get(2)?,
        adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
        target_id: r.get(4)?,
        payload: r.get(5)?,
        interval_minutes: r.get(6)?,
        next_run_at: r.get(7)?,
        last_run_at: r.get(8)?,
        enabled: enabled_i != 0,
        updated_at: r.get(10)?,
    })
}
