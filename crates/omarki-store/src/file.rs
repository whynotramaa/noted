use std::path::{Path, PathBuf};

use omarki_core::{Doc, Editor, Entry};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("sqlite: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("replaying op {seq}: {msg}")]
    Replay { seq: u64, msg: String },
    #[error("{0}")]
    Other(String),
}

pub const SNAPSHOT_EVERY: u64 = 500;

/// One `.omarki` file: a snapshot, the op log, and content-addressed assets, in one SQLite database.
pub struct FileStore {
    conn: Connection,
    path: PathBuf,
    stored_seq: u64,
    snapshot_seq: u64,
}

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS snapshot (id INTEGER PRIMARY KEY CHECK (id = 1), seq INTEGER NOT NULL, doc TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS ops (
    seq INTEGER PRIMARY KEY, txn INTEGER NOT NULL, author TEXT NOT NULL, label TEXT NOT NULL,
    at_ms INTEGER NOT NULL, op TEXT NOT NULL, inverse TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ops_author ON ops (author, at_ms);
CREATE TABLE IF NOT EXISTS assets (hash TEXT PRIMARY KEY, mime TEXT NOT NULL, bytes BLOB NOT NULL);
";

impl FileStore {
    pub fn create(path: &Path, doc: &Doc) -> Result<FileStore, StoreError> {
        if path.exists() {
            return Err(StoreError::Other(format!(
                "{} already exists",
                path.display()
            )));
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('format', 'omarki/1')",
            [],
        )?;
        conn.execute(
            "INSERT INTO snapshot (id, seq, doc) VALUES (1, 0, ?1)",
            params![serde_json::to_string(doc)?],
        )?;
        Ok(FileStore {
            conn,
            path: path.to_path_buf(),
            stored_seq: 0,
            snapshot_seq: 0,
        })
    }

    /// Opens a file: loads the snapshot, replays newer ops, and returns an editor holding the full history.
    pub fn open(path: &Path) -> Result<(FileStore, Editor), StoreError> {
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        let (snap_seq, json): (i64, String) =
            conn.query_row("SELECT seq, doc FROM snapshot WHERE id = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        let snap_seq = snap_seq as u64;
        let mut doc: Doc = serde_json::from_str(&json)?;
        let mut log = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT seq, txn, author, label, at_ms, op, inverse FROM ops ORDER BY seq",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)? as u64,
                    r.get::<_, i64>(1)? as u64,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)? as u64,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                ))
            })?;
            for row in rows {
                let (seq, txn, author, label, at_ms, op, inverse) = row?;
                let entry = Entry {
                    seq,
                    txn,
                    author: serde_json::from_str(&author)?,
                    label,
                    at_ms,
                    op: serde_json::from_str(&op)?,
                    inverse: serde_json::from_str(&inverse)?,
                };
                if seq > snap_seq {
                    entry.op.apply(&mut doc).map_err(|e| StoreError::Replay {
                        seq,
                        msg: e.to_string(),
                    })?;
                }
                log.push(entry);
            }
        }
        let stored = log.last().map(|e| e.seq).unwrap_or(snap_seq).max(snap_seq);
        let editor = Editor::with_log(doc, log);
        Ok((
            FileStore {
                conn,
                path: path.to_path_buf(),
                stored_seq: stored,
                snapshot_seq: snap_seq,
            },
            editor,
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Persists every log entry newer than what is stored, then snapshots if the tail grew long.
    pub fn sync(&mut self, editor: &Editor) -> Result<usize, StoreError> {
        let fresh: Vec<&Entry> = editor
            .log()
            .iter()
            .filter(|e| e.seq > self.stored_seq)
            .collect();
        if !fresh.is_empty() {
            let tx = self.conn.transaction()?;
            {
                let mut stmt = tx.prepare("INSERT INTO ops (seq, txn, author, label, at_ms, op, inverse) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
                for e in &fresh {
                    stmt.execute(params![
                        e.seq as i64,
                        e.txn as i64,
                        serde_json::to_string(&e.author)?,
                        e.label,
                        e.at_ms as i64,
                        serde_json::to_string(&e.op)?,
                        serde_json::to_string(&e.inverse)?
                    ])?;
                }
            }
            tx.commit()?;
            self.stored_seq = fresh.last().map(|e| e.seq).unwrap_or(self.stored_seq);
        }
        if self.stored_seq - self.snapshot_seq >= SNAPSHOT_EVERY {
            self.snapshot(&editor.doc, self.stored_seq)?;
        }
        Ok(fresh.len())
    }

    /// Writes the full doc as the new replay base. Ops stay for history.
    pub fn snapshot(&mut self, doc: &Doc, seq: u64) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE snapshot SET seq = ?1, doc = ?2 WHERE id = 1",
            params![seq as i64, serde_json::to_string(doc)?],
        )?;
        self.snapshot_seq = seq;
        Ok(())
    }

    pub fn put_asset(&self, bytes: &[u8], mime: &str) -> Result<String, StoreError> {
        let hash = blake3::hash(bytes).to_hex().to_string();
        self.conn.execute(
            "INSERT OR IGNORE INTO assets (hash, mime, bytes) VALUES (?1, ?2, ?3)",
            params![hash, mime, bytes],
        )?;
        Ok(hash)
    }

    pub fn asset(&self, hash: &str) -> Result<Option<(String, Vec<u8>)>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT mime, bytes FROM assets WHERE hash = ?1",
                params![hash],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    pub fn asset_hashes(&self) -> Result<Vec<String>, StoreError> {
        let mut stmt = self.conn.prepare("SELECT hash FROM assets ORDER BY hash")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.conn.execute("INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![key, value])?;
        Ok(())
    }
}
