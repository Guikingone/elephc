//! Purpose:
//! Optional project-root confinement of compile-time includes: with a root set
//! (`--confine-includes <root>`, `[build] confine_includes` in `elephc.toml`), every included or
//! autoloaded file must canonicalize to a path under that root.
//!
//! Called from:
//! - `crate::pipeline::compile()` sets the root once per compile.
//! - `super::files::parse_file_with_source()` checks every included file before reading it.
//!
//! Key details:
//! - Off by default: php itself reads a file wherever an include path points, so an unconfined
//!   build keeps that behaviour. The option is for pipelines that compile a project they do not
//!   trust, where an absolute path or a `../` chain could otherwise embed another application's
//!   PHP file (a `config.php` holding credentials) into the produced binary.
//! - The comparison is between canonical paths, so a symlink inside the root that points outside
//!   it is refused, and `..` components cannot climb out.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The canonical confinement root of the compile in progress, if one was requested.
static ROOT: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Sets (or clears, with `None`) the root includes are confined to. The root is canonicalized, so
/// it is compared against canonical include targets.
pub(crate) fn set_root(root: Option<&Path>) {
    let canonical = root.map(|root| crate::source::canonical(root).unwrap_or_else(|_| root.to_path_buf()));
    *ROOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = canonical;
}

/// The bytes of the confinement root, for the run-time data-file include of the program being
/// compiled; empty when includes are unconfined.
pub(crate) fn root_bytes() -> Vec<u8> {
    let guard = ROOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.as_ref().map(|root| root.as_os_str().as_encoded_bytes().to_vec()).unwrap_or_default()
}

/// Whether `canonical` (a canonical file path) lies under `root`.
pub(crate) fn is_inside(root: &Path, canonical: &Path) -> bool {
    canonical.starts_with(root)
}

/// The refusal message for an include target outside the confinement root, or `None` when the
/// target is allowed (no root set, or the target is under it).
pub(crate) fn violation(canonical: &Path) -> Option<String> {
    let guard = ROOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let root = guard.as_ref()?;
    if is_inside(root, canonical) {
        return None;
    }
    Some(format!(
        "include target '{}' is outside the confined root '{}' (--confine-includes)",
        canonical.display(),
        root.display()
    ))
}

#[cfg(test)]
mod tests {
    //! Tests for the pure containment rule; the global root is exercised end to end by the CLI
    //! tests, so no unit test mutates it under the parallel harness.

    use super::*;

    /// A path under the root is inside; a sibling directory sharing the root's prefix, a parent
    /// and an unrelated path are not.
    #[test]
    fn containment_is_by_path_component_not_string_prefix() {
        let root = Path::new("/srv/app");
        assert!(is_inside(root, Path::new("/srv/app/src/a.php")));
        assert!(is_inside(root, Path::new("/srv/app/a.php")));
        assert!(!is_inside(root, Path::new("/srv/app-secrets/config.php")));
        assert!(!is_inside(root, Path::new("/srv/config.php")));
        assert!(!is_inside(root, Path::new("/etc/passwd.php")));
    }

    /// With no root set nothing is refused.
    #[test]
    fn no_root_means_no_violation() {
        assert_eq!(violation(Path::new("/anywhere/x.php")), None);
    }
}
