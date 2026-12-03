//! Purpose:
//! Trace marks for the end of a CLI build, behind `ELEPHC_TEARDOWN_TRACE=1`.
//!
//! The CLI compiles one program and exits, so what a build still holds at its end is time between
//! "the output is written" and "the process is gone". The large codegen state (the shared wrapper
//! module copy, the data section, the module) is therefore freed early, before the late passes,
//! where the pages feed the passes that follow; nothing is left for the end of the build to walk.
//! The marks print one `[elephc-teardown] <label> at=<microseconds>` line each so a test can pin
//! both facts: the early frees come before the "late passes" mark, and the time from "output
//! written" to "compiler thread joined" stays small.
//!
//! Called from:
//! - `crate::codegen` (the early frees and the start of the late passes).
//! - `crate::pipeline::backend` (output written) and `crate::cli_entry` (compile returned, thread
//!   joined).
//!
//! Key details:
//! - Inert unless the variable is set: an unset variable costs one cached flag read per mark.
//! - Times are measured from the first mark, which the CLI entry takes before the compile.

use std::sync::OnceLock;
use std::time::Instant;

/// Whether `ELEPHC_TEARDOWN_TRACE` asks for the marks.
fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("ELEPHC_TEARDOWN_TRACE").is_some())
}

/// Prints one trace line for `label` when the trace is on.
pub fn mark(label: &str) {
    if !enabled() {
        return;
    }
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    eprintln!("[elephc-teardown] {label} at={}", start.elapsed().as_micros());
}

/// Drops `value` now, then marks `label`: the mark is emitted by the drop site itself, so moving
/// the drop later in the build moves the mark with it.
pub(crate) fn drop_marked<T>(label: &str, value: T) {
    drop(value);
    mark(label);
}
