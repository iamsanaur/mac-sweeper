//! The centralized safety policy.
//!
//! Every candidate — from Smart Scan, the uninstaller, duplicates, large files or
//! a manual selection — is evaluated here before it may be shown as selectable,
//! and evaluated *again* immediately before it is moved to the Trash.
//!
//! The policy is deliberately deterministic and conservative. It can only make a
//! verdict stricter than the caller proposed, never looser.

use crate::model::Risk;
use crate::paths::{canonical_parent_form, is_clean_absolute, is_within, Layout};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct SafetyVerdict {
    pub risk: Risk,
    /// May the user select this item for a move to Trash at all?
    pub eligible: bool,
    /// May it be preselected (only Green, validated items)?
    pub preselect: bool,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum MatchKind {
    /// The path and everything beneath it.
    Subtree,
    /// Children of `path` whose name starts with `prefix` (and their contents).
    ChildPrefix(&'static str),
    /// Any path component with this extension (e.g. a Photos library) and everything inside it.
    AnyWithExtension(&'static str),
    /// An item with this name at the top level of any volume mounted in `path`
    /// (`/Volumes/<disk>/<name>`), and everything inside it.
    OnEveryVolume(&'static str),
}

#[derive(Debug, Clone, Serialize)]
pub struct ProtectedRule {
    pub path: PathBuf,
    pub kind: MatchKind,
    pub reason: String,
}

impl ProtectedRule {
    fn matches(&self, p: &Path) -> bool {
        match self.kind {
            MatchKind::Subtree => is_within(p, &self.path),
            MatchKind::ChildPrefix(prefix) => match p.strip_prefix(&self.path) {
                Ok(rest) => rest
                    .components()
                    .next()
                    .is_some_and(|c| c.as_os_str().to_string_lossy().starts_with(prefix)),
                Err(_) => false,
            },
            MatchKind::AnyWithExtension(ext) => p.components().any(|c| {
                Path::new(c.as_os_str())
                    .extension()
                    .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(ext))
            }),
            MatchKind::OnEveryVolume(name) => match p.strip_prefix(&self.path) {
                Ok(rest) => rest.components().nth(1).is_some_and(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(name)),
                Err(_) => false,
            },
        }
    }

    /// Is a protected location *inside* `p`? (Trashing `p` would take it along.)
    fn is_inside(&self, p: &Path) -> bool {
        match self.kind {
            MatchKind::Subtree | MatchKind::ChildPrefix(_) => self.path.starts_with(p) && self.path != p,
            // Checked by content scan where relevant; volume roots are Red on their own.
            MatchKind::AnyWithExtension(_) | MatchKind::OnEveryVolume(_) => false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SafetyPolicy {
    layout: Layout,
    protected: Vec<ProtectedRule>,
    /// Folders that must never be removed themselves (only their contents).
    containers: Vec<PathBuf>,
    /// Locations whose contents are personal data: at least Yellow.
    personal: Vec<PathBuf>,
    user_exclusions: Vec<PathBuf>,
    /// Where other disks are mounted (`/Volumes`).
    volumes: PathBuf,
}

impl SafetyPolicy {
    pub fn new(layout: Layout) -> Self {
        let l = &layout;
        let sub = |t: &str, reason: &str| ProtectedRule { path: l.expand(t), kind: MatchKind::Subtree, reason: reason.into() };
        let pre = |t: &str, p: &'static str, reason: &str| ProtectedRule { path: l.expand(t), kind: MatchKind::ChildPrefix(p), reason: reason.into() };
        let ext = |e: &'static str, reason: &str| ProtectedRule { path: PathBuf::new(), kind: MatchKind::AnyWithExtension(e), reason: reason.into() };
        let vol = |n: &'static str, reason: &str| ProtectedRule { path: l.expand("/Volumes"), kind: MatchKind::OnEveryVolume(n), reason: reason.into() };
        let managed = "Managed by macOS on this disk (indexing, file-system events or versions). macOS maintains it itself.";
        let os = "Part of macOS. Modifying it could make the system unstable, and System Integrity Protection guards it.";
        let protected = vec![
            sub("/System", os),
            sub("/bin", os),
            sub("/sbin", os),
            sub("/usr", os),
            sub("/etc", os),
            sub("/private/etc", os),
            sub("/dev", os),
            sub("/private/var/db", os),
            sub("/private/var/vm", "Virtual memory swap and sleep image, managed by macOS."),
            sub("/Library/Apple", os),
            sub("/Library/Keychains", "System keychains hold certificates and passwords."),
            sub("/Library/Security", os),
            sub("/Library/Application Support/Apple", os),
            sub("~/Library/Keychains", "Your keychains hold passwords, keys and certificates."),
            sub("~/Library/Mobile Documents", "iCloud Drive documents. Removing them can delete them from all your devices."),
            sub("~/Library/CloudStorage", "Files synced by cloud storage providers."),
            sub("~/Library/Mail", "Your mail and attachments."),
            sub("~/Library/Messages", "Your Messages history and attachments."),
            sub("~/Library/Accounts", "Internet account configuration."),
            sub("~/Library/Calendars", "Your calendars."),
            sub("~/Library/Safari", "Safari bookmarks, history and settings. Use Privacy tools in Safari instead."),
            sub("~/Library/Cookies", "Website sign-ins. AURORA never removes cookies automatically."),
            sub("~/Library/HomeKit", "Home configuration."),
            sub("~/Library/IdentityServices", "Apple ID services data."),
            sub("~/Library/Photos", "Photos data."),
            sub("~/Library/Group Containers", "Data shared between apps and extensions; ownership cannot be verified safely."),
            sub("~/Library/Application Support/AddressBook", "Your contacts."),
            sub("~/Library/Application Support/MobileSync", "iPhone and iPad backups. Manage them in Finder."),
            sub("~/Library/Application Support/com.apple.TCC", "Privacy permissions database."),
            sub("~/Library/Developer/Xcode/UserData", "Your Xcode settings, snippets and key bindings."),
            pre("~/Library/Containers", "com.apple.", "Sandboxed data belonging to an Apple app."),
            pre("~/Library/Preferences", "com.apple.", "Settings for macOS and Apple apps."),
            sub("~/Library/Preferences/ByHost", "Per-Mac system settings."),
            sub("~/.ssh", "SSH keys."),
            sub("~/.gnupg", "GPG keys."),
            sub("~/.aws", "Cloud credentials."),
            sub("~/.kube", "Cluster credentials."),
            sub("~/.docker", "Docker configuration and credentials. Use Docker's own tools."),
            ext("photoslibrary", "A Photos library. Manage it in the Photos app."),
            ext("musiclibrary", "A Music library. Manage it in the Music app."),
            ext("tvlibrary", "A TV library."),
            ext("imovielibrary", "An iMovie library."),
            ext("keychain-db", "A keychain."),
            ext("backupbundle", "A Time Machine backup. Manage backups in Time Machine settings."),
            // Housekeeping folders macOS keeps at the top level of every disk.
            vol(".Spotlight-V100", managed),
            vol(".fseventsd", managed),
            vol(".DocumentRevisions-V100", managed),
            vol(".TemporaryItems", managed),
            vol(".PKInstallSandboxManager", managed),
            vol(".PKInstallSandboxManager-SystemSoftware", managed),
            vol(".Trashes", "This disk's Trash. Items in it are emptied with the Trash, never by AURORA."),
            vol(".MobileBackups", "Time Machine data. Manage backups in Time Machine settings."),
            vol("Backups.backupdb", "A Time Machine backup. Manage backups in Time Machine settings."),
            vol(".timemachine", "Time Machine data. Manage backups in Time Machine settings."),
        ];
        let containers = [
            "/", "/Applications", "/Library", "/Library/Caches", "/Library/Logs", "/Users", "/Volumes",
            "/private", "/private/tmp", "/tmp", "/private/var", "/private/var/folders", "/private/var/log",
            "~", "~/Library", "~/Library/Caches", "~/Library/Logs", "~/Library/Application Support",
            "~/Library/Preferences", "~/Library/Containers", "~/Library/Developer", "~/Library/Developer/Xcode",
            "~/Library/Developer/Xcode/DerivedData", "~/Library/Developer/Xcode/Archives",
            "~/Library/Developer/Xcode/iOS DeviceSupport", "~/Library/Developer/CoreSimulator",
            "~/Library/Saved Application State", "~/Library/HTTPStorages", "~/Library/WebKit",
            "~/Library/LaunchAgents", "~/Applications", "~/Documents", "~/Desktop", "~/Downloads",
            "~/Pictures", "~/Movies", "~/Music", "~/Public", "~/.Trash", "~/.cache", "~/.npm", "~/.cargo",
            "~/.gradle", "~/.m2", "~/.pub-cache", "~/go",
        ]
        .iter()
        .map(|t| l.expand(t))
        .collect();
        let personal = ["~/Documents", "~/Desktop", "~/Downloads", "~/Pictures", "~/Movies", "~/Music", "~/Public",
            "~/Library/Application Support", "~/Library/Containers", "/Applications", "~/Applications", "/Users/Shared",
            // Other disks hold whatever you put there; nothing on them is assumed to be junk.
            "/Volumes"]
            .iter()
            .map(|t| l.expand(t))
            .collect();
        let volumes = layout.expand("/Volumes");
        Self { layout, protected, containers, personal, user_exclusions: Vec::new(), volumes }
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn protected_rules(&self) -> &[ProtectedRule] {
        &self.protected
    }

    /// Extra paths the user excluded in Settings, or AURORA's own data directory.
    pub fn add_exclusion(&mut self, p: impl Into<PathBuf>) {
        self.user_exclusions.push(p.into());
    }

    pub fn add_protected(&mut self, p: impl Into<PathBuf>, reason: &str) {
        self.protected.push(ProtectedRule { path: p.into(), kind: MatchKind::Subtree, reason: reason.into() });
    }

    /// True if `p` is a strict ancestor of the home folder, a required
    /// container or a protected location — removing it would take those along.
    pub fn encloses_protected_location(&self, p: &Path) -> bool {
        let strictly_inside = |c: &Path| c != p && c.starts_with(p);
        strictly_inside(&self.layout.home)
            || self.containers.iter().any(|c| strictly_inside(c))
            || self.protected.iter().any(|r| r.kind == MatchKind::Subtree && strictly_inside(&r.path))
            || self.user_exclusions.iter().any(|e| strictly_inside(e))
    }

    /// Lexical evaluation (no filesystem access). Used for paths that may not exist.
    fn evaluate_lexical(&self, p: &Path, reasons: &mut Vec<String>) -> Risk {
        let mut risk = Risk::Green;
        for rule in &self.protected {
            if rule.matches(p) {
                reasons.push(rule.reason.clone());
                risk = Risk::Red;
            } else if rule.is_inside(p) {
                reasons.push(format!("Contains protected data ({}).", rule.path.display()));
                risk = Risk::Red;
            }
        }
        if self.encloses_protected_location(p) {
            reasons.push("Contains your home folder or other locations macOS and your apps require.".into());
            risk = Risk::Red;
        }
        if p.parent() == Some(self.volumes.as_path()) {
            reasons.push("The top level of a disk. Only items inside it can be cleaned.".into());
            risk = Risk::Red;
        }
        if self.containers.iter().any(|c| c == p) {
            reasons.push("This folder is required by macOS or your apps. Only items inside it can be cleaned.".into());
            risk = Risk::Red;
        }
        if self.user_exclusions.iter().any(|e| is_within(p, e)) {
            reasons.push("Excluded in AURORA settings.".into());
            risk = Risk::Red;
        }
        // Anything *inside* an app bundle: removing it breaks the app's code signature.
        let comps: Vec<_> = p.components().collect();
        if comps.len() > 1
            && comps[..comps.len() - 1].iter().any(|c| Path::new(c.as_os_str()).extension().is_some_and(|e| e.eq_ignore_ascii_case("app")))
        {
            reasons.push("Inside an application bundle. Changing it would break the app and its code signature.".into());
            risk = Risk::Red;
        }
        if risk < Risk::Yellow && self.personal.iter().any(|d| is_within(p, d)) {
            reasons.push("Located in a folder that holds your personal files or app data; review before removing.".into());
            risk = Risk::Yellow;
        }
        risk
    }

    /// Full evaluation. `proposed` is the risk suggested by the rule that found
    /// the item; the result is never less strict than it.
    pub fn evaluate(&self, path: &Path, proposed: Risk) -> SafetyVerdict {
        let mut reasons = Vec::new();
        if !is_clean_absolute(path) {
            return SafetyVerdict { risk: Risk::Red, eligible: false, preselect: false, reasons: vec!["Path is not absolute or not normalized.".into()] };
        }
        let mut risk = proposed.max(self.evaluate_lexical(path, &mut reasons));

        // Resolve symlinked ancestors and evaluate the real location too.
        match canonical_parent_form(path) {
            Ok(real) if real != path => {
                let canon_layout = Layout::with_root(
                    std::fs::canonicalize(&self.layout.home).unwrap_or_else(|_| self.layout.home.clone()),
                    std::fs::canonicalize(&self.layout.root).unwrap_or_else(|_| self.layout.root.clone()),
                );
                // Evaluate against a policy built on canonical roots so aliases like /var → /private/var match.
                let canon_policy = SafetyPolicy { user_exclusions: self.user_exclusions.clone(), ..SafetyPolicy::new(canon_layout.clone()) };
                risk = risk.max(canon_policy.evaluate_lexical(&real, &mut reasons));
                risk = risk.max(self.evaluate_lexical(&real, &mut reasons));
                // A path that claims to live in home but resolves elsewhere went through a symlink.
                if is_within(path, &self.layout.home) && !is_within(&real, &canon_layout.home) {
                    reasons.push(format!("Resolves through a symbolic link to {}, outside your home folder.", real.display()));
                    risk = Risk::Red;
                }
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                reasons.push("Location could not be verified.".into());
                risk = risk.max(Risk::Yellow);
            }
        }

        // Apple apps can't be removed, wherever they live.
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")) {
            if let Some(info) = crate::apps::read_bundle_info(path) {
                if info.bundle_id.starts_with("com.apple.") {
                    reasons.push("An Apple app that is part of macOS.".into());
                    risk = Risk::Red;
                }
            }
        }

        match std::fs::symlink_metadata(path) {
            Ok(md) if md.file_type().is_symlink() => {
                reasons.push("This is a symbolic link; only the link itself would be moved, not what it points to.".into());
                risk = risk.max(Risk::Yellow);
            }
            Ok(md) => {
                // A mount point (a different device from its parent folder) is the top of
                // another disk, wherever it is mounted.
                use std::os::unix::fs::MetadataExt;
                if let Some(parent) = path.parent() {
                    if std::fs::metadata(parent).is_ok_and(|pm| pm.dev() != md.dev()) {
                        let r = "The top level of a disk. Only items inside it can be cleaned.";
                        if !reasons.iter().any(|x| x == r) {
                            reasons.push(r.into());
                        }
                        risk = Risk::Red;
                    }
                }
            }
            Err(_) => {
                reasons.push("Item no longer exists or cannot be accessed.".into());
                return SafetyVerdict { risk: risk.max(Risk::Yellow), eligible: false, preselect: false, reasons };
            }
        }

        reasons.dedup();
        SafetyVerdict { risk, eligible: risk != Risk::Red, preselect: risk == Risk::Green, reasons }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn setup() -> (tempfile::TempDir, SafetyPolicy) {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let root = t.path().join("root");
        fs::create_dir_all(home.join("Library/Caches/com.example.app")).unwrap();
        fs::create_dir_all(root.join("System/Library")).unwrap();
        let p = SafetyPolicy::new(Layout::with_root(&home, &root));
        (t, p)
    }

    #[test]
    fn green_cache_child() {
        let (_t, p) = setup();
        let v = p.evaluate(&p.layout().expand("~/Library/Caches/com.example.app"), Risk::Green);
        assert_eq!(v.risk, Risk::Green, "{:?}", v.reasons);
        assert!(v.eligible && v.preselect);
    }

    #[test]
    fn containers_themselves_are_red() {
        let (_t, p) = setup();
        for c in ["~/Library/Caches", "~/Library", "~", "~/Documents"] {
            let path = p.layout().expand(c);
            fs::create_dir_all(&path).unwrap();
            let v = p.evaluate(&path, Risk::Green);
            assert_eq!(v.risk, Risk::Red, "{c}");
            assert!(!v.eligible);
        }
    }

    #[test]
    fn system_and_keychains_red() {
        let (_t, p) = setup();
        for c in ["/System/Library", "~/Library/Keychains/login.keychain-db", "~/Library/Mobile Documents/x", "~/.ssh/id_ed25519"] {
            let path = p.layout().expand(c);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"x").ok();
            let v = p.evaluate(&path, Risk::Green);
            assert_eq!(v.risk, Risk::Red, "{c}: {:?}", v.reasons);
        }
    }

    #[test]
    fn apple_prefix_and_library_extensions_red() {
        let (_t, p) = setup();
        let a = p.layout().expand("~/Library/Containers/com.apple.Notes/Data");
        fs::create_dir_all(&a).unwrap();
        assert_eq!(p.evaluate(&a, Risk::Green).risk, Risk::Red);
        let b = p.layout().expand("~/Library/Containers/com.thirdparty.app");
        fs::create_dir_all(&b).unwrap();
        assert_eq!(p.evaluate(&b, Risk::Green).risk, Risk::Yellow);
        let photos = p.layout().expand("~/Pictures/Photos Library.photoslibrary/database");
        fs::create_dir_all(&photos).unwrap();
        assert_eq!(p.evaluate(&photos, Risk::Green).risk, Risk::Red);
    }

    #[test]
    fn ancestor_of_protected_is_red() {
        let (_t, p) = setup();
        let lib = p.layout().expand("~/Library/Developer/Xcode");
        fs::create_dir_all(lib.join("UserData")).unwrap();
        // Xcode is a container; but a random parent of a protected path is red too.
        let parent = p.layout().expand("~/.ssh");
        fs::create_dir_all(&parent).unwrap();
        let v = p.evaluate(p.layout().home.as_path(), Risk::Green);
        assert_eq!(v.risk, Risk::Red);
    }

    #[test]
    fn personal_folders_at_least_yellow() {
        let (_t, p) = setup();
        let f = p.layout().expand("~/Documents/report.pdf");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, b"x").unwrap();
        let v = p.evaluate(&f, Risk::Green);
        assert_eq!(v.risk, Risk::Yellow);
        assert!(v.eligible && !v.preselect);
    }

    #[test]
    fn symlinked_ancestor_escaping_home_is_red() {
        let (t, p) = setup();
        // ~/Library/Caches/evil -> <root>/System ; candidate is a child through the link
        let sys = t.path().join("root/System/Library");
        fs::write(sys.join("kernel"), b"k").unwrap();
        let link = p.layout().expand("~/Library/Caches/evil");
        std::os::unix::fs::symlink(t.path().join("root/System"), &link).unwrap();
        let v = p.evaluate(&link.join("Library"), Risk::Green);
        assert_eq!(v.risk, Risk::Red, "{:?}", v.reasons);
        // The link itself is only Yellow (moving a link never touches its target).
        let v2 = p.evaluate(&link, Risk::Green);
        assert_eq!(v2.risk, Risk::Yellow);
    }

    #[test]
    fn relative_and_dotdot_rejected() {
        let (_t, p) = setup();
        let bad = PathBuf::from(format!("{}/Library/Caches/../../.ssh", p.layout().home.display()));
        assert_eq!(p.evaluate(&bad, Risk::Green).risk, Risk::Red);
        assert_eq!(p.evaluate(Path::new("Library/Caches"), Risk::Green).risk, Risk::Red);
    }

    #[test]
    fn proposed_risk_never_lowered() {
        let (_t, p) = setup();
        let v = p.evaluate(&p.layout().expand("~/Library/Caches/com.example.app"), Risk::Yellow);
        assert_eq!(v.risk, Risk::Yellow);
        assert!(!v.preselect);
    }

    #[test]
    fn user_exclusions_red() {
        let (_t, mut p) = setup();
        let c = p.layout().expand("~/Library/Caches/com.example.app");
        p.add_exclusion(c.clone());
        assert_eq!(p.evaluate(&c, Risk::Green).risk, Risk::Red);
    }

    #[test]
    fn missing_item_not_eligible() {
        let (_t, p) = setup();
        let v = p.evaluate(&p.layout().expand("~/Library/Caches/gone"), Risk::Green);
        assert!(!v.eligible);
    }

    #[test]
    fn external_volumes_are_protected_and_reviewed() {
        let (_t, p) = setup();
        let mk = |rel: &str| {
            let path = p.layout().expand(rel);
            fs::create_dir_all(&path).unwrap();
            path
        };
        // The disk itself and macOS housekeeping on it are never cleanable.
        for rel in ["/Volumes/Backup SSD", "/Volumes/Backup SSD/.Spotlight-V100", "/Volumes/Backup SSD/.fseventsd/0001",
                    "/Volumes/Backup SSD/.Trashes/501/old.mov", "/Volumes/Backup SSD/Backups.backupdb/Mac",
                    "/Volumes/Backup SSD/.DocumentRevisions-V100", "/Volumes/Backup SSD/Old.backupbundle"] {
            let v = p.evaluate(&mk(rel), Risk::Green);
            assert_eq!(v.risk, Risk::Red, "{rel}: {:?}", v.reasons);
            assert!(!v.eligible, "{rel}");
        }
        // Ordinary content is at least Yellow: never preselected, needs an explicit choice.
        for rel in ["/Volumes/Backup SSD/Projects/app/node_modules", "/Volumes/Backup SSD/Movies/big.mov"] {
            let v = p.evaluate(&mk(rel), Risk::Green);
            assert_eq!(v.risk, Risk::Yellow, "{rel}: {:?}", v.reasons);
            assert!(v.eligible && !v.preselect, "{rel}");
        }
        // Enclosing folders of the disk stay Red.
        assert_eq!(p.evaluate(&p.layout().expand("/Volumes"), Risk::Green).risk, Risk::Red);
    }

    #[test]
    fn similarly_named_folders_deeper_down_are_not_volume_housekeeping() {
        let (_t, p) = setup();
        let path = p.layout().expand("/Volumes/SSD/Projects/.Trashes");
        fs::create_dir_all(&path).unwrap();
        // Only the top level of a disk is housekeeping; deeper copies are ordinary (Yellow) content.
        assert_eq!(p.evaluate(&path, Risk::Green).risk, Risk::Yellow);
    }
}
