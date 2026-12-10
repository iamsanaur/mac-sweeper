//! Local SQLite audit log of cleanup transactions and scans.
//! Nothing here ever leaves the Mac.

use crate::{AuroraError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const SCHEMA_VERSION: i32 = 1;

pub struct History {
    conn: Mutex<Connection>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub enum ItemStatus {
    Trashed,
    Skipped,
    Failed,
    Restored,
}

impl ItemStatus {
    fn as_str(&self) -> &'static str {
        match self {
            ItemStatus::Trashed => "trashed",
            ItemStatus::Skipped => "skipped",
            ItemStatus::Failed => "failed",
            ItemStatus::Restored => "restored",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "trashed" => ItemStatus::Trashed,
            "skipped" => ItemStatus::Skipped,
            "restored" => ItemStatus::Restored,
            _ => ItemStatus::Failed,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TransactionRecord {
    pub id: i64,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub kind: String,
    pub title: String,
    pub trashed_count: u64,
    pub skipped_count: u64,
    pub failed_count: u64,
    pub restored_count: u64,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub free_before: Option<u64>,
    pub free_after: Option<u64>,
}

impl TransactionRecord {
    /// Measured change in free space, if both readings exist. Can differ from
    /// `allocated_bytes`: Trash still occupies the disk, APFS snapshots and
    /// clones can keep blocks alive, and other apps write concurrently.
    pub fn measured_free_change(&self) -> Option<i64> {
        Some(self.free_after? as i64 - self.free_before? as i64)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemRecord {
    pub id: i64,
    pub transaction_id: i64,
    pub original_path: PathBuf,
    pub trashed_path: Option<PathBuf>,
    pub category: String,
    pub rule_id: String,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub status: ItemStatus,
    pub message: String,
    pub restored_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanRunRecord {
    pub id: i64,
    pub at: i64,
    pub kind: String,
    pub item_count: u64,
    pub reclaimable_bytes: u64,
    pub duration_ms: u64,
}

pub fn now() -> i64 {
    crate::model::system_time_secs(Some(std::time::SystemTime::now()))
}

fn p2s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

impl History {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| AuroraError::io(dir, e))?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let v: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if v < 1 {
            conn.execute_batch(
                "BEGIN;
                CREATE TABLE IF NOT EXISTS transactions (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    started_at INTEGER NOT NULL,
                    finished_at INTEGER,
                    kind TEXT NOT NULL,
                    title TEXT NOT NULL,
                    free_before INTEGER,
                    free_after INTEGER
                );
                CREATE TABLE IF NOT EXISTS transaction_items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    transaction_id INTEGER NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
                    original_path TEXT NOT NULL,
                    trashed_path TEXT,
                    category TEXT NOT NULL,
                    rule_id TEXT NOT NULL,
                    logical_bytes INTEGER NOT NULL,
                    allocated_bytes INTEGER NOT NULL,
                    status TEXT NOT NULL,
                    message TEXT NOT NULL DEFAULT '',
                    restored_at INTEGER
                );
                CREATE INDEX IF NOT EXISTS idx_items_tx ON transaction_items(transaction_id);
                CREATE TABLE IF NOT EXISTS scan_runs (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    at INTEGER NOT NULL,
                    kind TEXT NOT NULL,
                    item_count INTEGER NOT NULL,
                    reclaimable_bytes INTEGER NOT NULL,
                    duration_ms INTEGER NOT NULL
                );
                PRAGMA user_version = 1;
                COMMIT;",
            )?;
        }
        debug_assert_eq!(SCHEMA_VERSION, 1);
        Ok(Self { conn: Mutex::new(conn) })
    }

    pub fn begin_transaction(&self, kind: &str, title: &str, free_before: Option<u64>) -> Result<i64> {
        let c = self.conn.lock().unwrap();
        c.execute(
            "INSERT INTO transactions (started_at, kind, title, free_before) VALUES (?1, ?2, ?3, ?4)",
            params![now(), kind, title, free_before.map(|v| v as i64)],
        )?;
        Ok(c.last_insert_rowid())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_item(
        &self,
        tx: i64,
        original: &Path,
        trashed: Option<&Path>,
        category: &str,
        rule_id: &str,
        logical: u64,
        allocated: u64,
        status: ItemStatus,
        message: &str,
    ) -> Result<i64> {
        let c = self.conn.lock().unwrap();
        c.execute(
            "INSERT INTO transaction_items (transaction_id, original_path, trashed_path, category, rule_id, logical_bytes, allocated_bytes, status, message)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![tx, p2s(original), trashed.map(p2s), category, rule_id, logical as i64, allocated as i64, status.as_str(), message],
        )?;
        Ok(c.last_insert_rowid())
    }

    pub fn finish_transaction(&self, tx: i64, free_after: Option<u64>) -> Result<()> {
        let c = self.conn.lock().unwrap();
        c.execute(
            "UPDATE transactions SET finished_at = ?1, free_after = ?2 WHERE id = ?3",
            params![now(), free_after.map(|v| v as i64), tx],
        )?;
        Ok(())
    }

    pub fn mark_restored(&self, item_id: i64, message: &str) -> Result<()> {
        let c = self.conn.lock().unwrap();
        c.execute(
            "UPDATE transaction_items SET status = 'restored', restored_at = ?1, message = ?2 WHERE id = ?3 AND status = 'trashed'",
            params![now(), message, item_id],
        )?;
        Ok(())
    }

    pub fn transactions(&self, limit: u32) -> Result<Vec<TransactionRecord>> {
        let c = self.conn.lock().unwrap();
        let mut st = c.prepare(
            "SELECT t.id, t.started_at, t.finished_at, t.kind, t.title, t.free_before, t.free_after,
                SUM(CASE WHEN i.status IN ('trashed','restored') THEN 1 ELSE 0 END),
                SUM(CASE WHEN i.status = 'skipped' THEN 1 ELSE 0 END),
                SUM(CASE WHEN i.status = 'failed' THEN 1 ELSE 0 END),
                SUM(CASE WHEN i.status = 'restored' THEN 1 ELSE 0 END),
                SUM(CASE WHEN i.status IN ('trashed','restored') THEN i.logical_bytes ELSE 0 END),
                SUM(CASE WHEN i.status IN ('trashed','restored') THEN i.allocated_bytes ELSE 0 END)
             FROM transactions t LEFT JOIN transaction_items i ON i.transaction_id = t.id
             GROUP BY t.id ORDER BY t.started_at DESC, t.id DESC LIMIT ?1",
        )?;
        let rows = st.query_map([limit], |r| {
            let g = |i: usize| -> rusqlite::Result<u64> { Ok(r.get::<_, Option<i64>>(i)?.unwrap_or(0) as u64) };
            Ok(TransactionRecord {
                id: r.get(0)?,
                started_at: r.get(1)?,
                finished_at: r.get(2)?,
                kind: r.get(3)?,
                title: r.get(4)?,
                free_before: r.get::<_, Option<i64>>(5)?.map(|v| v as u64),
                free_after: r.get::<_, Option<i64>>(6)?.map(|v| v as u64),
                trashed_count: g(7)?,
                skipped_count: g(8)?,
                failed_count: g(9)?,
                restored_count: g(10)?,
                logical_bytes: g(11)?,
                allocated_bytes: g(12)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn items(&self, tx: i64) -> Result<Vec<ItemRecord>> {
        let c = self.conn.lock().unwrap();
        let mut st = c.prepare(
            "SELECT id, transaction_id, original_path, trashed_path, category, rule_id, logical_bytes, allocated_bytes, status, message, restored_at
             FROM transaction_items WHERE transaction_id = ?1 ORDER BY id",
        )?;
        let rows = st.query_map([tx], Self::map_item)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn item(&self, id: i64) -> Result<Option<ItemRecord>> {
        let c = self.conn.lock().unwrap();
        Ok(c
            .query_row(
                "SELECT id, transaction_id, original_path, trashed_path, category, rule_id, logical_bytes, allocated_bytes, status, message, restored_at
                 FROM transaction_items WHERE id = ?1",
                [id],
                Self::map_item,
            )
            .optional()?)
    }

    fn map_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<ItemRecord> {
        Ok(ItemRecord {
            id: r.get(0)?,
            transaction_id: r.get(1)?,
            original_path: PathBuf::from(r.get::<_, String>(2)?),
            trashed_path: r.get::<_, Option<String>>(3)?.map(PathBuf::from),
            category: r.get(4)?,
            rule_id: r.get(5)?,
            logical_bytes: r.get::<_, i64>(6)? as u64,
            allocated_bytes: r.get::<_, i64>(7)? as u64,
            status: ItemStatus::parse(&r.get::<_, String>(8)?),
            message: r.get(9)?,
            restored_at: r.get(10)?,
        })
    }

    pub fn record_scan(&self, kind: &str, item_count: u64, reclaimable: u64, duration_ms: u64) -> Result<i64> {
        let c = self.conn.lock().unwrap();
        c.execute(
            "INSERT INTO scan_runs (at, kind, item_count, reclaimable_bytes, duration_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![now(), kind, item_count as i64, reclaimable as i64, duration_ms as i64],
        )?;
        Ok(c.last_insert_rowid())
    }

    pub fn last_scan(&self, kind: Option<&str>) -> Result<Option<ScanRunRecord>> {
        let c = self.conn.lock().unwrap();
        let map = |r: &rusqlite::Row<'_>| {
            Ok(ScanRunRecord {
                id: r.get(0)?,
                at: r.get(1)?,
                kind: r.get(2)?,
                item_count: r.get::<_, i64>(3)? as u64,
                reclaimable_bytes: r.get::<_, i64>(4)? as u64,
                duration_ms: r.get::<_, i64>(5)? as u64,
            })
        };
        let q = "SELECT id, at, kind, item_count, reclaimable_bytes, duration_ms FROM scan_runs";
        Ok(match kind {
            Some(k) => c.query_row(&format!("{q} WHERE kind = ?1 ORDER BY at DESC, id DESC LIMIT 1"), [k], map).optional()?,
            None => c.query_row(&format!("{q} ORDER BY at DESC, id DESC LIMIT 1"), [], map).optional()?,
        })
    }

    /// Total bytes moved to the Trash by AURORA (all time, excluding restored items).
    pub fn lifetime_trashed_bytes(&self) -> Result<u64> {
        let c = self.conn.lock().unwrap();
        let v: Option<i64> = c.query_row("SELECT SUM(allocated_bytes) FROM transaction_items WHERE status = 'trashed'", [], |r| r.get(0))?;
        Ok(v.unwrap_or(0) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_aggregates() {
        let h = History::open_in_memory().unwrap();
        let tx = h.begin_transaction("smart-scan", "Smart Scan cleanup", Some(1000)).unwrap();
        let a = h.record_item(tx, Path::new("/a"), Some(Path::new("/T/a")), "UserCache", "user-caches", 10, 4096, ItemStatus::Trashed, "").unwrap();
        h.record_item(tx, Path::new("/b"), None, "UserCache", "user-caches", 5, 4096, ItemStatus::Skipped, "changed").unwrap();
        h.record_item(tx, Path::new("/c"), None, "UserCache", "user-caches", 5, 4096, ItemStatus::Failed, "denied").unwrap();
        h.finish_transaction(tx, Some(5096)).unwrap();
        let t = &h.transactions(10).unwrap()[0];
        assert_eq!((t.trashed_count, t.skipped_count, t.failed_count), (1, 1, 1));
        assert_eq!(t.allocated_bytes, 4096);
        assert_eq!(t.measured_free_change(), Some(4096));
        h.mark_restored(a, "restored").unwrap();
        let t = &h.transactions(10).unwrap()[0];
        assert_eq!(t.restored_count, 1);
        assert_eq!(h.items(tx).unwrap()[0].status, ItemStatus::Restored);
        assert_eq!(h.lifetime_trashed_bytes().unwrap(), 0);
    }

    #[test]
    fn persists_on_disk() {
        let t = tempfile::tempdir().unwrap();
        let db = t.path().join("sub/history.sqlite");
        {
            let h = History::open(&db).unwrap();
            h.record_scan("smart", 3, 100, 20).unwrap();
        }
        let h = History::open(&db).unwrap();
        let s = h.last_scan(Some("smart")).unwrap().unwrap();
        assert_eq!(s.item_count, 3);
        assert!(h.last_scan(Some("other")).unwrap().is_none());
    }
}
