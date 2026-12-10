//! Rule-based cleanup discovery (Smart Scan).
//!
//! A rule names a location, what lives there, who owns it, whether it is
//! regenerable and the *proposed* risk. The [`SafetyPolicy`] has the final word.

use crate::cancel::{CancellationToken, ProgressCounters};
use crate::model::*;
use crate::paths::Layout;
use crate::safety::SafetyPolicy;
use crate::walk::{measure, NoopVisitor, WalkContext, WalkOptions};
use crate::Result;
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone)]
pub enum Matcher {
    /// Every direct child of the directory is one candidate. Children younger
    /// than `min_age_days` (by newest modification inside) are skipped.
    Children { dir: PathBuf, min_age_days: u32 },
    /// The path itself is one candidate.
    Single(PathBuf),
    /// Regular files directly inside `dir` with one of the extensions.
    FilesWithExtension { dir: PathBuf, extensions: Vec<&'static str>, min_age_days: u32 },
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub id: &'static str,
    pub title: &'static str,
    pub category: Category,
    pub risk: Risk,
    pub regenerable: bool,
    pub explanation: &'static str,
    pub matcher: Matcher,
}

/// A discovered, not yet measured candidate.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub path: PathBuf,
    pub rule_id: String,
    pub category: Category,
    pub risk: Risk,
    pub regenerable: bool,
    pub explanation: String,
    pub owner_app: Option<String>,
}

/// Refines a child of `~/Library/Caches` into a more specific category.
fn classify_cache_child(name: &str) -> (Category, Risk, &'static str) {
    const BROWSERS: &[&str] = &["Google", "com.google.Chrome", "Firefox", "Mozilla", "com.apple.Safari", "Microsoft Edge",
        "com.microsoft.edgemac", "BraveSoftware", "com.brave.Browser", "com.operasoftware.Opera", "company.thebrowser.Browser", "Vivaldi"];
    const DEV: &[(&str, &str)] = &[
        ("Homebrew", "Downloaded Homebrew bottles and source archives. Homebrew downloads them again when needed."),
        ("pip", "Python package downloads cached by pip. Re-downloaded on demand."),
        ("Yarn", "Yarn package cache. Re-downloaded on the next install."),
        ("CocoaPods", "CocoaPods spec and pod cache. Re-downloaded on `pod install`."),
        ("org.swift.swiftpm", "Swift Package Manager repository cache. Re-fetched on the next resolve."),
        ("org.carthage.CarthageKit", "Carthage dependency cache. Re-fetched on the next bootstrap."),
        ("go-build", "Go build cache. Rebuilt automatically by `go build`."),
        ("com.apple.dt.Xcode", "Xcode's own cache. Xcode recreates it."),
        ("JetBrains", "JetBrains IDE caches and indexes. Rebuilt when a project is reopened (first open will be slower)."),
        ("ms-playwright", "Browser binaries downloaded by Playwright. Re-installed with `playwright install`."),
        ("node-gyp", "Node.js native build headers. Re-downloaded when needed."),
        ("typescript", "TypeScript type acquisition cache."),
    ];
    if BROWSERS.contains(&name) {
        return (Category::BrowserCache, Risk::Green, "Web content cached by your browser (images, scripts, pages). The browser downloads it again as you browse; sign-ins and history are stored elsewhere and are not affected.");
    }
    if let Some((_, e)) = DEV.iter().find(|(n, _)| *n == name) {
        return (Category::DeveloperCache, Risk::Green, e);
    }
    if name.starts_with("com.apple.") {
        return (Category::UserCache, Risk::Yellow, "A cache managed by macOS or an Apple app. It is normally rebuilt, but some system caches hold state that is slow to recreate, so AURORA does not preselect it.");
    }
    (Category::ApplicationCache, Risk::Green, "Cached data an app stores to speed itself up. Apps recreate caches as needed; the app may be slower the first time it runs afterwards.")
}

fn looks_like_bundle_id(name: &str) -> bool {
    name.matches('.').count() >= 2 && !name.contains(' ') && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
}

