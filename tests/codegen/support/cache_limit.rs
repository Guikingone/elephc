//! Purpose:
//! Keeps the shared directory of assembled test runtime objects from growing without bound.
//!
//! Called from:
//! - `super::runner`, when a test process first uses the runtime object cache.
//!
//! Key details:
//! - Every change to the runtime gives new content hashes, so old objects are never read again.
//! - Above `MAX_ENTRIES` files the least recently used are removed down to `KEPT_ENTRIES`. A file
//!   used in the last hour stays: another live test process may be about to link it.
//! - A stamp file makes at most one process per `INTERVAL` list the directory.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Number of files that triggers a pruning pass (about 4 GB of runtime objects).
const MAX_ENTRIES: usize = 4000;
/// Number of files a pruning pass aims to leave.
const KEPT_ENTRIES: usize = 2000;
/// Shortest time between two passes over one directory.
const INTERVAL: Duration = Duration::from_secs(600);
/// Age below which a file is never removed.
const IN_USE: Duration = Duration::from_secs(3600);
/// Name of the file whose modification time records the last pass.
const STAMP: &str = ".pruned";

/// Marks a cache file as just used, so pruning removes it last.
pub(super) fn mark_used(path: &Path) {
    if let Ok(file) = fs::File::options().append(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

/// Prunes `dir` unless another process did so within `INTERVAL`.
pub(super) fn prune_if_due(dir: &Path) {
    let stamp = dir.join(STAMP);
    let recent = fs::metadata(&stamp)
        .and_then(|meta| meta.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < INTERVAL));
    if recent || fs::write(&stamp, b"").is_err() {
        return;
    }
    prune(dir, MAX_ENTRIES, KEPT_ENTRIES);
}

/// Removes the least recently used files of `dir` when it holds more than `max`, leaving `kept`
/// files where enough of them are older than `IN_USE`.
fn prune(dir: &Path, max: usize, kept: usize) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut files: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.file_name() != STAMP)
        .filter_map(|entry| {
            let meta = entry.metadata().ok().filter(|meta| meta.is_file())?;
            Some((meta.modified().ok()?, entry.path()))
        })
        .collect();
    if files.len() <= max {
        return;
    }
    files.sort();
    let excess = files.len() - kept;
    for (used, path) in files.into_iter().take(excess) {
        if used.elapsed().is_ok_and(|age| age >= IN_USE) {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pruning removes the oldest files first and keeps every file used within the last hour.
    #[test]
    fn test_runtime_cache_pruning_keeps_recently_used_objects() {
        let dir = std::env::temp_dir().join(format!("elephc_cache_limit_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for (name, hours) in [("oldest", 30), ("older", 20), ("old", 10), ("new", 0), ("newer", 0)] {
            let file = fs::File::create(dir.join(name)).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(hours * 3600)).unwrap();
        }
        mark_used(&dir.join("old"));
        prune(&dir, 4, 2);
        let mut left: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(left, ["new", "newer", "old"]);
    }
}
