//! Parallel, symlink-safe directory traversal.
//!
//! Guarantees:
//! * symlinks are never followed (`lstat` everywhere), so cycles are impossible;
//! * traversal stays on the root's device unless told otherwise, so mount points
//!   and APFS firmlinked volumes are not double counted;
//! * each hard-linked inode (nlink > 1) contributes its size once per walk;
//! * depth is bounded;
//! * unreadable entries are counted and reported, never fatal;
//! * entries that vanish mid-walk are skipped (race-tolerant);
//! * cancellation is checked per directory.

use crate::cancel::{CancellationToken, ProgressCounters};
use crate::model::{SizeInfo, system_time_secs};
use crate::paths::looks_like_package;
use crate::{AuroraError, Result};
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_RECORDED_INACCESSIBLE: usize = 500;

#[derive(Debug, Clone)]
pub struct WalkOptions {
    pub same_device: bool,
    pub exclude: Vec<PathBuf>,
    pub max_depth: usize,
    /// Keep per-directory child nodes (needed by the storage analyzer).
    pub retain_tree: bool,
}

impl Default for WalkOptions {
    fn default() -> Self {
        Self { same_device: true, exclude: Vec::new(), max_depth: 128, retain_tree: false }
    }
}

/// Shared state for one logical walk (may span several roots).
pub struct WalkContext<'a> {
    pub cancel: &'a CancellationToken,
    pub progress: Option<&'a ProgressCounters>,
    seen_links: Mutex<HashSet<(u64, u64)>>,
    inaccessible: Mutex<Vec<PathBuf>>,
}

impl<'a> WalkContext<'a> {
    pub fn new(cancel: &'a CancellationToken, progress: Option<&'a ProgressCounters>) -> Self {
        Self { cancel, progress, seen_links: Mutex::new(HashSet::new()), inaccessible: Mutex::new(Vec::new()) }
    }

    pub fn inaccessible(&self) -> Vec<PathBuf> {
        self.inaccessible.lock().unwrap().clone()
    }

    fn record_inaccessible(&self, p: &Path) {
        if let Some(pr) = self.progress {
            pr.add_error();
        }
        let mut v = self.inaccessible.lock().unwrap();
        if v.len() < MAX_RECORDED_INACCESSIBLE {
            v.push(p.to_path_buf());
        }
    }

    /// Returns `true` the first time an inode is seen. Only called for nlink > 1.
    fn first_sighting(&self, dev: u64, ino: u64) -> bool {
        self.seen_links.lock().unwrap().insert((dev, ino))
    }
}

/// A regular file (or symlink, or special file) encountered during a walk.
pub struct FileEntry<'a> {
    pub path: &'a Path,
    pub metadata: &'a Metadata,
    pub logical: u64,
    pub allocated: u64,
    /// This inode was already counted elsewhere (additional hard link).
    pub hardlink_duplicate: bool,
    /// The file lives inside a package directory (e.g. an .app bundle).
    pub in_package: bool,
}

impl FileEntry<'_> {
    pub fn is_regular_file(&self) -> bool {
        self.metadata.file_type().is_file()
    }
    pub fn modified_secs(&self) -> i64 {
        system_time_secs(self.metadata.modified().ok())
    }
}

