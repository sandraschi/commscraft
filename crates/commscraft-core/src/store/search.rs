use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::error::{CommsError, CommsResult};
use crate::model::AdapterKind;

use super::CommsStore;

pub(super) const FTS_SCHEMA: &str = r#"
CREATE VIRTUAL TABLE IF NOT EXISTS inbound_fts USING fts5(
    text,
    author_name,
    channel_id,
    content='inbound',
    content_rowid='id'
);

CREATE TRIGGER IF NOT EXISTS inbound_ai AFTER INSERT ON inbound BEGIN
    INSERT INTO inbound_fts(rowid, text, author_name, channel_id)
    VALUES (new.id, new.text, new.author_name, new.channel_id);
END;

CREATE TRIGGER IF NOT EXISTS inbound_ad AFTER DELETE ON inbound BEGIN
    INSERT INTO inbound_fts(inbound_fts, rowid, text, author_name, channel_id)
    VALUES ('delete', old.id, old.text, old.author_name, old.channel_id);
END;
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub source: String,
    pub id: i64,
    pub adapter: AdapterKind,
    pub channel_id: String,
    pub author: String,
    pub text: String,
    pub timestamp: String,
}

impl CommsStore {
    /// Full-text search across inbound (SQLite FTS5), outbox, and notify_history.
    pub fn search_all(
        &self,
        query: &str,
        adapter: Option<AdapterKind>,
        limit: usize,
    ) -> CommsResult<Vec<SearchHit>> {
        let q = query.trim();
        if q.is_empty() {
            return Err(CommsError::InvalidInput(
                "search query must not be empty".to_string(),
            ));
        }
        let lim = i64::try_from(limit.clamp(1, 200)).unwrap_or(50);
        let fts_query = sanitize_fts_query(q);
        let like_pattern = format!("%{}%", q.replace('%', "\\%").replace('_', "\\_"));
        let conn = self.lock_conn();

        let mut hits = Vec::new();

        // 1. Inbound via FTS5
        if !fts_query.is_empty() {
            let mut stmt = conn.prepare(
                "SELECT i.id, i.adapter, i.channel_id, i.author_name, i.text, i.received_at
                 FROM inbound_fts f
                 JOIN inbound i ON i.id = f.rowid
                 WHERE inbound_fts MATCH ?1
                   AND (?2 IS NULL OR i.adapter = ?2)
                 ORDER BY bm25(inbound_fts), i.id DESC
                 LIMIT ?3",
            )?;
            let rows = stmt.query_map(
                params![fts_query, adapter.map(AdapterKind::as_str), lim],
                |r| {
                    let adapter_s: String = r.get(1)?;
                    Ok(SearchHit {
                        source: "inbound".to_string(),
                        id: r.get(0)?,
                        adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
                        channel_id: r.get(2)?,
                        author: r.get(3)?,
                        text: r.get(4)?,
                        timestamp: r.get(5)?,
                    })
                },
            )?;
            for item in rows {
                hits.push(item?);
            }
        }

        // 2. Outbox via LIKE
        {
            let mut stmt = conn.prepare(
                "SELECT id, adapter, target_id, status, text, created_at
                 FROM outbox
                 WHERE text LIKE ?1 ESCAPE '\\'
                   AND (?2 IS NULL OR adapter = ?2)
                 ORDER BY id DESC LIMIT ?3",
            )?;
            let rows = stmt.query_map(
                params![like_pattern, adapter.map(AdapterKind::as_str), lim],
                |r| {
                    let adapter_s: String = r.get(1)?;
                    let status: String = r.get(3)?;
                    Ok(SearchHit {
                        source: "outbox".to_string(),
                        id: r.get(0)?,
                        adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
                        channel_id: r.get(2)?,
                        author: format!("outbox:{status}"),
                        text: r.get(4)?,
                        timestamp: r.get(5)?,
                    })
                },
            )?;
            for item in rows {
                hits.push(item?);
            }
        }

        // 3. Notify history via LIKE
        {
            let mut stmt = conn.prepare(
                "SELECT id, adapter, channel_id, severity, title, created_at
                 FROM notify_history
                 WHERE (title LIKE ?1 ESCAPE '\\' OR repo LIKE ?1 ESCAPE '\\' OR topic LIKE ?1 ESCAPE '\\')
                   AND (?2 IS NULL OR adapter = ?2)
                 ORDER BY id DESC LIMIT ?3",
            )?;
            let rows = stmt.query_map(
                params![like_pattern, adapter.map(AdapterKind::as_str), lim],
                |r| {
                    let adapter_s: String = r.get(1)?;
                    let sev: String = r.get(3)?;
                    Ok(SearchHit {
                        source: "notify".to_string(),
                        id: r.get(0)?,
                        adapter: adapter_s.parse().unwrap_or(AdapterKind::Discord),
                        channel_id: r.get(2)?,
                        author: format!("notify:{sev}"),
                        text: r.get(4)?,
                        timestamp: r.get(5)?,
                    })
                },
            )?;
            for item in rows {
                hits.push(item?);
            }
        }

        hits.truncate(limit.clamp(1, 200));
        Ok(hits)
    }
}

/// Quote each whitespace token safely for FTS5 MATCH so punctuation never throws syntax errors.
fn sanitize_fts_query(raw: &str) -> String {
    raw.split_whitespace()
        .filter_map(|tok| {
            let cleaned: String = tok
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            if cleaned.is_empty() {
                None
            } else {
                Some(format!("\"{cleaned}\"*"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
