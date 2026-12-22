//! Store support for the live listeners: who the owner is, small persistent settings
//! (such as the Telegram update offset), message lookup by platform id, and atomic job claims.

use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::{CommsError, CommsResult};
use crate::model::AdapterKind;

use super::{CommsStore, ScheduledJob};

pub(super) const LIVE_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS owners (
    adapter TEXT NOT NULL,
    user_id TEXT NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL,
    PRIMARY KEY (adapter, user_id)
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

/// A chat account that belongs to the person running CommsCraft. Only owners may run
/// `!` commands, resolve approvals or trigger reaction workflows from a chat platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerRecord {
    pub adapter: AdapterKind,
    pub user_id: String,
    pub label: String,
    pub updated_at: String,
}

/// Add `inbound.message_id` to databases created before v0.11 and index it.
pub(super) fn migrate_inbound_message_id(conn: &Connection) -> CommsResult<()> {
    let present: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info('inbound') WHERE name = 'message_id'",
        [],
        |r| r.get(0),
    )?;
    if present == 0 {
        conn.execute_batch("ALTER TABLE inbound ADD COLUMN message_id TEXT NOT NULL DEFAULT '';")?;
    }
    conn.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_inbound_platform_msg
         ON inbound(adapter, channel_id, message_id) WHERE message_id <> '';",
    )?;
    Ok(())
}

impl CommsStore {
    pub fn upsert_owner(
        &self,
        adapter: AdapterKind,
        user_id: &str,
        label: &str,
    ) -> CommsResult<OwnerRecord> {
        let id = user_id.trim();
        if id.is_empty() {
            return Err(CommsError::InvalidInput(
                "owner user_id must not be empty".to_string(),
            ));
        }
        let now = Utc::now().to_rfc3339();
        self.lock_conn().execute(
            "INSERT INTO owners(adapter, user_id, label, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(adapter, user_id) DO UPDATE SET
               label = excluded.label, updated_at = excluded.updated_at",
            params![adapter.as_str(), id, label, now],
        )?;
        Ok(OwnerRecord {
            adapter,
            user_id: id.to_string(),
            label: label.to_string(),
            updated_at: now,
        })
    }

    pub fn remove_owner(&self, adapter: AdapterKind, user_id: &str) -> CommsResult<bool> {
        let n = self.lock_conn().execute(
            "DELETE FROM owners WHERE adapter = ?1 AND user_id = ?2",
            params![adapter.as_str(), user_id.trim()],
        )?;
        Ok(n > 0)
    }

    pub fn list_owners(&self) -> CommsResult<Vec<OwnerRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT adapter, user_id, label, updated_at FROM owners ORDER BY adapter, user_id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (adapter, user_id, label, updated_at) = row?;
            // An unknown adapter name must never fall back to a real one here: that would
            // hand owner rights to a stranger who happens to share the id.
            if let Ok(adapter) = adapter.parse() {
                out.push(OwnerRecord {
                    adapter,
                    user_id,
                    label,
                    updated_at,
                });
            }
        }
        Ok(out)
    }

    pub fn has_owner(&self, adapter: AdapterKind, user_id: &str) -> CommsResult<bool> {
        let n: i64 = self.lock_conn().query_row(
            "SELECT COUNT(*) FROM owners WHERE adapter = ?1 AND user_id = ?2",
            params![adapter.as_str(), user_id.trim()],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    pub fn get_setting(&self, key: &str) -> CommsResult<Option<String>> {
        Ok(self
            .lock_conn()
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> CommsResult<()> {
        self.lock_conn().execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Text of a stored inbound message, looked up by its platform message id.
    pub fn find_inbound_text(
        &self,
        adapter: AdapterKind,
        channel_id: &str,
        message_id: &str,
    ) -> CommsResult<Option<String>> {
        if message_id.is_empty() {
            return Ok(None);
        }
        Ok(self
            .lock_conn()
            .query_row(
                "SELECT text FROM inbound
                 WHERE adapter = ?1 AND channel_id = ?2 AND message_id = ?3",
                params![adapter.as_str(), channel_id, message_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Atomically take a due job before running it. Returns `false` when another CommsCraft
    /// process already took this run, so a scheduled message is never sent twice.
    pub fn claim_scheduled_job(&self, job: &ScheduledJob) -> CommsResult<bool> {
        let now = Utc::now();
        let next = (now + Duration::minutes(job.interval_minutes.clamp(1, 43_200))).to_rfc3339();
        let n = self.lock_conn().execute(
            "UPDATE scheduled_jobs SET last_run_at = ?1, next_run_at = ?2, updated_at = ?1
             WHERE id = ?3 AND next_run_at = ?4 AND enabled = 1",
            params![now.to_rfc3339(), next, job.id, job.next_run_at],
        )?;
        Ok(n > 0)
    }
}

/// Normalize a user-supplied RFC 3339 time to UTC. Due jobs are found by comparing these
/// strings, so a `+01:00` value stored as typed would fire at the wrong time.
pub fn normalize_utc(raw: &str) -> CommsResult<String> {
    DateTime::parse_from_rfc3339(raw.trim())
        .map(|t| t.with_timezone(&Utc).to_rfc3339())
        .map_err(|e| CommsError::InvalidInput(format!("'{raw}' is not an RFC 3339 time: {e}")))
}
