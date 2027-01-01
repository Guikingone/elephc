//! Purpose:
//! Tripwire for the process-global FFI return-buffer class: a `static`
//! `Mutex<CString>` (or `Mutex<Vec<u8>>` / `Mutex<String>`, and their `RwLock`
//! siblings, however wrapped in `Lazy`/`OnceLock`) whose contents are handed out
//! as a raw pointer is a cross-thread use-after-free — assigning the cell drops
//! the previous contents and frees the exact bytes a previously handed-out
//! pointer still references. The mutex serializes the write; it does nothing for
//! the lifetime of the read.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - This shipped as a real intermittent CI failure: `elephc_pdo_sqlstate`
//!   answered garbage bytes instead of "00000" whenever the pg and my live
//!   round-trips ran concurrently in one process, because every pdo string
//!   return funneled through one process-global `Mutex<CString>`. The same
//!   pattern was then swept out of the tz/image/phar bridges. The durable form
//!   of that sweep is this test, not the memory of it.
//! - The rule (CONTRIBUTING.md § "Expose a stable C ABI"): returned buffers live
//!   in `thread_local!` cells — a thread can only invalidate pointers it was
//!   itself handed — or the caller owns the allocation. Id-keyed registries that
//!   hand out OWNED values (no interior pointer escapes) may stay global; they
//!   do not match this scan because their payload is not a bare buffer type.
//! - Detection is deliberately a coarse textual net over a precise semantic
//!   check: it flags the *cell shape*, not the pointer escape, because every
//!   instance of the shape found in this repo either escaped a pointer or was
//!   one refactor away from it. A genuinely justified future exception goes on
//!   ALLOWED with its reason — and the allowlist is shrink-only: an entry whose
//!   static disappears must be removed here, so the list cannot rot.

use std::fs;
use std::path::{Path, PathBuf};

/// Justified exceptions, as (`path suffix`, `static name`, reason). Only the per-request web
/// state remains (see `REQUEST_STATE_REASON`); the R7 sweep converted every other instance. An addition needs a reason that
/// explains why the handed-out bytes cannot outlive their validity — not merely
/// that the cell is convenient.
const ALLOWED: &[(&str, &str, &str)] = &[
    ("elephc-web/src/request_state.rs", "RESPONSE_BODY", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "OUTPUT_ORIGIN", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "RESPONSE_HEADERS", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "REQ_METHOD", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "REQ_URI", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "REQ_PATH", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "REQ_QUERY", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "REQ_HEADERS", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "REQ_BODY", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "REQ_REMOTE_ADDR", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "REQ_SERVER_ADDR", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "REQ_PROTOCOL", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "REQ_REQUEST_SCHEME", REQUEST_STATE_REASON),
    ("elephc-web/src/request_state.rs", "ENV_CACHE", REQUEST_STATE_REASON),
    // No pointer leaves it: `take_body_warning` moves the owned `String` out.
    ("elephc-web/src/request_state.rs", "REQ_BODY_WARNING", REQUEST_STATE_REASON),
    ("elephc-web/src/input.rs", "COOKIE_QUERY", REQUEST_STATE_REASON),
];

/// Why the per-request web state may stay `static mut` for now: the server fills it and the one
/// request thread of a prefork worker process reads it, so a pointer handed out of it is never
/// invalidated by another thread. The session buffers (`session/state.rs`), which only compiled
/// code touches, were converted to `thread_local!`; this state is written by the server side and
/// read by the handler, so moving it needs the threaded server's hand-off design first (bead
/// elephc-9w1p). Remove an entry when its static is converted.
const REQUEST_STATE_REASON: &str = "single request thread per prefork worker; server and handler share the thread";

/// A `static` item whose type spells a lock around a bare buffer type. Matches
/// through wrappers (`Lazy<Mutex<CString>>`, `OnceLock<RwLock<Vec<u8>>>`) because
/// the scan only requires the lock and the payload to appear in the type text.
fn is_suspect(static_type: &str) -> bool {
    let compact: String = static_type.chars().filter(|c| !c.is_whitespace()).collect();
    // For every lock opening in the type text, strip any `path::` qualifiers the
    // payload may carry (`Mutex<std::ffi::CString>` is the same hazard as
    // `Mutex<CString>`) and test the payload that immediately follows. Payload
    // POSITION matters: `Mutex<HashMap<String, …>>` is the id-keyed registry
    // shape and must not match, so only the token directly inside the lock counts.
    for lock in ["Mutex<", "RwLock<"] {
        let mut search = compact.as_str();
        while let Some(at) = search.find(lock) {
            let mut payload = &search[at + lock.len()..];
            loop {
                let Some(sep) = payload.find("::") else { break };
                if payload[..sep].chars().all(|c| c.is_alphanumeric() || c == '_') {
                    payload = &payload[sep + 2..];
                } else {
                    break;
                }
            }
            if payload.starts_with("CString") || payload.starts_with("String") || payload.starts_with("Vec<u8>") {
                return true;
            }
            search = &search[at + lock.len()..];
        }
    }
    false
}

