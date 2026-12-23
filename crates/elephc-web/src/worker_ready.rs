//! Purpose:
//! A tiny shared-memory table through which each forked worker tells the master it
//! reached readiness (listener bound, or application bootstrap committed).
//!
//! Called from:
//! - `crate::server` (allocation before the first fork, per-death lookup in the supervisor).
//! - `crate::worker` / `crate::isolated_worker` / `crate::server::spawn_worker` (mark ready).
//!
//! Key details:
//! - The table is one anonymous `MAP_SHARED` page mapped before any fork, so a store in a
//!   worker is visible to the master; slots are plain atomics, no lock is shared.
//! - A second table holds each worker's request deadline (monotonic ms, 0 = none): the
//!   execution-time watchdog is a plain store per request and a master-side scan, so the
//!   request path makes no syscall.
//! - The supervisor uses it to tell a startup failure (died before readiness) from a crash
//!   of a healthy worker (a PHP fatal in one request), which must be respawned, not fatal.

use std::sync::atomic::{AtomicPtr, AtomicU32, AtomicU64, AtomicUsize, Ordering};

/// Base of the shared slot array (null until `init`).
static SLOTS: AtomicPtr<AtomicU32> = AtomicPtr::new(std::ptr::null_mut());
/// Base of the shared per-worker deadline array (null until `init`).
static DEADLINES: AtomicPtr<AtomicU64> = AtomicPtr::new(std::ptr::null_mut());
/// Number of slots mapped.
static LEN: AtomicUsize = AtomicUsize::new(0);
/// Slot index of the current process when it is a worker (`usize::MAX` in the master).
static SELF_INDEX: AtomicUsize = AtomicUsize::new(usize::MAX);

/// Maps `count` zeroed shared slots. Must run in the master before the first fork;
/// without a mapping every later call degrades to "never ready" (the old behavior).
pub(crate) fn init(count: usize) {
    let bytes = count.max(1) * std::mem::size_of::<AtomicU32>();
    let ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            bytes,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED | libc::MAP_ANON,
            -1,
            0,
        )
    };
    if ptr == libc::MAP_FAILED {
        return;
    }
    LEN.store(count, Ordering::Relaxed);
    SLOTS.store(ptr as *mut AtomicU32, Ordering::Release);
    let dl = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            count.max(1) * std::mem::size_of::<AtomicU64>(),
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED | libc::MAP_ANON,
            -1,
            0,
        )
    };
    if dl != libc::MAP_FAILED {
        DEADLINES.store(dl as *mut AtomicU64, Ordering::Release);
    }
}

/// Returns the deadline cell for `index` when the table is mapped and in range.
fn deadline_cell(index: usize) -> Option<&'static AtomicU64> {
    let base = DEADLINES.load(Ordering::Acquire);
    if base.is_null() || index >= LEN.load(Ordering::Relaxed) {
        return None;
    }
    Some(unsafe { &*base.add(index) })
}

/// Monotonic milliseconds since an arbitrary origin, never 0. `clock_gettime` reads the
/// commpage / vDSO on the supported targets, so this is not a syscall on the request path.
pub(crate) fn monotonic_ms() -> u64 {
    let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    (ts.tv_sec as u64) * 1000 + (ts.tv_nsec as u64) / 1_000_000 + 1
}

/// Publishes the calling worker's request deadline (`secs` from now); a plain store.
pub(crate) fn arm_deadline(secs: u32) {
    if let Some(cell) = deadline_cell(SELF_INDEX.load(Ordering::Relaxed)) {
        cell.store(monotonic_ms() + u64::from(secs) * 1000, Ordering::Release);
    }
}

/// Clears the calling worker's request deadline at the end of a request.
pub(crate) fn clear_deadline() {
    if let Some(cell) = deadline_cell(SELF_INDEX.load(Ordering::Relaxed)) {
        cell.store(0, Ordering::Release);
    }
}

/// Master side: true (once) when worker `index` has a deadline at or before `now_ms`.
pub(crate) fn take_expired(index: usize, now_ms: u64) -> bool {
    let Some(cell) = deadline_cell(index) else { return false };
    let d = cell.load(Ordering::Acquire);
    d != 0 && d <= now_ms && cell.compare_exchange(d, 0, Ordering::AcqRel, Ordering::Relaxed).is_ok()
}

/// Returns the slot for `index` when the table is mapped and in range.
fn slot(index: usize) -> Option<&'static AtomicU32> {
    let base = SLOTS.load(Ordering::Acquire);
    if base.is_null() || index >= LEN.load(Ordering::Relaxed) {
        return None;
    }
    Some(unsafe { &*base.add(index) })
}

/// Clears the slot before (re)spawning worker `index`.
pub(crate) fn reset(index: usize) {
    if let Some(slot) = slot(index) {
        slot.store(0, Ordering::Release);
    }
    if let Some(cell) = deadline_cell(index) {
        cell.store(0, Ordering::Release);
    }
}

/// Records, in the forked child, which slot this process owns.
pub(crate) fn set_self(index: usize) {
    SELF_INDEX.store(index, Ordering::Relaxed);
}

/// Marks the calling worker ready; a no-op in the master or without a table.
pub(crate) fn mark_self_ready() {
    if let Some(slot) = slot(SELF_INDEX.load(Ordering::Relaxed)) {
        slot.store(1, Ordering::Release);
    }
}

/// Returns whether worker `index` announced readiness, then clears the slot.
pub(crate) fn take_ready(index: usize) -> bool {
    slot(index).is_some_and(|slot| slot.swap(0, Ordering::AcqRel) == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slot table and the owned index are process globals, so one test uses them at a time:
    /// another test's smaller `init` puts this one's index out of range.
    static TABLE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A mark in the owning slot is observed once by `take_ready` and then cleared.
    #[test]
    fn ready_flag_is_taken_once() {
        let _table = TABLE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        init(2);
        reset(1);
        set_self(1);
        mark_self_ready();
        assert!(!take_ready(0));
        assert!(take_ready(1));
        assert!(!take_ready(1));
        set_self(usize::MAX);
    }

    /// A published deadline expires once for the master scan, and clearing it disarms the worker.
    #[test]
    fn deadline_expires_once_and_clears() {
        let _table = TABLE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        init(3);
        reset(2);
        set_self(2);
        arm_deadline(1);
        let now = monotonic_ms();
        assert!(!take_expired(2, now), "not expired yet");
        assert!(take_expired(2, now + 2000));
        assert!(!take_expired(2, now + 2000), "taken only once");
        arm_deadline(1);
        clear_deadline();
        assert!(!take_expired(2, now + 5000));
        set_self(usize::MAX);
    }
}
