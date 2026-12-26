//! Purpose:
//! Runs whole PHP programs whose expected output was recorded from php 8.5, for behaviour that
//! the Symfony Demo relies on: lazy objects, closures, container probes, dates, exception traces.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - `tests/fixtures/php_parity/NAME.php` is the program and `NAME.out` what php prints for it;
//!   record a changed program again with `php NAME.php > NAME.out`.

use super::*;

/// Compiles and runs one fixture and compares its stdout with the output php gave.
fn assert_php_parity(source: &str, expected: &str) {
    assert_eq!(compile_and_run(source), expected);
}

/// An argument `TypeError` is located at the parameter and lists the callee frame, for direct and dynamic calls.
#[test]
fn test_php_parity_argument_type_error_location() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/argument_type_error_location.php"),
        include_str!("../../fixtures/php_parity/argument_type_error_location.out"),
    );
}

/// `isset`, `empty`, `??`, write and `unset` through `mixed` and `object` receivers.
#[test]
fn test_php_parity_array_access_probe_array_object() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/array_access_probe_array_object.php"),
        include_str!("../../fixtures/php_parity/array_access_probe_array_object.out"),
    );
}

/// `isset()` on an `ArrayObject` held by an `object` property.
#[test]
fn test_php_parity_array_access_probe_object_property() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/array_access_probe_object_property.php"),
        include_str!("../../fixtures/php_parity/array_access_probe_object_property.out"),
    );
}

/// The probe calls `offsetExists` then `offsetGet` exactly as php does.
#[test]
fn test_php_parity_array_access_probe_userland() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/array_access_probe_userland.php"),
        include_str!("../../fixtures/php_parity/array_access_probe_userland.out"),
    );
}

/// Attributes written on closures reach `ReflectionFunction::getAttributes()`, also through arrays.
#[test]
fn test_php_parity_closure_attributes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/closure_attributes.php"),
        include_str!("../../fixtures/php_parity/closure_attributes.out"),
    );
}

/// Probes of SPL lists, storages, weak maps, arrays, strings and scalars held as `mixed`.
#[test]
fn test_php_parity_container_probes_spl() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/container_probes_spl.php"),
        include_str!("../../fixtures/php_parity/container_probes_spl.out"),
    );
}

/// Dates show their state in dumps and casts, but reflection lists no such property.
#[test]
fn test_php_parity_date_internal_properties() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/date_internal_properties.php"),
        include_str!("../../fixtures/php_parity/date_internal_properties.out"),
    );
}

/// The include frame of a trace has php's keys in php's order, and names its path only when a
/// function called from the included file is above it.
#[test]
fn test_php_parity_include_frame_key_order() {
    let out = compile_and_run_files(
        &[
            ("main.php", include_str!("../../fixtures/php_parity/include_frame_key_order.php")),
            ("thrower.php", "<?php throw new Exception(\"q\");"),
            ("nested_thrower.php", "<?php function raise(): void { throw new Exception(\"q\"); } raise();"),
        ],
        "main.php",
    );
    assert_eq!(out, include_str!("../../fixtures/php_parity/include_frame_key_order.out"));
}

/// A throwing initializer releases the access temporaries and leaves the object lazy, on read, write, clone and JSON.
#[test]
fn test_php_parity_lazy_ghost_failed_initializer() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/lazy_ghost_failed_initializer.php"),
        include_str!("../../fixtures/php_parity/lazy_ghost_failed_initializer.out"),
    );
}

/// Increment and reference binding initialize first; the array cast does not.
#[test]
fn test_php_parity_lazy_ghost_property_updates() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/lazy_ghost_property_updates.php"),
        include_str!("../../fixtures/php_parity/lazy_ghost_property_updates.out"),
    );
}

/// Operations that must not initialize a lazy ghost, then the first property read that does.
#[test]
fn test_php_parity_lazy_ghost_untouched_operations() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/lazy_ghost_untouched_operations.php"),
        include_str!("../../fixtures/php_parity/lazy_ghost_untouched_operations.out"),
    );
}

/// First-class method callables report their method, class and receiver.
#[test]
fn test_php_parity_method_closure_reflection() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/method_closure_reflection.php"),
        include_str!("../../fixtures/php_parity/method_closure_reflection.out"),
    );
}

