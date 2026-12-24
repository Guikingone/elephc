//! Purpose:
//! Regression tests for the storage of a by-reference parameter: a narrowing or a later store in
//! the body must not re-type the slot, whose cell belongs to the caller.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Each fixture narrows one parameter type in every usual way and then forwards the parameter to
//!   callables unknown at compile time; the expected output is php's.

use crate::support::*;

/// Runs one fixture under heap debugging and compares it with php's output.
fn check(source: &str, expected: &str) {
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "stdout={:?}\nstderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, expected, "{}", out.stderr);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

macro_rules! fixture {
    ($(#[$doc:meta])* $name:ident, $file:literal) => {
        $(#[$doc])*
        #[test]
        fn $name() {
            check(
                include_str!(concat!("by_ref_param_storage/", $file, ".php")),
                include_str!(concat!("by_ref_param_storage/", $file, ".exp")),
            );
        }
    };
}

fixture!(
    /// Verifies a narrowed `bool &$v` keeps the caller's raw cell across forwards.
    test_narrowed_by_ref_bool_parameter, "bool"
);
fixture!(
    /// Verifies a narrowed `int &$v` keeps the caller's cell across closure forwards.
    test_narrowed_by_ref_int_parameter, "int"
);
fixture!(
    /// Verifies a narrowed `float &$v` keeps the caller's cell across closure forwards.
    test_narrowed_by_ref_float_parameter, "float"
);
fixture!(
    /// Verifies a narrowed `string &$v` keeps the caller's raw cell across forwards.
    test_narrowed_by_ref_string_parameter, "string"
);
fixture!(
    /// Verifies a narrowed `array &$v` keeps the caller's cell across forwards.
    test_narrowed_by_ref_array_parameter, "array"
);
fixture!(
    /// Verifies the asset-map shape: a narrowed by-ref bool handed to a callee that collects it
    /// into `func_get_args()` once the program uses `debug_backtrace()`.
    test_narrowed_by_ref_bool_reaches_func_args, "func_args_after_narrowing"
);
fixture!(
    /// Verifies a by-ref parameter detached by `unset` can be rebound and hold any type.
    test_detached_by_ref_parameter_takes_new_storage, "detached"
);
fixture!(
    /// Verifies a by-ref object parameter forwarded to an unknown callee taking the class.
    test_by_ref_object_parameter_forwarded, "object_parameter_forwarded"
);
fixture!(
    /// Verifies a by-ref bool parameter handed to an unknown callee taking `&$x`.
    test_by_ref_parameter_to_untyped_reference_callee, "untyped_reference_callee"
);
