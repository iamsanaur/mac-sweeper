//! Executes reviewed cleanup selections.
//!
//! Contract:
//! * Items only ever go to the Trash, through a [`Trasher`] the platform
//!   provides (`FileManager.trashItem` on macOS). There is no permanent delete.
//! * Each item is re-validated by the [`SafetyPolicy`] immediately before it
//!   moves; Red items are refused, Yellow items need explicit confirmation.
//! * Each item's identity (device, inode, size, mtime) must still match what
//!   the user reviewed, so a file replaced or rewritten after the scan is skipped.
//! * One failure never aborts the transaction; every outcome is logged.
//! * Restoring moves an item back only if its original location is free.

use crate::cancel::CancellationToken;
use crate::history::{History, ItemStatus};
use crate::model::{Category, FileIdentity, Risk};
use crate::safety::SafetyPolicy;
use crate::Result;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Moves one item to the Trash. Returns where it ended up, when known.
pub trait Trasher: Send + Sync {
    fn trash(&self, path: &Path) -> std::result::Result<Option<PathBuf>, String>;
}

/// A trasher that moves items into a directory. Used by tests and the Linux
/// development build; the macOS app uses `FileManager.trashItem` instead.
pub struct DirectoryTrasher {
    pub dir: PathBuf,
}

impl Trasher for DirectoryTrasher {
    fn trash(&self, path: &Path) -> std::result::Result<Option<PathBuf>, String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let name = path.file_name().ok_or("no file name")?.to_string_lossy().into_owned();
        let mut dest = self.dir.join(&name);
        let mut n = 1;
        while std::fs::symlink_metadata(&dest).is_ok() {
            n += 1;
            dest = self.dir.join(format!("{name} {n}"));
        }
        std::fs::rename(path, &dest).map_err(|e| e.to_string())?;
        Ok(Some(dest))
    }
}

