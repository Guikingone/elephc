//! Purpose:
//! Gives every `--web` request the process environment the worker started with, the way php
//! restores the environment at request shutdown so that a `putenv()` lasts one request.
//!
//! Called from:
//! - `crate::worker::run_handler` and the pool/request broker child's handler call, around each
//!   invocation of the compiled PHP handler.
//!
//! Key details:
//! - The baseline is captured before the first request a process serves, so variables a request
//!   sets (Laravel's Dotenv `putenv()`s every `.env` entry) are gone for the next one, as in php.
//! - The restore runs right after the handler returns, while that request's heap is still intact.
//!   Every change goes through `std::env::{set_var, remove_var}`, so the environment ends up
//!   holding only libc-owned strings.
//! - A request that leaves the environment alone costs one byte comparison per entry: the raw
//!   entries are kept in libc's order, and the name-keyed baseline is consulted only when they differ.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::sync::OnceLock;

/// Returns the process environment vector from libc.
#[cfg(target_vendor = "apple")]
unsafe fn current_environ() -> *const *mut std::ffi::c_char {
    extern "C" {
        fn _NSGetEnviron() -> *mut *mut *mut std::ffi::c_char;
    }
    // SAFETY: `_NSGetEnviron` returns libc's live environment vector pointer.
    unsafe { *_NSGetEnviron() as *const *mut std::ffi::c_char }
}

/// Returns the process environment vector from libc on Linux-like systems.
#[cfg(not(target_vendor = "apple"))]
unsafe fn current_environ() -> *const *mut std::ffi::c_char {
    extern "C" {
        static environ: *const *mut std::ffi::c_char;
    }
    // SAFETY: libc's `environ` names the live NUL-terminated environment vector.
    unsafe { environ }
}

/// The environment as it was before the first request this process served.
static BASELINE: OnceLock<HashMap<OsString, OsString>> = OnceLock::new();

thread_local! {
    /// The raw entries last found equal to the baseline, in libc's order; `None` until a restore
    /// has found some, so an emptied environment is never mistaken for an unchanged one.
    static UNCHANGED_ENTRIES: RefCell<Option<Vec<Vec<u8>>>> = const { RefCell::new(None) };
}

/// Calls `visit` with every raw `NAME=value` entry of the environment; stops when it returns false.
fn for_each_entry(mut visit: impl FnMut(&[u8]) -> bool) -> bool {
    // SAFETY: libc keeps the `environ` pointer valid for the process lifetime; the scan below
    // reads each NUL-terminated entry and never mutates or retains the pointers.
    let entries = unsafe { current_environ() };
    if entries.is_null() {
        return false;
    }
    let mut offset = 0usize;
    loop {
        // SAFETY: the environment vector is NUL-terminated by a null pointer entry.
        let entry = unsafe { *entries.add(offset) };
        if entry.is_null() {
            return true;
        }
        offset += 1;
        // SAFETY: every environment entry points at a NUL-terminated C string.
        if !visit(unsafe { CStr::from_ptr(entry) }.to_bytes()) {
            return false;
        }
    }
}

/// Returns whether the environment holds exactly the remembered entries, in the same order.
/// Allocates nothing.
fn entries_unchanged(remembered: Option<&[Vec<u8>]>) -> bool {
    let Some(remembered) = remembered else {
        return false;
    };
    let mut index = 0usize;
    let all_equal = for_each_entry(|entry| {
        let equal = remembered.get(index).is_some_and(|known| known == entry);
        index += 1;
        equal
    });
    all_equal && index == remembered.len()
}

/// Remembers the current entries so the next unchanged request is recognized without lookups.
fn remember_entries() {
    UNCHANGED_ENTRIES.with(|cell| {
        let mut slot = cell.borrow_mut();
        let remembered = slot.get_or_insert_with(Vec::new);
        remembered.clear();
        for_each_entry(|entry| {
            remembered.push(entry.to_vec());
            true
        });
    });
}

/// Records the baseline environment once, before the first request runs.
pub(crate) fn capture_baseline() {
    BASELINE.get_or_init(|| std::env::vars_os().collect());
}

/// Variables the runtime itself manages through the environment, which a request restore must
/// not undo.
///
/// `TZ` carries the PHP default timezone to libc: the runtime writes `TZ=<id>` and calls `tzset`
/// on the first date operation of a request (`__rt_date_default_timezone_set`). Removing it after
/// that request left the runtime still reporting `UTC` while libc parsed every later
/// `new DateTimeImmutable('2023-02-12 17:48:59')` in the machine's own zone -- an hour early here.
fn is_runtime_managed(name: &std::ffi::OsStr) -> bool {
    name == "TZ"
}

