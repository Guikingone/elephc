//! Purpose:
//! A widened by-reference scalar parameter that is stepped with `++`/`--` keeps php's overflow
//! semantics while its reads and the stepped store skip the per-call cell lookups.
//!
//! Called from:
//! - `cargo test --test codegen_tests` through Rust's test harness.
//!
//! Key details:
//! - Every expected string is `php -n` 8.5's output on the same program.
//! - The cheap paths are asserted on the emitted assembly: a parameter cell the callee retained
//!   at entry reads through `__rt_reference_cell_canonical_retained`, and an in-place step drops
//!   its extra owner without an exception-preserving release.

use crate::support::*;

const STEP_PROGRAM: &str = r#"<?php
function inc(int &$x) { $x++; }
function dec(int &$x) { --$x; }
$n = PHP_INT_MAX;
inc($n);
var_dump($n);
$m = PHP_INT_MIN;
dec($m);
var_dump($m);
$k = 5;
for ($i = 0; $i < 10; $i++) { inc($k); dec($k); inc($k); }
var_dump($k);
echo $k, "\n";
"#;

/// php: overflow promotes to float, in-range steps stay int.
#[test]
fn test_ref_param_step_keeps_overflow_semantics() {
    let out = compile_and_run(STEP_PROGRAM);
    assert_eq!(
        out,
        "float(9.223372036854776E+18)\nfloat(-9.223372036854776E+18)\nint(15)\n15\n"
    );
}

/// The retained-cell read and the in-place count drop are emitted for the stepped parameter.
#[test]
fn test_ref_param_step_uses_the_retained_cell_paths() {
    let (out, assembly) = compile_and_run_with_heap_debug_and_asm(STEP_PROGRAM);
    assert!(out.success, "{}", out.stderr);
    assert!(
        assembly.contains("__rt_reference_cell_canonical_retained"),
        "a retained parameter cell must read through the retained lookup"
    );
    assert!(
        assembly.contains("ref_cell_store_incremented"),
        "an in-place step must drop its extra owner in place"
    );
}
