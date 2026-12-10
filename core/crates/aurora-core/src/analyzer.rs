//! Storage Intelligence: a navigable size tree of a folder or volume, plus
//! largest files, file-type distribution and age distribution.
//!
//! Directory totals are computed bottom-up from files, each inode counted once,
//! so a parent is never the sum of overlapping child totals.

use crate::cancel::{CancellationToken, ProgressCounters};
use crate::model::{system_time_secs, SizeInfo};
use crate::walk::{walk, DirNode, FileEntry, FileVisitor, WalkContext, WalkOptions};
use crate::Result;
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum FileKind {
    Image,
    Video,
    Audio,
    Document,
    Archive,
    DiskImage,
    Code,
    Application,
    Other,
}

pub const ALL_KINDS: [FileKind; 9] = [
    FileKind::Image, FileKind::Video, FileKind::Audio, FileKind::Document, FileKind::Archive,
    FileKind::DiskImage, FileKind::Code, FileKind::Application, FileKind::Other,
];

impl FileKind {
    pub fn of(path: &Path, in_package: bool) -> FileKind {
        if in_package {
            return FileKind::Application;
        }
        let Some(ext) = crate::paths::extension_lower(path) else { return FileKind::Other };
        match ext.as_str() {
            "jpg" | "jpeg" | "png" | "heic" | "heif" | "gif" | "tif" | "tiff" | "bmp" | "webp" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "psd" | "svg" | "avif" => FileKind::Image,
            "mov" | "mp4" | "m4v" | "avi" | "mkv" | "webm" | "mts" | "braw" | "r3d" | "wmv" | "flv" | "prproj" => FileKind::Video,
            "mp3" | "m4a" | "aac" | "wav" | "aif" | "aiff" | "flac" | "alac" | "ogg" | "opus" | "caf" => FileKind::Audio,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "pages" | "numbers" | "key" | "txt" | "rtf" | "md" | "csv" | "epub" | "odt" => FileKind::Document,
            "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "rar" | "7z" | "zst" | "lz4" => FileKind::Archive,
            "dmg" | "iso" | "img" | "pkg" | "mpkg" | "xip" | "sparseimage" | "sparsebundle" | "vmdk" | "qcow2" | "vdi" | "ipsw" => FileKind::DiskImage,
            "swift" | "rs" | "c" | "h" | "m" | "mm" | "cpp" | "hpp" | "js" | "ts" | "tsx" | "jsx" | "py" | "rb" | "go" | "java" | "kt" | "json" | "yml" | "yaml" | "toml" | "html" | "css" | "o" | "a" | "dylib" | "so" | "class" | "jar" | "pyc" => FileKind::Code,
            "app" => FileKind::Application,
            _ => FileKind::Other,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            FileKind::Image => "Images",
            FileKind::Video => "Video",
            FileKind::Audio => "Audio",
            FileKind::Document => "Documents",
            FileKind::Archive => "Archives",
            FileKind::DiskImage => "Disk Images & Installers",
            FileKind::Code => "Code & Build Files",
            FileKind::Application => "Apps & Bundles",
            FileKind::Other => "Other",
        }
    }

    fn index(self) -> usize {
        ALL_KINDS.iter().position(|k| *k == self).unwrap()
    }
}

/// Age buckets by last modification.
pub const AGE_BUCKETS: [(&str, i64); 5] = [
    ("Last 30 days", 30),
    ("1–3 months", 90),
    ("3–12 months", 365),
    ("1–2 years", 730),
    ("Over 2 years", i64::MAX),
];

#[derive(Debug, Clone, Serialize)]
pub struct Bucket {
    pub label: String,
    pub file_count: u64,
    pub allocated_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LargeFileRecord {
    pub path: PathBuf,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub modified_secs: i64,
    pub kind: FileKind,
}

#[derive(Debug, Clone, Serialize)]
pub struct Node {
    pub id: usize,
    pub parent: Option<usize>,
    pub name: String,
    pub size: SizeInfo,
    pub newest_modified_secs: i64,
    pub is_package: bool,
    /// Child directory ids, largest first.
    pub children: Vec<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Analysis {
    pub root: PathBuf,
    pub nodes: Vec<Node>,
    pub largest_files: Vec<LargeFileRecord>,
    pub kinds: Vec<Bucket>,
    pub ages: Vec<Bucket>,
    pub inaccessible: Vec<PathBuf>,
    pub duration_ms: u64,
}

impl Analysis {
    pub fn root_node(&self) -> &Node {
        &self.nodes[0]
    }

