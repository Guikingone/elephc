//! Purpose:
//! Tells whether a data file compiled into a program still holds the bytes it was built from, and
//! if not what it answers now.
//!
//! Called from:
//! - `elephc_datafile_changed`, the routine a compiled data file's include runs first.
//! - The compiler, for the digest it stores in the include table (`digest`).
//!
//! Key details:
//! - The binary holds the length and SHA-256 of the source, never a time: a copy of the program's
//!   files changes their times but not their bytes, and two builds of one source are identical.
//! - A verdict is remembered per thread and path with the file's stamp, so an include of a file
//!   that was not touched costs one `stat`. A new stamp reads and hashes the file again.
//! - The memo only holds paths the program compiled, one entry each.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;

use sha2::{Digest, Sha256};

/// What identifies one state of a file without reading it: size, modification and change times
/// in nanoseconds, inode and device.
type Stamp = (u64, i64, i64, u64, u64);

/// The verdict on a file in the state `Stamp`: `None` while its bytes are the build's, else the
/// serialized value of its new content, itself `None` when the reader refuses it.
struct Memo {
    stamp: Stamp,
    changed: Option<Option<Vec<u8>>>,
}

thread_local! {
    static MEMOS: RefCell<HashMap<Vec<u8>, Memo>> = RefCell::new(HashMap::new());
    static READS: Cell<u64> = const { Cell::new(0) };
}

/// The SHA-256 of a source, as the include table holds it.
pub fn digest(source: &[u8]) -> [u8; 32] {
    Sha256::digest(source).into()
}

/// How many times this thread read a file to judge it.
pub fn reads() -> u64 {
    READS.get()
}

/// The stamp of the regular file at `path`.
fn stamp(path: &[u8]) -> Option<Stamp> {
    let meta = std::fs::metadata(std::ffi::OsStr::from_bytes(path)).ok()?;
    let nanos = |seconds: i64, rest: i64| seconds.saturating_mul(1_000_000_000).saturating_add(rest);
    meta.is_file().then(|| {
        let modified = nanos(meta.mtime(), meta.mtime_nsec());
        let changed = nanos(meta.ctime(), meta.ctime_nsec());
        (meta.len(), modified, changed, meta.ino(), meta.dev())
    })
}

/// Compares the file at `path` with the `size` bytes of digest `built` the program was compiled
/// from: `None` while they are the same or the file is absent (the compiled unit answers),
/// `Some(None)` when it changed into something the reader refuses, else its new serialized value.
pub fn read_if_changed(path: &[u8], size: u64, built: &[u8; 32]) -> Option<Option<Vec<u8>>> {
    let now = stamp(path)?;
    let known = MEMOS.with_borrow(|memos| {
        memos.get(path).filter(|memo| memo.stamp == now).map(|memo| memo.changed.clone())
    });
    if let Some(changed) = known {
        return changed;
    }
    let changed = judge(path, size, built);
    MEMOS.with_borrow_mut(|memos| memos.insert(path.to_vec(), Memo { stamp: now, changed: changed.clone() }));
    changed
}

/// Reads the file and compares it: another length is a change without hashing.
fn judge(path: &[u8], size: u64, built: &[u8; 32]) -> Option<Option<Vec<u8>>> {
    READS.set(READS.get() + 1);
    let Some(source) = super::source(path, b"") else { return Some(None) };
    if source.len() as u64 == size && digest(&source) == *built {
        return None;
    }
    Some(crate::parse::serialize_return(&source))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes `source` with the modification time `seconds` after the epoch.
    fn write_at(path: &std::path::Path, source: &str, seconds: u64) {
        std::fs::write(path, source).unwrap();
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
    }

    /// The same bytes under another time are unchanged and read once; a rewrite of the same size
    /// is seen; the original bytes restored are unchanged again; a refused content says so.
    #[test]
    fn a_file_is_changed_by_its_bytes_not_its_time() {
        let dir = std::env::temp_dir().join(format!("elephc-datafile-revalidate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("list.php");
        let built = "<?php\nreturn 'aaaa';\n";
        let (size, sha) = (built.len() as u64, digest(built.as_bytes()));
        let ask = || read_if_changed(file.as_os_str().as_bytes(), size, &sha);
        write_at(&file, built, 1_000);
        assert_eq!(ask(), None);
        let before = reads();
        assert_eq!(ask(), None);
        assert_eq!(reads(), before, "an untouched file is not read again");
        write_at(&file, built, 2_000);
        assert_eq!(ask(), None, "a copy with another time holds the same bytes");
        write_at(&file, "<?php\nreturn 'bbbb';\n", 2_000);
        assert_eq!(ask(), Some(Some(b"s:4:\"bbbb\";".to_vec())));
        let before = reads();
        assert_eq!(ask(), Some(Some(b"s:4:\"bbbb\";".to_vec())));
        assert_eq!(reads(), before, "a changed file is not parsed again");
        write_at(&file, built, 3_000);
        assert_eq!(ask(), None);
        write_at(&file, "<?php\nreturn time();\n", 4_000);
        assert_eq!(ask(), Some(None));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(ask(), None, "an absent file leaves the compiled value");
    }
}
