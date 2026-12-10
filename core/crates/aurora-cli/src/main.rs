//! `aurora` — read-only command-line front end to the AURORA engine.
//!
//! It never moves or deletes anything: there is deliberately no `clean`
//! command. Use it for diagnostics, CI and benchmarks.
//!
//!   aurora scan [--home DIR] [--json]
//!   aurora dev ROOT... [--json]
//!   aurora dupes ROOT... [--min-size BYTES] [--json]
//!   aurora analyze ROOT [--json]
//!   aurora large ROOT... [--min-size BYTES] [--min-age-days N] [--json]
//!   aurora apps [--home DIR]
//!   aurora startup [--home DIR]
//!   aurora check PATH...          (safety verdict for paths)
//!   aurora sample                 (one system metrics sample)
//!   aurora volumes                (mounted disks; which count as external)
//!   aurora bench DIR [--files N]  (generate a synthetic tree in DIR and time scans)

use aurora_core::explain::format_bytes;
use aurora_core::*;
use std::path::PathBuf;
use std::time::Instant;

struct Args {
    cmd: String,
    positional: Vec<String>,
    json: bool,
    home: Option<PathBuf>,
    min_size: Option<u64>,
    min_age_days: Option<u32>,
    files: usize,
}

fn parse() -> Args {
    let mut it = std::env::args().skip(1);
    let cmd = it.next().unwrap_or_else(|| "help".into());
    let mut a = Args { cmd, positional: vec![], json: false, home: None, min_size: None, min_age_days: None, files: 100_000 };
    while let Some(x) = it.next() {
        match x.as_str() {
            "--json" => a.json = true,
            "--home" => a.home = it.next().map(PathBuf::from),
            "--min-size" => a.min_size = it.next().and_then(|v| v.parse().ok()),
            "--min-age-days" => a.min_age_days = it.next().and_then(|v| v.parse().ok()),
            "--files" => a.files = it.next().and_then(|v| v.parse().ok()).unwrap_or(a.files),
            _ => a.positional.push(x),
        }
    }
    a
}

fn home(a: &Args) -> PathBuf {
    a.home.clone().or_else(|| std::env::var_os("HOME").map(PathBuf::from)).unwrap_or_else(|| "/".into())
}

fn roots(a: &Args) -> Vec<PathBuf> {
    if a.positional.is_empty() { vec![home(a)] } else { a.positional.iter().map(PathBuf::from).collect() }
}

fn print_report(r: &ScanReport, json: bool) {
    if json {
        println!("{}", serde_json::to_string_pretty(r).unwrap());
        return;
    }
    for i in &r.items {
        println!("{:>10}  {:<6} {:<13} {:<22} {}", format_bytes(i.size.allocated), format!("{:?}", i.risk), format!("{:?}", i.recommendation), i.category.title(), i.path.display());
    }
    println!("\n{} items, {} total, {} estimated reclaimable (preselected Green only), {} ms",
        r.items.len(), format_bytes(r.items.iter().map(|i| i.size.allocated).sum()), format_bytes(r.estimated_reclaimable_bytes), r.duration_ms);
    for ins in explain::insights(r) {
        println!("• {} — {}", ins.title, ins.detail);
    }
    if !r.inaccessible_locations.is_empty() {
        println!("{} locations could not be read (e.g. {})", r.inaccessible_locations.len(), r.inaccessible_locations[0].display());
    }
}

