//! Conversations: named channels, unread counts and the locally stored timeline.

use std::collections::BTreeMap;

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::error::CommsResult;
use crate::model::{AdapterKind, InboundEntry};

use super::CommsStore;

pub(super) const CHATS_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS chats (
    adapter TEXT NOT NULL,
    channel_id TEXT NOT NULL,
    name TEXT NOT NULL DEFAULT '',
    group_name TEXT NOT NULL DEFAULT '',
    position INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (adapter, channel_id)
);

CREATE TABLE IF NOT EXISTS read_state (
    adapter TEXT NOT NULL,
    channel_id TEXT NOT NULL,
    last_read_id INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (adapter, channel_id)
);
"#;

/// Bookmarks share the inbound table but are not part of any conversation.
const NOT_BOOKMARK: &str = "NOT (author_name = 'bookmark' AND message_id = '')";

/// Settings key holding the bot's own account id on a platform.
pub fn self_id_key(adapter: AdapterKind) -> String {
    format!("self_id:{}", adapter.as_str())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSummary {
    pub adapter: AdapterKind,
    pub channel_id: String,
    pub name: String,
    /// Heading it is listed under, for example "Server / Category".
    pub group: String,
    pub position: i64,
    pub unread: i64,
    pub last_author: String,
    pub last_text: String,
    pub last_at: String,
}

/// One message as shown in a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatLine {
    /// Platform message id, or empty when unknown.
    pub id: String,
    pub author: String,
    pub text: String,
    /// RFC 3339.
    pub at: String,
    /// Sent by this bot account.
    pub mine: bool,
    /// Why sending failed, for lines that never reached the platform.
    #[serde(default)]
    pub error: Option<String>,
}

impl CommsStore {
    pub fn upsert_chat(
        &self,
        adapter: AdapterKind,
        channel_id: &str,
        name: &str,
        group: &str,
        position: i64,
    ) -> CommsResult<()> {
        self.lock_conn().execute(
            "INSERT INTO chats(adapter, channel_id, name, group_name, position)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(adapter, channel_id) DO UPDATE SET
               name = excluded.name, group_name = excluded.group_name,
               position = excluded.position",
            params![adapter.as_str(), channel_id, name, group, position],
        )?;
        Ok(())
    }

