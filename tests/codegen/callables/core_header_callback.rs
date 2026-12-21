//! Purpose:
//! End-to-end tests for `header_register_callback()` outside `--web`: the callback fires once,
//! before the first output byte or after the final drain, and a late registration is ignored.
//!
//! Called from:
//! - `cargo test --test codegen_tests_core test_core_header_callback_`.
//!
//! Key details:
//! - Expected output was taken from `php -n` (8.5): the CLI fires the callback at the same
//!   moment php-cli sends its (empty) headers.
//! - `tests/web/header_callback.rs` covers the header edits the callback makes under `--web`.

use crate::support::*;

/// The callback fires before the first output byte, once, and a later registration replaces an
/// unfired one but is ignored after the headers went out.
#[test]
fn test_core_header_callback_fires_once_before_the_first_output() {
    let out = compile_and_run(
        r#"<?php
var_dump(header_register_callback(function () { echo "[first]"; }));
var_dump(header_register_callback(function () { echo "[second]"; }));
echo "body\n";
echo "more\n";
"#,
    );
    assert_eq!(out, "[first]bool(true)\nbool(true)\nbody\nmore\n");
}

/// A later registration replaces the earlier callback before any output.
#[test]
fn test_core_header_callback_keeps_only_the_last_registration() {
    let out = compile_and_run(
        r#"<?php
header_register_callback(function () { echo "[first]"; });
header_register_callback(function () { echo "[second]"; });
echo "z\n";
"#,
    );
    assert_eq!(out, "[second]z\n");
}

/// A script that prints nothing still fires the callback, after the final drain.
#[test]
fn test_core_header_callback_fires_at_the_end_without_output() {
    let out = compile_and_run(
        r#"<?php
header_register_callback(function () { echo "[cb]"; });
"#,
    );
    assert_eq!(out, "[cb]");
}

/// The first output a shutdown function makes is what sends the headers, so the callback
/// precedes it.
#[test]
fn test_core_header_callback_precedes_shutdown_function_output() {
    let out = compile_and_run(
        r#"<?php
register_shutdown_function(function () { echo "[shutdown]"; });
header_register_callback(function () { echo "[cb]"; });
"#,
    );
    assert_eq!(out, "[cb][shutdown]");
}

/// Output held by an output buffer does not send the headers: the callback fires when the
/// buffer is flushed, and a registration after that is ignored.
#[test]
fn test_core_header_callback_waits_for_the_buffer_flush_and_ignores_late_registration() {
    let out = compile_and_run(
        r#"<?php
ob_start();
header_register_callback(function () { echo "[cb]"; });
echo "buffered";
ob_end_flush();
echo "\n";
\header_register_callback(fn() => print("[ns]"));
HEADER_REGISTER_CALLBACK(function () { echo "[upper]"; });
echo "z\n";
"#,
    );
    assert_eq!(out, "[cb]buffered\nz\n");
}

/// A namespaced call resolves to the global builtin, and a static method callable works.
#[test]
fn test_core_header_callback_namespaced_call_and_static_method_callable() {
    let out = compile_and_run(
        r#"<?php
namespace App;
class Hook { public static function fire(): void { echo "[static]"; } }
header_register_callback([Hook::class, 'fire']);
echo "x\n";
"#,
    );
    assert_eq!(out, "[static]x\n");
}

/// The callback runs inside the output path of the first `echo`, so its own output is not
/// buffered behind the byte that triggered it and it cannot fire twice.
#[test]
fn test_core_header_callback_output_does_not_refire_itself() {
    let out = compile_and_run(
        r#"<?php
$count = 0;
header_register_callback(function () use (&$count) { $count++; echo "[cb$count]"; });
echo "a";
echo "b";
echo "|", $count, "\n";
"#,
    );
    assert_eq!(out, "[cb1]ab|1\n");
}
