//! Purpose:
//! Serializes the crate tests that touch process-wide server state: the response and request
//! statics, the session statics and the process environment.
//!
//! Called from:
//! - Unit tests of `request_state`, `request_env`, `session`, `input` and `ctx_state`.
//!
//! Key details:
//! - A handler-owning process runs PHP on one thread, so only the parallel test harness can
//!   reach this state from two threads.
//! - One lock for all of it: the environment restore also removes variables other tests set.

use std::sync::{Mutex, MutexGuard};

static LOCK: Mutex<()> = Mutex::new(());

/// Takes the shared-state lock. A test that panicked while holding it does not poison the
/// others: each test sets its own starting state after taking it.
pub(crate) fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
