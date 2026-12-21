//! Purpose:
//! Heap-debug regression for `Throwable::getPrevious()` over a compiled `previous` slot.
//!
//! Called from:
//! - `cargo test` through Rust's test harness (`codegen_tests_runtime`).
//!
//! Key details:
//! - The raw-object arm of the getter used to retain the previous exception twice (an explicit
//!   incref plus the retain done by boxing), leaking the whole exception chain.

use crate::support::*;

/// Reading the previous exception of a chained throwable releases every owner it takes.
#[test]
fn test_throwable_get_previous_balances_the_boxed_previous() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
$e = new Exception("a", 0, new RuntimeException("b"));
$p = $e->getPrevious();
echo get_class($p), '|', $e->getPrevious()->getMessage(), '|';
unset($p, $e);
"#,
    );
    assert!(out.success, "stdout={:?}\nstderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, "RuntimeException|b|");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
