use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Cooperative cancellation shared between the UI and a running operation.
#[derive(Clone, Default, Debug)]
pub struct CancellationToken(Arc<AtomicBool>);

impl CancellationToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    pub fn check(&self) -> crate::Result<()> {
        if self.is_cancelled() {
            Err(crate::AuroraError::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// Lock-free progress counters. Operations update them; the UI polls
/// [`ProgressCounters::snapshot`] on its own schedule (no callback storms).
#[derive(Default, Debug)]
pub struct ProgressCounters {
    pub files: AtomicU64,
    pub directories: AtomicU64,
    pub bytes: AtomicU64,
    pub errors: AtomicU64,
    pub phase_done: AtomicU64,
    pub phase_total: AtomicU64,
    phase: Mutex<String>,
    current: Mutex<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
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

impl ProgressCounters {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    pub fn set_phase(&self, phase: &str, total: u64) {
        *self.phase.lock().unwrap() = phase.to_string();
        self.phase_total.store(total, Ordering::Relaxed);
        self.phase_done.store(0, Ordering::Relaxed);
    }
    pub fn advance_phase(&self) {
        self.phase_done.fetch_add(1, Ordering::Relaxed);
    }
    pub fn set_current(&self, path: &std::path::Path) {
        // try_lock: never block a scanning thread just to update a status label.
        if let Ok(mut c) = self.current.try_lock() {
            c.clear();
            c.push_str(&path.to_string_lossy());
        }
    }
    pub fn add_file(&self, bytes: u64) {
        self.files.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }
    pub fn add_dir(&self) {
        self.directories.fetch_add(1, Ordering::Relaxed);
    }
    pub fn add_error(&self) {
        self.errors.fetch_add(1, Ordering::Relaxed);
    }
    pub fn snapshot(&self) -> ProgressSnapshot {
        ProgressSnapshot {
            phase: self.phase.lock().unwrap().clone(),
            current_path: self.current.lock().unwrap().clone(),
            files: self.files.load(Ordering::Relaxed),
            directories: self.directories.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
            errors: self.errors.load(Ordering::Relaxed),
            phase_done: self.phase_done.load(Ordering::Relaxed),
            phase_total: self.phase_total.load(Ordering::Relaxed),
        }
    }
}
