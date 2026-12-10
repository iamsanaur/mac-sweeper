//! Shared data model.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Cleanup risk classification. Ordering matters: `Green < Yellow < Red`,
/// and the effective risk of an item is always the *maximum* of every opinion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Risk {
    /// Known regenerable data covered by a validated rule.
    Green,
    /// User data or uncertain ownership: never preselected, needs review.
    Yellow,
    /// Protected, sensitive or potentially destructive: never eligible.
    Red,
}

impl Risk {
    pub fn label(self) -> &'static str {
        match self {
            Risk::Green => "Safe to clean",
            Risk::Yellow => "Review first",
            Risk::Red => "Protected",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Category {
    UserCache,
    ApplicationCache,
    SystemLog,
    TemporaryFiles,
    BrowserCache,
    OldInstaller,
    DeveloperCache,
    DeveloperBuildArtifact,
    DeveloperDependencies,
    DeveloperEnvironment,
    ApplicationLeftover,
    LargeFile,
    OldFile,
    Duplicate,
    Download,
    Trash,
    ApplicationBundle,
    Other,
}

impl Category {
    pub fn title(self) -> &'static str {
        match self {
            Category::UserCache => "User Caches",
            Category::ApplicationCache => "Application Caches",
            Category::SystemLog => "Logs",
            Category::TemporaryFiles => "Temporary Files",
            Category::BrowserCache => "Browser Caches",
            Category::OldInstaller => "Old Installers",
            Category::DeveloperCache => "Developer Caches",
            Category::DeveloperBuildArtifact => "Build Artifacts",
            Category::DeveloperDependencies => "Project Dependencies",
            Category::DeveloperEnvironment => "Virtual Environments",
            Category::ApplicationLeftover => "Application Leftovers",
            Category::LargeFile => "Large Files",
            Category::OldFile => "Old Files",
            Category::Duplicate => "Duplicates",
            Category::Download => "Downloads",
            Category::Trash => "Trash",
            Category::ApplicationBundle => "Applications",
            Category::Other => "Other",
        }
    }
}

/// What AURORA recommends doing with an item. Never "delete permanently".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Recommendation {
    /// Preselected for cleanup (Green only).
    MoveToTrash,
    /// Shown, not preselected; the user decides.
    Review,
    /// Shown for information; cannot be selected.
    Keep,
}

/// A snapshot of an inode's identity, taken at scan time and re-checked
/// immediately before any cleanup action. If anything differs, the item
/// changed after the user reviewed it and the action is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct FileIdentity {
    pub device: u64,
    pub inode: u64,
    pub is_dir: bool,
    /// Modification time in nanoseconds since the Unix epoch (0 if unknown).
    pub modified_ns: i128,
    /// Logical length for files; ignored for directories (their contents change legitimately, e.g. caches being written).
    pub length: u64,
}

impl FileIdentity {
    pub fn of(path: &Path) -> std::io::Result<Self> {
        let md = std::fs::symlink_metadata(path)?;
        Ok(Self::from_metadata(&md))
    }

    pub fn from_metadata(md: &std::fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        let is_dir = md.is_dir();
        Self {
            device: md.dev(),
            inode: md.ino(),
            is_dir,
            modified_ns: if is_dir { 0 } else { system_time_ns(md.modified().ok()) },
            length: if is_dir { 0 } else { md.len() },
        }
    }

    /// Directories are matched on device + inode (a replaced directory gets a new inode);
    /// files additionally on length and mtime.
    pub fn matches(&self, current: &FileIdentity) -> bool {
        self.device == current.device
            && self.inode == current.inode
            && self.is_dir == current.is_dir
            && (self.is_dir || (self.length == current.length && self.modified_ns == current.modified_ns))
    }
}

pub fn system_time_ns(t: Option<SystemTime>) -> i128 {
    match t {
        Some(t) => match t.duration_since(UNIX_EPOCH) {
            Ok(d) => d.as_nanos() as i128,
            Err(e) => -(e.duration().as_nanos() as i128),
        },
        None => 0,
    }
}

pub fn system_time_secs(t: Option<SystemTime>) -> i64 {
    (system_time_ns(t) / 1_000_000_000) as i64
}

/// Size of a file or directory tree.
///
/// `logical` is the sum of file lengths. `allocated` is the sum of blocks
/// actually allocated (st_blocks × 512), counting each hard-linked inode once.
/// On APFS, cloned files share blocks but the public API still reports each
/// clone's full allocation, so `allocated` is an upper bound for cloned data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct SizeInfo {
    pub logical: u64,
    pub allocated: u64,
    pub file_count: u64,
    pub dir_count: u64,
    /// Entries that could not be read (permission denied, vanished, ...).
    pub unreadable: u64,
}

impl SizeInfo {
    pub fn add(&mut self, other: &SizeInfo) {
        self.logical += other.logical;
        self.allocated += other.allocated;
        self.file_count += other.file_count;
        self.dir_count += other.dir_count;
        self.unreadable += other.unreadable;
    }
}

/// One cleanup candidate as presented to the user.
#[derive(Debug, Clone, Serialize)]
pub struct ScanItem {
    pub path: PathBuf,
    pub name: String,
    pub size: SizeInfo,
    pub modified_secs: i64,
    pub category: Category,
    pub rule_id: String,
    pub owner_app: Option<String>,
    pub risk: Risk,
    pub recommendation: Recommendation,
    pub explanation: String,
    /// The safety engine's reasons, for display ("Why is this protected?").
    pub safety_notes: Vec<String>,
    pub regenerable: bool,
    pub trash_eligible: bool,
    pub accessible: bool,
    pub identity: Option<FileIdentity>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CategorySummary {
    pub category: Category,
    pub item_count: u64,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub preselected_allocated_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanReport {
    pub items: Vec<ScanItem>,
    pub categories: Vec<CategorySummary>,
    /// Estimated space reclaimable by the *preselected* (Green) items.
    /// This is an estimate; confirmed recovery is only known after cleanup.
    pub estimated_reclaimable_bytes: u64,
    pub inaccessible_locations: Vec<PathBuf>,
    pub duration_ms: u64,
    pub cancelled: bool,
}

impl ScanReport {
    pub fn from_items(mut items: Vec<ScanItem>, inaccessible: Vec<PathBuf>, duration_ms: u64, cancelled: bool) -> Self {
        items.sort_by(|a, b| b.size.allocated.cmp(&a.size.allocated));
        let mut cats: Vec<CategorySummary> = Vec::new();
        let mut est = 0;
        for it in &items {
            let pre = it.recommendation == Recommendation::MoveToTrash;
            if pre {
                est += it.size.allocated;
            }
            match cats.iter_mut().find(|c| c.category == it.category) {
                Some(c) => {
                    c.item_count += 1;
                    c.logical_bytes += it.size.logical;
                    c.allocated_bytes += it.size.allocated;
                    if pre {
                        c.preselected_allocated_bytes += it.size.allocated;
                    }
                }
                None => cats.push(CategorySummary {
                    category: it.category,
                    item_count: 1,
                    logical_bytes: it.size.logical,
                    allocated_bytes: it.size.allocated,
                    preselected_allocated_bytes: if pre { it.size.allocated } else { 0 },
                }),
            }
        }
        cats.sort_by(|a, b| b.allocated_bytes.cmp(&a.allocated_bytes));
        ScanReport {
            items,
            categories: cats,
            estimated_reclaimable_bytes: est,
            inaccessible_locations: inaccessible,
            duration_ms,
            cancelled,
        }
    }
}

pub fn file_name_lossy(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string_lossy().into_owned())
}
