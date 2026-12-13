use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::CommsResult;
use crate::model::AdapterKind;

use super::CommsStore;

pub const DIRECTORY_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS contacts (
    id TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    tags TEXT NOT NULL DEFAULT '',
    notes TEXT NOT NULL DEFAULT '',
    preferred_adapter TEXT NOT NULL DEFAULT '',
    preferred_target TEXT NOT NULL DEFAULT '',
    handles_json TEXT NOT NULL DEFAULT '{}',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS templates (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    default_adapter TEXT NOT NULL DEFAULT 'discord',
    body TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
);
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactRecord {
    pub id: String,
    pub display_name: String,
    pub tags: Vec<String>,
    pub notes: String,
    pub preferred_adapter: String,
    pub preferred_target: String,
    /// Map of adapter name (e.g. "discord", "slack", "bluesky") -> handle / user_id.
    pub handles: serde_json::Map<String, serde_json::Value>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateRecord {
    pub id: String,
    pub name: String,
    pub default_adapter: AdapterKind,
    pub body: String,
    pub description: String,
    pub updated_at: String,
}

impl CommsStore {
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_contact(
        &self,
        id: &str,
        display_name: &str,
        tags: &[String],
        notes: &str,
        preferred_adapter: &str,
        preferred_target: &str,
        handles: &serde_json::Map<String, serde_json::Value>,
    ) -> CommsResult<ContactRecord> {
        let now = Utc::now().to_rfc3339();
        let tags_joined = tags
            .iter()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        let handles_json = serde_json::to_string(handles)?;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO contacts (id, display_name, tags, notes, preferred_adapter, preferred_target, handles_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
               display_name = excluded.display_name,
               tags = excluded.tags,
               notes = excluded.notes,
               preferred_adapter = excluded.preferred_adapter,
               preferred_target = excluded.preferred_target,
               handles_json = excluded.handles_json,
               updated_at = excluded.updated_at",
            params![
                id,
                display_name,
                tags_joined,
                notes,
                preferred_adapter,
                preferred_target,
                handles_json,
                now
            ],
        )?;
        Ok(ContactRecord {
            id: id.to_string(),
            display_name: display_name.to_string(),
            tags: split_tags(&tags_joined),
            notes: notes.to_string(),
            preferred_adapter: preferred_adapter.to_string(),
            preferred_target: preferred_target.to_string(),
            handles: handles.clone(),
            updated_at: now,
        })
    }

    pub fn list_contacts(&self, tag_filter: Option<&str>) -> CommsResult<Vec<ContactRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, display_name, tags, notes, preferred_adapter, preferred_target, handles_json, updated_at
             FROM contacts ORDER BY display_name ASC, id ASC",
        )?;
        let rows = stmt.query_map([], map_contact_row)?;
        let mut out = Vec::new();
        for item in rows {
            let rec = item?;
            if let Some(tag) = tag_filter.map(str::trim).filter(|t| !t.is_empty()) {
                if !rec.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                    continue;
                }
            }
            out.push(rec);
        }
        Ok(out)
    }

    pub fn delete_contact(&self, id: &str) -> CommsResult<bool> {
        let conn = self.lock_conn();
        let n = conn.execute("DELETE FROM contacts WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    /// Resolve a contact by exact id, display name substring, or any adapter handle match.
    pub fn resolve_contact(
        &self,
        adapter: Option<&str>,
        query: &str,
    ) -> CommsResult<Vec<ContactRecord>> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return Ok(Vec::new());
        }
        let adapter_lc = adapter.map(|a| a.trim().to_ascii_lowercase());
        let all = self.list_contacts(None)?;
        let mut matches = Vec::new();
        for rec in all {
            let id_match = rec.id.to_ascii_lowercase() == needle;
            let name_match = rec.display_name.to_ascii_lowercase().contains(&needle);
            let handle_match = rec.handles.iter().any(|(k, v)| {
                let key_ok = adapter_lc
                    .as_deref()
                    .map(|a| k.eq_ignore_ascii_case(a))
                    .unwrap_or(true);
                key_ok
                    && v.as_str()
                        .map(|s| s.to_ascii_lowercase().contains(&needle))
                        .unwrap_or(false)
            });
            if id_match || name_match || handle_match {
                matches.push(rec);
            }
        }
        Ok(matches)
    }

    pub fn upsert_template(
        &self,
        id: &str,
        name: &str,
        default_adapter: AdapterKind,
        body: &str,
        description: &str,
    ) -> CommsResult<TemplateRecord> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO templates (id, name, default_adapter, body, description, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               default_adapter = excluded.default_adapter,
               body = excluded.body,
               description = excluded.description,
               updated_at = excluded.updated_at",
            params![id, name, default_adapter.as_str(), body, description, now],
        )?;
        Ok(TemplateRecord {
            id: id.to_string(),
            name: name.to_string(),
            default_adapter,
            body: body.to_string(),
            description: description.to_string(),
            updated_at: now,
        })
    }

    pub fn list_templates(&self) -> CommsResult<Vec<TemplateRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, default_adapter, body, description, updated_at
             FROM templates ORDER BY name ASC, id ASC",
        )?;
        let rows = stmt.query_map([], map_template_row)?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn get_template(&self, id: &str) -> CommsResult<Option<TemplateRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, default_adapter, body, description, updated_at
             FROM templates WHERE id = ?1",
        )?;
        let row = stmt.query_row(params![id], map_template_row).optional()?;
        Ok(row)
    }

    pub fn delete_template(&self, id: &str) -> CommsResult<bool> {
        let conn = self.lock_conn();
        let n = conn.execute("DELETE FROM templates WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }
}

fn split_tags(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn map_contact_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ContactRecord> {
    let tags_raw: String = r.get(2)?;
    let handles_raw: String = r.get(6)?;
    let handles: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&handles_raw).unwrap_or_default();
    Ok(ContactRecord {
        id: r.get(0)?,
        display_name: r.get(1)?,
        tags: split_tags(&tags_raw),
        notes: r.get(3)?,
        preferred_adapter: r.get(4)?,
        preferred_target: r.get(5)?,
        handles,
        updated_at: r.get(7)?,
    })
}

fn map_template_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<TemplateRecord> {
    let adapter_str: String = r.get(2)?;
    let default_adapter = adapter_str.parse().unwrap_or(AdapterKind::Discord);
    Ok(TemplateRecord {
        id: r.get(0)?,
        name: r.get(1)?,
        default_adapter,
        body: r.get(3)?,
        description: r.get(4)?,
        updated_at: r.get(5)?,
    })
}