pub fn builtin_rules(layout: &Layout, temp_dir: Option<&Path>) -> Vec<Rule> {
    use Category::*;
    use Matcher::*;
    let e = |t: &str| layout.expand(t);
    let mut rules = vec![
        Rule { id: "user-caches", title: "User caches", category: ApplicationCache, risk: Risk::Green, regenerable: true,
            explanation: "", matcher: Children { dir: e("~/Library/Caches"), min_age_days: 0 } },
        Rule { id: "user-logs", title: "User logs", category: SystemLog, risk: Risk::Green, regenerable: true,
            explanation: "Diagnostic logs written by apps. They are only needed when troubleshooting; apps start new logs automatically.",
            matcher: Children { dir: e("~/Library/Logs"), min_age_days: 0 } },
        Rule { id: "system-logs", title: "System-wide logs", category: SystemLog, risk: Risk::Yellow, regenerable: true,
            explanation: "Logs written by installers and system-wide services. Most require administrator rights to remove; useful when troubleshooting.",
            matcher: Children { dir: e("/Library/Logs"), min_age_days: 7 } },
        Rule { id: "saved-state", title: "Saved application state", category: ApplicationCache, risk: Risk::Green, regenerable: true,
            explanation: "Window positions macOS restores when an app reopens. Removing it only means windows open in their default places.",
            matcher: Children { dir: e("~/Library/Saved Application State"), min_age_days: 0 } },
        Rule { id: "old-installers", title: "Old installers", category: OldInstaller, risk: Risk::Yellow, regenerable: false,
            explanation: "Disk images and installer packages are rarely needed after an app is installed. Keep them if you cannot download them again.",
            matcher: FilesWithExtension { dir: e("~/Downloads"), extensions: vec!["dmg", "pkg", "mpkg", "xip"], min_age_days: 14 } },
        Rule { id: "old-archives", title: "Old archives in Downloads", category: Download, risk: Risk::Yellow, regenerable: false,
            explanation: "Compressed archives that have been in Downloads for over a month. Often already extracted, but AURORA cannot know that, so review them.",
            matcher: FilesWithExtension { dir: e("~/Downloads"), extensions: vec!["zip", "tar", "gz", "tgz", "bz2", "xz", "rar", "7z"], min_age_days: 30 } },
        // Developer: Apple toolchain
        Rule { id: "xcode-derived-data", title: "Xcode DerivedData", category: DeveloperBuildArtifact, risk: Risk::Green, regenerable: true,
            explanation: "Intermediate build products and indexes. Xcode rebuilds them; the next build of that project takes longer.",
            matcher: Children { dir: e("~/Library/Developer/Xcode/DerivedData"), min_age_days: 0 } },
        Rule { id: "xcode-archives", title: "Xcode archives", category: DeveloperBuildArtifact, risk: Risk::Yellow, regenerable: false,
            explanation: "App archives created by Product › Archive. They contain debug symbols needed to read crash reports for builds you shipped. Keep archives of released versions.",
            matcher: Children { dir: e("~/Library/Developer/Xcode/Archives"), min_age_days: 0 } },
        Rule { id: "xcode-ios-device-support", title: "iOS device support", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "Debug symbols copied from a connected device's OS version. Xcode copies them again the next time a device with that version is connected.",
            matcher: Children { dir: e("~/Library/Developer/Xcode/iOS DeviceSupport"), min_age_days: 0 } },
        Rule { id: "xcode-watchos-device-support", title: "watchOS device support", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "Debug symbols for a watchOS version. Recopied when a device with that version is connected.",
            matcher: Children { dir: e("~/Library/Developer/Xcode/watchOS DeviceSupport"), min_age_days: 0 } },
        Rule { id: "simulator-caches", title: "Simulator caches", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "Caches shared by iOS simulators (dyld shared caches). Rebuilt when a simulator boots.",
            matcher: Single(e("~/Library/Developer/CoreSimulator/Caches")) },
        Rule { id: "simulator-devices", title: "Simulator devices", category: DeveloperEnvironment, risk: Risk::Yellow, regenerable: false,
            explanation: "A simulated device, including apps and data installed in it. Prefer removing unavailable devices with Xcode's Devices window or `xcrun simctl delete unavailable`.",
            matcher: Children { dir: e("~/Library/Developer/CoreSimulator/Devices"), min_age_days: 0 } },
        // Developer: package managers
        Rule { id: "npm-cache", title: "npm cache", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "npm's content-addressed download cache. Packages are re-downloaded on the next install.",
            matcher: Single(e("~/.npm/_cacache")) },
        Rule { id: "pnpm-store", title: "pnpm store", category: DeveloperCache, risk: Risk::Yellow, regenerable: true,
            explanation: "pnpm's global package store. Projects hard-link into it, so space is only freed once their node_modules are removed too; projects need `pnpm install` afterwards.",
            matcher: Single(e("~/Library/pnpm/store")) },
        Rule { id: "yarn-berry-cache", title: "Yarn cache", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "Yarn's global package cache. Re-downloaded on the next install.",
            matcher: Single(e("~/.yarn/berry/cache")) },
        Rule { id: "gradle-caches", title: "Gradle caches", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "Downloaded dependencies and build caches. Gradle re-downloads them; the next build is slower and needs a network connection.",
            matcher: Single(e("~/.gradle/caches")) },
        Rule { id: "gradle-wrapper", title: "Gradle distributions", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "Gradle versions downloaded by the Gradle wrapper. Re-downloaded by projects that need them.",
            matcher: Single(e("~/.gradle/wrapper/dists")) },
        Rule { id: "maven-repository", title: "Maven repository", category: DeveloperCache, risk: Risk::Yellow, regenerable: true,
            explanation: "Maven's local repository. Mostly downloaded artifacts, but it can also hold artifacts you installed locally with `mvn install` that exist nowhere else.",
            matcher: Single(e("~/.m2/repository")) },
        Rule { id: "cargo-registry-cache", title: "Cargo registry cache", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "Downloaded crate archives. Cargo re-downloads them as needed.",
            matcher: Single(e("~/.cargo/registry/cache")) },
        Rule { id: "cargo-registry-src", title: "Cargo registry sources", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "Unpacked crate sources. Cargo unpacks them again from its cache or the registry.",
            matcher: Single(e("~/.cargo/registry/src")) },
        Rule { id: "cargo-git", title: "Cargo git checkouts", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "Git dependencies checked out by Cargo. Re-fetched on the next build.",
            matcher: Single(e("~/.cargo/git/checkouts")) },
        Rule { id: "go-module-cache", title: "Go module cache", category: DeveloperCache, risk: Risk::Yellow, regenerable: true,
            explanation: "Downloaded Go modules. Re-downloaded on demand; offline builds will fail until they are.",
            matcher: Single(e("~/go/pkg/mod")) },
        Rule { id: "android-cache", title: "Android SDK cache", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "Android tooling download cache.",
            matcher: Single(e("~/.android/cache")) },
        Rule { id: "vscode-cache", title: "VS Code caches", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "Visual Studio Code web and extension caches. Recreated when VS Code starts.",
            matcher: Children { dir: e("~/Library/Application Support/Code/Cache"), min_age_days: 0 } },
        Rule { id: "vscode-cached-data", title: "VS Code cached data", category: DeveloperCache, risk: Risk::Green, regenerable: true,
            explanation: "Compiled code caches for previous VS Code versions.",
            matcher: Children { dir: e("~/Library/Application Support/Code/CachedData"), min_age_days: 0 } },
    ];
    if let Some(t) = temp_dir {
        rules.push(Rule { id: "temporary-files", title: "Temporary files", category: TemporaryFiles, risk: Risk::Yellow, regenerable: true,
            explanation: "Temporary items in your private temporary folder that have not changed for at least 3 days. Running apps may still use recent ones, so those are left alone.",
            matcher: Children { dir: t.to_path_buf(), min_age_days: 3 } });
    }
    rules
}

