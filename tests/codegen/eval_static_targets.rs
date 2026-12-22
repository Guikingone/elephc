//! Purpose:
//! Pins that a string naming `eval` is not a callable.
//!
//! Called from:
//! - The `codegen_tests_eval` integration test binary.
//!
//! Key details:
//! - The expected behaviour is `php -n`'s: an uncaught `Error` at the call.

use crate::support::compile_and_run_capture_raw;

/// `eval` is a language construct, so a string naming it is no function: php stops with an
/// uncaught `Error` at the call (`php -n`: "Call to undefined function eval()").
#[test]
fn test_string_naming_eval_is_not_callable() {
    let output = compile_and_run_capture_raw(r#"<?php
$prefix = 'ev'; $invoke = $prefix . 'al';
echo "a\n";
$invoke('return 1;');
echo "no\n";
"#);
    assert!(!output.success, "{}", output.stdout);
    assert!(
        output.stdout.starts_with("a\n") && output.stdout.contains("Call to undefined function eval()"),
        "stdout: {}\nstderr: {}", output.stdout, output.stderr,
    );
}