#[derive(Debug, Clone)]
pub struct CleanupRequest {
    pub path: PathBuf,
    /// Identity captured at scan time. Requests without one are refused.
    pub identity: Option<FileIdentity>,
    pub proposed_risk: Risk,
    pub category: Category,
    pub rule_id: String,
    /// The user explicitly selected this item (required for Yellow items).
    pub user_confirmed: bool,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub enum Outcome {
    Trashed { trashed_path: Option<PathBuf> },
    Skipped { reason: String },
    Failed { error: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemResult {
    pub path: PathBuf,
    pub outcome: Outcome,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CleanupReport {
    pub transaction_id: i64,
    pub results: Vec<ItemResult>,
    pub trashed_count: u64,
    pub skipped_count: u64,
    pub failed_count: u64,
    /// Sum of the allocated size of items moved to the Trash. Space is only
    /// returned to the volume when the Trash is emptied.
    pub moved_allocated_bytes: u64,
    pub moved_logical_bytes: u64,
    pub free_before: Option<u64>,
    pub free_after: Option<u64>,
}

/// Validation without side effects: why would this request be refused?
pub fn preflight(policy: &SafetyPolicy, r: &CleanupRequest) -> std::result::Result<(), String> {
    let Some(expected) = r.identity else {
        return Err("No scan record for this item; scan again before cleaning.".into());
    };
    let verdict = policy.evaluate(&r.path, r.proposed_risk);
    if !verdict.eligible {
        let why = verdict.reasons.first().cloned().unwrap_or_else(|| "Protected by AURORA's safety rules.".into());
        return Err(why);
    }
    if verdict.risk == Risk::Yellow && !r.user_confirmed {
        return Err("Needs your explicit confirmation.".into());
    }
    match FileIdentity::of(&r.path) {
        Err(_) => Err("The item no longer exists.".into()),
        Ok(cur) if !expected.matches(&cur) => Err("The item changed after it was scanned. Scan again to review it.".into()),
        Ok(_) => Ok(()),
    }
}

/// Runs a cleanup transaction.
#[allow(clippy::too_many_arguments)]
pub fn execute(
    policy: &SafetyPolicy,
    history: &History,
    kind: &str,
    title: &str,
    requests: &[CleanupRequest],
    trasher: &dyn Trasher,
    free_space: &dyn Fn() -> Option<u64>,
    cancel: &CancellationToken,
) -> Result<CleanupReport> {
    let free_before = free_space();
    let tx = history.begin_transaction(kind, title, free_before)?;
    let mut report = CleanupReport {
        transaction_id: tx,
        results: Vec::with_capacity(requests.len()),
        trashed_count: 0,
        skipped_count: 0,
        failed_count: 0,
        moved_allocated_bytes: 0,
        moved_logical_bytes: 0,
        free_before,
        free_after: None,
    };
    // Process parents before children; if a parent moves, its children are skipped.
    let mut ordered: Vec<&CleanupRequest> = requests.iter().collect();
    ordered.sort_by(|a, b| a.path.cmp(&b.path));
    let mut moved: Vec<PathBuf> = Vec::new();

    for r in ordered {
        let outcome = if cancel.is_cancelled() {
            Outcome::Skipped { reason: "Cleanup was stopped before this item.".into() }
        } else if moved.iter().any(|m| r.path.starts_with(m)) {
            Outcome::Skipped { reason: "Already moved together with its enclosing folder.".into() }
        } else {
            match preflight(policy, r) {
                Err(reason) => Outcome::Skipped { reason },
                Ok(()) => match trasher.trash(&r.path) {
                    Ok(dest) => {
                        moved.push(r.path.clone());
                        Outcome::Trashed { trashed_path: dest }
                    }
                    Err(error) => Outcome::Failed { error },
                },
            }
        };
        let (status, trashed, msg) = match &outcome {
            Outcome::Trashed { trashed_path } => {
                report.trashed_count += 1;
                report.moved_allocated_bytes += r.allocated_bytes;
                report.moved_logical_bytes += r.logical_bytes;
                (ItemStatus::Trashed, trashed_path.as_deref(), String::new())
            }
            Outcome::Skipped { reason } => {
                report.skipped_count += 1;
                (ItemStatus::Skipped, None, reason.clone())
            }
            Outcome::Failed { error } => {
                report.failed_count += 1;
                (ItemStatus::Failed, None, error.clone())
            }
        };
        history.record_item(tx, &r.path, trashed, &format!("{:?}", r.category), &r.rule_id, r.logical_bytes, r.allocated_bytes, status, &msg)?;
        report.results.push(ItemResult { path: r.path.clone(), outcome, logical_bytes: r.logical_bytes, allocated_bytes: r.allocated_bytes });
    }
    report.free_after = free_space();
    history.finish_transaction(tx, report.free_after)?;
    Ok(report)
}

#[derive(Debug, Clone, Serialize)]
pub struct RestoreResult {
    pub item_id: i64,
    pub original_path: PathBuf,
    pub restored: bool,
    pub message: String,
}

/// Moves trashed items of a transaction back to where they came from.
/// `item_ids = None` restores every restorable item of the transaction.
pub fn restore(history: &History, transaction_id: i64, item_ids: Option<&[i64]>) -> Result<Vec<RestoreResult>> {
    let mut out = Vec::new();
    for item in history.items(transaction_id)? {
        if let Some(ids) = item_ids {
            if !ids.contains(&item.id) {
                continue;
            }
        }
        if item.status != ItemStatus::Trashed {
            continue;
        }
        let res = |restored: bool, message: String| RestoreResult { item_id: item.id, original_path: item.original_path.clone(), restored, message };
        let Some(trashed) = item.trashed_path.as_ref() else {
            out.push(res(false, "The Trash location was not recorded. Use Finder's Put Back instead.".into()));
            continue;
        };
        if std::fs::symlink_metadata(trashed).is_err() {
            out.push(res(false, "No longer in the Trash. It may have been emptied or put back already.".into()));
            continue;
        }
        if std::fs::symlink_metadata(&item.original_path).is_ok() {
            out.push(res(false, "Something already exists at the original location.".into()));
            continue;
        }
        match item.original_path.parent() {
            Some(p) if p.is_dir() => {}
            _ => {
                out.push(res(false, "The original folder no longer exists.".into()));
                continue;
            }
        }
        match std::fs::rename(trashed, &item.original_path) {
            Ok(()) => {
                history.mark_restored(item.id, "Restored to its original location.")?;
                out.push(res(true, "Restored to its original location.".into()));
            }
            Err(e) => out.push(res(false, format!("Could not move it back: {e}"))),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Layout;
    use std::fs;
    use std::sync::Mutex;

    struct Env {
        _t: tempfile::TempDir,
        home: PathBuf,
        trash: PathBuf,
        policy: SafetyPolicy,
        history: History,
    }

    fn env() -> Env {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        fs::create_dir_all(home.join("Library/Caches")).unwrap();
        let trash = t.path().join("trash");
        let policy = SafetyPolicy::new(Layout::with_root(&home, t.path().join("root")));
        Env { home, trash, policy, history: History::open_in_memory().unwrap(), _t: t }
    }

    fn req(p: &Path, risk: Risk, confirmed: bool) -> CleanupRequest {
        CleanupRequest {
            path: p.to_path_buf(),
            identity: FileIdentity::of(p).ok(),
            proposed_risk: risk,
            category: Category::ApplicationCache,
            rule_id: "test".into(),
            user_confirmed: confirmed,
            logical_bytes: 10,
            allocated_bytes: 4096,
        }
    }

    fn run(e: &Env, reqs: &[CleanupRequest], trasher: &dyn Trasher) -> CleanupReport {
        execute(&e.policy, &e.history, "test", "Test", reqs, trasher, &|| None, &CancellationToken::new()).unwrap()
    }

    #[test]
    fn trashes_green_and_restores() {
        let e = env();
        let c = e.home.join("Library/Caches/com.example.app");
        fs::create_dir_all(&c).unwrap();
        fs::write(c.join("blob"), b"data").unwrap();
        let rep = run(&e, &[req(&c, Risk::Green, false)], &DirectoryTrasher { dir: e.trash.clone() });
        assert_eq!(rep.trashed_count, 1, "{:?}", rep.results);
        assert!(!c.exists());
        let restored = restore(&e.history, rep.transaction_id, None).unwrap();
        assert!(restored[0].restored, "{:?}", restored);
        assert_eq!(fs::read(c.join("blob")).unwrap(), b"data");
        // Second restore is a no-op.
        assert!(restore(&e.history, rep.transaction_id, None).unwrap().is_empty());
    }

    #[test]
    fn red_items_never_trashed_even_if_caller_claims_green() {
        let e = env();
        let kc = e.home.join("Library/Keychains/login.keychain-db");
        fs::create_dir_all(kc.parent().unwrap()).unwrap();
        fs::write(&kc, b"secret").unwrap();
        let caches = e.home.join("Library/Caches");
        let rep = run(&e, &[req(&kc, Risk::Green, true), req(&caches, Risk::Green, true), req(&e.home, Risk::Green, true)], &DirectoryTrasher { dir: e.trash.clone() });
        assert_eq!(rep.trashed_count, 0);
        assert_eq!(rep.skipped_count, 3);
        assert!(kc.exists() && caches.exists());
    }

    #[test]
    fn yellow_requires_confirmation() {
        let e = env();
        let doc = e.home.join("Documents/a.txt");
        fs::create_dir_all(doc.parent().unwrap()).unwrap();
        fs::write(&doc, b"x").unwrap();
        let rep = run(&e, &[req(&doc, Risk::Yellow, false)], &DirectoryTrasher { dir: e.trash.clone() });
        assert_eq!(rep.skipped_count, 1);
        assert!(doc.exists());
        let rep = run(&e, &[req(&doc, Risk::Yellow, true)], &DirectoryTrasher { dir: e.trash.clone() });
        assert_eq!(rep.trashed_count, 1);
    }

    #[test]
    fn modified_or_replaced_after_scan_is_skipped() {
        let e = env();
        let f = e.home.join("Library/Caches/file.bin");
        fs::write(&f, b"original").unwrap();
        let r = req(&f, Risk::Green, false);
        fs::write(&f, b"rewritten with different length").unwrap();
        let rep = run(&e, &[r], &DirectoryTrasher { dir: e.trash.clone() });
        assert_eq!(rep.skipped_count, 1);
        assert!(f.exists());

        let d = e.home.join("Library/Caches/dir");
        fs::create_dir(&d).unwrap();
        let r = req(&d, Risk::Green, false);
        fs::remove_dir(&d).unwrap();
        fs::create_dir(&d).unwrap(); // same path, new inode (usually)
        let new_ino = FileIdentity::of(&d).unwrap().inode;
        let rep = run(&e, &[r.clone()], &DirectoryTrasher { dir: e.trash.clone() });
        if new_ino != r.identity.unwrap().inode {
            assert_eq!(rep.skipped_count, 1);
        }
    }

    #[test]
    fn vanished_item_skipped_and_missing_identity_refused() {
        let e = env();
        let f = e.home.join("Library/Caches/gone");
        fs::write(&f, b"x").unwrap();
        let r = req(&f, Risk::Green, false);
        fs::remove_file(&f).unwrap();
        let mut r2 = r.clone();
        r2.path = e.home.join("Library/Caches/noid");
        fs::write(&r2.path, b"y").unwrap();
        r2.identity = None;
        let rep = run(&e, &[r, r2], &DirectoryTrasher { dir: e.trash.clone() });
        assert_eq!(rep.skipped_count, 2);
    }

    struct FlakyTrasher {
        inner: DirectoryTrasher,
        fail_on: String,
        calls: Mutex<u32>,
    }
    impl Trasher for FlakyTrasher {
        fn trash(&self, p: &Path) -> std::result::Result<Option<PathBuf>, String> {
            *self.calls.lock().unwrap() += 1;
            if p.ends_with(&self.fail_on) {
                return Err("Operation not permitted".into());
            }
            self.inner.trash(p)
        }
    }

    #[test]
    fn partial_failure_continues_and_is_logged() {
        let e = env();
        let mut reqs = Vec::new();
        for n in ["a", "b", "c"] {
            let p = e.home.join("Library/Caches").join(n);
            fs::write(&p, n).unwrap();
            reqs.push(req(&p, Risk::Green, false));
        }
        let t = FlakyTrasher { inner: DirectoryTrasher { dir: e.trash.clone() }, fail_on: "b".into(), calls: Mutex::new(0) };
        let rep = run(&e, &reqs, &t);
        assert_eq!((rep.trashed_count, rep.failed_count), (2, 1));
        assert_eq!(*t.calls.lock().unwrap(), 3);
        let items = e.history.items(rep.transaction_id).unwrap();
        assert_eq!(items.len(), 3);
        assert!(items.iter().any(|i| i.status == ItemStatus::Failed && i.message.contains("not permitted")));
    }

    #[test]
    fn nested_selection_moves_parent_once() {
        let e = env();
        let p = e.home.join("Library/Caches/parent");
        fs::create_dir_all(p.join("child")).unwrap();
        let rep = run(&e, &[req(&p.join("child"), Risk::Green, false), req(&p, Risk::Green, false)], &DirectoryTrasher { dir: e.trash.clone() });
        assert_eq!(rep.trashed_count, 1);
        assert_eq!(rep.skipped_count, 1);
    }

    #[test]
    fn restore_refuses_to_overwrite() {
        let e = env();
        let f = e.home.join("Library/Caches/x");
        fs::write(&f, b"old").unwrap();
        let rep = run(&e, &[req(&f, Risk::Green, false)], &DirectoryTrasher { dir: e.trash.clone() });
        fs::write(&f, b"new").unwrap();
        let r = restore(&e.history, rep.transaction_id, None).unwrap();
        assert!(!r[0].restored);
        assert_eq!(fs::read(&f).unwrap(), b"new");
    }

    #[test]
    fn cancellation_skips_remaining() {
        let e = env();
        let p = e.home.join("Library/Caches/a");
        fs::write(&p, b"a").unwrap();
        let c = CancellationToken::new();
        c.cancel();
        let rep = execute(&e.policy, &e.history, "t", "t", &[req(&p, Risk::Green, false)], &DirectoryTrasher { dir: e.trash.clone() }, &|| None, &c).unwrap();
        assert_eq!(rep.skipped_count, 1);
        assert!(p.exists());
    }
}
