//! Content-verified duplicate detection.
//!
//! Stages: metadata filter → size buckets → partial hash (head + tail) →
//! full BLAKE3 hash. Names are never used to decide duplication. Hard links to
//! the same inode are one file, not duplicates. Files that change while being
//! hashed are dropped. Nothing is ever selected for removal automatically.

use crate::cancel::{CancellationToken, ProgressCounters};
use crate::model::{FileIdentity, Risk, system_time_secs};
use crate::safety::SafetyPolicy;
use crate::walk::{walk, FileEntry, FileVisitor, WalkContext, WalkOptions};
use crate::Result;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

const PARTIAL_CHUNK: u64 = 16 * 1024;

#[derive(Debug, Clone)]
pub struct DuplicateOptions {
    pub roots: Vec<PathBuf>,
    pub min_size: u64,
    pub include_hidden: bool,
    pub include_package_contents: bool,
    pub exclude: Vec<PathBuf>,
    /// Concurrent hashing threads (I/O bound; keep small on spinning disks).
    pub hash_threads: usize,
}

impl Default for DuplicateOptions {
    fn default() -> Self {
        Self { roots: Vec::new(), min_size: 64 * 1024, include_hidden: false, include_package_contents: false, exclude: Vec::new(), hash_threads: 4 }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DuplicateFile {
    pub path: PathBuf,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub modified_secs: i64,
    pub identity: FileIdentity,
    pub risk: Risk,
    pub trash_eligible: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DuplicateGroup {
    pub content_hash: String,
    pub logical_bytes: u64,
    pub files: Vec<DuplicateFile>,
    /// Index into `files` of the copy AURORA suggests keeping.
    pub keep_index: usize,
    pub keep_reason: String,
    /// Space reclaimable if every other copy were removed (estimate).
    pub reclaimable_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DuplicateReport {
    pub groups: Vec<DuplicateGroup>,
    pub reclaimable_bytes: u64,
    pub files_considered: u64,
    pub bytes_hashed: u64,
    pub inaccessible: Vec<PathBuf>,
    pub duration_ms: u64,
}

#[derive(Clone)]
struct Cand {
    path: PathBuf,
    size: u64,
    allocated: u64,
    dev: u64,
    ino: u64,
    mtime: i64,
}

struct Collector<'a> {
    opts: &'a DuplicateOptions,
    out: Mutex<Vec<Cand>>,
}

impl FileVisitor for Collector<'_> {
    fn file(&self, e: &FileEntry<'_>) {
        if !e.is_regular_file() || e.hardlink_duplicate || e.logical < self.opts.min_size.max(1) {
            return;
        }
        if e.in_package && !self.opts.include_package_contents {
            return;
        }
        if !self.opts.include_hidden {
            // Only components below the scan root count (the root itself may live in a dot folder).
            let rel = self.opts.roots.iter().find_map(|r| e.path.strip_prefix(r).ok()).unwrap_or(e.path);
            if rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')) {
                return;
            }
        }
        self.out.lock().unwrap().push(Cand {
            path: e.path.to_path_buf(),
            size: e.logical,
            allocated: e.allocated,
            dev: e.metadata.dev(),
            ino: e.metadata.ino(),
            mtime: system_time_secs(e.metadata.modified().ok()),
        });
    }
}

fn partial_hash(p: &Path, size: u64) -> std::io::Result<[u8; 32]> {
    let mut f = std::fs::File::open(p)?;
    let mut h = blake3::Hasher::new();
    h.update(&size.to_le_bytes());
    let mut buf = vec![0u8; PARTIAL_CHUNK as usize];
    let n = read_full(&mut f, &mut buf)?;
    h.update(&buf[..n]);
    if size > 2 * PARTIAL_CHUNK {
        f.seek(SeekFrom::Start(size - PARTIAL_CHUNK))?;
        let n = read_full(&mut f, &mut buf)?;
        h.update(&buf[..n]);
    }
    Ok(*h.finalize().as_bytes())
}

fn read_full(f: &mut std::fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

fn full_hash(p: &Path, cancel: &CancellationToken, progress: Option<&ProgressCounters>) -> std::io::Result<Option<[u8; 32]>> {
    let mut f = std::fs::File::open(p)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        if let Some(pr) = progress {
            pr.bytes.fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
        }
    }
    Ok(Some(*h.finalize().as_bytes()))
}

fn unchanged(c: &Cand) -> bool {
    std::fs::symlink_metadata(&c.path)
        .map(|m| m.ino() == c.ino && m.dev() == c.dev && m.len() == c.size && system_time_secs(m.modified().ok()) == c.mtime)
        .unwrap_or(false)
}

/// Scores how likely a copy is the one worth keeping. Higher is better.
fn keep_score(p: &Path, mtime: i64, home: &Path) -> (i64, &'static str) {
    let s = p.to_string_lossy().to_lowercase();
    let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut score: i64 = 0;
    let mut reason = "Oldest copy, most likely the original.";
    let rel = p.strip_prefix(home).unwrap_or(p).to_string_lossy().to_lowercase();
    if rel.starts_with("downloads/") || s.contains("/.trash/") || s.contains("/caches/") || s.contains("/tmp/") {
        score -= 1000;
    } else if rel.starts_with("documents/") || rel.starts_with("pictures/") || rel.starts_with("music/") || rel.starts_with("movies/") || rel.starts_with("desktop/") {
        score += 200;
        reason = "Stored in a primary personal folder rather than Downloads or a cache.";
    }
    let stem = name.rsplit_once('.').map(|(a, _)| a).unwrap_or(&name);
    if stem.ends_with(" copy") || stem.contains(" copy ") || (stem.ends_with(')') && stem.rsplit_once(" (").is_some_and(|(_, n)| n.trim_end_matches(')').chars().all(|c| c.is_ascii_digit()))) {
        score -= 500;
    }
    score -= p.components().count() as i64; // shallower paths slightly preferred
    score -= mtime / 86_400 / 365; // older slightly preferred
    (score, reason)
}

pub fn find_duplicates(
    policy: &SafetyPolicy,
    opts: &DuplicateOptions,
    cancel: &CancellationToken,
    progress: Option<&ProgressCounters>,
) -> Result<DuplicateReport> {
    let start = Instant::now();
    let collector = Collector { opts, out: Mutex::new(Vec::new()) };
    let ctx = WalkContext::new(cancel, progress);
    let wopts = WalkOptions { exclude: opts.exclude.clone(), ..Default::default() };
    if let Some(p) = progress {
        p.set_phase("Collecting files", opts.roots.len() as u64);
    }
    for root in &opts.roots {
        match walk(root, &wopts, &ctx, &collector) {
            Ok(_) | Err(crate::AuroraError::Io { .. }) | Err(crate::AuroraError::Other(_)) => {}
            Err(e) => return Err(e),
        }
        if let Some(p) = progress {
            p.advance_phase();
        }
    }
    cancel.check()?;
    let mut all = collector.out.into_inner().unwrap();
    let files_considered = all.len() as u64;
    // Same inode reachable from two roots counts once.
    all.sort_by(|a, b| (a.dev, a.ino).cmp(&(b.dev, b.ino)));
    all.dedup_by(|a, b| a.dev == b.dev && a.ino == b.ino);

    // Stage 2: size buckets.
    let mut by_size: HashMap<u64, Vec<Cand>> = HashMap::new();
    for c in all {
        by_size.entry(c.size).or_default().push(c);
    }
    let size_groups: Vec<Vec<Cand>> = by_size.into_values().filter(|v| v.len() > 1).collect();

    let pool = rayon::ThreadPoolBuilder::new().num_threads(opts.hash_threads.max(1)).build().map_err(|e| crate::AuroraError::Other(e.to_string()))?;

    // Stage 3: partial hashes.
    let to_partial: Vec<Cand> = size_groups.into_iter().flatten().collect();
    if let Some(p) = progress {
        p.set_phase("Comparing file contents", to_partial.len() as u64);
    }
    let partials: Vec<(Cand, [u8; 32])> = pool.install(|| {
        to_partial
            .into_par_iter()
            .filter_map(|c| {
                if cancel.is_cancelled() {
                    return None;
                }
                let r = partial_hash(&c.path, c.size).ok().map(|h| (c, h));
                if let Some(p) = progress {
                    p.advance_phase();
                }
                r
            })
            .collect()
    });
    cancel.check()?;
    let mut by_partial: HashMap<(u64, [u8; 32]), Vec<Cand>> = HashMap::new();
    for (c, h) in partials {
        by_partial.entry((c.size, h)).or_default().push(c);
    }

    // Stage 4: full hashes (files ≤ 2 chunks were fully covered by the partial hash).
    let mut confirmed: Vec<(String, Vec<Cand>)> = Vec::new();
    let mut need_full: Vec<Cand> = Vec::new();
    for ((size, h), v) in by_partial {
        if v.len() < 2 {
            continue;
        }
        if size <= 2 * PARTIAL_CHUNK {
            confirmed.push((blake3::Hash::from(h).to_hex().to_string(), v));
        } else {
            need_full.extend(v);
        }
    }
    if let Some(p) = progress {
        p.set_phase("Verifying duplicates", need_full.len() as u64);
    }
    let fulls: Vec<(Cand, [u8; 32])> = pool.install(|| {
        need_full
            .into_par_iter()
            .filter_map(|c| {
                let r = match full_hash(&c.path, cancel, progress) {
                    Ok(Some(h)) if unchanged(&c) => Some((c, h)),
                    _ => None,
                };
                if let Some(p) = progress {
                    p.advance_phase();
                }
                r
            })
            .collect()
    });
    cancel.check()?;
    let bytes_hashed = fulls.iter().map(|(c, _)| c.size).sum();
    let mut by_full: HashMap<[u8; 32], Vec<Cand>> = HashMap::new();
    for (c, h) in fulls {
        by_full.entry(h).or_default().push(c);
    }
    confirmed.extend(by_full.into_iter().filter(|(_, v)| v.len() > 1).map(|(h, v)| (blake3::Hash::from(h).to_hex().to_string(), v)));

    // Build groups.
    let home = policy.layout().home.clone();
    let mut groups: Vec<DuplicateGroup> = confirmed
        .into_iter()
        .filter_map(|(hash, mut v)| {
            v.retain(unchanged);
            if v.len() < 2 {
                return None;
            }
            v.sort_by(|a, b| a.path.cmp(&b.path));
            let (keep_index, keep_reason) = v
                .iter()
                .enumerate()
                .map(|(i, c)| (i, keep_score(&c.path, c.mtime, &home)))
                .max_by_key(|(_, (s, _))| *s)
                .map(|(i, (_, r))| (i, r.to_string()))
                .unwrap_or((0, String::new()));
            let files: Vec<DuplicateFile> = v
                .iter()
                .map(|c| {
                    // Duplicates are never preselected: Yellow at minimum.
                    let verdict = policy.evaluate(&c.path, Risk::Yellow);
                    DuplicateFile {
                        path: c.path.clone(),
                        logical_bytes: c.size,
                        allocated_bytes: c.allocated,
                        modified_secs: c.mtime,
                        identity: FileIdentity::of(&c.path).unwrap_or(FileIdentity { device: c.dev, inode: c.ino, is_dir: false, modified_ns: 0, length: c.size }),
                        risk: verdict.risk,
                        trash_eligible: verdict.eligible && crate::rules::parent_writable(&c.path),
                        notes: verdict.reasons,
                    }
                })
                .collect();
            let reclaimable = files.iter().enumerate().filter(|(i, _)| *i != keep_index).map(|(_, f)| f.allocated_bytes).sum();
            Some(DuplicateGroup { content_hash: hash, logical_bytes: v[0].size, files, keep_index, keep_reason, reclaimable_bytes: reclaimable })
        })
        .collect();
    groups.sort_by(|a, b| b.reclaimable_bytes.cmp(&a.reclaimable_bytes));
    let reclaimable_bytes = groups.iter().map(|g| g.reclaimable_bytes).sum();
    Ok(DuplicateReport {
        groups,
        reclaimable_bytes,
        files_considered,
        bytes_hashed,
        inaccessible: ctx.inaccessible(),
        duration_ms: start.elapsed().as_millis() as u64,
    })
}

/// Refuses a selection that would remove every copy in a group.
pub fn selection_keeps_a_copy(group: &DuplicateGroup, selected: &[PathBuf]) -> bool {
    group.files.iter().any(|f| !selected.contains(&f.path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Layout;
    use std::fs;

    fn opts(root: &Path) -> DuplicateOptions {
        DuplicateOptions { roots: vec![root.to_path_buf()], min_size: 1, ..Default::default() }
    }

    #[test]
    fn finds_content_duplicates_not_name_matches() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().to_path_buf();
        let big: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        fs::create_dir_all(home.join("Documents")).unwrap();
        fs::create_dir_all(home.join("Downloads")).unwrap();
        fs::write(home.join("Documents/photo.raw"), &big).unwrap();
        fs::write(home.join("Downloads/photo (1).raw"), &big).unwrap();
        // Same name, different content: not a duplicate.
        fs::create_dir_all(home.join("Other")).unwrap();
        fs::write(home.join("Other/photo.raw"), vec![9u8; 200_000]).unwrap();
        // Same size, same head and tail, different middle: caught by full hash.
        let mut mid = big.clone();
        mid[100_000] ^= 0xFF;
        fs::write(home.join("Other/tricky.raw"), &mid).unwrap();
        let policy = SafetyPolicy::new(Layout::with_root(&home, t.path().join("root")));
        let r = find_duplicates(&policy, &opts(&home), &CancellationToken::new(), None).unwrap();
        assert_eq!(r.groups.len(), 1, "{:#?}", r.groups);
        let g = &r.groups[0];
        assert_eq!(g.files.len(), 2);
        assert!(g.files[g.keep_index].path.ends_with("Documents/photo.raw"));
        assert!(g.files.iter().all(|f| f.risk >= Risk::Yellow));
        assert_eq!(g.reclaimable_bytes, g.files[1 - g.keep_index].allocated_bytes);
    }

    #[test]
    fn small_files_and_hard_links() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("a"), b"hello world").unwrap();
        fs::write(t.path().join("b"), b"hello world").unwrap();
        fs::hard_link(t.path().join("a"), t.path().join("a-link")).unwrap();
        let policy = SafetyPolicy::new(Layout::new(t.path()));
        let r = find_duplicates(&policy, &opts(t.path()), &CancellationToken::new(), None).unwrap();
        assert_eq!(r.groups.len(), 1);
        assert_eq!(r.groups[0].files.len(), 2, "hard link must not be a separate duplicate");
    }

