//! Swift-facing API of the AURORA engine, generated with UniFFI.
//!
//! All calls are synchronous and may take a long time (scans). The Swift
//! layer calls them off the main actor and cancels them with [`CancelToken`].
//! Progress is pulled with [`ProgressTracker::snapshot`], not pushed.

use aurora_core as ac;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

uniffi::setup_scaffolding!();

// MARK: - Errors

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum AuroraError {
    #[error("Cancelled")]
    Cancelled,
    #[error("{message}")]
    Io { message: String },
    #[error("{message}")]
    Database { message: String },
    #[error("{message}")]
    Other { message: String },
}

impl From<ac::AuroraError> for AuroraError {
    fn from(e: ac::AuroraError) -> Self {
        match e {
            ac::AuroraError::Cancelled => AuroraError::Cancelled,
            ac::AuroraError::Io { .. } | ac::AuroraError::InvalidPath(_) => AuroraError::Io { message: e.to_string() },
            ac::AuroraError::Database(_) => AuroraError::Database { message: e.to_string() },
            ac::AuroraError::Other(m) => AuroraError::Other { message: m },
        }
    }
}

type R<T> = Result<T, AuroraError>;

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

// MARK: - Cancellation & progress

#[derive(uniffi::Object, Default)]
pub struct CancelToken(ac::CancellationToken);

#[uniffi::export]
impl CancelToken {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    pub fn cancel(&self) {
        self.0.cancel()
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }
}

#[derive(uniffi::Record)]
pub struct ProgressSnapshot {
    pub phase: String,
    pub current_path: String,
    pub files: u64,
    pub directories: u64,
    pub bytes: u64,
    pub errors: u64,
    pub phase_done: u64,
    pub phase_total: u64,
}

#[derive(uniffi::Object)]
pub struct ProgressTracker(Arc<ac::ProgressCounters>);

#[uniffi::export]
impl ProgressTracker {
    #[uniffi::constructor]
    pub fn new() -> Arc<Self> {
        Arc::new(Self(ac::ProgressCounters::new()))
    }
    pub fn snapshot(&self) -> ProgressSnapshot {
        let p = self.0.snapshot();
        ProgressSnapshot { phase: p.phase, current_path: p.current_path, files: p.files, directories: p.directories, bytes: p.bytes, errors: p.errors, phase_done: p.phase_done, phase_total: p.phase_total }
    }
}

// MARK: - Shared model

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risk {
    Green,
    Yellow,
    Red,
}

impl From<ac::Risk> for Risk {
    fn from(r: ac::Risk) -> Self {
        match r {
            ac::Risk::Green => Risk::Green,
            ac::Risk::Yellow => Risk::Yellow,
            ac::Risk::Red => Risk::Red,
        }
    }
}
impl From<Risk> for ac::Risk {
    fn from(r: Risk) -> Self {
        match r {
            Risk::Green => ac::Risk::Green,
            Risk::Yellow => ac::Risk::Yellow,
            Risk::Red => ac::Risk::Red,
        }
    }
}

macro_rules! mirror_enum {
    ($name:ident, $core:path, [$($v:ident),* $(,)?]) => {
        #[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($v),* }
        impl From<$core> for $name {
            fn from(c: $core) -> Self { match c { $(<$core>::$v => $name::$v),* } }
        }
        impl From<$name> for $core {
            fn from(c: $name) -> Self { match c { $($name::$v => <$core>::$v),* } }
        }
    };
}

mirror_enum!(ItemCategory, ac::Category, [
    UserCache, ApplicationCache, SystemLog, TemporaryFiles, BrowserCache, OldInstaller, DeveloperCache,
    DeveloperBuildArtifact, DeveloperDependencies, DeveloperEnvironment, ApplicationLeftover, LargeFile,
    OldFile, Duplicate, Download, Trash, ApplicationBundle, Other,
]);
mirror_enum!(Recommendation, ac::Recommendation, [MoveToTrash, Review, Keep]);
mirror_enum!(FileKind, ac::analyzer::FileKind, [Image, Video, Audio, Document, Archive, DiskImage, Code, Application, Other]);
mirror_enum!(LaunchScope, ac::startup::LaunchScope, [UserAgent, GlobalAgent, GlobalDaemon]);

#[uniffi::export]
pub fn category_title(category: ItemCategory) -> String {
    ac::Category::from(category).title().to_string()
}

#[uniffi::export]
pub fn format_bytes(bytes: u64) -> String {
    ac::explain::format_bytes(bytes)
}

#[derive(uniffi::Record, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileIdentity {
    pub device: u64,
    pub inode: u64,
    pub is_dir: bool,
    pub modified_ns: i64,
    pub length: u64,
}

impl From<ac::FileIdentity> for FileIdentity {
    fn from(i: ac::FileIdentity) -> Self {
        Self { device: i.device, inode: i.inode, is_dir: i.is_dir, modified_ns: i.modified_ns.clamp(i64::MIN as i128, i64::MAX as i128) as i64, length: i.length }
    }
}
impl From<FileIdentity> for ac::FileIdentity {
    fn from(i: FileIdentity) -> Self {
        Self { device: i.device, inode: i.inode, is_dir: i.is_dir, modified_ns: i.modified_ns as i128, length: i.length }
    }
}

#[derive(uniffi::Record, Clone, Copy, Debug, Default)]
pub struct SizeInfo {
    pub logical: u64,
    pub allocated: u64,
    pub file_count: u64,
    pub dir_count: u64,
    pub unreadable: u64,
}

impl From<ac::SizeInfo> for SizeInfo {
    fn from(s: ac::SizeInfo) -> Self {
        Self { logical: s.logical, allocated: s.allocated, file_count: s.file_count, dir_count: s.dir_count, unreadable: s.unreadable }
    }
}
impl From<SizeInfo> for ac::SizeInfo {
    fn from(s: SizeInfo) -> Self {
        Self { logical: s.logical, allocated: s.allocated, file_count: s.file_count, dir_count: s.dir_count, unreadable: s.unreadable }
    }
}

