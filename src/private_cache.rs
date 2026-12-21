//! Purpose:
//! Resolves and vets the per-user directories the compiler's build caches live in, and writes
//! cache files without following planted links.
//!
//! Called from:
//! - `crate::linker::asm_cache` (assembled slice objects) and `crate::autoload::deferral_memo`
//!   (deferral and erasure memos).
//!
//! Key details:
//! - There is no shared fallback: without `XDG_CACHE_HOME` or `HOME` the caches are disabled
//!   rather than placed under the world-writable temporary directory.
//! - A cache directory is created `0700` and is used only when it is a real directory (not a
//!   symlink) owned by the effective user and not writable by group or others; a directory
//!   another user could write into could hand attacker-chosen bytes to a later build.
//! - Cache files are created with `O_EXCL | O_NOFOLLOW`, so a predictable temporary name cannot
//!   be pre-planted as a symlink to a file the build user can write.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The per-user cache root (`$XDG_CACHE_HOME/elephc` or `$HOME/.cache/elephc`), or `None` when
/// neither variable names one: the caches are then off, never moved to a shared directory.
pub(crate) fn user_cache_root() -> Option<PathBuf> {
    cache_root_from(std::env::var_os("XDG_CACHE_HOME"), std::env::var_os("HOME"))
}

/// `user_cache_root` over explicit values, so the rule is testable without touching the process
/// environment: an unset or empty variable names no root.
fn cache_root_from(xdg: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> Option<PathBuf> {
    if let Some(path) = xdg.filter(|path| !path.is_empty()) {
        return Some(PathBuf::from(path).join("elephc"));
    }
    let home = home.filter(|path| !path.is_empty())?;
    Some(PathBuf::from(home).join(".cache").join("elephc"))
}

/// Creates `directory` (and missing parents) with mode `0700` for the directories it creates,
/// then returns whether the final directory is safe to trust.
pub(crate) fn ensure_private_dir(directory: &Path) -> bool {
    if !directory.exists() {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        if builder.create(directory).is_err() {
            return false;
        }
    }
    is_private_dir(directory)
}

/// Whether `directory` is a real directory (a symlink is refused) owned by the effective user and
/// not writable by group or others.
pub(crate) fn is_private_dir(directory: &Path) -> bool {
    let Ok(metadata) = fs::symlink_metadata(directory) else {
        return false;
    };
    // SAFETY: geteuid has no preconditions and cannot fail.
    let owner = unsafe { libc::geteuid() };
    metadata.is_dir() && metadata.uid() == owner && metadata.permissions().mode() & 0o022 == 0
}

/// Writes `bytes` to a NEW file at `path` (`O_EXCL | O_NOFOLLOW`, mode `0600`): an existing file
/// or symlink at that name fails the call instead of being written through.
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    file.write_all(bytes)
}

#[cfg(test)]
mod tests {
    //! Directory vetting and exclusive-write tests for the cache helpers.

    use super::*;

    /// A fresh directory under the temporary directory, removed first so a rerun starts clean.
    fn scratch(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("elephc_private_cache_{}_{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        path
    }

    /// With neither variable set there is no cache root: no fallback to the shared temp dir.
    #[test]
    fn no_home_and_no_xdg_means_no_cache_root() {
        assert_eq!(cache_root_from(None, None), None);
        assert_eq!(cache_root_from(Some("".into()), Some("".into())), None);
        assert_eq!(
            cache_root_from(Some("/x".into()), Some("/h".into())),
            Some(PathBuf::from("/x/elephc"))
        );
        assert_eq!(
            cache_root_from(None, Some("/h".into())),
            Some(PathBuf::from("/h/.cache/elephc"))
        );
    }

    /// A directory created by the helper is mode 0700 and accepted.
    #[test]
    fn a_created_directory_is_private_and_accepted() {
        let directory = scratch("create").join("a").join("b");
        assert!(ensure_private_dir(&directory));
        let mode = fs::metadata(&directory).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        let _ = fs::remove_dir_all(scratch("create"));
    }

    /// A group- or world-writable directory is refused, as is a symlink to a good directory.
    #[test]
    fn a_writable_or_linked_directory_is_refused() {
        let base = scratch("refuse");
        fs::create_dir_all(&base).unwrap();
        let open = base.join("open");
        fs::create_dir(&open).unwrap();
        fs::set_permissions(&open, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(!ensure_private_dir(&open), "a world-writable directory must be refused");
        fs::set_permissions(&open, fs::Permissions::from_mode(0o770)).unwrap();
        assert!(!is_private_dir(&open), "a group-writable directory must be refused");
        let good = base.join("good");
        assert!(ensure_private_dir(&good));
        let link = base.join("link");
        std::os::unix::fs::symlink(&good, &link).unwrap();
        assert!(!is_private_dir(&link), "a symlinked directory must be refused");
        let _ = fs::remove_dir_all(&base);
    }

    /// An existing file or a planted symlink at the temporary name is not written through.
    #[test]
    fn write_new_never_follows_or_overwrites() {
        let base = scratch("exclusive");
        fs::create_dir_all(&base).unwrap();
        let victim = base.join("victim");
        fs::write(&victim, b"KEEP").unwrap();
        let planted = base.join("tmp");
        std::os::unix::fs::symlink(&victim, &planted).unwrap();
        assert!(write_new(&planted, b"EVIL").is_err());
        assert_eq!(fs::read(&victim).unwrap(), b"KEEP");
        assert!(write_new(&victim, b"EVIL").is_err());
        let fresh = base.join("fresh");
        write_new(&fresh, b"OK").unwrap();
        assert_eq!(fs::read(&fresh).unwrap(), b"OK");
        let _ = fs::remove_dir_all(&base);
    }
}