    #[test]
    fn min_size_and_hidden_filters() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("x"), b"same").unwrap();
        fs::write(t.path().join("y"), b"same").unwrap();
        fs::write(t.path().join(".h1"), vec![1u8; 100]).unwrap();
        fs::write(t.path().join(".h2"), vec![1u8; 100]).unwrap();
        let policy = SafetyPolicy::new(Layout::new(t.path()));
        let mut o = opts(t.path());
        o.min_size = 10;
        assert!(find_duplicates(&policy, &o, &CancellationToken::new(), None).unwrap().groups.is_empty());
    }

    #[test]
    fn selection_guard() {
        let f = |p: &str| DuplicateFile { path: p.into(), logical_bytes: 1, allocated_bytes: 1, modified_secs: 0, identity: FileIdentity { device: 0, inode: 0, is_dir: false, modified_ns: 0, length: 1 }, risk: Risk::Yellow, trash_eligible: true, notes: vec![] };
        let g = DuplicateGroup { content_hash: String::new(), logical_bytes: 1, files: vec![f("/a"), f("/b")], keep_index: 0, keep_reason: String::new(), reclaimable_bytes: 1 };
        assert!(selection_keeps_a_copy(&g, &["/b".into()]));
        assert!(!selection_keeps_a_copy(&g, &["/a".into(), "/b".into()]));
    }
}