#[derive(uniffi::Record, Clone, Debug)]
pub struct ScanItem {
    pub path: String,
    pub name: String,
    pub size: SizeInfo,
    pub modified_secs: i64,
    pub category: ItemCategory,
    pub rule_id: String,
    pub owner_app: Option<String>,
    pub risk: Risk,
    pub recommendation: Recommendation,
    pub explanation: String,
    pub safety_notes: Vec<String>,
    pub regenerable: bool,
    pub trash_eligible: bool,
    pub accessible: bool,
    pub identity: Option<FileIdentity>,
}

impl From<ac::ScanItem> for ScanItem {
    fn from(i: ac::ScanItem) -> Self {
        Self {
            path: s(&i.path),
            name: i.name,
            size: i.size.into(),
            modified_secs: i.modified_secs,
            category: i.category.into(),
            rule_id: i.rule_id,
            owner_app: i.owner_app,
            risk: i.risk.into(),
            recommendation: i.recommendation.into(),
            explanation: i.explanation,
            safety_notes: i.safety_notes,
            regenerable: i.regenerable,
            trash_eligible: i.trash_eligible,
            accessible: i.accessible,
            identity: i.identity.map(Into::into),
        }
    }
}
impl From<ScanItem> for ac::ScanItem {
    fn from(i: ScanItem) -> Self {
        Self {
            path: PathBuf::from(i.path),
            name: i.name,
            size: i.size.into(),
            modified_secs: i.modified_secs,
            category: i.category.into(),
            rule_id: i.rule_id,
            owner_app: i.owner_app,
            risk: i.risk.into(),
            recommendation: i.recommendation.into(),
            explanation: i.explanation,
            safety_notes: i.safety_notes,
            regenerable: i.regenerable,
            trash_eligible: i.trash_eligible,
            accessible: i.accessible,
            identity: i.identity.map(Into::into),
        }
    }
}

#[derive(uniffi::Record, Clone, Debug)]
pub struct CategorySummary {
    pub category: ItemCategory,
    pub title: String,
    pub item_count: u64,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub preselected_allocated_bytes: u64,
}

#[derive(uniffi::Record, Clone, Debug)]
pub struct Insight {
    pub title: String,
    pub detail: String,
    pub action: String,
    pub bytes: u64,
}

#[derive(uniffi::Record, Clone, Debug)]
pub struct ScanReport {
    pub items: Vec<ScanItem>,
    pub categories: Vec<CategorySummary>,
    pub estimated_reclaimable_bytes: u64,
    pub inaccessible_locations: Vec<String>,
    pub insights: Vec<Insight>,
    pub duration_ms: u64,
}

impl From<ac::ScanReport> for ScanReport {
    fn from(r: ac::ScanReport) -> Self {
        let insights = ac::explain::insights(&r).into_iter().map(|i| Insight { title: i.title, detail: i.detail, action: i.action, bytes: i.bytes }).collect();
        Self {
            categories: r
                .categories
                .iter()
                .map(|c| CategorySummary {
                    category: c.category.into(),
                    title: c.category.title().into(),
                    item_count: c.item_count,
                    logical_bytes: c.logical_bytes,
                    allocated_bytes: c.allocated_bytes,
                    preselected_allocated_bytes: c.preselected_allocated_bytes,
                })
                .collect(),
            items: r.items.into_iter().map(Into::into).collect(),
            estimated_reclaimable_bytes: r.estimated_reclaimable_bytes,
            inaccessible_locations: r.inaccessible_locations.iter().map(|p| s(p)).collect(),
            insights,
            duration_ms: r.duration_ms,
        }
    }
}

#[derive(uniffi::Record)]
pub struct ItemExplanation {
    pub what: String,
    pub why_listed: String,
    pub regenerable: String,
    pub if_removed: String,
    pub safest_action: String,
}

#[derive(uniffi::Record)]
pub struct SafetyVerdict {
    pub risk: Risk,
    pub eligible: bool,
    pub preselect: bool,
    pub reasons: Vec<String>,
}

#[derive(uniffi::Record)]
pub struct ProtectedLocation {
    pub path: String,
    pub description: String,
}

// MARK: - Cleanup

/// Implemented in Swift with `FileManager.trashItem(at:resultingItemURL:)`.
#[uniffi::export(with_foreign)]
pub trait Trasher: Send + Sync {
    fn trash(&self, path: String) -> TrashOutcome;
}

#[derive(uniffi::Record)]
pub struct TrashOutcome {
    pub trashed_path: Option<String>,
    pub error: Option<String>,
}

struct TrasherAdapter(Arc<dyn Trasher>);
impl ac::cleanup::Trasher for TrasherAdapter {
    fn trash(&self, path: &Path) -> Result<Option<PathBuf>, String> {
        let o = self.0.trash(s(path));
        match o.error {
            Some(e) => Err(e),
            None => Ok(o.trashed_path.map(PathBuf::from)),
        }
    }
}

/// A trasher that moves items into a folder. For tests and development builds only.
#[derive(uniffi::Object)]
pub struct FolderTrasher(ac::cleanup::DirectoryTrasher);

#[uniffi::export]
impl FolderTrasher {
    #[uniffi::constructor]
    pub fn new(folder: String) -> Arc<Self> {
        Arc::new(Self(ac::cleanup::DirectoryTrasher { dir: folder.into() }))
    }
}

impl Trasher for FolderTrasher {
    fn trash(&self, path: String) -> TrashOutcome {
        match ac::cleanup::Trasher::trash(&self.0, Path::new(&path)) {
            Ok(p) => TrashOutcome { trashed_path: p.map(|p| s(&p)), error: None },
            Err(e) => TrashOutcome { trashed_path: None, error: Some(e) },
        }
    }
}