    pub fn path_of(&self, id: usize) -> PathBuf {
        let mut names = Vec::new();
        let mut cur = Some(id);
        while let Some(i) = cur {
            if i == 0 {
                break;
            }
            names.push(self.nodes[i].name.as_str());
            cur = self.nodes[i].parent;
        }
        let mut p = self.root.clone();
        for n in names.iter().rev() {
            p.push(n);
        }
        p
    }

    /// Largest directories at any depth (excluding the root), without
    /// overlap: a directory is skipped if an ancestor is already listed.
    pub fn largest_directories(&self, limit: usize) -> Vec<usize> {
        let mut ids: Vec<usize> = (1..self.nodes.len()).collect();
        ids.sort_by(|a, b| self.nodes[*b].size.allocated.cmp(&self.nodes[*a].size.allocated));
        let mut picked: Vec<usize> = Vec::new();
        for id in ids {
            if picked.len() >= limit {
                break;
            }
            let mut anc = self.nodes[id].parent;
            let mut overlaps = false;
            while let Some(a) = anc {
                if picked.contains(&a) {
                    overlaps = true;
                    break;
                }
                anc = self.nodes[a].parent;
            }
            // Also skip if it is an ancestor of something picked (picked are larger, so it would dominate).
            if !overlaps {
                picked.push(id);
            }
        }
        picked
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<usize> {
        let q = query.to_lowercase();
        let mut v: Vec<usize> = self.nodes.iter().filter(|n| n.id != 0 && n.name.to_lowercase().contains(&q)).map(|n| n.id).collect();
        v.sort_by(|a, b| self.nodes[*b].size.allocated.cmp(&self.nodes[*a].size.allocated));
        v.truncate(limit);
        v
    }
}

#[derive(Debug, Clone)]
pub struct AnalyzeOptions {
    pub root: PathBuf,
    pub exclude: Vec<PathBuf>,
    pub same_device: bool,
    pub largest_files: usize,
}

struct Stats {
    kinds: [(AtomicU64, AtomicU64); 9],
    ages: [(AtomicU64, AtomicU64); 5],
    top: Mutex<BinaryHeap<Reverse<(u64, PathBuf, u64, i64, FileKind)>>>,
    top_n: usize,
    top_floor: AtomicU64,
    now: i64,
}

impl FileVisitor for Stats {
    fn file(&self, e: &FileEntry<'_>) {
        if e.hardlink_duplicate {
            return;
        }
        let kind = FileKind::of(e.path, e.in_package);
        let k = &self.kinds[kind.index()];
        k.0.fetch_add(1, Ordering::Relaxed);
        k.1.fetch_add(e.allocated, Ordering::Relaxed);
        let mtime = e.modified_secs();
        let age_days = (self.now - mtime) / 86_400;
        let bi = AGE_BUCKETS.iter().position(|(_, d)| age_days < *d).unwrap_or(4);
        self.ages[bi].0.fetch_add(1, Ordering::Relaxed);
        self.ages[bi].1.fetch_add(e.allocated, Ordering::Relaxed);
        if e.is_regular_file() && !e.in_package && e.allocated > self.top_floor.load(Ordering::Relaxed) {
            let mut h = self.top.lock().unwrap();
            h.push(Reverse((e.allocated, e.path.to_path_buf(), e.logical, mtime, kind)));
            if h.len() > self.top_n {
                h.pop();
                if let Some(Reverse((min, ..))) = h.peek() {
                    self.top_floor.store(*min, Ordering::Relaxed);
                }
            }
        }
    }
}

fn flatten(node: DirNode, parent: Option<usize>, out: &mut Vec<Node>) -> usize {
    let id = out.len();
    out.push(Node { id, parent, name: node.name, size: node.size, newest_modified_secs: node.newest_modified_secs, is_package: node.is_package, children: Vec::new() });
    let mut kids: Vec<DirNode> = node.children;
    kids.sort_by(|a, b| b.size.allocated.cmp(&a.size.allocated));
    let ids: Vec<usize> = kids.into_iter().map(|k| flatten(k, Some(id), out)).collect();
    out[id].children = ids;
    id
}

pub fn analyze(opts: &AnalyzeOptions, cancel: &CancellationToken, progress: Option<&ProgressCounters>) -> Result<Analysis> {
    let start = Instant::now();
    if let Some(p) = progress {
        p.set_phase("Analyzing storage", 0);
    }
    let stats = Stats {
        kinds: Default::default(),
        ages: Default::default(),
        top: Mutex::new(BinaryHeap::new()),
        top_n: opts.largest_files.max(1),
        top_floor: AtomicU64::new(0),
        now: system_time_secs(Some(std::time::SystemTime::now())),
    };
    let ctx = WalkContext::new(cancel, progress);
    let wopts = WalkOptions { same_device: opts.same_device, exclude: opts.exclude.clone(), retain_tree: true, ..Default::default() };
    let tree = walk(&opts.root, &wopts, &ctx, &stats)?;
    let mut nodes = Vec::new();
    flatten(tree, None, &mut nodes);
    nodes[0].name = opts.root.to_string_lossy().into_owned();
    let mut largest: Vec<LargeFileRecord> = stats
        .top
        .into_inner()
        .unwrap()
        .into_iter()
        .map(|Reverse((alloc, path, logical, mtime, kind))| LargeFileRecord { path, logical_bytes: logical, allocated_bytes: alloc, modified_secs: mtime, kind })
        .collect();
    largest.sort_by(|a, b| b.allocated_bytes.cmp(&a.allocated_bytes));
    let kinds = ALL_KINDS
        .iter()
        .map(|k| {
            let s = &stats.kinds[k.index()];
            Bucket { label: k.title().into(), file_count: s.0.load(Ordering::Relaxed), allocated_bytes: s.1.load(Ordering::Relaxed) }
        })
        .collect();
    let ages = AGE_BUCKETS
        .iter()
        .enumerate()
        .map(|(i, (l, _))| Bucket { label: (*l).into(), file_count: stats.ages[i].0.load(Ordering::Relaxed), allocated_bytes: stats.ages[i].1.load(Ordering::Relaxed) })
        .collect();
    Ok(Analysis { root: opts.root.clone(), nodes, largest_files: largest, kinds, ages, inaccessible: ctx.inaccessible(), duration_ms: start.elapsed().as_millis() as u64 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn tree_totals_and_paths() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("a/b")).unwrap();
        fs::create_dir_all(t.path().join("c")).unwrap();
        fs::write(t.path().join("a/b/big.mov"), vec![0u8; 300_000]).unwrap();
        fs::write(t.path().join("a/small.txt"), vec![0u8; 1000]).unwrap();
        fs::write(t.path().join("c/pic.jpg"), vec![0u8; 50_000]).unwrap();
        fs::hard_link(t.path().join("a/b/big.mov"), t.path().join("a/big-link.mov")).unwrap();
        let a = analyze(&AnalyzeOptions { root: t.path().into(), exclude: vec![], same_device: true, largest_files: 10 }, &CancellationToken::new(), None).unwrap();
        let root = a.root_node();
        assert_eq!(root.size.logical, 351_000, "hard link counted once");
        let first_child = root.children[0];
        assert_eq!(a.nodes[first_child].name, "a");
        assert_eq!(a.path_of(a.nodes[first_child].children[0]), t.path().join("a/b"));
        assert!(a.largest_files[0].path.file_name().unwrap().to_string_lossy().starts_with("big"));
        assert_eq!(a.largest_files.len(), 3, "hard link appears once in largest files");
        let video = a.kinds.iter().find(|b| b.label == "Video").unwrap();
        assert_eq!(video.file_count, 1);
        assert_eq!(a.ages[0].file_count, 3);
        let dirs = a.largest_directories(5);
        // "a" and its child "a/b" never both appear.
        let names: Vec<_> = dirs.iter().map(|d| a.nodes[*d].name.clone()).collect();
        assert!(!(names.contains(&"a".to_string()) && names.contains(&"b".to_string())));
        assert_eq!(a.search("B", 5).len(), 1);
    }

    #[test]
    fn kinds() {
        assert_eq!(FileKind::of(Path::new("/x/a.HEIC"), false), FileKind::Image);
        assert_eq!(FileKind::of(Path::new("/x/a.dmg"), false), FileKind::DiskImage);
        assert_eq!(FileKind::of(Path::new("/x/a.dylib"), true), FileKind::Application);
    }
}