/// A `static mut` item whose type holds a returnable buffer (`CString`, `String`, `Vec<u8>` or `Box<[u8]>`).
/// There is no lock to look for: an unlocked `static mut` buffer is the same use-after-free as the
/// locked shape, plus a data race, and only a single-threaded process hides it. `thread_local!`
/// cells (no `static mut`) are the accepted form.
fn is_suspect_static_mut(static_type: &str) -> bool {
    let compact: String = static_type.chars().filter(|c| !c.is_whitespace()).collect();
    ["CString", "String", "Vec<u8>", "Box<[u8]>"].iter().any(|buffer| compact.contains(buffer))
}

/// Strips a leading `pub`, `pub(crate)`, `pub(super)` or `pub(in path)` qualifier and a following
/// space, returning the rest of the line.
fn strip_visibility(line: &str) -> &str {
    let Some(rest) = line.strip_prefix("pub") else {
        return line;
    };
    let rest = rest.trim_start();
    if let Some(inner) = rest.strip_prefix('(') {
        return inner.split_once(')').map_or(line, |(_, after)| after.trim_start());
    }
    rest
}

/// Records process-global mutable string buffers declared by one Rust source file.
fn scan_file(path: &Path, findings: &mut Vec<String>) {
    let Ok(source) = fs::read_to_string(path) else {
        return;
    };
    for (index, line) in source.lines().enumerate() {
        let trimmed = line.trim_start();
        // `static NAME: <type> = ...;` — the type text between ':' and '=' (or
        // line end) is what the shape check inspects. One line is enough: every
        // real instance declared the full type on the `static`'s own line.
        let Some(rest) = strip_visibility(trimmed).strip_prefix("static ") else {
            continue;
        };
        let is_mut = rest.starts_with("mut ");
        let Some((name_part, type_part)) = rest.split_once(':') else {
            continue;
        };
        let static_name = name_part.trim().trim_start_matches("mut ").trim();
        let static_type = type_part.split('=').next().unwrap_or(type_part);
        if !(is_suspect(static_type) || (is_mut && is_suspect_static_mut(static_type))) {
            continue;
        }
        let allowed = ALLOWED.iter().any(|(suffix, name, _)| {
            path.to_string_lossy().ends_with(suffix) && *name == static_name
        });
        if !allowed {
            findings.push(format!("{}:{} static {static_name}: {}", path.display(), index + 1, static_type.trim()));
        }
    }
}

/// Recursively scans Rust sources while skipping generated and version-control trees.
fn scan_tree(root: &Path, findings: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name();
            if name == "target" || name == ".git" {
                continue;
            }
            scan_tree(&path, findings);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            scan_file(&path, findings);
        }
    }
}

/// Every workspace source tree is free of process-global lock-around-buffer
/// statics, except the reasoned allowlist above.
#[test]
fn no_process_global_ffi_return_buffers() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut findings = Vec::new();
    scan_tree(&manifest_dir.join("crates"), &mut findings);
    scan_tree(&manifest_dir.join("src"), &mut findings);
    assert!(
        findings.is_empty(),
        "process-global lock-around-buffer statics found — a raw pointer handed out \
         of such a cell is freed by the NEXT call from any thread (see \
         CONTRIBUTING.md § \"Expose a stable C ABI\"; convert to thread_local! or \
         caller-owned, or add a reasoned ALLOWED entry):\n{}",
        findings.join("\n")
    );
}

/// The allowlist is shrink-only: every entry must still name a real static, so a
/// converted or deleted cell cannot leave a stale exception behind.
#[test]
fn ffi_buffer_allowlist_entries_still_exist() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for (suffix, name, _reason) in ALLOWED {
        let mut hit = false;
        let mut stack = vec![manifest_dir.join("crates"), manifest_dir.join("src")];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.to_string_lossy().ends_with(suffix)
                    && fs::read_to_string(&path).is_ok_and(|s| s.contains(name))
                {
                    hit = true;
                }
            }
        }
        assert!(hit, "stale ALLOWED entry ({suffix}, {name}): the static no longer exists — remove it");
    }
}

/// The gate flags an unlocked `static mut` buffer in any visibility, and accepts a `thread_local!`
/// cell and a scalar `static mut`.
#[test]
fn the_gate_flags_static_mut_buffers() {
    let flagged = |line: &str| {
        let dir = std::env::temp_dir().join(format!("elephc_ffi_gate_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("probe.rs");
        fs::write(&file, line).unwrap();
        let mut findings = Vec::new();
        scan_file(&file, &mut findings);
        let _ = fs::remove_dir_all(&dir);
        !findings.is_empty()
    };
    assert!(flagged("pub(super) static mut RET: Option<CString> = None;"));
    assert!(flagged("static mut DATA: Vec<u8> = Vec::new();"));
    assert!(flagged("pub(crate) static mut KEEP: Vec<Box<[u8]>> = Vec::new();"));
    assert!(flagged("pub static mut NAME: String = String::new();"));
    assert!(!flagged("pub(super) static mut COUNT: i64 = 0;"));
    assert!(!flagged("static NAME: &str = \"x\";"));
}