#[uniffi::export]
pub fn folder_trasher(folder: String) -> Arc<dyn Trasher> {
    FolderTrasher::new(folder)
}

#[derive(uniffi::Record, Clone)]
pub struct CleanupRequest {
    pub path: String,
    pub identity: Option<FileIdentity>,
    pub proposed_risk: Risk,
    pub category: ItemCategory,
    pub rule_id: String,
    pub user_confirmed: bool,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
}

impl From<CleanupRequest> for ac::cleanup::CleanupRequest {
    fn from(r: CleanupRequest) -> Self {
        Self {
            path: r.path.into(),
            identity: r.identity.map(Into::into),
            proposed_risk: r.proposed_risk.into(),
            category: r.category.into(),
            rule_id: r.rule_id,
            user_confirmed: r.user_confirmed,
            logical_bytes: r.logical_bytes,
            allocated_bytes: r.allocated_bytes,
        }
    }
}

#[uniffi::export]
pub fn cleanup_request_for(item: ScanItem, user_confirmed: bool) -> CleanupRequest {
    CleanupRequest {
        path: item.path,
        identity: item.identity,
        proposed_risk: item.risk,
        category: item.category,
        rule_id: item.rule_id,
        user_confirmed,
        logical_bytes: item.size.logical,
        allocated_bytes: item.size.allocated,
    }
}

#[derive(uniffi::Enum)]
pub enum CleanupOutcome {
    Trashed { trashed_path: Option<String> },
    Skipped { reason: String },
    Failed { error: String },
}

#[derive(uniffi::Record)]
pub struct CleanupItemResult {
    pub path: String,
    pub outcome: CleanupOutcome,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
}

#[derive(uniffi::Record)]
pub struct CleanupReport {
    pub transaction_id: i64,
    pub results: Vec<CleanupItemResult>,
    pub trashed_count: u64,
    pub skipped_count: u64,
    pub failed_count: u64,
    pub moved_allocated_bytes: u64,
    pub moved_logical_bytes: u64,
    pub free_before: Option<u64>,
    pub free_after: Option<u64>,
}

#[derive(uniffi::Record)]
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
    pub measured_free_change: Option<i64>,
}

#[derive(uniffi::Enum, Clone, Copy, PartialEq, Eq)]
pub enum ItemStatus {
    Trashed,
    Skipped,
    Failed,
    Restored,
}

#[derive(uniffi::Record)]
pub struct TransactionItem {
    pub id: i64,
    pub transaction_id: i64,
    pub original_path: String,
    pub trashed_path: Option<String>,
    pub category: String,
    pub rule_id: String,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub status: ItemStatus,
    pub message: String,
    pub restored_at: Option<i64>,
    /// Still in the Trash at its recorded location (restorable).
    pub restorable: bool,
}

#[derive(uniffi::Record)]
pub struct RestoreResult {
    pub item_id: i64,
    pub original_path: String,
    pub restored: bool,
    pub message: String,
}

#[derive(uniffi::Record)]
pub struct ScanRun {
    pub at: i64,
    pub kind: String,
    pub item_count: u64,
    pub reclaimable_bytes: u64,
    pub duration_ms: u64,
}

// MARK: - Analyzer

#[derive(uniffi::Record)]
pub struct AnalysisNode {
    pub id: u64,
    pub parent: Option<u64>,
    pub name: String,
    pub path: String,
    pub size: SizeInfo,
    pub newest_modified_secs: i64,
    pub is_package: bool,
    pub child_count: u64,
}

#[derive(uniffi::Record)]
pub struct Bucket {
    pub label: String,
    pub file_count: u64,
    pub allocated_bytes: u64,
}

#[derive(uniffi::Record)]
pub struct LargeFileRecord {
    pub path: String,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub modified_secs: i64,
    pub kind: FileKind,
}

#[derive(uniffi::Object)]
pub struct StorageAnalysis(ac::analyzer::Analysis);

impl StorageAnalysis {
    fn node_rec(&self, id: usize) -> AnalysisNode {
        let n = &self.0.nodes[id];
        AnalysisNode {
            id: id as u64,
            parent: n.parent.map(|p| p as u64),
            name: n.name.clone(),
            path: s(&self.0.path_of(id)),
            size: n.size.into(),
            newest_modified_secs: n.newest_modified_secs,
            is_package: n.is_package,
            child_count: n.children.len() as u64,
        }
    }
}

#[uniffi::export]
impl StorageAnalysis {
    pub fn root(&self) -> AnalysisNode {
        self.node_rec(0)
    }
    pub fn node(&self, id: u64) -> Option<AnalysisNode> {
        ((id as usize) < self.0.nodes.len()).then(|| self.node_rec(id as usize))
    }
    /// Child directories, largest first.
    pub fn children(&self, id: u64, limit: u32) -> Vec<AnalysisNode> {
        let Some(n) = self.0.nodes.get(id as usize) else { return vec![] };
        n.children.iter().take(limit as usize).map(|c| self.node_rec(*c)).collect()
    }
    /// Bytes directly in this directory's files (excluding subdirectories).
    pub fn own_files_size(&self, id: u64) -> SizeInfo {
        let Some(n) = self.0.nodes.get(id as usize) else { return SizeInfo::default() };
        let mut sz = n.size;
        for c in &n.children {
            let cs = self.0.nodes[*c].size;
            sz.logical -= cs.logical;
            sz.allocated -= cs.allocated;
            sz.file_count -= cs.file_count;
            sz.dir_count -= cs.dir_count;
            sz.unreadable -= cs.unreadable;
        }
        sz.into()
    }
    pub fn largest_directories(&self, limit: u32) -> Vec<AnalysisNode> {
        self.0.largest_directories(limit as usize).into_iter().map(|i| self.node_rec(i)).collect()
    }
    pub fn largest_files(&self, limit: u32) -> Vec<LargeFileRecord> {
        self.0
            .largest_files
            .iter()
            .take(limit as usize)
            .map(|f| LargeFileRecord { path: s(&f.path), logical_bytes: f.logical_bytes, allocated_bytes: f.allocated_bytes, modified_secs: f.modified_secs, kind: f.kind.into() })
            .collect()
    }
    pub fn kinds(&self) -> Vec<Bucket> {
        self.0.kinds.iter().map(|b| Bucket { label: b.label.clone(), file_count: b.file_count, allocated_bytes: b.allocated_bytes }).collect()
    }
    pub fn ages(&self) -> Vec<Bucket> {
        self.0.ages.iter().map(|b| Bucket { label: b.label.clone(), file_count: b.file_count, allocated_bytes: b.allocated_bytes }).collect()
    }
    pub fn search(&self, query: String, limit: u32) -> Vec<AnalysisNode> {
        self.0.search(&query, limit as usize).into_iter().map(|i| self.node_rec(i)).collect()
    }
    pub fn inaccessible(&self) -> Vec<String> {
        self.0.inaccessible.iter().map(|p| s(p)).collect()
    }
    pub fn duration_ms(&self) -> u64 {
        self.0.duration_ms
    }
    pub fn node_count(&self) -> u64 {
        self.0.nodes.len() as u64
    }
}

