//! Store support for "Needs me": where approval cards were posted, and which messages
//! address the owner directly.

use rusqlite::{params, Connection};

use crate::error::CommsResult;
use crate::model::{AdapterKind, ApprovalRecord, InboundEntry};

use super::CommsStore;

pub(super) fn migrate(conn: &Connection) -> CommsResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS approval_posts (
            approval_id TEXT NOT NULL,
            adapter TEXT NOT NULL,
            channel_id TEXT NOT NULL,
            message_id TEXT NOT NULL,
            PRIMARY KEY (adapter, channel_id, message_id)
        );",
    )?;
    let present: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info('inbound') WHERE name = 'for_me'",
        [],
        |r| r.get(0),
    )?;
    if present == 0 {
        conn.execute_batch("ALTER TABLE inbound ADD COLUMN for_me INTEGER NOT NULL DEFAULT 0;")?;
    }
    Ok(())
}

/// One chat message that shows an approval card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalPost {
    pub adapter: AdapterKind,
    pub channel_id: String,
    pub message_id: String,
}

impl CommsStore {
    pub fn add_approval_post(&self, approval_id: &str, post: &ApprovalPost) -> CommsResult<()> {
        self.lock_conn().execute(
            "INSERT OR REPLACE INTO approval_posts(approval_id, adapter, channel_id, message_id)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                approval_id,
                post.adapter.as_str(),
                post.channel_id,
                post.message_id
            ],
        )?;
        Ok(())
    }

    pub fn list_approval_posts(&self, approval_id: &str) -> CommsResult<Vec<ApprovalPost>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT adapter, channel_id, message_id FROM approval_posts WHERE approval_id = ?1",
        )?;
        let rows = stmt.query_map(params![approval_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (adapter, channel_id, message_id) = row?;
            if let Ok(adapter) = adapter.parse() {
                out.push(ApprovalPost {
                    adapter,
                    channel_id,
                    message_id,
                });
            }
        }
        Ok(out)
    }

    pub fn get_approval(&self, id: &str) -> CommsResult<Option<ApprovalRecord>> {
        Ok(self.list_approvals(None)?.into_iter().find(|a| a.id == id))
    }

    /// The open approval shown by a chat message.
    pub fn find_pending_by_message(
        &self,
        adapter: AdapterKind,
        channel_id: &str,
        message_id: &str,
    ) -> CommsResult<Option<ApprovalRecord>> {
        if message_id.is_empty() {
            return Ok(None);
        }
        // Discord ids are unique everywhere; other platforms only number them per chat.
        let same_chat = |c: &str| adapter == AdapterKind::Discord || c == channel_id;
        for a in self.list_approvals(Some("pending"))? {
            let direct =
                a.adapter == adapter && a.message_id == message_id && same_chat(&a.channel_id);
            let posted = self.list_approval_posts(&a.id)?.iter().any(|p| {
                p.adapter == adapter && p.message_id == message_id && same_chat(&p.channel_id)
            });
            if direct || posted {
                return Ok(Some(a));
            }
        }
        Ok(None)
    }

    pub fn mark_for_me(&self, inbound_id: i64) -> CommsResult<()> {
        self.lock_conn().execute(
            "UPDATE inbound SET for_me = 1 WHERE id = ?1",
            params![inbound_id],
        )?;
        Ok(())
    }

    /// Unread messages that mention the owner or were sent to them directly, newest first.
    pub fn unread_for_me(&self, limit: usize) -> CommsResult<Vec<InboundEntry>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT i.adapter, i.id, i.channel_id, i.author_id, i.author_name, i.text,
                    i.received_at, i.expires_at, i.message_id
             FROM inbound i
             LEFT JOIN read_state r ON r.adapter = i.adapter AND r.channel_id = i.channel_id
             WHERE i.for_me = 1 AND i.id > COALESCE(r.last_read_id, 0)
             ORDER BY i.id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![i64::try_from(limit).unwrap_or(50)], |r| {
            Ok((
                r.get::<_, String>(0)?,
                InboundEntry {
                    id: r.get(1)?,
                    adapter: AdapterKind::Discord,
                    channel_id: r.get(2)?,
                    author_id: r.get(3)?,
                    author_name: r.get(4)?,
                    text: r.get(5)?,
                    received_at: r.get(6)?,
                    expires_at: r.get(7)?,
                    message_id: r.get(8)?,
                },
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (adapter, mut entry) = row?;
            if let Ok(adapter) = adapter.parse() {
                entry.adapter = adapter;
                out.push(entry);
            }
        }
        Ok(out)
    }
}