/// A PDO exception names the user's line and none of the frames elephc's own PDO adds.
#[test]
fn test_php_parity_pdo_exception_frames() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/pdo_exception_frames.php"),
        include_str!("../../fixtures/php_parity/pdo_exception_frames.out"),
    );
}

/// Real memory usage grows by 2 MiB chunks, as the Zend allocator reports it.
#[test]
fn test_php_parity_real_memory_usage() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/real_memory_usage.php"),
        include_str!("../../fixtures/php_parity/real_memory_usage.out"),
    );
}

/// An exception thrown from a boxed local is released once it is caught and dropped.
#[test]
fn test_php_parity_rethrown_local_exception() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/rethrown_local_exception.php"),
        include_str!("../../fixtures/php_parity/rethrown_local_exception.out"),
    );
}

/// References to declared properties, and every dump of an object whose properties were unset.
#[test]
fn test_php_parity_unset_declared_properties() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/unset_declared_properties.php"),
        include_str!("../../fixtures/php_parity/unset_declared_properties.out"),
    );
}

/// Enum cases serialize by name in every container and come back as the case itself.
#[test]
fn test_php_parity_serialize_enum_cases() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/serialize_enum_cases.php"),
        include_str!("../../fixtures/php_parity/serialize_enum_cases.out"),
    );
}

/// An element bound by reference is written once, then as `R:<n>;`.
#[test]
fn test_php_parity_serialize_references() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/serialize_references.php"),
        include_str!("../../fixtures/php_parity/serialize_references.out"),
    );
}

/// The form profiler's data tree, whose nodes share their children by reference.
#[test]
fn test_php_parity_serialize_form_tree_references() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/serialize_form_tree_references.php"),
        include_str!("../../fixtures/php_parity/serialize_form_tree_references.out"),
    );
}

/// Malformed and unknown `E:` records warn and report the offsets php reports.
#[test]
fn test_php_parity_unserialize_enum_cases() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/unserialize_enum_cases.php"),
        include_str!("../../fixtures/php_parity/unserialize_enum_cases.out"),
    );
}

/// A lazy object's initializer is called by the access itself, or by the reflection method.
#[test]
fn test_php_parity_lazy_initializer_frames() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/lazy_initializer_frames.php"),
        include_str!("../../fixtures/php_parity/lazy_initializer_frames.out"),
    );
}

/// Argument and return errors of dynamic calls keep the callee's frame, file and line.
#[test]
fn test_php_parity_dynamic_call_error_frames() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/dynamic_call_error_frames.php"),
        include_str!("../../fixtures/php_parity/dynamic_call_error_frames.out"),
    );
}

/// A proxy runs its factory once, at the first access, and shares state with the real instance.
#[test]
fn test_php_parity_lazy_proxy_lifecycle() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/lazy_proxy_lifecycle.php"),
        include_str!("../../fixtures/php_parity/lazy_proxy_lifecycle.out"),
    );
}

/// Clones, dumps, references, magic methods and resets of a proxy reach its real instance.
#[test]
fn test_php_parity_lazy_proxy_redirected_access() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/lazy_proxy_redirected_access.php"),
        include_str!("../../fixtures/php_parity/lazy_proxy_redirected_access.out"),
    );
}

/// Only the real instance is destructed, once, whatever the program did through the proxy; a
/// warning after the factory still names the line of the access.
#[test]
fn test_php_parity_lazy_proxy_destructors() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/lazy_proxy_destructors.php"),
        include_str!("../../fixtures/php_parity/lazy_proxy_destructors.out"),
    );
}

/// A name the class does not declare goes to the magic method before any initialization.
#[test]
fn test_php_parity_lazy_magic_method_before_initializer() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/lazy_magic_method_before_initializer.php"),
        include_str!("../../fixtures/php_parity/lazy_magic_method_before_initializer.out"),
    );
}

/// Writes, `unset`, by-reference walks and calls work on a receiver typed only `object`.
#[test]
fn test_php_parity_object_receiver_property_updates() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/object_receiver_property_updates.php"),
        include_str!("../../fixtures/php_parity/object_receiver_property_updates.out"),
    );
}

/// `var_dump` spells the declared type of an uninitialized property as php does.
#[test]
fn test_php_parity_uninitialized_property_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/uninitialized_property_types.php"),
        include_str!("../../fixtures/php_parity/uninitialized_property_types.out"),
    );
}