fn main() {
    let a = parse();
    let cancel = CancellationToken::new();
    let h = home(&a);
    let layout = paths::Layout::new(&h);
    let policy = safety::SafetyPolicy::new(layout.clone());
    match a.cmd.as_str() {
        "scan" => {
            let tmp = std::env::var_os("TMPDIR").map(PathBuf::from);
            let r = rules::scan(&policy, &rules::builtin_rules(&layout, tmp.as_deref()), &cancel, None).expect("scan");
            print_report(&r, a.json);
        }
        "dev" => {
            let r = devclean::scan(&policy, &devclean::DevScanOptions { roots: roots(&a), max_depth: 8 }, &cancel, None).expect("dev scan");
            print_report(&r, a.json);
        }
        "dupes" => {
            let o = duplicates::DuplicateOptions { roots: roots(&a), min_size: a.min_size.unwrap_or(64 * 1024), ..Default::default() };
            let r = duplicates::find_duplicates(&policy, &o, &cancel, None).expect("duplicates");
            if a.json {
                println!("{}", serde_json::to_string_pretty(&r).unwrap());
            } else {
                for g in &r.groups {
                    println!("{} × {} ({} reclaimable) — keep {}", g.files.len(), format_bytes(g.logical_bytes), format_bytes(g.reclaimable_bytes), g.files[g.keep_index].path.display());
                    for (i, f) in g.files.iter().enumerate() {
                        if i != g.keep_index { println!("      duplicate: {}", f.path.display()); }
                    }
                }
                println!("\n{} groups, {} reclaimable, {} files considered, {} hashed, {} ms", r.groups.len(), format_bytes(r.reclaimable_bytes), r.files_considered, format_bytes(r.bytes_hashed), r.duration_ms);
            }
        }
        "analyze" => {
            let root = roots(&a).remove(0);
            let r = analyzer::analyze(&analyzer::AnalyzeOptions { root, exclude: vec![], same_device: true, largest_files: 20 }, &cancel, None).expect("analyze");
            if a.json {
                println!("{}", serde_json::json!({"root": r.root, "total": r.root_node().size, "kinds": r.kinds, "ages": r.ages, "largest_files": r.largest_files, "inaccessible": r.inaccessible.len(), "duration_ms": r.duration_ms}));
            } else {
                let root = r.root_node();
                println!("{}: {} on disk ({} logical), {} files, {} folders, {} ms", r.root.display(), format_bytes(root.size.allocated), format_bytes(root.size.logical), root.size.file_count, root.size.dir_count, r.duration_ms);
                println!("\nLargest folders:");
                for id in r.largest_directories(10) {
                    println!("  {:>10}  {}", format_bytes(r.nodes[id].size.allocated), r.path_of(id).display());
                }
                println!("\nBy type:");
                for b in &r.kinds { if b.allocated_bytes > 0 { println!("  {:>10}  {} ({} files)", format_bytes(b.allocated_bytes), b.label, b.file_count); } }
                println!("\nBy age:");
                for b in &r.ages { println!("  {:>10}  {}", format_bytes(b.allocated_bytes), b.label); }
                println!("\nLargest files:");
                for f in r.largest_files.iter().take(10) { println!("  {:>10}  {}", format_bytes(f.allocated_bytes), f.path.display()); }
                if !r.inaccessible.is_empty() { println!("\n{} locations unreadable", r.inaccessible.len()); }
            }
        }
        "large" => {
            let f = largefiles::LargeFileFilter { roots: roots(&a), min_size: a.min_size.unwrap_or(100_000_000), min_age_days: a.min_age_days, ..Default::default() };
            let r = largefiles::find(&policy, &f, &cancel, None).expect("large files");
            if a.json { println!("{}", serde_json::to_string_pretty(&r).unwrap()); } else {
                for x in &r.files { println!("{:>10}  {:<10} {}", format_bytes(x.item.size.allocated), x.kind.title(), x.item.path.display()); }
                println!("\n{} files, {}", r.files.len(), format_bytes(r.total_allocated_bytes));
            }
        }
        "apps" => {
            for app in apps::discover_apps(&layout, &apps::default_app_dirs(&layout), true, &cancel) {
                println!("{:>10}  {:<30} {:<40} {}{}", format_bytes(app.size.allocated), app.name, app.bundle_id, app.version, if app.protected { "  [protected]" } else { "" });
            }
        }
        "startup" => {
            for i in startup::list_launch_items(&layout, &policy) {
                println!("{:?}  {}{}\n    {}", i.scope, i.label, if i.removable { "  [orphaned]" } else { "" }, i.explanation);
            }
        }
        "check" => {
            for p in &a.positional {
                let v = policy.evaluate(std::path::Path::new(p), Risk::Green);
                println!("{p}: {:?} (eligible: {}, preselect: {})", v.risk, v.eligible, v.preselect);
                for r in v.reasons { println!("    - {r}"); }
            }
        }
        "sample" => {
            let mut m = system::SystemMonitor::new();
            std::thread::sleep(std::time::Duration::from_millis(500));
            let s = m.sample(10);
            println!("{}", serde_json::to_string_pretty(&s).unwrap());
        }
        "volumes" => {
            for v in system::volumes() {
                println!("{:>10} free of {:>10}  {:<8} {}{}{}  {}", format_bytes(v.available), format_bytes(v.total), v.file_system,
                    if v.external { "[external]" } else { "" }, if v.read_only { "[read-only]" } else { "" }, if v.removable { "[removable]" } else { "" }, v.mount_point);
            }
        }
        "bench" => bench(&a),
        _ => {
            eprintln!("aurora — read-only diagnostics for the AURORA engine\n\ncommands: scan, dev, dupes, analyze, large, apps, startup, check, sample, volumes, bench\nNothing is ever moved or deleted by this tool.");
        }
    }
}