// MARK: - Duplicates

#[derive(uniffi::Record, Clone)]
pub struct DuplicateFile {
    pub path: String,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub modified_secs: i64,
    pub identity: FileIdentity,
    pub risk: Risk,
    pub trash_eligible: bool,
    pub notes: Vec<String>,
}

#[derive(uniffi::Record, Clone)]
pub struct DuplicateGroup {
    pub content_hash: String,
    pub logical_bytes: u64,
    pub files: Vec<DuplicateFile>,
    pub keep_index: u32,
    pub keep_reason: String,
    pub reclaimable_bytes: u64,
}

#[derive(uniffi::Record)]
pub struct DuplicateReport {
    pub groups: Vec<DuplicateGroup>,
    pub reclaimable_bytes: u64,
    pub files_considered: u64,
    pub bytes_hashed: u64,
    pub inaccessible: Vec<String>,
    pub duration_ms: u64,
}

#[derive(uniffi::Record)]
pub struct DuplicateOptions {
    pub roots: Vec<String>,
    pub min_size: u64,
    pub include_hidden: bool,
    pub include_package_contents: bool,
    pub exclude: Vec<String>,
}

/// True if the selection leaves at least one copy in the group.
#[uniffi::export]
pub fn duplicate_selection_keeps_copy(group: DuplicateGroup, selected_paths: Vec<String>) -> bool {
    group.files.iter().any(|f| !selected_paths.contains(&f.path))
}

#[uniffi::export]
pub fn cleanup_request_for_duplicate(file: DuplicateFile) -> CleanupRequest {
    CleanupRequest {
        path: file.path,
        identity: Some(file.identity),
        proposed_risk: file.risk,
        category: ItemCategory::Duplicate,
        rule_id: "duplicate".into(),
        user_confirmed: true,
        logical_bytes: file.logical_bytes,
        allocated_bytes: file.allocated_bytes,
    }
}

// MARK: - Large files

#[derive(uniffi::Record)]
pub struct LargeFileFilter {
    pub roots: Vec<String>,
    pub min_size: u64,
    pub min_age_days: Option<u32>,
    pub kinds: Option<Vec<FileKind>>,
    pub include_package_contents: bool,
    pub exclude: Vec<String>,
    pub limit: u32,
}

#[derive(uniffi::Record)]
pub struct LargeFile {
    pub item: ScanItem,
    pub kind: FileKind,
}

#[derive(uniffi::Record)]
pub struct LargeFileReport {
    pub files: Vec<LargeFile>,
    pub total_allocated_bytes: u64,
    pub inaccessible: Vec<String>,
    pub duration_ms: u64,
}

// MARK: - Apps & startup

#[derive(uniffi::Record, Clone)]
pub struct AppInfo {
    pub path: String,
    pub name: String,
    pub bundle_id: String,
    pub version: String,
    pub build: String,
    pub size: SizeInfo,
    pub is_apple: bool,
    pub protected: bool,
    pub modified_secs: i64,
}

impl From<ac::apps::AppInfo> for AppInfo {
    fn from(a: ac::apps::AppInfo) -> Self {
        Self { path: s(&a.path), name: a.name, bundle_id: a.bundle_id, version: a.version, build: a.build, size: a.size.into(), is_apple: a.is_apple, protected: a.protected, modified_secs: a.modified_secs }
    }
}
impl From<AppInfo> for ac::apps::AppInfo {
    fn from(a: AppInfo) -> Self {
        Self { path: a.path.into(), name: a.name, bundle_id: a.bundle_id, version: a.version, build: a.build, size: a.size.into(), is_apple: a.is_apple, protected: a.protected, modified_secs: a.modified_secs }
    }
}

#[derive(uniffi::Record)]
pub struct LaunchItem {
    pub plist_path: String,
    pub label: String,
    pub program: Option<String>,
    pub program_exists: bool,
    pub run_at_load: bool,
    pub keep_alive: bool,
    pub interval_secs: Option<u64>,
    pub disabled_in_plist: bool,
    pub scope: LaunchScope,
    pub vendor_hint: Option<String>,
    pub explanation: String,
    pub risk: Risk,
    pub removable: bool,
    pub modified_secs: i64,
    pub identity: Option<FileIdentity>,
}

// MARK: - System

#[derive(uniffi::Record)]
pub struct ProcessSample {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory: u64,
    pub disk_read_per_sec: u64,
    pub disk_written_per_sec: u64,
}