/// Observes files during a walk. Must be cheap and thread-safe.
pub trait FileVisitor: Sync {
    fn file(&self, _entry: &FileEntry<'_>) {}
}

pub struct NoopVisitor;
impl FileVisitor for NoopVisitor {}

#[derive(Debug, Clone, Default)]
pub struct DirNode {
    pub name: String,
    pub size: SizeInfo,
    pub newest_modified_secs: i64,
    pub is_package: bool,
    pub children: Vec<DirNode>,
}

/// Measures a path (file or directory). Symlinks are measured as links.
pub fn measure(path: &Path, opts: &WalkOptions, ctx: &WalkContext<'_>, visitor: &dyn FileVisitor) -> Result<DirNode> {
    let md = std::fs::symlink_metadata(path).map_err(|e| AuroraError::io(path, e))?;
    if md.is_dir() {
        walk(path, opts, ctx, visitor)
    } else {
        let mut node = DirNode { name: crate::model::file_name_lossy(path), ..Default::default() };
        account_file(path, &md, false, ctx, visitor, &mut node);
        Ok(node)
    }
}

/// Walks a directory tree. Returns `Err(Cancelled)` if cancelled.
pub fn walk(root: &Path, opts: &WalkOptions, ctx: &WalkContext<'_>, visitor: &dyn FileVisitor) -> Result<DirNode> {
    let md = std::fs::symlink_metadata(root).map_err(|e| AuroraError::io(root, e))?;
    if !md.is_dir() {
        return Err(AuroraError::Other(format!("not a directory: {}", root.display())));
    }
    let node = walk_dir(root, md.dev(), 0, looks_like_package(root), opts, ctx, visitor);
    ctx.cancel.check()?;
    let mut node = node;
    node.name = crate::model::file_name_lossy(root);
    Ok(node)
}

fn is_excluded(p: &Path, opts: &WalkOptions) -> bool {
    opts.exclude.iter().any(|e| p.starts_with(e))
}

fn account_file(path: &Path, md: &Metadata, in_package: bool, ctx: &WalkContext<'_>, visitor: &dyn FileVisitor, node: &mut DirNode) {
    let ft = md.file_type();
    let mut logical = if ft.is_file() || ft.is_symlink() { md.len() } else { 0 };
    let mut allocated = md.blocks() * 512;
    let mut dup = false;
    if ft.is_file() && md.nlink() > 1 && !ctx.first_sighting(md.dev(), md.ino()) {
        dup = true;
        logical = 0;
        allocated = 0;
    }
    node.size.logical += logical;
    node.size.allocated += allocated;
    node.size.file_count += 1;
    node.newest_modified_secs = node.newest_modified_secs.max(system_time_secs(md.modified().ok()));
    if let Some(p) = ctx.progress {
        p.add_file(allocated);
    }
    visitor.file(&FileEntry { path, metadata: md, logical, allocated, hardlink_duplicate: dup, in_package });
}

fn walk_dir(
    dir: &Path,
    root_dev: u64,
    depth: usize,
    in_package: bool,
    opts: &WalkOptions,
    ctx: &WalkContext<'_>,
    visitor: &dyn FileVisitor,
) -> DirNode {
    let mut node = DirNode { is_package: looks_like_package(dir), ..Default::default() };
    node.size.dir_count = 1;
    if ctx.cancel.is_cancelled() {
        return node;
    }
    if let Some(p) = ctx.progress {
        p.add_dir();
        p.set_current(dir);
    }
    if depth > opts.max_depth {
        node.size.unreadable += 1;
        ctx.record_inaccessible(dir);
        return node;
    }
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) => {
            // A directory that vanished between listing and opening is not an error worth showing.
            if e.kind() != std::io::ErrorKind::NotFound {
                node.size.unreadable += 1;
                ctx.record_inaccessible(dir);
            }
            return node;
        }
    };

    let mut subdirs: Vec<(PathBuf, bool)> = Vec::new();
    for entry in rd {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => {
                node.size.unreadable += 1;
                continue;
            }
        };
        let path = entry.path();
        if is_excluded(&path, opts) {
            continue;
        }
        // DirEntry::metadata does not traverse symlinks on Unix.
        let md = match entry.metadata() {
            Ok(m) => m,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    node.size.unreadable += 1;
                    ctx.record_inaccessible(&path);
                }
                continue;
            }
        };
        if md.is_dir() {
            if opts.same_device && md.dev() != root_dev {
                continue; // mount point or separate volume
            }
            let pkg = in_package || looks_like_package(&path);
            subdirs.push((path, pkg));
        } else {
            account_file(&path, &md, in_package, ctx, visitor, &mut node);
        }
    }

    let children: Vec<DirNode> = subdirs
        .par_iter()
        .map(|(p, pkg)| {
            let mut child = walk_dir(p, root_dev, depth + 1, *pkg, opts, ctx, visitor);
            child.name = crate::model::file_name_lossy(p);
            child
        })
        .collect();

    for c in &children {
        node.size.add(&c.size);
        node.newest_modified_secs = node.newest_modified_secs.max(c.newest_modified_secs);
    }
    if opts.retain_tree {
        node.children = children;
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn ctx_walk(p: &Path, opts: &WalkOptions) -> (DirNode, Vec<PathBuf>) {
        let c = CancellationToken::new();
        let ctx = WalkContext::new(&c, None);
        let n = walk(p, opts, &ctx, &NoopVisitor).unwrap();
        (n, ctx.inaccessible())
    }

    #[test]
    fn sums_files_and_dirs() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("a/b")).unwrap();
        fs::write(t.path().join("a/x"), vec![0u8; 1000]).unwrap();
        fs::write(t.path().join("a/b/y"), vec![0u8; 3000]).unwrap();
        let (n, _) = ctx_walk(t.path(), &WalkOptions::default());
        assert_eq!(n.size.logical, 4000);
        assert_eq!(n.size.file_count, 2);
        assert_eq!(n.size.dir_count, 3);
    }

    #[test]
    fn symlinks_not_followed_and_cycles_safe() {
        let t = tempfile::tempdir().unwrap();
        let big = tempfile::tempdir().unwrap();
        fs::write(big.path().join("huge"), vec![0u8; 50_000]).unwrap();
        fs::create_dir(t.path().join("d")).unwrap();
        std::os::unix::fs::symlink(big.path(), t.path().join("d/link_out")).unwrap();
        std::os::unix::fs::symlink(t.path(), t.path().join("d/loop")).unwrap();
        let (n, _) = ctx_walk(t.path(), &WalkOptions::default());
        assert!(n.size.logical < 50_000, "symlink target must not be counted");
        assert_eq!(n.size.file_count, 2); // the two links themselves
    }

    #[test]
    fn hard_links_counted_once() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("orig"), vec![1u8; 10_000]).unwrap();
        fs::hard_link(t.path().join("orig"), t.path().join("link")).unwrap();
        let (n, _) = ctx_walk(t.path(), &WalkOptions::default());
        assert_eq!(n.size.logical, 10_000);
        assert_eq!(n.size.file_count, 2);
    }

    #[test]
    fn unreadable_directory_reported() {
        if unsafe { libc::geteuid() } == 0 {
            return; // root bypasses permission bits
        }
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let locked = t.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::write(locked.join("secret"), b"x").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let (n, inacc) = ctx_walk(t.path(), &WalkOptions::default());
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(n.size.unreadable, 1);
        assert_eq!(inacc, vec![locked]);
    }

    #[test]
    fn exclusions_and_depth_limit() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("skip")).unwrap();
        fs::write(t.path().join("skip/f"), vec![0u8; 500]).unwrap();
        fs::create_dir_all(t.path().join("d1/d2/d3")).unwrap();
        fs::write(t.path().join("d1/d2/d3/deep"), vec![0u8; 700]).unwrap();
        let opts = WalkOptions { exclude: vec![t.path().join("skip")], max_depth: 1, ..Default::default() };
        let (n, _) = ctx_walk(t.path(), &opts);
        assert_eq!(n.size.logical, 0);
        assert!(n.size.unreadable >= 1);
    }

    #[test]
    fn cancellation_returns_error() {
        let t = tempfile::tempdir().unwrap();
        let c = CancellationToken::new();
        c.cancel();
        let ctx = WalkContext::new(&c, None);
        assert!(matches!(walk(t.path(), &WalkOptions::default(), &ctx, &NoopVisitor), Err(AuroraError::Cancelled)));
    }

    #[test]
    fn retained_tree() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("a")).unwrap();
        fs::write(t.path().join("a/f"), vec![0u8; 10]).unwrap();
        let (n, _) = ctx_walk(t.path(), &WalkOptions { retain_tree: true, ..Default::default() });
        assert_eq!(n.children.len(), 1);
        assert_eq!(n.children[0].name, "a");
        assert_eq!(n.children[0].size.logical, 10);
    }
}
