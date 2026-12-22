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

/// The callback sinks answer as `php -n` does for a string naming `eval`: it is not callable, a
/// call through it raises, and `call_user_func()` reports an invalid callback.
#[test]
fn test_callback_sinks_refuse_a_string_naming_eval() {
    let output = crate::support::compile_and_run(r#"<?php
var_dump(is_callable('eval'), function_exists('eval'), is_callable('EVAL'));
$f = 'eval';
try { $f('return 1;'); } catch (Error $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
try { call_user_func('eval', 'return 1;'); } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
try { call_user_func_array('eval', ['return 1;']); } catch (Throwable $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
"#);
    assert_eq!(
        output,
        concat!(
            "bool(false)\nbool(false)\nbool(false)\n",
            "Error: Call to undefined function eval()\n",
            "TypeError: call_user_func(): Argument #1 ($callback) must be a valid callback, function \"eval\" not found or invalid function name\n",
            "TypeError: call_user_func_array(): Argument #1 ($callback) must be a valid callback, function \"eval\" not found or invalid function name\n",
        )
    );
}
