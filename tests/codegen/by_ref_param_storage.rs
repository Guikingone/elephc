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
    /// Verifies a local passed by reference early and bound into an array later stays one cell.
    test_named_calls_then_array_reference, "named_calls_then_array_reference"
);
fixture!(
    /// Verifies a by-ref bool parameter handed to an unknown callee taking `&$x`.
    test_by_ref_parameter_to_untyped_reference_callee, "untyped_reference_callee"
);
fixture!(
    /// Verifies a by-ref object parameter forwarded to an unknown callee taking the class.
    test_by_ref_object_parameter_forwarded, "object_parameter_forwarded"
);
fixture!(
    /// Verifies raw by-ref calls made before an array literal element takes the local's reference.
    test_reference_promotion_after_calls_arr, "promotion_arr"
);
fixture!(
    /// Verifies raw by-ref calls made before `$r = &$s` takes the local's reference.
    test_reference_promotion_after_calls_ref, "promotion_ref"
);
fixture!(
    /// Verifies raw by-ref calls made before `$a[] = &$s` takes the local's reference.
    test_reference_promotion_after_calls_push, "promotion_push"
);
fixture!(
    /// Verifies raw by-ref calls made before a `use (&$s)` capture takes the local's reference.
    test_reference_promotion_after_calls_use, "promotion_use"
);
fixture!(
    /// Verifies raw by-ref calls made before a by-reference foreach takes the local's reference.
    test_reference_promotion_after_calls_each, "promotion_each"
);
fixture!(
    /// Verifies raw by-ref calls made before `global` takes the local's reference.
    test_reference_promotion_after_calls_glob, "promotion_glob"
);
fixture!(
    /// Verifies raw by-ref calls made before `static` takes the local's reference.
    test_reference_promotion_after_calls_stat, "promotion_stat"
);
fixture!(
    /// Verifies raw by-ref calls made before an unknown callee takes the local's reference.
    test_reference_promotion_after_calls_unk, "promotion_unk"
);
fixture!(
    /// Verifies raw by-ref calls made before an array element bound later in a loop takes the local's reference.
    test_reference_promotion_after_calls_loop, "promotion_loop"
);
fixture!(
    /// Verifies raw by-ref calls made before a main-scope array element takes the local's reference.
    test_reference_promotion_after_calls_mainarr, "promotion_mainarr"
);
fixture!(
    /// Verifies raw by-ref calls made before `$r = &$s` later in a loop takes the local's reference.
    test_reference_promotion_after_calls_lref, "promotion_lref"
);
fixture!(
    /// Verifies raw by-ref calls made before a capture later in a loop takes the local's reference.
    test_reference_promotion_after_calls_luse, "promotion_luse"
);
fixture!(
    /// Verifies a by-ref parameter detached by `unset` can be rebound and hold any type.
    test_detached_by_ref_parameter_takes_new_storage, "detached"
);
fixture!(
    /// Verifies `$o->p = &$s` after raw by-ref calls shares one cell.
    test_reference_promotion_after_calls_property, "property_bind"
);
fixture!(
    /// Verifies the property bind sitting later in a loop.
    test_reference_promotion_after_calls_property_loop, "property_bind_loop"
);
fixture!(
    /// Verifies a property bound to a by-reference list a builtin has mutated (console sections).
    test_property_bound_to_mutated_by_ref_list, "section_output_shared_list"
);
fixture!(
    /// Verifies a `?array &` parameter rebound to `$_SESSION` (native session storage).
    test_by_ref_parameter_rebound_to_session, "session_storage_rebind"
);
fixture!(
    /// Verifies reading and rewriting an untyped property `unset()` after a by-reference bind.
    test_unset_reference_property_reads_as_missing, "unset_reference_property"
);
