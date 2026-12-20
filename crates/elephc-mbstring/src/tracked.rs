//! Purpose:
//! A `RefCell` that remembers whether anyone borrowed it mutably since the last request reset.
//!
//! Called from:
//! - `crate::abi` (request state) and `crate::regex::request` (mbregex session data).
//!
//! Key details:
//! - Every mutable borrow marks the cell dirty; shared borrows do not. A web worker's per-request
//!   reset skips a clean cell, since a value nothing wrote still equals its initial state.
//! - A new cell starts dirty so the first reset always synchronizes it with the configuration.

use std::cell::{Cell, Ref, RefCell, RefMut};

/// Interior-mutable value with a write-since-reset flag.
pub struct Tracked<T> { cell: RefCell<T>, dirty: Cell<bool> }

impl<T> Tracked<T> {
    /// Wraps `value`; the cell starts dirty.
    pub fn new(value: T) -> Self { Self { cell: RefCell::new(value), dirty: Cell::new(true) } }

    /// Shared borrow; leaves the dirty flag alone.
    pub fn borrow(&self) -> Ref<'_, T> { self.cell.borrow() }

    /// Mutable borrow; marks the cell dirty because the caller may write through it.
    pub fn borrow_mut(&self) -> RefMut<'_, T> { self.dirty.set(true); self.cell.borrow_mut() }

    /// Forces the next reset to run (the configuration the initial state derives from changed).
    pub fn mark_dirty(&self) { self.dirty.set(true); }

    /// Returns whether a write happened since the last call, and clears the flag.
    pub fn take_dirty(&self) -> bool { self.dirty.replace(false) }

    /// Replaces the value as the reset itself, without counting it as a request write.
    pub fn reset_to(&self, value: T) { *self.cell.borrow_mut() = value; self.dirty.set(false); }

    /// Reads the flag without clearing it.
    pub fn is_dirty(&self) -> bool { self.dirty.get() }
}

impl<T: Default> Default for Tracked<T> {
    /// Builds a dirty cell around `T::default()`.
    fn default() -> Self { Self::new(T::default()) }
}
