//! Application discovery and validated leftover detection.
//!
//! Ownership is established by **bundle identifier**, never by fuzzy names.
//! Locations matched only by the app's exact display name are reported as
//! "unverified" (Yellow, never preselected) with that caveat explained.

use crate::cancel::CancellationToken;
use crate::model::*;
use crate::paths::Layout;
use crate::rules::{assess, Candidate};
use crate::safety::SafetyPolicy;
use crate::walk::{measure, NoopVisitor, WalkContext, WalkOptions};
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct AppInfo {
    pub path: PathBuf,
    pub name: String,
    pub bundle_id: String,
    pub version: String,
    pub build: String,
    pub size: SizeInfo,
    pub is_apple: bool,
    /// Lives on the sealed system volume or is an Apple app: never removable.
    pub protected: bool,
    pub modified_secs: i64,
}

pub struct BundleInfo {
    pub bundle_id: String,
    pub name: String,
    pub version: String,
    pub build: String,
}

pub fn read_bundle_info(app: &Path) -> Option<BundleInfo> {
    let v: plist::Value = plist::from_file(app.join("Contents/Info.plist")).ok()?;
    let d = v.as_dictionary()?;
    let s = |k: &str| d.get(k).and_then(|v| v.as_string()).map(str::to_string);
    let bundle_id = s("CFBundleIdentifier")?;
    let name = s("CFBundleDisplayName")
        .or_else(|| s("CFBundleName"))
        .unwrap_or_else(|| app.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    Some(BundleInfo { bundle_id, name, version: s("CFBundleShortVersionString").unwrap_or_default(), build: s("CFBundleVersion").unwrap_or_default() })
}

/// Default search locations for installed apps.
pub fn default_app_dirs(layout: &Layout) -> Vec<PathBuf> {
    vec![layout.expand("/Applications"), layout.expand("/Applications/Utilities"), layout.expand("~/Applications"), layout.expand("/System/Applications"), layout.expand("/System/Applications/Utilities")]
}

pub fn discover_apps(layout: &Layout, dirs: &[PathBuf], with_sizes: bool, cancel: &CancellationToken) -> Vec<AppInfo> {
    let mut bundles: Vec<PathBuf> = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if !ft.is_dir() {
                continue;
            }
            if crate::paths::extension_lower(&p).as_deref() == Some("app") {
                bundles.push(p);
            } else if !dirs.contains(&p) {
                // One level of grouping folders, e.g. /Applications/Setapp.
                if let Ok(rd2) = std::fs::read_dir(&p) {
                    for e2 in rd2.flatten() {
                        let p2 = e2.path();
                        if crate::paths::extension_lower(&p2).as_deref() == Some("app") && e2.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                            bundles.push(p2);
                        }
                    }
                }
            }
        }
    }
    bundles.sort();
    bundles.dedup();
    let system = layout.expand("/System");
    let ctx = WalkContext::new(cancel, None);
    let mut apps: Vec<AppInfo> = bundles
        .par_iter()
        .filter_map(|p| {
            if cancel.is_cancelled() {
                return None;
            }
            let info = read_bundle_info(p)?;
            let is_apple = info.bundle_id.starts_with("com.apple.");
            let size = if with_sizes { measure(p, &WalkOptions::default(), &ctx, &NoopVisitor).map(|n| n.size).unwrap_or_default() } else { SizeInfo::default() };
            let modified_secs = std::fs::symlink_metadata(p).ok().map(|m| system_time_secs(m.modified().ok())).unwrap_or(0);
            Some(AppInfo { protected: is_apple || p.starts_with(&system), is_apple, path: p.clone(), name: info.name, bundle_id: info.bundle_id, version: info.version, build: info.build, size, modified_secs })
        })
        .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// Validated locations for one app, plus exact-name matches marked unverified.
