//! Purpose:
//! Remembers, between builds of one program, which autoloaded class files the compiler handed
//! back to the runtime autoloader, so the next build defers them up front.
//!
//! Called from:
//! - `crate::pipeline::compile()`, before the first type-check round (`load`) and after the last
//!   one succeeds (`store`).
//!
//! Key details:
//! - Every file the checker refuses costs a whole type-check round, and every body the backend
//!   cannot lower costs a whole second compile. On the Symfony demo that was 7 s of checking for
//!   files whose refusal no edit of the program had touched.
//! - An entry is reused only while the file's bytes hash the same, and the memo itself is keyed by
//!   the compiler binary (path, size, mtime), the entry path and the full argument list, so a new
//!   compiler, other flags or an edited deferred file all start from a clean round.
//! - A memo can only defer a file, which is always a legal build state: the file still runs, in
//!   the interpreter, exactly as when a round refuses it. The cost of a stale entry is a class
//!   left interpreted after an edit ELSEWHERE made it compilable; `ELEPHC_DEFERRAL_MEMO=0` builds
//!   without the memo.
//! - The file lives under the elephc cache root next to the assembler cache
//!   (`$XDG_CACHE_HOME/elephc/deferrals/<key>.txt`), one `hash<TAB>path<TAB>reason` line per file.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// Bumped when the key or hash scheme changes; version 2 moved from SipHash to SHA-256, so old
/// memos are never read.
const FORMAT_VERSION: u32 = 2;

/// One remembered deferral: the file and why it was handed back.
pub struct MemoEntry {
    pub path: PathBuf,
    pub reason: String,
}

/// Whether the memo is consulted at all. Only `0` and `off` disable it.
fn enabled() -> bool {
    !matches!(
        std::env::var("ELEPHC_DEFERRAL_MEMO").as_deref(),
        Ok("0") | Ok("off")
    )
}

/// The memo directory under the per-user cache root the assembler cache uses; `None` when no
/// per-user root exists (the memo is then off, never moved to a shared temporary directory).
fn cache_root() -> Option<PathBuf> {
    crate::private_cache::user_cache_root().map(|root| root.join("deferrals"))
}

/// Feeds a length-framed field into `hasher`, so field boundaries cannot be shifted.
fn feed(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

/// Lowercase hex of a digest.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The memo file for this compiler, entry program and argument list, if one can be named.
fn memo_path(entry: &Path) -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    let metadata = std::fs::metadata(&executable).ok()?;
    let mut hasher = Sha256::new();
    feed(&mut hasher, &FORMAT_VERSION.to_le_bytes());
    feed(&mut hasher, executable.as_os_str().as_encoded_bytes());
    feed(&mut hasher, &metadata.len().to_le_bytes());
    let age = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|age| age.as_nanos())
        .unwrap_or(0);
    feed(&mut hasher, &age.to_le_bytes());
    let entry = entry.canonicalize().unwrap_or_else(|_| entry.to_path_buf());
    feed(&mut hasher, entry.as_os_str().as_encoded_bytes());
    // Where the binary is written does not change what compiles, so the output directory stays
    // out of the key: two builds of one program into two directories share a memo.
    let mut skip_value = false;
    for argument in std::env::args_os().skip(1) {
        if std::mem::take(&mut skip_value) {
            continue;
        }
        let text = argument.to_string_lossy();
        if text == "--output-dir" {
            skip_value = true;
            continue;
        }
        if text.starts_with("--output-dir=") {
            continue;
        }
        feed(&mut hasher, argument.as_encoded_bytes());
    }
    Some(cache_root()?.join(format!("{}.txt", hex(&hasher.finalize()))))
}

/// A sibling memo of this build's deferral memo, with its own extension (`erased` for the
/// files `docblock::erasure` compiles with their written types).
pub fn sibling_memo_path(entry: &Path, extension: &str) -> Option<PathBuf> {
    if !enabled() {
        return None;
    }
    memo_path(entry).map(|path| path.with_extension(extension))
}

/// The SHA-256 (lowercase hex) of a file's current bytes, or `None` when it cannot be read.
pub fn content_hash(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(hex(&Sha256::digest(bytes)))
}

/// Reads a memo file, only from a vetted per-user directory: a memo another user could have
/// written is ignored.
pub fn read_memo(path: &Path) -> Option<String> {
    if !crate::private_cache::is_private_dir(path.parent()?) {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// Writes a memo file: into a vetted per-user directory (created `0700`), through a new
/// `O_EXCL | O_NOFOLLOW` temporary renamed over the target, so a concurrent build reads the old
/// memo or the new one and a planted link is never written through. Silent on any failure.
pub fn write_memo(path: &Path, text: &str) {
    let Some(parent) = path.parent() else {
        return;
    };
    if !crate::private_cache::ensure_private_dir(parent) {
        return;
    }
    let temporary = path.with_extension(format!("tmp{}", std::process::id()));
    let _ = std::fs::remove_file(&temporary);
    if crate::private_cache::write_new(&temporary, text.as_bytes()).is_ok()
        && std::fs::rename(&temporary, path).is_err()
    {
        let _ = std::fs::remove_file(&temporary);
    }
}

/// The remembered deferrals whose files still hold the bytes they held when they were refused.
pub fn load(entry: &Path) -> Vec<MemoEntry> {
    if !enabled() {
        return Vec::new();
    }
    let Some(path) = memo_path(entry) else {
        return Vec::new();
    };
    let Some(text) = read_memo(&path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\t');
            let hash = fields.next()?;
            let file = PathBuf::from(fields.next()?);
            let reason = fields.next().unwrap_or_default().to_string();
            (content_hash(&file)? == hash).then_some(MemoEntry { path: file, reason })
        })
        .collect()
}

/// Records the files this build handed back. An empty set removes the memo.
pub fn store(entry: &Path, deferred: &[MemoEntry]) {
    if !enabled() {
        return;
    }
    let Some(path) = memo_path(entry) else {
        return;
    };
    if deferred.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let mut text = String::new();
    for item in deferred {
        let Some(hash) = content_hash(&item.path) else {
            continue;
        };
        let reason = item.reason.replace(['\n', '\t'], " ");
        text.push_str(&format!("{hash}\t{}\t{reason}\n", item.path.display()));
    }
    write_memo(&path, &text);
}

#[cfg(test)]
mod tests {
    //! Tests for the memo's hash and its vetted storage directory.

    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A fresh scratch directory path.
    fn scratch(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("elephc_memo_{}_{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        path
    }

    /// A file's memo hash is a 256-bit SHA-256 (64 hex digits) of its bytes.
    #[test]
    fn the_content_hash_is_a_sha256() {
        let dir = scratch("hash");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.php");
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(
            content_hash(&file).as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A memo is written into a fresh 0700 directory and read back; a memo in a directory other
    /// users can write is neither read nor written.
    #[test]
    fn a_memo_directory_must_be_private() {
        let dir = scratch("dir").join("deferrals");
        let memo = dir.join("m.txt");
        write_memo(&memo, "line\n");
        assert_eq!(read_memo(&memo).as_deref(), Some("line\n"));
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);

        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(read_memo(&memo), None, "a world-writable directory is not trusted");
        write_memo(&memo, "other\n");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(read_memo(&memo).as_deref(), Some("line\n"), "nothing was written through");
        let _ = std::fs::remove_dir_all(scratch("dir"));
    }
}
