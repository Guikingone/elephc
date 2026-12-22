//! Purpose:
//! Removes the temporary directory a test created when that test ends, passing or panicking.
//!
//! Called from:
//! - The `make_test_dir` helpers of the integration suites and `make_cli_test_dir` of codegen.
//!
//! Key details:
//! - libtest runs each test on a thread named after it, so a thread-local guard is dropped when
//!   the test ends. Directories created on the main thread or an unnamed helper thread are left
//!   to `scripts/test-runner.sh`, which removes the whole per-process temporary directory.
//! - `ELEPHC_KEEP_TEST_DIRS=1` keeps everything, for debugging a fixture.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

/// A directory removed when dropped.
struct Scratch(PathBuf);

impl Drop for Scratch {
    /// Removes the directory, making entries a fixture locked on purpose removable first.
    fn drop(&mut self) {
        remove(&self.0);
    }
}

thread_local! {
    static OWNED: RefCell<Vec<Scratch>> = const { RefCell::new(Vec::new()) };
}

/// Removes `path` and everything under it, restoring owner permissions where a test took them away.
fn remove(path: &Path) {
    if fs::remove_dir_all(path).is_err() && path.exists() {
        unlock(path);
        let _ = fs::remove_dir_all(path);
    }
}

/// Gives the owner back full access to every directory under `path`, without following links.
fn unlock(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let Ok(metadata) = fs::symlink_metadata(path) else { return };
        if !metadata.is_dir() {
            return;
        }
        let mut permissions = metadata.permissions();
        permissions.set_mode(permissions.mode() | 0o700);
        let _ = fs::set_permissions(path, permissions);
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                unlock(&entry.path());
            }
        }
    }
}

/// Ties `dir` to the current test and returns it unchanged.
pub(crate) fn guard(dir: PathBuf) -> PathBuf {
    let on_test_thread = std::thread::current().name().is_some_and(|name| name != "main");
    if on_test_thread && std::env::var_os("ELEPHC_KEEP_TEST_DIRS").is_none() {
        OWNED.with(|owned| owned.borrow_mut().push(Scratch(dir.clone())));
    }
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test directory is gone once its test thread ends, after a panic and with a locked
    /// subdirectory inside.
    #[test]
    fn test_directory_is_removed_when_the_test_thread_panics() {
        let dir = std::env::temp_dir().join(format!("elephc_scratch_{}", std::process::id()));
        let inner = dir.clone();
        let outcome = std::thread::Builder::new()
            .name("scratch_probe".to_string())
            .spawn(move || {
                let locked = inner.join("locked");
                fs::create_dir_all(&locked).unwrap();
                fs::write(locked.join("file"), "x").unwrap();
                guard(inner);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(&locked, fs::Permissions::from_mode(0)).unwrap();
                }
                panic!("a failing test");
            })
            .unwrap()
            .join();
        assert!(outcome.is_err());
        assert!(!dir.exists(), "{} survived its test", dir.display());
    }
}
