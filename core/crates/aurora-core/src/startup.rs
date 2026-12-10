//! Startup Manager: read-only inspection of launchd property lists.
//!
//! AURORA never loads, unloads or edits launchd jobs. Login Items and
//! "Allow in the Background" toggles belong to System Settings, which the app
//! links to. Only *user* launch agents whose program no longer exists may be
//! moved to the Trash (Yellow, explicit confirmation).

use crate::model::{system_time_secs, FileIdentity, Risk};
use crate::paths::Layout;
use crate::safety::SafetyPolicy;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LaunchScope {
    /// ~/Library/LaunchAgents — runs as you, when you log in.
    UserAgent,
    /// /Library/LaunchAgents — runs as each user, installed by an admin.
    GlobalAgent,
    /// /Library/LaunchDaemons — runs as root at boot.
    GlobalDaemon,
}

#[derive(Debug, Clone, Serialize)]
pub struct LaunchItem {
    pub plist_path: PathBuf,
    pub label: String,
    pub program: Option<PathBuf>,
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

fn parse(path: &Path, scope: LaunchScope, policy: &SafetyPolicy) -> Option<LaunchItem> {
    let v: plist::Value = plist::from_file(path).ok()?;
    let d = v.as_dictionary()?;
    let label = d.get("Label").and_then(|v| v.as_string()).unwrap_or_default().to_string();
    let program = d
        .get("Program")
        .and_then(|v| v.as_string())
        .or_else(|| d.get("ProgramArguments").and_then(|a| a.as_array()).and_then(|a| a.first()).and_then(|v| v.as_string()))
        .map(PathBuf::from);
    let program_exists = match &program {
        Some(p) if p.is_absolute() => p.exists(),
        Some(_) => true, // resolved through PATH by launchd; can't verify
        None => false,
    };
    let run_at_load = d.get("RunAtLoad").and_then(|v| v.as_boolean()).unwrap_or(false);
    let keep_alive = match d.get("KeepAlive") {
        Some(plist::Value::Boolean(b)) => *b,
        Some(plist::Value::Dictionary(_)) => true,
        _ => false,
    };
    let interval_secs = d.get("StartInterval").and_then(|v| v.as_unsigned_integer());
    let disabled_in_plist = d.get("Disabled").and_then(|v| v.as_boolean()).unwrap_or(false);
    let vendor_hint = {
        let parts: Vec<&str> = label.split('.').collect();
        (parts.len() >= 2).then(|| parts[1].to_string())
    };
    let when = match (run_at_load, keep_alive, interval_secs) {
        (_, true, _) => "kept running continuously by macOS".to_string(),
        (true, _, Some(s)) => format!("started at login and every {} minutes", s / 60),
        (true, _, None) => "started when you log in".to_string(),
        (false, _, Some(s)) => format!("started every {} minutes", s / 60),
        _ => "started on demand (when another program or event needs it)".to_string(),
    };
    let who = match scope {
        LaunchScope::UserAgent => "for your account",
        LaunchScope::GlobalAgent => "for every user (installed by an administrator)",
        LaunchScope::GlobalDaemon => "as a system service with administrator privileges",
    };
    let mut explanation = format!("“{label}” is {when}, {who}.");
    if !program_exists {
        explanation.push_str(" The program it launches no longer exists — this is likely left over from an app you removed.");
    }
    if disabled_in_plist {
        explanation.push_str(" It is marked disabled in its configuration.");
    }
    explanation.push_str(" Turn background items on or off in System Settings › General › Login Items & Extensions.");
    let removable = scope == LaunchScope::UserAgent && !program_exists;
    let verdict = policy.evaluate(path, Risk::Yellow);
    Some(LaunchItem {
        plist_path: path.to_path_buf(),
        label,
        program,
        program_exists,
        run_at_load,
        keep_alive,
        interval_secs,
        disabled_in_plist,
        scope,
        vendor_hint,
        explanation,
        risk: if removable { verdict.risk } else { Risk::Red },
        removable: removable && verdict.eligible,
        modified_secs: std::fs::symlink_metadata(path).ok().map(|m| system_time_secs(m.modified().ok())).unwrap_or(0),
        identity: FileIdentity::of(path).ok(),
    })
}

pub fn list_launch_items(layout: &Layout, policy: &SafetyPolicy) -> Vec<LaunchItem> {
    let mut out = Vec::new();
    for (dir, scope) in [
        (layout.expand("~/Library/LaunchAgents"), LaunchScope::UserAgent),
        (layout.expand("/Library/LaunchAgents"), LaunchScope::GlobalAgent),
        (layout.expand("/Library/LaunchDaemons"), LaunchScope::GlobalDaemon),
    ] {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if crate::paths::extension_lower(&p).as_deref() == Some("plist") {
                if let Some(item) = parse(&p, scope, policy) {
                    out.push(item);
                }
            }
        }
    }
    out.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parses_and_flags_orphans() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let layout = Layout::with_root(&home, t.path().join("root"));
        let ua = home.join("Library/LaunchAgents");
        fs::create_dir_all(&ua).unwrap();
        let prog = t.path().join("bin/helper");
        fs::create_dir_all(prog.parent().unwrap()).unwrap();
        fs::write(&prog, b"#!").unwrap();
        let mk = |file: &str, label: &str, program: &Path| {
            let mut d = plist::Dictionary::new();
            d.insert("Label".into(), label.into());
            d.insert("ProgramArguments".into(), plist::Value::Array(vec![program.to_string_lossy().into_owned().into(), "--flag".into()]));
            d.insert("RunAtLoad".into(), true.into());
            plist::Value::Dictionary(d).to_file_xml(ua.join(file)).unwrap();
        };
        mk("com.vendor.ok.plist", "com.vendor.ok", &prog);
        mk("com.gone.updater.plist", "com.gone.updater", &t.path().join("missing/updater"));
        let gd = layout.expand("/Library/LaunchDaemons");
        fs::create_dir_all(&gd).unwrap();
        let mut d = plist::Dictionary::new();
        d.insert("Label".into(), "com.sys.daemon".into());
        d.insert("Program".into(), "/nonexistent".into());
        d.insert("KeepAlive".into(), true.into());
        plist::Value::Dictionary(d).to_file_xml(gd.join("com.sys.daemon.plist")).unwrap();

        let items = list_launch_items(&layout, &SafetyPolicy::new(layout.clone()));
        assert_eq!(items.len(), 3);
        let ok = items.iter().find(|i| i.label == "com.vendor.ok").unwrap();
        assert!(ok.program_exists && ok.run_at_load && !ok.removable);
        let gone = items.iter().find(|i| i.label == "com.gone.updater").unwrap();
        assert!(!gone.program_exists && gone.removable);
        assert_eq!(gone.risk, Risk::Yellow);
        let daemon = items.iter().find(|i| i.label == "com.sys.daemon").unwrap();
        assert!(daemon.keep_alive && !daemon.removable, "system daemons are never removable");
    }
}