#[derive(uniffi::Record)]
pub struct SystemSnapshot {
    pub cpu_percent: f32,
    pub per_core_percent: Vec<f32>,
    pub load_1: f64,
    pub load_5: f64,
    pub load_15: f64,
    pub memory_total: u64,
    pub memory_used: u64,
    pub memory_available: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    pub memory_pressure_level: Option<u32>,
    pub network_received_per_sec: u64,
    pub network_transmitted_per_sec: u64,
    pub disk_read_per_sec: u64,
    pub disk_written_per_sec: u64,
    pub processes: Vec<ProcessSample>,
    pub process_count: u64,
}

#[derive(uniffi::Record)]
pub struct HostInfo {
    pub os_name: String,
    pub os_version: String,
    pub kernel_version: String,
    pub host_name: String,
    pub cpu_brand: String,
    pub cpu_count: u64,
    pub uptime_secs: u64,
}

#[derive(uniffi::Record)]
pub struct VolumeInfo {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub total: u64,
    pub available: u64,
    pub removable: bool,
    pub read_only: bool,
    /// A local disk in /Volumes other than the startup disk (e.g. an external SSD).
    pub external: bool,
}

impl From<ac::system::VolumeStats> for VolumeInfo {
    fn from(v: ac::system::VolumeStats) -> Self {
        VolumeInfo { name: v.name, mount_point: v.mount_point, file_system: v.file_system, total: v.total, available: v.available, removable: v.removable, read_only: v.read_only, external: v.external }
    }
}

#[derive(uniffi::Record)]
pub struct TrashSummary {
    /// Totals across your Trash and the Trash folders on other disks.
    pub item_count: u64,
    pub size: SizeInfo,
    /// The part of the totals that sits in the Trash on other disks.
    pub other_disks_item_count: u64,
    pub other_disks_size: SizeInfo,
}

// MARK: - Engine

#[derive(uniffi::Record)]
pub struct EngineConfig {
    pub home: String,
    /// "/" in production; a temporary directory in tests.
    pub root: String,
    pub database_path: String,
    pub temp_dir: Option<String>,
    pub exclusions: Vec<String>,
}

#[derive(uniffi::Object)]
pub struct AuroraEngine {
    layout: ac::paths::Layout,
    policy: RwLock<ac::safety::SafetyPolicy>,
    history: ac::history::History,
    temp_dir: Option<PathBuf>,
    database_path: PathBuf,
    monitor: Mutex<Option<ac::system::SystemMonitor>>,
}

impl AuroraEngine {
    fn build_policy(layout: &ac::paths::Layout, exclusions: &[String], db: &Path) -> ac::safety::SafetyPolicy {
        let mut p = ac::safety::SafetyPolicy::new(layout.clone());
        for e in exclusions {
            p.add_exclusion(PathBuf::from(e));
        }
        if let Some(dir) = db.parent() {
            p.add_protected(dir.to_path_buf(), "AURORA's own history and settings.");
        }
        p
    }

    /// Conventional project folders at the top level of other local disks
    /// (e.g. `/Volumes/SSD/Projects`). Whole disks are not searched by default.
    fn external_project_roots(&self) -> Vec<PathBuf> {
        const NAMES: [&str; 13] = ["Projects", "projects", "Developer", "Code", "code", "src", "dev", "repos", "git", "GitHub", "workspace", "Work", "Sites"];
        let mut roots = Vec::new();
        for v in ac::system::other_volumes(&self.layout.expand("/Volumes")) {
            for n in NAMES {
                let p = Path::new(&v.mount_point).join(n);
                // Case-insensitive disks would list "Projects" and "projects" twice.
                if p.is_dir() && !roots.iter().any(|r: &PathBuf| r.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy())) {
                    roots.push(p);
                }
            }
        }
        roots
    }
}

#[uniffi::export]
impl AuroraEngine {
    #[uniffi::constructor]
    pub fn new(config: EngineConfig) -> R<Arc<Self>> {
        let layout = ac::paths::Layout::with_root(&config.home, &config.root);
        let db = PathBuf::from(&config.database_path);
        let history = ac::history::History::open(&db)?;
        let policy = Self::build_policy(&layout, &config.exclusions, &db);
        Ok(Arc::new(Self { layout, policy: RwLock::new(policy), history, temp_dir: config.temp_dir.map(PathBuf::from), database_path: db, monitor: Mutex::new(None) }))
    }

    pub fn set_exclusions(&self, paths: Vec<String>) {
        *self.policy.write().unwrap() = Self::build_policy(&self.layout, &paths, &self.database_path);
    }

    pub fn protected_locations(&self) -> Vec<ProtectedLocation> {
        self.policy
            .read()
            .unwrap()
            .protected_rules()
            .iter()
            .map(|r| ProtectedLocation {
                path: match r.kind {
                    ac::safety::MatchKind::Subtree => s(&r.path),
                    ac::safety::MatchKind::ChildPrefix(p) => format!("{}/{}*", s(&r.path), p),
                    ac::safety::MatchKind::AnyWithExtension(e) => format!("Any .{e}"),
                    ac::safety::MatchKind::OnEveryVolume(n) => format!("{}/<any disk>/{n}", s(&r.path)),
                },
                description: r.reason.clone(),
            })
            .collect()
    }

    pub fn evaluate(&self, path: String, proposed: Risk) -> SafetyVerdict {
        let v = self.policy.read().unwrap().evaluate(Path::new(&path), proposed.into());
        SafetyVerdict { risk: v.risk.into(), eligible: v.eligible, preselect: v.preselect, reasons: v.reasons }
    }

    pub fn explain(&self, item: ScanItem) -> ItemExplanation {
        let e = ac::explain::explain_item(&item.into());
        ItemExplanation { what: e.what, why_listed: e.why_listed, regenerable: e.regenerable, if_removed: e.if_removed, safest_action: e.safest_action }
    }

    // Scans

