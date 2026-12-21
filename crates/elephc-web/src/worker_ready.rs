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
//! - The supervisor uses it to tell a startup failure (died before readiness) from a crash
//!   of a healthy worker (a PHP fatal in one request), which must be respawned, not fatal.

use std::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering};

/// Base of the shared slot array (null until `init`).
static SLOTS: AtomicPtr<AtomicU32> = AtomicPtr::new(std::ptr::null_mut());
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

    /// A mark in the owning slot is observed once by `take_ready` and then cleared.
    #[test]
    fn ready_flag_is_taken_once() {
        init(2);
        reset(1);
        set_self(1);
        mark_self_ready();
        assert!(!take_ready(0));
        assert!(take_ready(1));
        assert!(!take_ready(1));
        set_self(usize::MAX);
    }
}
