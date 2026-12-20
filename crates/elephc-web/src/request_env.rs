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
/// runtime-managed `TZ` entry and allocating nothing for untouched variables.
fn environment_matches_baseline(baseline: &HashMap<OsString, OsString>) -> bool {
    // SAFETY: libc keeps the `environ` pointer valid for the process lifetime; the scan below
    // reads each NUL-terminated entry and never mutates or retains the pointers.
    let entries = unsafe { current_environ() };
    if entries.is_null() {
        return false;
    }
    let expected = baseline.len() - usize::from(baseline.keys().any(|name| is_runtime_managed(name)));
    let mut seen = 0usize;
    let mut offset = 0usize;
    loop {
        // SAFETY: the environment vector is NUL-terminated by a null pointer entry.
        let entry = unsafe { *entries.add(offset) };
        if entry.is_null() {
            break;
        }
        offset += 1;
        // SAFETY: every environment entry points at a NUL-terminated C string.
        let bytes = unsafe { CStr::from_ptr(entry) }.to_bytes();
        let Some(eq) = bytes.iter().position(|byte| *byte == b'=') else {
            continue;
        };
        let (name, value) = bytes.split_at(eq);
        let value = &value[1..];
        if name == b"TZ" {
            continue;
        }
        let name = OsStr::from_bytes(name);
        let Some(original) = baseline.get(name) else {
            return false;
        };
        if original.as_os_str().as_bytes() != value {
            return false;
        }
        seen += 1;
    }
    seen == expected
}

/// Undoes every environment change the request just made: added variables are removed, changed
/// or removed ones get their baseline value back.
pub(crate) fn restore_baseline() {
    let Some(baseline) = BASELINE.get() else {
        return;
    };
    if environment_matches_baseline(baseline) {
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

    /// A request's additions, changes and removals are all undone; untouched variables stay.
    #[test]
    fn restore_returns_the_environment_to_its_baseline() {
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
    }
}