    pub fn smart_scan(&self, cancel: Arc<CancelToken>, progress: Arc<ProgressTracker>) -> R<ScanReport> {
        let rules = ac::rules::builtin_rules(&self.layout, self.temp_dir.as_deref());
        let policy = self.policy.read().unwrap().clone();
        let mut r = ac::rules::scan(&policy, &rules, &cancel.0, Some(&progress.0))?;
        // Build products in project folders on other disks (e.g. an external SSD).
        // The policy keeps everything on those disks at Review: never preselected.
        let external = self.external_project_roots();
        if !external.is_empty() {
            let dev = ac::devclean::scan(&policy, &ac::devclean::DevScanOptions { roots: external, max_depth: 8 }, &cancel.0, Some(&progress.0))?;
            let mut items = std::mem::take(&mut r.items);
            items.extend(dev.items);
            let mut inaccessible = std::mem::take(&mut r.inaccessible_locations);
            inaccessible.extend(dev.inaccessible_locations);
            r = ac::ScanReport::from_items(items, inaccessible, r.duration_ms + dev.duration_ms, false);
        }
        let _ = self.history.record_scan("smart-scan", r.items.len() as u64, r.estimated_reclaimable_bytes, r.duration_ms);
        Ok(r.into())
    }

    /// Smart Scan restricted to the given rule ids (e.g. a single category screen).
    pub fn scan_rules(&self, rule_ids: Vec<String>, cancel: Arc<CancelToken>, progress: Arc<ProgressTracker>) -> R<ScanReport> {
        let rules: Vec<_> = ac::rules::builtin_rules(&self.layout, self.temp_dir.as_deref()).into_iter().filter(|r| rule_ids.iter().any(|id| id == r.id)).collect();
        let policy = self.policy.read().unwrap().clone();
        Ok(ac::rules::scan(&policy, &rules, &cancel.0, Some(&progress.0))?.into())
    }

    pub fn rule_ids(&self) -> Vec<String> {
        ac::rules::builtin_rules(&self.layout, self.temp_dir.as_deref()).iter().map(|r| r.id.to_string()).collect()
    }

    pub fn default_developer_roots(&self) -> Vec<String> {
        ["~/Developer", "~/Projects", "~/projects", "~/Code", "~/code", "~/src", "~/dev", "~/repos", "~/git", "~/GitHub", "~/workspace", "~/Documents", "~/Desktop"]
            .iter()
            .map(|t| self.layout.expand(t))
            .filter(|p| p.is_dir())
            .chain(self.external_project_roots())
            .map(|p| s(&p))
            .collect()
    }

    /// Local disks other than the startup disk, such as external SSDs.
    pub fn external_volumes(&self) -> Vec<VolumeInfo> {
        ac::system::other_volumes(&self.layout.expand("/Volumes")).into_iter().map(Into::into).collect()
    }

    pub fn developer_scan(&self, roots: Vec<String>, cancel: Arc<CancelToken>, progress: Arc<ProgressTracker>) -> R<ScanReport> {
        let policy = self.policy.read().unwrap().clone();
        let mut project = ac::devclean::scan(&policy, &ac::devclean::DevScanOptions { roots: roots.into_iter().map(PathBuf::from).collect(), max_depth: 8 }, &cancel.0, Some(&progress.0))?;
        // Add global developer caches from the rule catalog.
        let dev_rules: Vec<_> = ac::rules::builtin_rules(&self.layout, None)
            .into_iter()
            .filter(|r| matches!(r.category, ac::Category::DeveloperCache | ac::Category::DeveloperBuildArtifact | ac::Category::DeveloperEnvironment) || r.id == "user-caches")
            .collect();
        let global = ac::rules::scan(&policy, &dev_rules, &cancel.0, Some(&progress.0))?;
        let mut items = project.items;
        items.extend(global.items.into_iter().filter(|i| matches!(i.category, ac::Category::DeveloperCache | ac::Category::DeveloperBuildArtifact | ac::Category::DeveloperEnvironment | ac::Category::DeveloperDependencies)));
        project.inaccessible_locations.extend(global.inaccessible_locations);
        let r = ac::ScanReport::from_items(items, project.inaccessible_locations, project.duration_ms + global.duration_ms, false);
        let _ = self.history.record_scan("developer", r.items.len() as u64, r.estimated_reclaimable_bytes, r.duration_ms);
        Ok(r.into())
    }

    pub fn analyze(&self, root: String, exclude: Vec<String>, cancel: Arc<CancelToken>, progress: Arc<ProgressTracker>) -> R<Arc<StorageAnalysis>> {
        let a = ac::analyzer::analyze(
            &ac::analyzer::AnalyzeOptions { root: root.into(), exclude: exclude.into_iter().map(PathBuf::from).collect(), same_device: true, largest_files: 200 },
            &cancel.0,
            Some(&progress.0),
        )?;
        Ok(Arc::new(StorageAnalysis(a)))
    }

    pub fn find_duplicates(&self, options: DuplicateOptions, cancel: Arc<CancelToken>, progress: Arc<ProgressTracker>) -> R<DuplicateReport> {
        let policy = self.policy.read().unwrap().clone();
        let o = ac::duplicates::DuplicateOptions {
            roots: options.roots.into_iter().map(PathBuf::from).collect(),
            min_size: options.min_size,
            include_hidden: options.include_hidden,
            include_package_contents: options.include_package_contents,
            exclude: options.exclude.into_iter().map(PathBuf::from).collect(),
            hash_threads: 4,
        };
        let r = ac::duplicates::find_duplicates(&policy, &o, &cancel.0, Some(&progress.0))?;
        let _ = self.history.record_scan("duplicates", r.groups.len() as u64, r.reclaimable_bytes, r.duration_ms);
        Ok(DuplicateReport {
            groups: r
                .groups
                .into_iter()
                .map(|g| DuplicateGroup {
                    content_hash: g.content_hash,
                    logical_bytes: g.logical_bytes,
                    keep_index: g.keep_index as u32,
                    keep_reason: g.keep_reason,
                    reclaimable_bytes: g.reclaimable_bytes,
                    files: g
                        .files
                        .into_iter()
                        .map(|f| DuplicateFile { path: s(&f.path), logical_bytes: f.logical_bytes, allocated_bytes: f.allocated_bytes, modified_secs: f.modified_secs, identity: f.identity.into(), risk: f.risk.into(), trash_eligible: f.trash_eligible, notes: f.notes })
                        .collect(),
                })
                .collect(),
            reclaimable_bytes: r.reclaimable_bytes,
            files_considered: r.files_considered,
            bytes_hashed: r.bytes_hashed,
            inaccessible: r.inaccessible.iter().map(|p| s(p)).collect(),
            duration_ms: r.duration_ms,
        })
    }

