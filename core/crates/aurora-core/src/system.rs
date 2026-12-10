//! Live system metrics through public interfaces (sysinfo → host_statistics,
//! libproc, sysctl on macOS). No RAM "cleaning", no process termination here.
//!
//! Battery, thermal state and purgeable-aware volume capacity come from the
//! Swift layer (IOKit / ProcessInfo / URLResourceValues).

use serde::Serialize;
use std::path::Path;
use sysinfo::{Disks, Networks, ProcessesToUpdate, System};

#[derive(Debug, Clone, Serialize)]
pub struct CpuStats {
    pub total_percent: f32,
    pub per_core_percent: Vec<f32>,
    pub load_1: f64,
    pub load_5: f64,
    pub load_15: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemoryStats {
    pub total: u64,
    pub used: u64,
    pub available: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    /// macOS memory pressure: 1 = normal, 2 = warning, 4 = critical. None elsewhere.
    pub pressure_level: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessStats {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory: u64,
    pub disk_read_per_sec: u64,
    pub disk_written_per_sec: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkStats {
    pub received_per_sec: u64,
    pub transmitted_per_sec: u64,
    pub total_received: u64,
    pub total_transmitted: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskIoStats {
    /// Summed from per-process counters visible to this user; an approximation.
    pub read_per_sec: u64,
    pub written_per_sec: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct VolumeStats {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub total: u64,
    pub available: u64,
    pub removable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct HostInfo {
    pub os_name: String,
    pub os_version: String,
    pub kernel_version: String,
    pub host_name: String,
    pub cpu_brand: String,
    pub cpu_count: usize,
    pub uptime_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemSnapshot {
    pub cpu: CpuStats,
    pub memory: MemoryStats,
    pub network: NetworkStats,
    pub disk_io: DiskIoStats,
    pub processes: Vec<ProcessStats>,
    pub process_count: usize,
}

/// Keeps state between samples so rates (CPU %, bytes/s) can be computed.
pub struct SystemMonitor {
    sys: System,
    nets: Networks,
    last: std::time::Instant,
}

impl Default for SystemMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemMonitor {
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        sys.refresh_processes(ProcessesToUpdate::All, true);
        Self { sys, nets: Networks::new_with_refreshed_list(), last: std::time::Instant::now() }
    }

    pub fn host_info(&self) -> HostInfo {
        HostInfo {
            os_name: System::name().unwrap_or_default(),
            os_version: System::os_version().unwrap_or_default(),
            kernel_version: System::kernel_version().unwrap_or_default(),
            host_name: System::host_name().unwrap_or_default(),
            cpu_brand: self.sys.cpus().first().map(|c| c.brand().to_string()).unwrap_or_default(),
            cpu_count: self.sys.cpus().len(),
            uptime_secs: System::uptime(),
        }
    }

    /// Takes a sample. Call at a modest interval (≥ 1 s); the first call after
    /// construction reports rates over the time since construction.
    pub fn sample(&mut self, top_processes: usize) -> SystemSnapshot {
        let elapsed = self.last.elapsed().as_secs_f64().max(0.001);
        self.last = std::time::Instant::now();
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes(ProcessesToUpdate::All, true);
        self.nets.refresh(true);
        let la = System::load_average();
        let rate = |b: u64| (b as f64 / elapsed) as u64;

        let mut procs: Vec<ProcessStats> = self
            .sys
            .processes()
            .values()
            .map(|p| {
                let du = p.disk_usage();
                ProcessStats {
                    pid: p.pid().as_u32(),
                    name: p.name().to_string_lossy().into_owned(),
                    cpu_percent: p.cpu_usage(),
                    memory: p.memory(),
                    disk_read_per_sec: rate(du.read_bytes),
                    disk_written_per_sec: rate(du.written_bytes),
                }
            })
            .collect();
        let disk_io = DiskIoStats {
            read_per_sec: procs.iter().map(|p| p.disk_read_per_sec).sum(),
            written_per_sec: procs.iter().map(|p| p.disk_written_per_sec).sum(),
        };
        let process_count = procs.len();
        procs.sort_by(|a, b| b.cpu_percent.partial_cmp(&a.cpu_percent).unwrap_or(std::cmp::Ordering::Equal).then(b.memory.cmp(&a.memory)));
        procs.truncate(top_processes);

        let (mut rx, mut tx, mut trx, mut ttx) = (0, 0, 0, 0);
        for (_, d) in &self.nets {
            rx += d.received();
            tx += d.transmitted();
            trx += d.total_received();
            ttx += d.total_transmitted();
        }
        SystemSnapshot {
            cpu: CpuStats {
                total_percent: self.sys.global_cpu_usage(),
                per_core_percent: self.sys.cpus().iter().map(|c| c.cpu_usage()).collect(),
                load_1: la.one,
                load_5: la.five,
                load_15: la.fifteen,
            },
            memory: MemoryStats {
                total: self.sys.total_memory(),
                used: self.sys.used_memory(),
                available: self.sys.available_memory(),
                swap_total: self.sys.total_swap(),
                swap_used: self.sys.used_swap(),
                pressure_level: memory_pressure_level(),
            },
            network: NetworkStats { received_per_sec: rate(rx), transmitted_per_sec: rate(tx), total_received: trx, total_transmitted: ttx },
            disk_io,
            processes: procs,
            process_count,
        }
    }
}

pub fn volumes() -> Vec<VolumeStats> {
    Disks::new_with_refreshed_list()
        .iter()
        .map(|d| VolumeStats {
            name: d.name().to_string_lossy().into_owned(),
            mount_point: d.mount_point().to_string_lossy().into_owned(),
            file_system: d.file_system().to_string_lossy().into_owned(),
            total: d.total_space(),
            available: d.available_space(),
            removable: d.is_removable(),
        })
        .collect()
}

/// (total, available-to-user) bytes for the volume containing `path`, via statvfs.
/// On macOS prefer `volumeAvailableCapacityForImportantUsage`, which also
/// counts purgeable space macOS can free on demand.
pub fn volume_capacity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let frsize = s.f_frsize as u64;
    Some((s.f_blocks as u64 * frsize, s.f_bavail as u64 * frsize))
}

#[cfg(target_os = "macos")]
pub fn memory_pressure_level() -> Option<u32> {
    let name = std::ffi::CString::new("kern.memorystatus_vm_pressure_level").ok()?;
    let mut level: libc::c_int = 0;
    let mut len = std::mem::size_of::<libc::c_int>();
    let r = unsafe { libc::sysctlbyname(name.as_ptr(), &mut level as *mut _ as *mut libc::c_void, &mut len, std::ptr::null_mut(), 0) };
    (r == 0).then_some(level as u32)
}

#[cfg(not(target_os = "macos"))]
pub fn memory_pressure_level() -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_is_sane() {
        let mut m = SystemMonitor::new();
        std::thread::sleep(std::time::Duration::from_millis(250));
        let s = m.sample(5);
        assert!(s.memory.total > 0);
        assert!(s.memory.used <= s.memory.total);
        assert!(s.cpu.total_percent >= 0.0 && s.cpu.total_percent <= 100.0 * s.cpu.per_core_percent.len().max(1) as f32);
        assert!(s.process_count > 0);
        assert!(s.processes.len() <= 5);
        let (total, avail) = volume_capacity(Path::new("/")).unwrap();
        assert!(total > 0 && avail <= total);
        assert!(m.host_info().cpu_count > 0);
    }
}
