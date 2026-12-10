//! Large & old file finder. Results are always "Review": a file is never
//! junk just because it is big or old.

use crate::analyzer::FileKind;
use crate::cancel::{CancellationToken, ProgressCounters};
use crate::model::*;
use crate::safety::SafetyPolicy;
use crate::walk::{walk, FileEntry, FileVisitor, WalkContext, WalkOptions};
use crate::Result;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct LargeFileFilter {
    pub roots: Vec<PathBuf>,
    pub min_size: u64,
    /// Only files not modified for at least this many days.
    pub min_age_days: Option<u32>,
    pub kinds: Option<Vec<FileKind>>,
    pub include_package_contents: bool,
    pub exclude: Vec<PathBuf>,
    pub limit: usize,
}

impl Default for LargeFileFilter {
    fn default() -> Self {
        Self { roots: vec![], min_size: 100 * 1024 * 1024, min_age_days: None, kinds: None, include_package_contents: false, exclude: vec![], limit: 1000 }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LargeFile {
    pub item: ScanItem,
    pub kind: FileKind,
}

#[derive(Debug, Clone, Serialize)]
pub struct LargeFileReport {
    pub files: Vec<LargeFile>,
    pub total_allocated_bytes: u64,
    pub inaccessible: Vec<PathBuf>,
    pub duration_ms: u64,
}

struct Collect<'a> {
    f: &'a LargeFileFilter,
    now: i64,
    out: Mutex<Vec<(PathBuf, u64, u64, i64, FileKind)>>,
}

impl FileVisitor for Collect<'_> {
    fn file(&self, e: &FileEntry<'_>) {
        if !e.is_regular_file() || e.hardlink_duplicate || e.logical < self.f.min_size {
            return;
        }
        if e.in_package && !self.f.include_package_contents {
            return;
        }
        let mtime = e.modified_secs();
        if let Some(days) = self.f.min_age_days {
            if self.now - mtime < days as i64 * 86_400 {
                return;
            }
        }
        let kind = FileKind::of(e.path, e.in_package);
        if let Some(k) = &self.f.kinds {
            if !k.contains(&kind) {
                return;
            }
        }
        self.out.lock().unwrap().push((e.path.to_path_buf(), e.logical, e.allocated, mtime, kind));
    }
}

pub fn find(policy: &SafetyPolicy, f: &LargeFileFilter, cancel: &CancellationToken, progress: Option<&ProgressCounters>) -> Result<LargeFileReport> {
    let start = Instant::now();
    let now = system_time_secs(Some(std::time::SystemTime::now()));
    let c = Collect { f, now, out: Mutex::new(Vec::new()) };
    let ctx = WalkContext::new(cancel, progress);
    let wopts = WalkOptions { exclude: f.exclude.clone(), ..Default::default() };
    for r in &f.roots {
        match walk(r, &wopts, &ctx, &c) {
            Err(crate::AuroraError::Cancelled) => return Err(crate::AuroraError::Cancelled),
            _ => {}
        }
    }
    let mut raw = c.out.into_inner().unwrap();
    raw.sort_by(|a, b| b.2.cmp(&a.2));
    raw.truncate(f.limit);
    let files: Vec<LargeFile> = raw
        .into_iter()
        .map(|(path, logical, allocated, mtime, kind)| {
            let v = policy.evaluate(&path, Risk::Yellow);
            let eligible = v.eligible && crate::rules::parent_writable(&path);
            let age_days = (now - mtime) / 86_400;
            let category = if f.min_age_days.is_some() { Category::OldFile } else { Category::LargeFile };
            let explanation = format!(
                "{} {}, last modified {}. Size and age alone don't make a file unnecessary — open it or check where it came from before removing it.",
                kind.title().trim_end_matches('s'),
                crate::explain::format_bytes(allocated),
                crate::explain::format_age_days(age_days)
            );
            LargeFile {
                kind,
                item: ScanItem {
                    name: file_name_lossy(&path),
                    identity: FileIdentity::of(&path).ok(),
                    path,
                    size: SizeInfo { logical, allocated, file_count: 1, dir_count: 0, unreadable: 0 },
                    modified_secs: mtime,
                    category,
                    rule_id: "large-old-files".into(),
                    owner_app: None,
                    risk: v.risk,
                    recommendation: if eligible { Recommendation::Review } else { Recommendation::Keep },
                    explanation,
                    safety_notes: v.reasons,
                    regenerable: false,
                    trash_eligible: eligible,
                    accessible: true,
                },
            }
        })
        .collect();
    Ok(LargeFileReport {
        total_allocated_bytes: files.iter().map(|f| f.item.size.allocated).sum(),
        files,
        inaccessible: ctx.inaccessible(),
        duration_ms: start.elapsed().as_millis() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Layout;
    use std::fs;

    #[test]
    fn filters_by_size_age_kind_and_never_preselects() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().to_path_buf();
        fs::create_dir_all(home.join("Movies")).unwrap();
        fs::write(home.join("Movies/new.mov"), vec![0u8; 5000]).unwrap();
        fs::write(home.join("Movies/old.mov"), vec![0u8; 6000]).unwrap();
        fs::write(home.join("Movies/old.pdf"), vec![0u8; 7000]).unwrap();
        fs::write(home.join("Movies/tiny.mov"), vec![0u8; 10]).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(400 * 86_400);
        for n in ["old.mov", "old.pdf"] {
            fs::File::options().write(true).open(home.join("Movies").join(n)).unwrap().set_modified(old).unwrap();
        }
        let policy = SafetyPolicy::new(Layout::with_root(&home, t.path().join("r")));
        let mut f = LargeFileFilter { roots: vec![home.clone()], min_size: 1000, ..Default::default() };
        let r = find(&policy, &f, &CancellationToken::new(), None).unwrap();
        assert_eq!(r.files.len(), 3);
        assert!(r.files.iter().all(|x| x.item.recommendation != Recommendation::MoveToTrash));
        f.min_age_days = Some(365);
        assert_eq!(find(&policy, &f, &CancellationToken::new(), None).unwrap().files.len(), 2);
        f.kinds = Some(vec![FileKind::Video]);
        let r = find(&policy, &f, &CancellationToken::new(), None).unwrap();
        assert_eq!(r.files.len(), 1);
        assert_eq!(r.files[0].item.category, Category::OldFile);
    }
}