    pub fn find_large_files(&self, filter: LargeFileFilter, cancel: Arc<CancelToken>, progress: Arc<ProgressTracker>) -> R<LargeFileReport> {
        let policy = self.policy.read().unwrap().clone();
        let f = ac::largefiles::LargeFileFilter {
            roots: filter.roots.into_iter().map(PathBuf::from).collect(),
            min_size: filter.min_size,
            min_age_days: filter.min_age_days,
            kinds: filter.kinds.map(|v| v.into_iter().map(Into::into).collect()),
            include_package_contents: filter.include_package_contents,
            exclude: filter.exclude.into_iter().map(PathBuf::from).collect(),
            limit: filter.limit as usize,
        };
        let r = ac::largefiles::find(&policy, &f, &cancel.0, Some(&progress.0))?;
        Ok(LargeFileReport {
            files: r.files.into_iter().map(|f| LargeFile { item: f.item.into(), kind: f.kind.into() }).collect(),
            total_allocated_bytes: r.total_allocated_bytes,
            inaccessible: r.inaccessible.iter().map(|p| s(p)).collect(),
            duration_ms: r.duration_ms,
        })
    }

    pub fn list_applications(&self, with_sizes: bool, cancel: Arc<CancelToken>) -> Vec<AppInfo> {
        ac::apps::discover_apps(&self.layout, &ac::apps::default_app_dirs(&self.layout), with_sizes, &cancel.0).into_iter().map(Into::into).collect()
    }

    pub fn uninstall_preview(&self, app: AppInfo, cancel: Arc<CancelToken>) -> Vec<ScanItem> {
        let policy = self.policy.read().unwrap().clone();
        ac::apps::uninstall_preview(&policy, &app.into(), &cancel.0).into_iter().map(Into::into).collect()
    }

    pub fn orphaned_leftovers(&self, installed: Vec<AppInfo>, cancel: Arc<CancelToken>) -> ScanReport {
        let policy = self.policy.read().unwrap().clone();
        let apps: Vec<ac::apps::AppInfo> = installed.into_iter().map(Into::into).collect();
        ac::apps::orphaned_leftovers(&policy, &apps, &cancel.0).into()
    }

    pub fn launch_items(&self) -> Vec<LaunchItem> {
        let policy = self.policy.read().unwrap().clone();
        ac::startup::list_launch_items(&self.layout, &policy)
            .into_iter()
            .map(|i| LaunchItem {
                plist_path: s(&i.plist_path),
                label: i.label,
                program: i.program.map(|p| s(&p)),
                program_exists: i.program_exists,
                run_at_load: i.run_at_load,
                keep_alive: i.keep_alive,
                interval_secs: i.interval_secs,
                disabled_in_plist: i.disabled_in_plist,
                scope: i.scope.into(),
                vendor_hint: i.vendor_hint,
                explanation: i.explanation,
                risk: i.risk.into(),
                removable: i.removable,
                modified_secs: i.modified_secs,
                identity: i.identity.map(Into::into),
            })
            .collect()
    }

    pub fn trash_summary(&self) -> TrashSummary {
        let measure = |dir: &std::path::Path| -> (u64, ac::SizeInfo) {
            let count = std::fs::read_dir(dir).map(|rd| rd.flatten().filter(|e| e.file_name() != ".DS_Store").count()).unwrap_or(0);
            let c = ac::CancellationToken::new();
            let ctx = ac::walk::WalkContext::new(&c, None);
            let size = ac::walk::measure(dir, &Default::default(), &ctx, &ac::walk::NoopVisitor).map(|n| n.size).unwrap_or_default();
            (count as u64, size)
        };
        let (home_count, home_size) = measure(&self.layout.expand("~/.Trash"));
        // Items trashed from another disk stay on that disk, in /Volumes/<disk>/.Trashes/<uid>.
        use std::os::unix::fs::MetadataExt;
        let mut other_count = 0;
        let mut other = ac::SizeInfo::default();
        if let Ok(uid) = std::fs::metadata(&self.layout.home).map(|m| m.uid()) {
            for v in ac::system::other_volumes(&self.layout.expand("/Volumes")) {
                let (c, sz) = measure(&std::path::Path::new(&v.mount_point).join(".Trashes").join(uid.to_string()));
                other_count += c;
                other.add(&sz);
            }
        }
        let mut total = home_size;
        total.add(&other);
        TrashSummary { item_count: home_count + other_count, size: total.into(), other_disks_item_count: other_count, other_disks_size: other.into() }
    }

    // Cleanup & history

    pub fn preflight(&self, request: CleanupRequest) -> Option<String> {
        ac::cleanup::preflight(&self.policy.read().unwrap(), &request.into()).err()
    }

