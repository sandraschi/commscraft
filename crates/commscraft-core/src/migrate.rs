use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::error::CommsResult;
use crate::model::AdapterKind;
use crate::store::CommsStore;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MigrationReport {
    pub dry_run: bool,
    pub discord_db: Option<String>,
    pub comms_db: Option<String>,
    pub routes_imported: usize,
    pub threads_imported: usize,
    pub approvals_imported: usize,
    pub inbound_imported: usize,
    pub outbox_imported: usize,
}

/// Locate legacy `discord-mcp` and `comms-mcp` SQLite databases (read-only). Nothing is guessed:
/// set `COMMSCRAFT_LEGACY_DISCORD_DB` and/or `COMMSCRAFT_LEGACY_COMMS_DB`, or pass paths
/// explicitly to the `migrate_legacy` operation.
pub fn default_legacy_paths() -> (Option<PathBuf>, Option<PathBuf>) {
    let from_env = |key: &str| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
    };
    (
        from_env("COMMSCRAFT_LEGACY_DISCORD_DB"),
        from_env("COMMSCRAFT_LEGACY_COMMS_DB"),
    )
}

/// Non-destructively import routes, dedupe threads, approvals, inbound, and outbox rows
/// from legacy `discord-mcp` and `comms-mcp` SQLite databases into `commscraft`.
pub fn migrate_legacy_dbs(
    target: &CommsStore,
    discord_db: Option<&Path>,
    comms_db: Option<&Path>,
    retention_days: i64,
    dry_run: bool,
) -> CommsResult<MigrationReport> {
    let mut report = MigrationReport {
        dry_run,
        discord_db: discord_db.map(|p| p.display().to_string()),
        comms_db: comms_db.map(|p| p.display().to_string()),
        ..Default::default()
    };

    if let Some(path) = discord_db {
        if path.is_file() {
            let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            if table_exists(&conn, "notify_routes") {
                let mut stmt =
                    conn.prepare("SELECT route_key, channel_id, label FROM notify_routes")?;
                let rows = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2).unwrap_or_default(),
                    ))
                })?;
                for row in rows {
                    let (key, ch, label) = row?;
                    if !dry_run {
                        let _ =
                            target.upsert_notify_route(&key, AdapterKind::Discord, &ch, &label)?;
                    }
                    report.routes_imported += 1;
                }
            }
            if table_exists(&conn, "notify_threads") {
                let mut stmt = conn.prepare(
                    "SELECT dedupe_key, channel_id, thread_id, message_id, last_title FROM notify_threads",
                )?;
                let rows = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4).unwrap_or_default(),
                    ))
                })?;
                for row in rows {
                    let (dk, ch, tid, mid, title) = row?;
                    if !dry_run {
                        let _ = target.upsert_notify_thread(
                            &dk,
                            AdapterKind::Discord,
                            &ch,
                            &tid,
                            &mid,
                            &title,
                        )?;
                    }
                    report.threads_imported += 1;
                }
            }
            if table_exists(&conn, "devcraft_approvals") {
                let mut stmt = conn.prepare(
                    "SELECT title, action, details, channel_id, message_id FROM devcraft_approvals WHERE status = 'pending'",
                )?;
                let rows = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2).unwrap_or_default(),
                        r.get::<_, String>(3).unwrap_or_default(),
                        r.get::<_, String>(4).unwrap_or_default(),
                    ))
                })?;
                for row in rows {
                    let (title, action, details, ch, mid) = row?;
                    if !dry_run {
                        let _ = target.create_approval(
                            &title,
                            &action,
                            &details,
                            AdapterKind::Discord,
                            &ch,
                            &mid,
                        )?;
                    }
                    report.approvals_imported += 1;
                }
            }
        }
    }

    if let Some(path) = comms_db {
        if path.is_file() {
            let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            if table_exists(&conn, "inbound") {
                let mut stmt = conn.prepare(
                    "SELECT channel, chat_id, from_id, text FROM inbound ORDER BY id DESC LIMIT 200",
                )?;
                let rows = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                })?;
                for row in rows {
                    let (ch_name, chat_id, from_id, text) = row?;
                    let adapter = ch_name.parse().unwrap_or(AdapterKind::Telegram);
                    if !dry_run {
                        let _ = target.store_inbound(
                            adapter,
                            &chat_id,
                            &from_id,
                            &from_id,
                            &text,
                            retention_days,
                        )?;
                    }
                    report.inbound_imported += 1;
                }
            }
            if table_exists(&conn, "outbox") {
                let mut stmt = conn.prepare(
                    "SELECT channel, chat_id, text, status, error FROM outbox ORDER BY id DESC LIMIT 200",
                )?;
                let rows = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)
                            .unwrap_or_else(|_| "pending".to_string()),
                        r.get::<_, Option<String>>(4).unwrap_or(None),
                    ))
                })?;
                for row in rows {
                    let (ch_name, chat_id, text, status, err) = row?;
                    let adapter = ch_name.parse().unwrap_or(AdapterKind::Telegram);
                    if !dry_run {
                        let e = target.enqueue_outbox(adapter, &chat_id, &text, None, None)?;
                        if status == "sent" {
                            let _ = target.mark_outbox_sent(e.id);
                        } else if status == "failed" {
                            let _ = target.mark_outbox_failed(
                                e.id,
                                err.as_deref().unwrap_or("legacy_failed"),
                            );
                        }
                    }
                    report.outbox_imported += 1;
                }
            }
        }
    }

    Ok(report)
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
        [name],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
        > 0
}
