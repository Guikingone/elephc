//! Purpose:
//! Process-level engine state an application worker restores before every request: the working
//! directory and the umask php-fpm would start each request with (the boot values).
//!
//! Called from:
//! - The generated `elephc_web_application_request_begin` (first call snapshots, later calls
//!   restore the items whose dirty bit the `chdir()` / `umask()` setters raised).
//!
//! Key details:
//! - Bit 0 = cwd, bit 1 = umask, bits 4, 8 and 16 (default timezone, error and exception handler stacks) are
//!   restored by the generated code itself; the timezone identifier it restores is kept here; `SNAPSHOT` records the boot values instead of restoring.
//! - Nothing changed means the generated code never calls in: one load and one branch.

use std::sync::Mutex;

/// The `chdir()` setter ran since the last restore.
pub(crate) const DIRTY_CWD: u64 = 1;
/// The `umask()` setter ran since the last restore.
pub(crate) const DIRTY_UMASK: u64 = 2;
/// First call of the worker: record the boot values.
pub(crate) const SNAPSHOT: u64 = 0x100;

/// Boot working directory and umask.
struct Boot {
    cwd: Option<std::path::PathBuf>,
    umask: libc::mode_t,
}

static BOOT: Mutex<Option<Boot>> = Mutex::new(None);
thread_local! {
    /// The boot default-timezone identifier (the generated code saves it at the snapshot), one
    /// per serving thread: its pointer is handed to the generated code, which no other thread's
    /// save may free.
    /// The generated `_web_ctx_snapshotted` flag is still process-wide: a second serving thread
    /// would skip the snapshot and read an empty cell until that flag moves into the context.
    static BOOT_TZ: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Reads the live umask without changing it.
fn current_umask() -> libc::mode_t {
    unsafe {
        let old = libc::umask(0o077);
        libc::umask(old);
        old
    }
}

/// Snapshots (`SNAPSHOT`) or restores the flagged process-level items.
pub(crate) fn apply(mask: u64) {
    let mut guard = BOOT.lock().unwrap_or_else(|e| e.into_inner());
    if mask & SNAPSHOT != 0 {
        *guard = Some(Boot { cwd: std::env::current_dir().ok(), umask: current_umask() });
        return;
    }
    let Some(boot) = guard.as_ref() else { return };
    if mask & DIRTY_CWD != 0 {
        if let Some(cwd) = &boot.cwd {
            let _ = std::env::set_current_dir(cwd);
        }
    }
    if mask & DIRTY_UMASK != 0 {
        unsafe { libc::umask(boot.umask) };
    }
}

/// Records the boot default-timezone identifier (`ptr`/`len` from `date_default_timezone_get`).
#[no_mangle]
pub extern "C" fn elephc_web_ctx_save_tz(ptr: *const u8, len: u64) {
    let bytes = if ptr.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(ptr, len as usize) }.to_vec() };
    BOOT_TZ.with(|tz| *tz.borrow_mut() = bytes);
}

/// Returns this thread's boot timezone bytes and stores their length through `out_len`. The
/// pointer stays valid until this thread saves again (the snapshot is taken once).
#[no_mangle]
pub extern "C" fn elephc_web_ctx_boot_tz(out_len: *mut u64) -> *const u8 {
    BOOT_TZ.with(|tz| {
        let tz = tz.borrow();
        unsafe { *out_len = tz.len() as u64 };
        tz.as_ptr()
    })
}

/// Entry point for the generated request-begin code.
#[no_mangle]
pub extern "C" fn elephc_web_ctx_restore(mask: u64) {
    apply(mask);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A changed cwd and umask return to their snapshot values, and an unflagged item is left alone.
    #[test]
    fn restores_only_the_flagged_items() {
        let _state = crate::test_state::lock();
        let tz = b"Europe/Paris";
        elephc_web_ctx_save_tz(tz.as_ptr(), tz.len() as u64);
        let mut len = 0u64;
        let ptr = elephc_web_ctx_boot_tz(&mut len);
        assert_eq!(unsafe { std::slice::from_raw_parts(ptr, len as usize) }, tz);
        let dir = std::env::temp_dir();
        apply(SNAPSHOT);
        let boot_cwd = std::env::current_dir().unwrap();
        let boot_umask = current_umask();
        std::env::set_current_dir(&dir).unwrap();
        unsafe { libc::umask(0o027) };
        apply(DIRTY_UMASK);
        assert_eq!(current_umask(), boot_umask);
        assert_eq!(std::env::current_dir().unwrap().canonicalize().unwrap(), dir.canonicalize().unwrap());
        apply(DIRTY_CWD);
        assert_eq!(std::env::current_dir().unwrap().canonicalize().unwrap(), boot_cwd.canonicalize().unwrap());
    }
}