    pub fn execute_cleanup(&self, kind: String, title: String, requests: Vec<CleanupRequest>, trasher: Arc<dyn Trasher>, cancel: Arc<CancelToken>) -> R<CleanupReport> {
        let policy = self.policy.read().unwrap().clone();
        let reqs: Vec<ac::cleanup::CleanupRequest> = requests.into_iter().map(Into::into).collect();
        let home = self.layout.home.clone();
        let free = move || ac::system::volume_capacity(&home).map(|(_, a)| a);
        let r = ac::cleanup::execute(&policy, &self.history, &kind, &title, &reqs, &TrasherAdapter(trasher), &free, &cancel.0)?;
        Ok(CleanupReport {
            transaction_id: r.transaction_id,
            results: r
                .results
                .into_iter()
                .map(|i| CleanupItemResult {
                    path: s(&i.path),
                    outcome: match i.outcome {
                        ac::cleanup::Outcome::Trashed { trashed_path } => CleanupOutcome::Trashed { trashed_path: trashed_path.map(|p| s(&p)) },
                        ac::cleanup::Outcome::Skipped { reason } => CleanupOutcome::Skipped { reason },
                        ac::cleanup::Outcome::Failed { error } => CleanupOutcome::Failed { error },
                    },
                    logical_bytes: i.logical_bytes,
                    allocated_bytes: i.allocated_bytes,
                })
                .collect(),
            trashed_count: r.trashed_count,
            skipped_count: r.skipped_count,
            failed_count: r.failed_count,
            moved_allocated_bytes: r.moved_allocated_bytes,
            moved_logical_bytes: r.moved_logical_bytes,
            free_before: r.free_before,
            free_after: r.free_after,
        })
    }

    pub fn history(&self, limit: u32) -> R<Vec<TransactionRecord>> {
        Ok(self
            .history
            .transactions(limit)?
            .into_iter()
            .map(|t| TransactionRecord {
                measured_free_change: t.measured_free_change(),
                id: t.id,
                started_at: t.started_at,
                finished_at: t.finished_at,
                kind: t.kind,
                title: t.title,
                trashed_count: t.trashed_count,
                skipped_count: t.skipped_count,
                failed_count: t.failed_count,
                restored_count: t.restored_count,
                logical_bytes: t.logical_bytes,
                allocated_bytes: t.allocated_bytes,
                free_before: t.free_before,
                free_after: t.free_after,
            })
            .collect())
    }

    pub fn transaction_items(&self, transaction_id: i64) -> R<Vec<TransactionItem>> {
        Ok(self
            .history
            .items(transaction_id)?
            .into_iter()
            .map(|i| TransactionItem {
                restorable: i.status == ac::history::ItemStatus::Trashed && i.trashed_path.as_ref().is_some_and(|p| std::fs::symlink_metadata(p).is_ok()),
                id: i.id,
                transaction_id: i.transaction_id,
                original_path: s(&i.original_path),
                trashed_path: i.trashed_path.map(|p| s(&p)),
                category: i.category,
                rule_id: i.rule_id,
                logical_bytes: i.logical_bytes,
                allocated_bytes: i.allocated_bytes,
                status: match i.status {
                    ac::history::ItemStatus::Trashed => ItemStatus::Trashed,
                    ac::history::ItemStatus::Skipped => ItemStatus::Skipped,
                    ac::history::ItemStatus::Failed => ItemStatus::Failed,
                    ac::history::ItemStatus::Restored => ItemStatus::Restored,
                },
                message: i.message,
                restored_at: i.restored_at,
            })
            .collect())
    }

    pub fn restore(&self, transaction_id: i64, item_ids: Option<Vec<i64>>) -> R<Vec<RestoreResult>> {
        Ok(ac::cleanup::restore(&self.history, transaction_id, item_ids.as_deref())?
            .into_iter()
            .map(|r| RestoreResult { item_id: r.item_id, original_path: s(&r.original_path), restored: r.restored, message: r.message })
            .collect())
    }

    pub fn last_scan(&self, kind: Option<String>) -> R<Option<ScanRun>> {
        Ok(self.history.last_scan(kind.as_deref())?.map(|r| ScanRun { at: r.at, kind: r.kind, item_count: r.item_count, reclaimable_bytes: r.reclaimable_bytes, duration_ms: r.duration_ms }))
    }

    pub fn lifetime_trashed_bytes(&self) -> R<u64> {
        Ok(self.history.lifetime_trashed_bytes()?)
    }

    // System

    pub fn system_sample(&self, top_processes: u32) -> SystemSnapshot {
        let mut g = self.monitor.lock().unwrap();
        let m = g.get_or_insert_with(ac::system::SystemMonitor::new);
        let s = m.sample(top_processes as usize);
        SystemSnapshot {
            cpu_percent: s.cpu.total_percent,
            per_core_percent: s.cpu.per_core_percent,
            load_1: s.cpu.load_1,
            load_5: s.cpu.load_5,
            load_15: s.cpu.load_15,
            memory_total: s.memory.total,
            memory_used: s.memory.used,
            memory_available: s.memory.available,
            swap_total: s.memory.swap_total,
            swap_used: s.memory.swap_used,
            memory_pressure_level: s.memory.pressure_level,
            network_received_per_sec: s.network.received_per_sec,
            network_transmitted_per_sec: s.network.transmitted_per_sec,
            disk_read_per_sec: s.disk_io.read_per_sec,
            disk_written_per_sec: s.disk_io.written_per_sec,
            process_count: s.process_count as u64,
            processes: s
                .processes
                .into_iter()
                .map(|p| ProcessSample { pid: p.pid, name: p.name, cpu_percent: p.cpu_percent, memory: p.memory, disk_read_per_sec: p.disk_read_per_sec, disk_written_per_sec: p.disk_written_per_sec })
                .collect(),
        }
    }

    pub fn host_info(&self) -> HostInfo {
        let mut g = self.monitor.lock().unwrap();
        let h = g.get_or_insert_with(ac::system::SystemMonitor::new).host_info();
        HostInfo { os_name: h.os_name, os_version: h.os_version, kernel_version: h.kernel_version, host_name: h.host_name, cpu_brand: h.cpu_brand, cpu_count: h.cpu_count as u64, uptime_secs: h.uptime_secs }
    }

    pub fn volumes(&self) -> Vec<VolumeInfo> {
        ac::system::volumes().into_iter().map(Into::into).collect()
    }
}