    /// All known conversations: synced channels plus anything a message arrived from.
    pub fn list_chats(&self) -> CommsResult<Vec<ChatSummary>> {
        let conn = self.lock_conn();
        let mut chats: BTreeMap<(AdapterKind, String), ChatSummary> = BTreeMap::new();

        let mut stmt =
            conn.prepare("SELECT adapter, channel_id, name, group_name, position FROM chats")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
            ))
        })?;
        for row in rows {
            let (adapter, channel_id, name, group, position) = row?;
            let Ok(adapter) = adapter.parse::<AdapterKind>() else {
                continue;
            };
            chats.insert(
                (adapter, channel_id.clone()),
                ChatSummary {
                    adapter,
                    channel_id,
                    name,
                    group,
                    position,
                    unread: 0,
                    last_author: String::new(),
                    last_text: String::new(),
                    last_at: String::new(),
                },
            );
        }

        // SQLite returns the other columns from the row that holds MAX(id).
        let mut stmt = conn.prepare(&format!(
            "SELECT i.adapter, i.channel_id, i.author_name, i.text, i.received_at, MAX(i.id),
                    SUM(i.id > COALESCE(r.last_read_id, 0) AND i.author_id <> COALESCE(s.value, ''))
             FROM inbound i
             LEFT JOIN read_state r ON r.adapter = i.adapter AND r.channel_id = i.channel_id
             LEFT JOIN settings s ON s.key = 'self_id:' || i.adapter
             WHERE {NOT_BOOKMARK}
             GROUP BY i.adapter, i.channel_id"
        ))?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(6)?,
            ))
        })?;
        for row in rows {
            let (adapter, channel_id, author, text, at, unread) = row?;
            let Ok(adapter) = adapter.parse::<AdapterKind>() else {
                continue;
            };
            let chat = chats
                .entry((adapter, channel_id.clone()))
                .or_insert_with(|| ChatSummary {
                    adapter,
                    channel_id,
                    // Direct messages have no channel name; the person is the name.
                    name: author.clone(),
                    group: "Direct messages".to_string(),
                    position: 0,
                    unread: 0,
                    last_author: String::new(),
                    last_text: String::new(),
                    last_at: String::new(),
                });
            chat.unread = unread;
            chat.last_author = author;
            chat.last_text = text;
            chat.last_at = at;
        }

        let mut out: Vec<ChatSummary> = chats.into_values().collect();
        out.sort_by(|a, b| {
            (a.adapter, &a.group, a.position, &a.name)
                .cmp(&(b.adapter, &b.group, b.position, &b.name))
        });
        Ok(out)
    }

    pub fn mark_chat_read(&self, adapter: AdapterKind, channel_id: &str) -> CommsResult<()> {
        self.lock_conn().execute(
            "INSERT INTO read_state(adapter, channel_id, last_read_id)
             SELECT ?1, ?2, COALESCE(MAX(id), 0) FROM inbound
             WHERE adapter = ?1 AND channel_id = ?2
             ON CONFLICT(adapter, channel_id) DO UPDATE SET last_read_id = excluded.last_read_id",
            params![adapter.as_str(), channel_id],
        )?;
        Ok(())
    }

    /// Messages stored after inbound row `after_id`, oldest first.
    pub fn inbound_since(&self, after_id: i64, limit: usize) -> CommsResult<Vec<InboundEntry>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT id, adapter, channel_id, author_id, author_name, text, received_at, expires_at, message_id
             FROM inbound WHERE id > ?1 AND {NOT_BOOKMARK} ORDER BY id ASC LIMIT ?2"
        ))?;
        let rows = stmt.query_map(
            params![after_id, i64::try_from(limit).unwrap_or(100)],
            |r| {
                Ok((
                    r.get::<_, String>(1)?,
                    InboundEntry {
                        id: r.get(0)?,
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
            },
        )?;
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

    pub fn last_inbound_id(&self) -> CommsResult<i64> {
        Ok(self
            .lock_conn()
            .query_row("SELECT COALESCE(MAX(id), 0) FROM inbound", [], |r| r.get(0))?)
    }

    /// The conversation as known locally: received messages plus what was sent from here.
    /// Used for platforms without a history API and when the platform cannot be reached.
    pub fn local_timeline(
        &self,
        adapter: AdapterKind,
        channel_id: &str,
        limit: usize,
    ) -> CommsResult<Vec<ChatLine>> {
        let own = self.get_setting(&self_id_key(adapter))?.unwrap_or_default();
        let conn = self.lock_conn();
        let lim = i64::try_from(limit.clamp(1, 500)).unwrap_or(100);
        let mut lines = Vec::new();

        let mut stmt = conn.prepare(&format!(
            "SELECT message_id, author_name, text, received_at, author_id FROM inbound
             WHERE adapter = ?1 AND channel_id = ?2 AND {NOT_BOOKMARK}
             ORDER BY id DESC LIMIT ?3"
        ))?;
        let rows = stmt.query_map(params![adapter.as_str(), channel_id, lim], |r| {
            let author_id: String = r.get(4)?;
            Ok(ChatLine {
                id: r.get(0)?,
                author: r.get(1)?,
                text: r.get(2)?,
                at: r.get(3)?,
                mine: !own.is_empty() && author_id == own,
                error: None,
            })
        })?;
        for row in rows {
            lines.push(row?);
        }

        // Discord and Slack echo our own messages back, so the outbox would duplicate them.
        let echoes = lines.iter().any(|l| l.mine);
        let mut stmt = conn.prepare(
            "SELECT text, created_at, status, error FROM outbox
             WHERE adapter = ?1 AND target_id = ?2 AND status IN ('sent', 'failed')
             ORDER BY id DESC LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![adapter.as_str(), channel_id, lim], |r| {
            Ok((
                r.get::<_, String>(2)?,
                ChatLine {
                    id: String::new(),
                    author: "Me".to_string(),
                    text: r.get(0)?,
                    at: r.get(1)?,
                    mine: true,
                    error: r.get(3)?,
                },
            ))
        })?;
        for row in rows {
            let (status, line) = row?;
            if status == "failed" || !echoes {
                lines.push(line);
            }
        }
        lines.sort_by(|a, b| a.at.cmp(&b.at));
        let skip = lines.len().saturating_sub(limit);
        Ok(lines.split_off(skip))
    }
}
