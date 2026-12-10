//! Path handling helpers. All paths that reach the safety engine must be
//! absolute and free of `.`/`..` components.

use std::path::{Component, Path, PathBuf};

/// Locations AURORA reasons about, rooted at a (possibly synthetic) home
/// directory so the whole engine can be exercised against temporary trees.
#[derive(Debug, Clone)]
pub struct Layout {
    pub home: PathBuf,
    /// Absolute filesystem root used for system-wide rules (`/` in production,
    /// a temporary directory in tests).
    pub root: PathBuf,
}

impl Layout {
    pub fn new(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into(), root: PathBuf::from("/") }
    }

    pub fn with_root(home: impl Into<PathBuf>, root: impl Into<PathBuf>) -> Self {
        Self { home: home.into(), root: root.into() }
    }

    /// Expands `~/x` relative to home and `/x` relative to the layout root.
    pub fn expand(&self, template: &str) -> PathBuf {
        if let Some(rest) = template.strip_prefix("~/") {
            self.home.join(rest)
        } else if template == "~" {
            self.home.clone()
        } else if let Some(rest) = template.strip_prefix('/') {
            self.root.join(rest)
        } else {
            self.home.join(template)
        }
    }

    pub fn library(&self) -> PathBuf {
        self.home.join("Library")
    }
}

/// True when the path is absolute and contains no `.`/`..` components.
pub fn is_clean_absolute(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    // `Path::components` silently normalizes `/./` and `//`, so inspect the raw bytes.
    let bytes = p.as_os_str().as_bytes();
    p.is_absolute()
        && !bytes.contains(&0)
        && bytes.split(|b| *b == b'/').skip(1).enumerate().all(|(i, seg)| {
            let last = i + 2 == bytes.split(|b| *b == b'/').count();
            seg != b"." && seg != b".." && !(seg.is_empty() && !last)
        })
        && p.components().all(|c| matches!(c, Component::RootDir | Component::Normal(_)))
}

/// `true` if `p` is `ancestor` or lies beneath it (component-wise, not string prefix).
pub fn is_within(p: &Path, ancestor: &Path) -> bool {
    p.starts_with(ancestor)
}

/// Canonicalizes the *parent* of `p` and re-appends the final component. This
/// resolves symlinked ancestors (e.g. macOS `/var` → `/private/var`) without
/// following a symlink at `p` itself.
pub fn canonical_parent_form(p: &Path) -> std::io::Result<PathBuf> {
    match (p.parent(), p.file_name()) {
        (Some(parent), Some(name)) => Ok(std::fs::canonicalize(parent)?.join(name)),
        _ => std::fs::canonicalize(p),
    }
}

pub fn extension_lower(p: &Path) -> Option<String> {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase())
}

/// Directory extensions that macOS presents as a single document/bundle.
/// The Swift layer can refine this with `URLResourceValues.isPackage`.
pub const PACKAGE_EXTENSIONS: &[&str] = &[
    "app", "appex", "bundle", "framework", "plugin", "kext", "xpc", "qlgenerator", "mdimporter",
    "prefpane", "saver", "photoslibrary", "musiclibrary", "tvlibrary", "imovielibrary", "fcpbundle",
    "logicx", "band", "xcarchive", "xcodeproj", "xcworkspace", "playground", "rtfd", "pages",
    "numbers", "key", "dsym", "pkg", "mpkg", "sparsebundle", "photolibrary", "aplibrary",
    "lrdata", "sketch", "scriptd", "wdgt", "docarchive", "xcresult",
];

pub fn looks_like_package(p: &Path) -> bool {
    extension_lower(p).is_some_and(|e| PACKAGE_EXTENSIONS.contains(&e.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_absolute() {
        assert!(is_clean_absolute(Path::new("/Users/a/Library")));
        assert!(!is_clean_absolute(Path::new("Users/a")));
        assert!(!is_clean_absolute(Path::new("/Users/a/../b")));
        assert!(!is_clean_absolute(Path::new("/Users/./a")));
        assert!(!is_clean_absolute(Path::new("/Users//a")));
        assert!(is_clean_absolute(Path::new("/")));
        assert!(is_clean_absolute(Path::new("/Users/a/")));
    }

    #[test]
    fn within_is_component_wise() {
        assert!(is_within(Path::new("/a/b/c"), Path::new("/a/b")));
        assert!(!is_within(Path::new("/a/bc"), Path::new("/a/b")));
    }

    #[test]
    fn expand_templates() {
        let l = Layout::with_root("/h", "/r");
        assert_eq!(l.expand("~/Library/Caches"), PathBuf::from("/h/Library/Caches"));
        assert_eq!(l.expand("/Library/Logs"), PathBuf::from("/r/Library/Logs"));
    }
}