pub fn related_candidates(layout: &Layout, bundle_id: &str, app_name: &str) -> Vec<Candidate> {
    let mut out = Vec::new();
    if bundle_id.is_empty() || bundle_id.contains('/') || bundle_id.contains("..") {
        return out;
    }
    let lib = layout.library();
    let push = |out: &mut Vec<Candidate>, p: PathBuf, cat: Category, risk: Risk, regen: bool, expl: &str| {
        if std::fs::symlink_metadata(&p).is_ok() {
            out.push(Candidate { path: p, rule_id: "app-leftover".into(), category: cat, risk, regenerable: regen, explanation: expl.into(), owner_app: Some(bundle_id.to_string()) });
        }
    };
    use Category::*;
    push(&mut out, lib.join("Caches").join(bundle_id), ApplicationLeftover, Risk::Green, true, "The app's cache (matched by bundle identifier).");
    push(&mut out, lib.join("HTTPStorages").join(bundle_id), ApplicationLeftover, Risk::Green, true, "The app's network cache (matched by bundle identifier).");
    push(&mut out, lib.join("Saved Application State").join(format!("{bundle_id}.savedState")), ApplicationLeftover, Risk::Green, true, "Window state for the app (matched by bundle identifier).");
    push(&mut out, lib.join("Logs").join(bundle_id), ApplicationLeftover, Risk::Green, true, "The app's logs (matched by bundle identifier).");
    push(&mut out, lib.join("Preferences").join(format!("{bundle_id}.plist")), ApplicationLeftover, Risk::Yellow, false, "The app's settings (matched by bundle identifier). Keep it if you might reinstall the app.");
    push(&mut out, lib.join("Application Support").join(bundle_id), ApplicationLeftover, Risk::Yellow, false, "The app's data folder (matched by bundle identifier). It may contain documents, libraries or licences.");
    push(&mut out, lib.join("Containers").join(bundle_id), ApplicationLeftover, Risk::Yellow, false, "The app's sandbox container (matched by bundle identifier). It can contain documents and settings you created in the app.");
    push(&mut out, lib.join("WebKit").join(bundle_id), ApplicationLeftover, Risk::Yellow, false, "Web storage used by the app (matched by bundle identifier).");
    push(&mut out, lib.join("Application Scripts").join(bundle_id), ApplicationLeftover, Risk::Yellow, false, "Scripts installed for the app (matched by bundle identifier).");
    // Extensions and helpers: identifiers nested under the app's identifier (com.vendor.app.helper).
    for dir in ["Containers", "Application Scripts", "Caches", "Preferences"] {
        if let Ok(rd) = std::fs::read_dir(lib.join(dir)) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with(&format!("{bundle_id}.")) && n != format!("{bundle_id}.plist") && n != format!("{bundle_id}.savedState") {
                    push(&mut out, e.path(), ApplicationLeftover, Risk::Yellow, false, "Belongs to a helper or extension of the app (its identifier is nested under the app's).");
                }
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(lib.join("LaunchAgents")) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n == format!("{bundle_id}.plist") || n.starts_with(&format!("{bundle_id}.")) {
                push(&mut out, e.path(), ApplicationLeftover, Risk::Yellow, false, "Starts a helper of this app when you log in. Removing it takes effect after you log out.");
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(lib.join("Group Containers")) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.ends_with(&format!(".{bundle_id}")) {
                push(&mut out, e.path(), ApplicationLeftover, Risk::Red, false, "Data shared between this app and others from the same developer. AURORA leaves group containers alone.");
            }
        }
    }
    // Exact display-name matches: plausible, not proven.
    let name_ok = !app_name.is_empty() && !app_name.contains('/') && app_name != "." && app_name != "..";
    if name_ok {
        for dir in ["Application Support", "Caches", "Logs"] {
            push(&mut out, lib.join(dir).join(app_name), ApplicationLeftover, Risk::Yellow, false,
                "Unverified: this folder has the same name as the app, but nothing proves the app created it. Another app could share the name. Inspect it before removing.");
        }
    }
    crate::rules::dedupe_nested(out)
}

