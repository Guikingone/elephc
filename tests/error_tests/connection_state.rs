//! Purpose:
//! Verifies the signature diagnostics of `ignore_user_abort()`, `connection_aborted()` and
//! `connection_status()`.
//!
//! Called from:
//! - The frontend error integration suite (`cargo test --test integration connection_state::`).
//!
//! Key details:
//! - PHP declares `ignore_user_abort(?bool $enable = null): int`; the other two take nothing.

use super::*;

/// A surplus argument fails before backend lowering.
#[test]
fn test_connection_state_arity_errors() {
    for (name, call) in [
        ("ignore_user_abort", "ignore_user_abort(true, 1)"),
        ("connection_aborted", "connection_aborted(1)"),
        ("connection_status", "connection_status(1)"),
    ] {
        let error = check_source_strict(&format!("<?php {call};")).expect_err("a wrong argument count must fail");
        assert!(error.contains(name) && error.contains("argument"), "{call}: {error}");
    }
}

/// `ignore_user_abort()` refuses what php's `?bool` parameter throws `TypeError` for.
#[test]
fn test_ignore_user_abort_argument_type_error() {
    let error = check_source_strict("<?php ignore_user_abort([]);").expect_err("php throws TypeError");
    assert!(error.contains("ignore_user_abort"), "{error}");
}
