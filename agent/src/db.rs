use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::types::{
    ActivityEvent, ChatInfo, FeedbackKind, ProposalRecord, ProposalStatus, RememberIntentProposal,
};

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path).with_context(|| format!("open sqlite {}", path.display()))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS chats (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                is_group INTEGER NOT NULL DEFAULT 0,
                watched INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                chat_id TEXT NOT NULL,
                chat_name TEXT NOT NULL,
                sender TEXT NOT NULL,
                text TEXT NOT NULL,
                timestamp TEXT NOT NULL,
                is_file_transfer INTEGER NOT NULL DEFAULT 0,
                ingested_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS proposals (
                id TEXT PRIMARY KEY,
                message_id TEXT NOT NULL,
                chat_id TEXT NOT NULL,
                title TEXT NOT NULL,
                datetime_iso TEXT,
                confidence REAL NOT NULL,
                status TEXT NOT NULL,
                rationale TEXT NOT NULL,
                proposal_json TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS feedback (
                id TEXT PRIMARY KEY,
                proposal_id TEXT,
                kind TEXT NOT NULL,
                text TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS examples (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                chat_id TEXT,
                text TEXT NOT NULL,
                weight REAL NOT NULL DEFAULT 1.0,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS preferences (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sink_accounts (
                provider TEXT PRIMARY KEY,
                payload TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS audit_log (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                summary TEXT NOT NULL,
                detail TEXT,
                created_at TEXT NOT NULL
            );
            "#,
        )?;
        Ok(())
    }

    pub fn is_paused(&self) -> Result<bool> {
        Ok(self.get_pref("paused")?.as_deref() == Some("true"))
    }

    pub fn set_paused(&self, paused: bool) -> Result<()> {
        self.set_pref("paused", if paused { "true" } else { "false" })
    }

    pub fn get_pref(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT value FROM preferences WHERE key = ?1")?;
        let v = stmt
            .query_row(params![key], |r| r.get::<_, String>(0))
            .optional()?;
        Ok(v)
    }

    pub fn set_pref(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO preferences(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn upsert_chat(&self, chat: &ChatInfo) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO chats(id, name, is_group, watched) VALUES(?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, is_group = excluded.is_group",
            params![chat.id, chat.name, chat.is_group as i64, chat.watched as i64],
        )?;
        Ok(())
    }

    pub fn set_watched(&self, chat_id: &str, watched: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE chats SET watched = ?1 WHERE id = ?2",
            params![watched as i64, chat_id],
        )?;
        Ok(())
    }

    pub fn list_chats(&self) -> Result<Vec<ChatInfo>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT c.id, c.name, c.is_group, c.watched,
                    (SELECT MAX(m.timestamp) FROM messages m WHERE m.chat_id = c.id) AS last_activity
             FROM chats c
             ORDER BY c.name",
        )?;
        let rows = stmt.query_map([], |r| {
            let last_raw: Option<String> = r.get(4)?;
            let last_activity = last_raw.and_then(|s| {
                DateTime::parse_from_rfc3339(&s)
                    .ok()
                    .map(|d| d.with_timezone(&Utc))
            });
            Ok(ChatInfo {
                id: r.get(0)?,
                name: r.get(1)?,
                is_group: r.get::<_, i64>(2)? != 0,
                watched: r.get::<_, i64>(3)? != 0,
                last_activity,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn list_recent_proposals(&self, limit: usize) -> Result<Vec<ProposalRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, message_id, chat_id, title, datetime_iso, confidence, status, rationale, created_at
             FROM proposals
             ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let status_s: String = r.get(6)?;
            let status = serde_json::from_value(serde_json::Value::String(status_s))
                .unwrap_or(ProposalStatus::Proposed);
            Ok(ProposalRecord {
                id: Uuid::parse_str(&r.get::<_, String>(0)?).unwrap_or_else(|_| Uuid::nil()),
                message_id: r.get(1)?,
                chat_id: r.get(2)?,
                title: r.get(3)?,
                datetime_iso: r.get(4)?,
                confidence: r.get(5)?,
                status,
                rationale: r.get(7)?,
                created_at: DateTime::parse_from_rfc3339(&r.get::<_, String>(8)?)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn is_watched(&self, chat_id: &str) -> Result<bool> {
        Ok(self.watched_or(chat_id, false)?)
    }

    /// Returns stored watch flag, or `default` when the chat row does not exist yet.
    pub fn watched_or(&self, chat_id: &str, default: bool) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT watched FROM chats WHERE id = ?1")?;
        let watched = stmt
            .query_row(params![chat_id], |r| r.get::<_, i64>(0))
            .optional()?;
        Ok(match watched {
            Some(v) => v != 0,
            None => default,
        })
    }

    /// Returns true if newly inserted (not a duplicate).
    pub fn insert_message_if_new(
        &self,
        id: &str,
        chat_id: &str,
        chat_name: &str,
        sender: &str,
        text: &str,
        timestamp: DateTime<Utc>,
        is_file_transfer: bool,
    ) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "INSERT OR IGNORE INTO messages(id, chat_id, chat_name, sender, text, timestamp, is_file_transfer, ingested_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                id,
                chat_id,
                chat_name,
                sender,
                text,
                timestamp.to_rfc3339(),
                is_file_transfer as i64,
                Utc::now().to_rfc3339()
            ],
        )?;
        Ok(changed > 0)
    }

    pub fn audit(&self, kind: &str, summary: &str, detail: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO audit_log(id, kind, summary, detail, created_at) VALUES(?1, ?2, ?3, ?4, ?5)",
            params![
                Uuid::new_v4().to_string(),
                kind,
                summary,
                detail,
                Utc::now().to_rfc3339()
            ],
        )?;
        Ok(())
    }

    pub fn list_activity(&self, limit: usize) -> Result<Vec<ActivityEvent>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, kind, summary, detail, created_at FROM audit_log
             ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(ActivityEvent {
                id: r.get(0)?,
                kind: r.get(1)?,
                summary: r.get(2)?,
                detail: r.get(3)?,
                created_at: DateTime::parse_from_rfc3339(&r.get::<_, String>(4)?)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn save_proposal(
        &self,
        message_id: &str,
        chat_id: &str,
        proposal: &RememberIntentProposal,
        status: ProposalStatus,
    ) -> Result<Uuid> {
        let id = Uuid::new_v4();
        let status_s = serde_json::to_value(&status)?
            .as_str()
            .unwrap_or("proposed")
            .to_string();
        let title = proposal
            .title
            .clone()
            .unwrap_or_else(|| "Untitled reminder".into());
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO proposals(id, message_id, chat_id, title, datetime_iso, confidence, status, rationale, proposal_json, created_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id.to_string(),
                message_id,
                chat_id,
                title,
                proposal.datetime_iso,
                proposal.confidence,
                status_s,
                proposal.rationale,
                serde_json::to_string(proposal)?,
                Utc::now().to_rfc3339()
            ],
        )?;
        Ok(id)
    }

    pub fn update_proposal_status(&self, id: Uuid, status: ProposalStatus) -> Result<()> {
        let status_s = serde_json::to_value(&status)?
            .as_str()
            .unwrap_or("proposed")
            .to_string();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE proposals SET status = ?1 WHERE id = ?2",
            params![status_s, id.to_string()],
        )?;
        Ok(())
    }

    pub fn latest_awaiting_proposal(&self) -> Result<Option<ProposalRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, message_id, chat_id, title, datetime_iso, confidence, status, rationale, created_at
             FROM proposals
             WHERE status IN ('awaiting_feedback', 'awaiting_edit', 'proposed')
             ORDER BY created_at DESC LIMIT 1",
        )?;
        let row = stmt
            .query_row([], |r| {
                let status_s: String = r.get(6)?;
                let status = serde_json::from_value(serde_json::Value::String(status_s))
                    .unwrap_or(ProposalStatus::Proposed);
                Ok(ProposalRecord {
                    id: Uuid::parse_str(&r.get::<_, String>(0)?).unwrap_or_else(|_| Uuid::nil()),
                    message_id: r.get(1)?,
                    chat_id: r.get(2)?,
                    title: r.get(3)?,
                    datetime_iso: r.get(4)?,
                    confidence: r.get(5)?,
                    status,
                    rationale: r.get(7)?,
                    created_at: DateTime::parse_from_rfc3339(&r.get::<_, String>(8)?)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                })
            })
            .optional()?;
        Ok(row)
    }

    pub fn get_proposal(&self, id: Uuid) -> Result<Option<ProposalRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, message_id, chat_id, title, datetime_iso, confidence, status, rationale, created_at
             FROM proposals WHERE id = ?1",
        )?;
        let row = stmt
            .query_row(params![id.to_string()], |r| {
                let status_s: String = r.get(6)?;
                let status = serde_json::from_value(serde_json::Value::String(status_s))
                    .unwrap_or(ProposalStatus::Proposed);
                Ok(ProposalRecord {
                    id: Uuid::parse_str(&r.get::<_, String>(0)?).unwrap_or_else(|_| Uuid::nil()),
                    message_id: r.get(1)?,
                    chat_id: r.get(2)?,
                    title: r.get(3)?,
                    datetime_iso: r.get(4)?,
                    confidence: r.get(5)?,
                    status,
                    rationale: r.get(7)?,
                    created_at: DateTime::parse_from_rfc3339(&r.get::<_, String>(8)?)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now()),
                })
            })
            .optional()?;
        Ok(row)
    }

    pub fn add_feedback(
        &self,
        proposal_id: Option<Uuid>,
        kind: FeedbackKind,
        text: Option<&str>,
    ) -> Result<()> {
        let kind_s = serde_json::to_value(&kind)?
            .as_str()
            .unwrap_or("useful")
            .to_string();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO feedback(id, proposal_id, kind, text, created_at) VALUES(?1, ?2, ?3, ?4, ?5)",
            params![
                Uuid::new_v4().to_string(),
                proposal_id.map(|u| u.to_string()),
                kind_s,
                text,
                Utc::now().to_rfc3339()
            ],
        )?;
        Ok(())
    }

    pub fn add_example(&self, kind: &str, chat_id: Option<&str>, text: &str, weight: f64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO examples(id, kind, chat_id, text, weight, created_at) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                Uuid::new_v4().to_string(),
                kind,
                chat_id,
                text,
                weight,
                Utc::now().to_rfc3339()
            ],
        )?;
        Ok(())
    }

    pub fn memory_snippets(&self, chat_id: &str, limit: usize) -> Result<Vec<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT kind || ': ' || text FROM examples
             WHERE chat_id IS NULL OR chat_id = ?1
             ORDER BY weight DESC, created_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![chat_id, limit as i64], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn put_sink_payload(&self, provider: &str, payload: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO sink_accounts(provider, payload, updated_at) VALUES(?1, ?2, ?3)
             ON CONFLICT(provider) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at",
            params![provider, payload, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn get_sink_payload(&self, provider: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT payload FROM sink_accounts WHERE provider = ?1")?;
        let v = stmt
            .query_row(params![provider], |r| r.get::<_, String>(0))
            .optional()?;
        Ok(v)
    }

    pub fn suppress_score(&self, chat_id: &str, text: &str) -> Result<f64> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT COALESCE(SUM(weight), 0) FROM examples
             WHERE kind = 'suppress' AND (chat_id IS NULL OR chat_id = ?1)
             AND (?2 LIKE '%' || substr(text, 1, 24) || '%' OR text LIKE '%' || substr(?2, 1, 24) || '%')",
        )?;
        let score: f64 = stmt.query_row(params![chat_id, text], |r| r.get(0))?;
        Ok(score)
    }

    pub fn must_catch_boost(&self, chat_id: &str, text: &str) -> Result<f64> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT COALESCE(SUM(weight), 0) FROM examples
             WHERE kind = 'must_catch' AND (chat_id IS NULL OR chat_id = ?1)
             AND (?2 LIKE '%' || substr(text, 1, 24) || '%' OR text LIKE '%' || substr(?2, 1, 24) || '%')",
        )?;
        let score: f64 = stmt.query_row(params![chat_id, text], |r| r.get(0))?;
        Ok(score)
    }
}