/// Returns whether the process environment still matches the captured baseline, skipping the
/// runtime-managed `TZ` entry and allocating nothing.
fn environment_matches_baseline(baseline: &HashMap<OsString, OsString>) -> bool {
    let expected = baseline.len() - usize::from(baseline.keys().any(|name| is_runtime_managed(name)));
    let mut seen = 0usize;
    let all_known = for_each_entry(|bytes| {
        let Some(eq) = bytes.iter().position(|byte| *byte == b'=') else {
            return true;
        };
        let (name, value) = bytes.split_at(eq);
        if name == b"TZ" {
            return true;
        }
        seen += 1;
        baseline
            .get(OsStr::from_bytes(name))
            .is_some_and(|original| original.as_os_str().as_bytes() == &value[1..])
    });
    all_known && seen == expected
}

/// Undoes every environment change the request just made: added variables are removed, changed
/// or removed ones get their baseline value back.
pub(crate) fn restore_baseline() {
    let Some(baseline) = BASELINE.get() else {
        return;
    };
    if UNCHANGED_ENTRIES.with(|cell| entries_unchanged(cell.borrow().as_deref())) {
        return;
    }
    if environment_matches_baseline(baseline) {
        remember_entries();
        return;
    }
    for (name, value) in std::env::vars_os() {
        if is_runtime_managed(&name) {
            continue;
        }
        match baseline.get(&name) {
            None => std::env::remove_var(&name),
            Some(original) if *original != value => std::env::set_var(&name, original),
            Some(_) => {}
        }
    }
    for (name, original) in baseline {
        if is_runtime_managed(name) {
            continue;
        }
        if std::env::var_os(name).is_none() {
            std::env::set_var(name, original);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A first request that removes every variable, before any request left the environment alone,
    /// gets all of them back. Runs in its own process: emptying this one would break other tests.
    #[test]
    fn restore_brings_back_an_emptied_environment() {
        let _state = crate::test_state::lock();
        const CHILD: &str = "ELEPHC_WEB_ENV_EMPTIED_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().expect("test binary"))
                .args(["--exact", "request_env::tests::restore_brings_back_an_emptied_environment"])
                .env(CHILD, "1")
                .status()
                .expect("spawn the child test");
            assert!(status.success());
            return;
        }
        capture_baseline();
        let baseline: Vec<_> = std::env::vars_os().collect();
        assert!(!baseline.is_empty());
        for (name, _) in &baseline {
            std::env::remove_var(name);
        }
        restore_baseline();
        for (name, value) in &baseline {
            assert_eq!(std::env::var_os(name).as_ref(), Some(value));
        }
    }

    /// A request's additions, changes and removals are all undone; untouched variables stay.
    #[test]
    fn restore_returns_the_environment_to_its_baseline() {
        let _state = crate::test_state::lock();
        std::env::set_var("ELEPHC_WEB_ENV_KEPT", "kept");
        std::env::set_var("ELEPHC_WEB_ENV_CHANGED", "before");
        std::env::set_var("ELEPHC_WEB_ENV_REMOVED", "present");
        std::env::remove_var("ELEPHC_WEB_ENV_ADDED");
        capture_baseline();

        std::env::set_var("ELEPHC_WEB_ENV_CHANGED", "after");
        std::env::remove_var("ELEPHC_WEB_ENV_REMOVED");
        std::env::set_var("ELEPHC_WEB_ENV_ADDED", "new");
        restore_baseline();

        assert_eq!(std::env::var("ELEPHC_WEB_ENV_KEPT").as_deref(), Ok("kept"));
        assert_eq!(std::env::var("ELEPHC_WEB_ENV_CHANGED").as_deref(), Ok("before"));
        assert_eq!(std::env::var("ELEPHC_WEB_ENV_REMOVED").as_deref(), Ok("present"));
        assert!(std::env::var_os("ELEPHC_WEB_ENV_ADDED").is_none());

        // A request that changes nothing is recognized from the remembered entries, and one
        // that rewrites a value in place afterwards is still undone.
        restore_baseline();
        assert!(UNCHANGED_ENTRIES.with(|cell| entries_unchanged(cell.borrow().as_deref())));
        std::env::set_var("ELEPHC_WEB_ENV_KEPT", "gone");
        assert!(!UNCHANGED_ENTRIES.with(|cell| entries_unchanged(cell.borrow().as_deref())));
        restore_baseline();
        assert_eq!(std::env::var("ELEPHC_WEB_ENV_KEPT").as_deref(), Ok("kept"));
    }
}