fn now_secs() -> i64 {
    system_time_secs(Some(std::time::SystemTime::now()))
}

/// Discovery: list candidates without measuring them.
pub fn discover(policy: &SafetyPolicy, rules: &[Rule], cancel: &CancellationToken) -> (Vec<Candidate>, Vec<PathBuf>) {
    let mut out = Vec::new();
    let mut inaccessible = Vec::new();
    let now = now_secs();
    for rule in rules {
        if cancel.is_cancelled() {
            break;
        }
        let mk = |path: PathBuf, category: Category, risk: Risk, explanation: &str| {
            let name = file_name_lossy(&path);
            Candidate {
                owner_app: looks_like_bundle_id(&name).then(|| name.trim_end_matches(".savedState").to_string()),
                path,
                rule_id: rule.id.to_string(),
                category,
                risk,
                regenerable: rule.regenerable,
                explanation: explanation.to_string(),
            }
        };
        match &rule.matcher {
            Matcher::Single(p) => {
                if std::fs::symlink_metadata(p).is_ok() {
                    out.push(mk(p.clone(), rule.category, rule.risk, rule.explanation));
                }
            }
            Matcher::Children { dir, min_age_days } => {
                let rd = match std::fs::read_dir(dir) {
                    Ok(rd) => rd,
                    Err(e) => {
                        if e.kind() == std::io::ErrorKind::PermissionDenied {
                            inaccessible.push(dir.clone());
                        }
                        continue;
                    }
                };
                for entry in rd.flatten() {
                    let path = entry.path();
                    let name = file_name_lossy(&path);
                    if name == ".DS_Store" || name == ".localized" {
                        continue;
                    }
                    if *min_age_days > 0 {
                        // Checked again after measuring with the newest mtime inside.
                        if let Ok(md) = entry.metadata() {
                            let age = now - system_time_secs(md.modified().ok());
                            if !md.is_dir() && age < *min_age_days as i64 * 86_400 {
                                continue;
                            }
                        }
                    }
                    let (cat, risk, expl) = if rule.id == "user-caches" {
                        classify_cache_child(&name)
                    } else {
                        (rule.category, rule.risk, rule.explanation)
                    };
                    let mut c = mk(path, cat, risk, expl);
                    if rule.id == "simulator-devices" {
                        if let Some(desc) = describe_simulator(&c.path) {
                            c.explanation = format!("{desc}. {}", c.explanation);
                        }
                    }
                    out.push(c);
                }
            }
            Matcher::FilesWithExtension { dir, extensions, min_age_days } => {
                let Ok(rd) = std::fs::read_dir(dir) else { continue };
                for entry in rd.flatten() {
                    let path = entry.path();
                    let Ok(md) = entry.metadata() else { continue };
                    let ext_ok = crate::paths::extension_lower(&path).is_some_and(|e| extensions.contains(&e.as_str()));
                    // .pkg may be a directory bundle; allow dirs only for package-type extensions.
                    if !ext_ok || (md.is_dir() && !crate::paths::looks_like_package(&path)) {
                        continue;
                    }
                    let age = now - system_time_secs(md.modified().ok());
                    if age < *min_age_days as i64 * 86_400 {
                        continue;
                    }
                    out.push(mk(path, rule.category, rule.risk, rule.explanation));
                }
            }
        }
    }
    // A candidate enclosing protected or required locations can never be cleaned,
    // and must not swallow the candidates nested inside it during dedupe.
    out.retain(|c| !policy.encloses_protected_location(&c.path));
    (dedupe_nested(out), inaccessible)
}