/// Builds the uninstall preview: the app bundle plus related files, each assessed by the safety policy.
pub fn uninstall_preview(policy: &SafetyPolicy, app: &AppInfo, cancel: &CancellationToken) -> Vec<ScanItem> {
    let ctx = WalkContext::new(cancel, None);
    let mut items = Vec::new();
    let bundle = Candidate {
        path: app.path.clone(),
        rule_id: "app-bundle".into(),
        category: Category::ApplicationBundle,
        risk: if app.protected { Risk::Red } else { Risk::Yellow },
        regenerable: false,
        explanation: if app.protected { "Apple and system apps are part of macOS and can't be removed.".into() } else { format!("The {} application itself. You can reinstall it from where you got it.", app.name) },
        owner_app: Some(app.bundle_id.clone()),
    };
    if let Some(mut it) = assess(policy, &bundle, &ctx, 0) {
        if app.protected {
            it.risk = Risk::Red;
            it.trash_eligible = false;
            it.recommendation = Recommendation::Keep;
        }
        items.push(it);
    }
    if !app.protected {
        let cands = related_candidates(policy.layout(), &app.bundle_id, &app.name);
        items.extend(cands.par_iter().filter_map(|c| assess(policy, c, &ctx, 0)).collect::<Vec<_>>());
    }
    // Nothing in an uninstall is preselected silently; the UI shows it all for review.
    for it in &mut items {
        if it.recommendation == Recommendation::MoveToTrash && it.category == Category::ApplicationBundle {
            it.recommendation = Recommendation::Review;
        }
    }
    items
}

