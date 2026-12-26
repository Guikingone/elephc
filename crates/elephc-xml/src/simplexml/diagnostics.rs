//! Purpose:
//! Transfers operation-local libxml diagnostics to the compiled PHP warning dispatcher.
//!
//! Called from:
//! - Document parsing, XPath evaluation, and the diagnostic string C ABI.
//!
//! Key details:
//! - Native callbacks finish before PHP handlers run; consuming the string prevents stale reports.

use super::*;

/// The two buffers one native operation fills: its warning lines and its error records.
pub(super) type Buffers = [*mut c_char; 2];

thread_local! {
    static PENDING: RefCell<Vec<u8>> = RefCell::new(Vec::new());
    static RECORDS: RefCell<Vec<u8>> = RefCell::new(Vec::new());
}

/// Clears a previous operation's unconsumed messages before an early failure is possible.
pub(super) fn reset() {
    PENDING.with(|pending| pending.borrow_mut().clear());
    RECORDS.with(|records| records.borrow_mut().clear());
}

/// Copies and frees the shim's completed operation-local buffers.
pub(super) unsafe fn capture(raw: Buffers) {
    let (text, records) = (owned_bytes(raw[0]), owned_bytes(raw[1]));
    PENDING.with(|pending| *pending.borrow_mut() = text);
    RECORDS.with(|pending| *pending.borrow_mut() = records);
}

/// Consumes a diagnostic snapshot so nested PHP handlers cannot overwrite its contents.
pub(super) fn take() -> Vec<u8> { PENDING.with(|pending| std::mem::take(&mut *pending.borrow_mut())) }

/// Consumes the operation's error records: `level code column line message-length file-length`,
/// a newline, the message and the file, once per error.
pub(super) fn take_records() -> Vec<u8> { RECORDS.with(|records| std::mem::take(&mut *records.borrow_mut())) }