/// Builds a synthetic tree (never touches user data) and times the engine.
fn bench(a: &Args) {
    let dir = PathBuf::from(a.positional.first().expect("usage: aurora bench DIR [--files N]"));
    assert!(std::fs::read_dir(&dir).map(|mut d| d.next().is_none()).unwrap_or(true), "bench DIR must be empty or not exist");
    let n = a.files;
    let t = Instant::now();
    let per_dir = 200;
    for i in 0..n {
        let d = dir.join(format!("d{:03}/s{:04}", i / (per_dir * 50), (i / per_dir) % 10_000));
        if i % per_dir == 0 { std::fs::create_dir_all(&d).unwrap(); }
        // Every 97th file shares content with another, to give the duplicate finder work.
        let size = 512 + (i % 7) * 1024;
        let byte = if i % 97 == 0 { 0xAB } else { (i % 251) as u8 };
        std::fs::write(d.join(format!("f{i}.bin")), vec![byte; size]).unwrap();
    }
    println!("generated {n} files in {:.2?}", t.elapsed());
    let cancel = CancellationToken::new();
    let rss = || std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmHWM")).map(|l| l.split_whitespace().nth(1).unwrap_or("?").to_string() + " kB")).unwrap_or_else(|| "n/a".into());

    let t = Instant::now();
    let r = analyzer::analyze(&analyzer::AnalyzeOptions { root: dir.clone(), exclude: vec![], same_device: true, largest_files: 200 }, &cancel, None).unwrap();
    let el = t.elapsed();
    println!("analyze: {} files, {} dirs in {:.2?} ({:.0} files/s), peak RSS {}", r.root_node().size.file_count, r.root_node().size.dir_count, el, r.root_node().size.file_count as f64 / el.as_secs_f64(), rss());

    let policy = safety::SafetyPolicy::new(paths::Layout::new(&dir));
    let t = Instant::now();
    let d = duplicates::find_duplicates(&policy, &duplicates::DuplicateOptions { roots: vec![dir.clone()], min_size: 1, ..Default::default() }, &cancel, None).unwrap();
    println!("duplicates: {} groups among {} files in {:.2?}, peak RSS {}", d.groups.len(), d.files_considered, t.elapsed(), rss());

    let c2 = CancellationToken::new();
    let c3 = c2.clone();
    let t = Instant::now();
    std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(5)); c3.cancel(); });
    let res = analyzer::analyze(&analyzer::AnalyzeOptions { root: dir.clone(), exclude: vec![], same_device: true, largest_files: 10 }, &c2, None);
    println!("cancellation: analyze stopped after {:.2?} (cancelled: {})", t.elapsed(), res.is_err());
}