/// Leftovers of apps that are no longer installed: bundle-id named folders in
/// Library locations with no installed app claiming them.
pub fn orphaned_leftovers(policy: &SafetyPolicy, installed: &[AppInfo], cancel: &CancellationToken) -> ScanReport {
    let start = std::time::Instant::now();
    let lib = policy.layout().library();
    let known: Vec<&str> = installed.iter().map(|a| a.bundle_id.as_str()).collect();
    let claimed = |id: &str| known.iter().any(|k| id == *k || id.starts_with(&format!("{k}.")));
    let mut ids: Vec<String> = Vec::new();
    for dir in ["Application Support", "Caches", "Containers", "Saved Application State", "HTTPStorages", "Logs"] {
        if let Ok(rd) = std::fs::read_dir(lib.join(dir)) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                let id = n.trim_end_matches(".savedState").to_string();
                let looks = id.matches('.').count() >= 2 && !id.contains(' ') && !id.starts_with("com.apple.");
                if looks && !claimed(&id) && !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
    }
    let ctx = WalkContext::new(cancel, None);
    let mut items: Vec<ScanItem> = Vec::new();
    for id in ids {
        if cancel.is_cancelled() {
            break;
        }
        for mut c in related_candidates(policy.layout(), &id, "") {
            c.explanation = format!("No installed app uses the identifier “{id}”. {} If you still use this app from another location, keep it.", c.explanation);
            // Never preselect leftovers of apps we can't see: the app may live on another volume.
            c.risk = c.risk.max(Risk::Yellow);
            if let Some(it) = assess(policy, &c, &ctx, 0) {
                items.push(it);
            }
        }
    }
    ScanReport::from_items(items, ctx.inaccessible(), start.elapsed().as_millis() as u64, cancel.is_cancelled())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_app(dir: &Path, name: &str, id: &str) -> PathBuf {
        let app = dir.join(format!("{name}.app"));
        fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        fs::write(app.join("Contents/MacOS").join(name), vec![0u8; 2048]).unwrap();
        let mut d = plist::Dictionary::new();
        d.insert("CFBundleIdentifier".into(), id.into());
        d.insert("CFBundleName".into(), name.into());
        d.insert("CFBundleShortVersionString".into(), "1.2.3".into());
        plist::Value::Dictionary(d).to_file_xml(app.join("Contents/Info.plist")).unwrap();
        app
    }

    #[test]
    fn discovery_and_validated_leftovers() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let layout = Layout::with_root(&home, t.path().join("root"));
        let apps_dir = layout.expand("/Applications");
        make_app(&apps_dir, "Editor", "com.vendor.editor");
        make_app(&apps_dir, "Safari", "com.apple.Safari");
        let lib = home.join("Library");
        for p in ["Caches/com.vendor.editor/x", "Application Support/com.vendor.editor/db", "Containers/com.vendor.editor.helper/d",
                  "Application Support/Editor/legacy", "Application Support/EditorPro/other", "Caches/com.vendor.editorial/z"] {
            fs::create_dir_all(lib.join(p).parent().unwrap()).unwrap();
            fs::write(lib.join(p), b"data").unwrap();
        }
        fs::create_dir_all(lib.join("Preferences")).unwrap();
        fs::write(lib.join("Preferences/com.vendor.editor.plist"), b"p").unwrap();

        let c = CancellationToken::new();
        let apps = discover_apps(&layout, &default_app_dirs(&layout), true, &c);
        assert_eq!(apps.len(), 2);
        let editor = apps.iter().find(|a| a.bundle_id == "com.vendor.editor").unwrap();
        assert_eq!(editor.version, "1.2.3");
        assert!(editor.size.logical > 2048);
        assert!(apps.iter().find(|a| a.is_apple).unwrap().protected);

        let policy = SafetyPolicy::new(layout.clone());
        let items = uninstall_preview(&policy, editor, &c);
        let rel: Vec<String> = items.iter().map(|i| i.path.strip_prefix(&t.path()).unwrap().to_string_lossy().into_owned()).collect();
        assert!(rel.iter().any(|p| p.ends_with("Caches/com.vendor.editor")));
        assert!(rel.iter().any(|p| p.ends_with("Containers/com.vendor.editor.helper")));
        assert!(rel.iter().any(|p| p.ends_with("Preferences/com.vendor.editor.plist")));
        assert!(rel.iter().any(|p| p.ends_with("Application Support/Editor")));
        assert!(!rel.iter().any(|p| p.contains("EditorPro")), "similar names never match");
        assert!(!rel.iter().any(|p| p.contains("editorial")), "prefix without a dot never matches");
        let unverified = items.iter().find(|i| i.path.ends_with("Application Support/Editor")).unwrap();
        assert!(unverified.explanation.starts_with("Unverified"));
        assert_eq!(unverified.risk, Risk::Yellow);
        let bundle = items.iter().find(|i| i.category == Category::ApplicationBundle).unwrap();
        assert_ne!(bundle.recommendation, Recommendation::MoveToTrash);

        let safari = apps.iter().find(|a| a.is_apple).unwrap();
        let s = uninstall_preview(&policy, safari, &c);
        assert_eq!(s.len(), 1);
        assert!(!s[0].trash_eligible);
    }

    #[test]
    fn orphans_exclude_installed_and_apple() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let layout = Layout::with_root(&home, t.path().join("root"));
        let lib = home.join("Library");
        for p in ["Caches/com.gone.app/x", "Caches/com.vendor.editor/x", "Caches/com.apple.thing/x"] {
            fs::create_dir_all(lib.join(p).parent().unwrap()).unwrap();
            fs::write(lib.join(p), b"x").unwrap();
        }
        let installed = vec![AppInfo { path: "/Applications/E.app".into(), name: "E".into(), bundle_id: "com.vendor.editor".into(), version: String::new(), build: String::new(), size: Default::default(), is_apple: false, protected: false, modified_secs: 0 }];
        let r = orphaned_leftovers(&SafetyPolicy::new(layout), &installed, &CancellationToken::new());
        assert_eq!(r.items.len(), 1);
        assert!(r.items[0].path.ends_with("com.gone.app"));
        assert_eq!(r.items[0].risk, Risk::Yellow);
    }
}