fn describe_simulator(dir: &Path) -> Option<String> {
    let v: plist::Value = plist::from_file(dir.join("device.plist")).ok()?;
    let d = v.as_dictionary()?;
    let name = d.get("name")?.as_string()?;
    let runtime = d.get("runtime").and_then(|r| r.as_string()).unwrap_or("");
    // "com.apple.CoreSimulator.SimRuntime.iOS-17-2" -> "iOS 17.2"
    let last = runtime.rsplit('.').next().unwrap_or("");
    let rt = match last.split_once('-') {
        Some((os, ver)) => format!("{os} {}", ver.replace('-', ".")),
        None => last.to_string(),
    };
    Some(if rt.is_empty() { format!("Simulator “{name}”") } else { format!("Simulator “{name}” ({rt})") })
}

/// Drops candidates nested inside other candidates so nothing is counted twice.
pub fn dedupe_nested(mut v: Vec<Candidate>) -> Vec<Candidate> {
    v.sort_by(|a, b| a.path.cmp(&b.path));
    let mut out: Vec<Candidate> = Vec::with_capacity(v.len());
    for c in v {
        if let Some(last) = out.last() {
            if c.path.starts_with(&last.path) {
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// True if the current user may modify the directory containing `p`
/// (required to move `p` to the Trash).
pub fn parent_writable(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Some(parent) = p.parent() else { return false };
    let Ok(c) = std::ffi::CString::new(parent.as_os_str().as_bytes()) else { return false };
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

/// Measures a candidate and runs it through the safety policy.
pub fn assess(policy: &SafetyPolicy, c: &Candidate, ctx: &WalkContext<'_>, min_age_days: u32) -> Option<ScanItem> {
    let md = std::fs::symlink_metadata(&c.path).ok()?;
    let identity = FileIdentity::from_metadata(&md);
    let node = match measure(&c.path, &WalkOptions::default(), ctx, &NoopVisitor) {
        Ok(n) => n,
        Err(crate::AuroraError::Cancelled) => return None,
        Err(_) => Default::default(),
    };
    let modified = node.newest_modified_secs.max(system_time_secs(md.modified().ok()));
    if min_age_days > 0 && now_secs() - modified < min_age_days as i64 * 86_400 {
        return None;
    }
    if node.size.logical == 0 && node.size.allocated == 0 && node.size.unreadable == 0 {
        return None;
    }
    let verdict = policy.evaluate(&c.path, c.risk);
    let writable = parent_writable(&c.path);
    let mut notes = verdict.reasons.clone();
    if node.size.unreadable > 0 {
        notes.push(format!("{} item(s) inside could not be read; the size shown is a minimum.", node.size.unreadable));
    }
    if verdict.eligible && !writable {
        notes.push("You don't have permission to move this item. It may require an administrator.".into());
    }
    let eligible = verdict.eligible && writable;
    let recommendation = if eligible && verdict.preselect {
        Recommendation::MoveToTrash
    } else if eligible {
        Recommendation::Review
    } else {
        Recommendation::Keep
    };
    Some(ScanItem {
        name: file_name_lossy(&c.path),
        path: c.path.clone(),
        size: node.size,
        modified_secs: modified,
        category: c.category,
        rule_id: c.rule_id.clone(),
        owner_app: c.owner_app.clone(),
        risk: verdict.risk,
        recommendation,
        explanation: c.explanation.clone(),
        safety_notes: notes,
        regenerable: c.regenerable,
        trash_eligible: eligible,
        accessible: node.size.unreadable == 0,
        identity: Some(identity),
    })
}

/// Runs discovery and measurement for a rule set.
pub fn scan(policy: &SafetyPolicy, rules: &[Rule], cancel: &CancellationToken, progress: Option<&ProgressCounters>) -> Result<ScanReport> {
    let start = Instant::now();
    if let Some(p) = progress {
        p.set_phase("Discovering", rules.len() as u64);
    }
    let (candidates, mut inaccessible) = discover(policy, rules, cancel);
    cancel.check()?;
    if let Some(p) = progress {
        p.set_phase("Measuring", candidates.len() as u64);
    }
    let ctx = WalkContext::new(cancel, progress);
    let age_of = |c: &Candidate| {
        rules.iter().find(|r| r.id == c.rule_id).map(|r| match r.matcher {
            Matcher::Children { min_age_days, .. } => min_age_days,
            _ => 0,
        }).unwrap_or(0)
    };
    let items: Vec<ScanItem> = candidates
        .par_iter()
        .filter_map(|c| {
            let r = assess(policy, c, &ctx, age_of(c));
            if let Some(p) = progress {
                p.advance_phase();
            }
            r
        })
        .collect();
    let cancelled = cancel.is_cancelled();
    if cancelled {
        return Err(crate::AuroraError::Cancelled);
    }
    inaccessible.extend(ctx.inaccessible());
    Ok(ScanReport::from_items(items, inaccessible, start.elapsed().as_millis() as u64, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(p: &Path, n: usize) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![7u8; n]).unwrap();
    }

    #[test]
    fn smart_scan_classifies_and_never_preselects_unsafe() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let layout = Layout::with_root(&home, t.path().join("root"));
        write(&home.join("Library/Caches/com.example.editor/blob"), 4096);
        write(&home.join("Library/Caches/Google/Chrome/Default/Cache/data"), 8192);
        write(&home.join("Library/Caches/Homebrew/downloads/x.tar.gz"), 2048);
        write(&home.join("Library/Caches/com.apple.Spotlight/idx"), 1024);
        write(&home.join("Library/Logs/SomeApp/log.txt"), 100);
        write(&home.join("Library/Developer/Xcode/DerivedData/App-abc/Build/x.o"), 5000);
        write(&home.join("Library/Developer/Xcode/Archives/2026-01-01/App.xcarchive/Info.plist"), 300);
        write(&home.join(".npm/_cacache/content/aa"), 777);
        write(&home.join("Library/Keychains/login.keychain-db"), 999);
        write(&home.join("Documents/thesis.docx"), 12345);
        let policy = SafetyPolicy::new(layout.clone());
        let rules = builtin_rules(&layout, None);
        let r = scan(&policy, &rules, &CancellationToken::new(), None).unwrap();

        let find = |suffix: &str| r.items.iter().find(|i| i.path.ends_with(suffix)).unwrap_or_else(|| panic!("missing {suffix}"));
        assert_eq!(find("com.example.editor").category, Category::ApplicationCache);
        assert_eq!(find("com.example.editor").owner_app.as_deref(), Some("com.example.editor"));
        assert_eq!(find("Google").category, Category::BrowserCache);
        assert_eq!(find("Homebrew").category, Category::DeveloperCache);
        assert_eq!(find("com.apple.Spotlight").risk, Risk::Yellow);
        assert_eq!(find("com.apple.Spotlight").recommendation, Recommendation::Review);
        assert_eq!(find("App-abc").recommendation, Recommendation::MoveToTrash);
        assert_eq!(find("2026-01-01").risk, Risk::Yellow);
        assert_eq!(find("_cacache").size.logical, 777);
        assert!(r.items.iter().all(|i| !i.path.starts_with(home.join("Library/Keychains"))));
        assert!(r.items.iter().all(|i| !i.path.starts_with(home.join("Documents"))));
        // No container directory is ever a candidate.
        assert!(r.items.iter().all(|i| i.path != home.join("Library/Caches")));
        // Estimated reclaimable counts only preselected items.
        let pre: u64 = r.items.iter().filter(|i| i.recommendation == Recommendation::MoveToTrash).map(|i| i.size.allocated).sum();
        assert_eq!(r.estimated_reclaimable_bytes, pre);
        // Every preselected item is Green.
        assert!(r.items.iter().filter(|i| i.recommendation == Recommendation::MoveToTrash).all(|i| i.risk == Risk::Green));
    }

    #[test]
    fn temp_rule_enclosing_home_does_not_hide_caches() {
        // Regression: when TMPDIR is an ancestor of home (e.g. tests, unusual setups),
        // the temp-files rule must not swallow cache candidates inside home.
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("sandbox/home");
        let layout = Layout::with_root(&home, t.path().join("root"));
        write(&home.join("Library/Caches/com.example.editor/blob"), 4096);
        let rules = builtin_rules(&layout, Some(t.path()));
        let policy = SafetyPolicy::new(layout);
        let r = scan(&policy, &rules, &CancellationToken::new(), None).unwrap();
        assert!(r.items.iter().any(|i| i.path.ends_with("com.example.editor")), "{:?}", r.items.iter().map(|i| &i.path).collect::<Vec<_>>());
        assert!(!r.items.iter().any(|i| i.path == t.path().join("sandbox")));
        assert_eq!(policy.evaluate(&t.path().join("sandbox"), Risk::Green).risk, Risk::Red);
    }

    #[test]
    fn nested_candidates_deduped() {
        let c = |p: &str| Candidate { path: p.into(), rule_id: "r".into(), category: Category::Other, risk: Risk::Green, regenerable: true, explanation: String::new(), owner_app: None };
        let v = dedupe_nested(vec![c("/a/b/c"), c("/a/b"), c("/a/bc")]);
        let paths: Vec<_> = v.iter().map(|c| c.path.clone()).collect();
        assert_eq!(paths, vec![PathBuf::from("/a/b"), PathBuf::from("/a/bc")]);
    }

    #[test]
    fn young_installers_skipped_old_ones_found() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let layout = Layout::with_root(&home, t.path().join("root"));
        write(&home.join("Downloads/new.dmg"), 100);
        write(&home.join("Downloads/old.dmg"), 100);
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(40 * 86_400);
        let f = fs::File::options().write(true).open(home.join("Downloads/old.dmg")).unwrap();
        f.set_modified(old).unwrap();
        let rules: Vec<Rule> = builtin_rules(&layout, None).into_iter().filter(|r| r.id == "old-installers").collect();
        let r = scan(&SafetyPolicy::new(layout), &rules, &CancellationToken::new(), None).unwrap();
        assert_eq!(r.items.len(), 1);
        assert!(r.items[0].path.ends_with("old.dmg"));
        assert_eq!(r.items[0].risk, Risk::Yellow);
    }

    #[test]
    fn cancelled_scan_errors() {
        let t = tempfile::tempdir().unwrap();
        let layout = Layout::new(t.path());
        let c = CancellationToken::new();
        c.cancel();
        assert!(scan(&SafetyPolicy::new(layout.clone()), &builtin_rules(&layout, None), &c, None).is_err());
    }
}
