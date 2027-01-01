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

/// Compares one fixture's stdout with php's and requires every heap block to be released.
fn assert_php_parity_without_leaks(source: &str, expected: &str) {
    let output = compile_and_run_with_heap_debug(source);
    assert_eq!(output.stdout, expected, "{}", output.stderr);
    assert!(output.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", output.stderr);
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

/// `__get`, `__isset` and `__unset` are not entered twice for one object and name: the inner access is an ordinary one.
#[test]
fn test_php_parity_magic_recursion() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/magic_recursion.php"),
        include_str!("../../fixtures/php_parity/magic_recursion.out"),
    );
}

/// The refused inner access is judged from the scope that makes it, also in a fiber, a trait and another object.
#[test]
fn test_php_parity_magic_recursion_scopes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/magic_recursion_scopes.php"),
        include_str!("../../fixtures/php_parity/magic_recursion_scopes.out"),
    );
}

/// Names known only at run time reach the magic methods, and a runtime name can miss every declared property.
#[test]
fn test_php_parity_magic_runtime_names() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/magic_runtime_names.php"),
        include_str!("../../fixtures/php_parity/magic_runtime_names.out"),
    );
}

/// A by-reference `foreach` over a boxed value walks a plain object's visible properties, an array, or neither.
#[test]
fn test_php_parity_by_ref_walk_boxed() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/by_ref_walk_boxed.php"),
        include_str!("../../fixtures/php_parity/by_ref_walk_boxed.out"),
    );
}

/// The element of a by-reference walk is walked by reference in turn, whether it is an object or an array.
#[test]
fn test_php_parity_by_ref_walk_nested() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/by_ref_walk_nested.php"),
        include_str!("../../fixtures/php_parity/by_ref_walk_nested.out"),
    );
}

/// The nested walk compiles for several classes reaching the same loop.
#[test]
fn test_php_parity_by_ref_walk_nested_classes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/by_ref_walk_nested_classes.php"),
        include_str!("../../fixtures/php_parity/by_ref_walk_nested_classes.out"),
    );
}

/// A receiver typed `object` is walked by reference over the properties its scope sees.
#[test]
fn test_php_parity_by_ref_walk_object() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/by_ref_walk_object.php"),
        include_str!("../../fixtures/php_parity/by_ref_walk_object.out"),
    );
}

/// `ArrayObject` and `ArrayIterator` are walked over their storage; any other iterator and a generator throw php's refusals.
#[test]
fn test_php_parity_by_ref_walk_iterators() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/by_ref_walk_iterators.php"),
        include_str!("../../fixtures/php_parity/by_ref_walk_iterators.out"),
    );
}

/// Reads, `isset`, `empty`, `??` and updates of a property whose name is known only at run time.
#[test]
fn test_php_parity_runtime_name_probes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/runtime_name_probes.php"),
        include_str!("../../fixtures/php_parity/runtime_name_probes.out"),
    );
}

/// A nested write through a runtime name creates the missing property, with php's deprecation for a class without dynamic properties.
#[test]
fn test_php_parity_runtime_name_creation() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/runtime_name_creation.php"),
        include_str!("../../fixtures/php_parity/runtime_name_creation.out"),
    );
}

/// A nested write through a runtime name reaches declared, typed and nullable array properties.
#[test]
fn test_php_parity_runtime_name_nested_writes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/runtime_name_nested_writes.php"),
        include_str!("../../fixtures/php_parity/runtime_name_nested_writes.out"),
    );
}

/// An untyped receiver called with two classes keeps its writes on the second one.
#[test]
fn test_php_parity_runtime_name_two_classes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/runtime_name_two_classes.php"),
        include_str!("../../fixtures/php_parity/runtime_name_two_classes.out"),
    );
}

/// A nested write into a missing property creates it without a warning, and probes stay silent.
#[test]
fn test_php_parity_missing_property_nested_writes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/missing_property_nested_writes.php"),
        include_str!("../../fixtures/php_parity/missing_property_nested_writes.out"),
    );
}

/// `unset($o->$name[$key])` removes the element whatever holds the property, and stays silent on a
/// missing one.
#[test]
fn test_php_parity_runtime_name_element_unset() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/runtime_name_element_unset.php"),
        include_str!("../../fixtures/php_parity/runtime_name_element_unset.out"),
    );
}

/// An uninitialized property read or walk that throws releases the receiver held in a `mixed`
/// variable.
#[test]
fn test_php_parity_receiver_release_on_throw() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/receiver_release_on_throw.php"),
        include_str!("../../fixtures/php_parity/receiver_release_on_throw.out"),
    );
}

/// A typed property passed by reference converts or refuses what the callee assigns, inside the callee.
#[test]
fn test_php_parity_typed_reference_arguments() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/typed_reference_arguments.php"),
        include_str!("../../fixtures/php_parity/typed_reference_arguments.out"),
    );
}

/// References to typed properties of every declared kind judge each write like the property itself.
#[test]
fn test_php_parity_typed_reference_places() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/typed_reference_places.php"),
        include_str!("../../fixtures/php_parity/typed_reference_places.out"),
    );
}

/// A local bound to a typed property keeps the declared type of the property.
#[test]
fn test_php_parity_typed_reference_locals() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/typed_reference_locals.php"),
        include_str!("../../fixtures/php_parity/typed_reference_locals.out"),
    );
}

/// Writes through parameters, elements, closures and compound assignments reach the declared type.
#[test]
fn test_php_parity_typed_reference_writes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/typed_reference_writes.php"),
        include_str!("../../fixtures/php_parity/typed_reference_writes.out"),
    );
}

/// An array element bound to a typed property judges plain writes, in shared copies and captured arrays,
/// and a refused value leaves the array whole.
#[test]
fn test_php_parity_typed_reference_elements() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/typed_reference_elements.php"),
        include_str!("../../fixtures/php_parity/typed_reference_elements.out"),
    );
}

/// A refused value and the array being written are both released.
#[test]
fn test_php_parity_typed_reference_refusal_memory() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/typed_reference_refusal_memory.php"),
        include_str!("../../fixtures/php_parity/typed_reference_refusal_memory.out"),
    );
}

/// A `Closure` property accepts closures only, whatever the source is boxed as.
#[test]
fn test_php_parity_closure_typed_properties() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/closure_typed_properties.php"),
        include_str!("../../fixtures/php_parity/closure_typed_properties.out"),
    );
}

/// A static method override with wider or untyped parameters receives the caller's own values.
#[test]
fn test_php_parity_static_method_overrides() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/static_method_overrides.php"),
        include_str!("../../fixtures/php_parity/static_method_overrides.out"),
    );
}

/// `unset()` of an element works on a property holding a value of any type.
#[test]
fn test_php_parity_untyped_property_element_unset() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/untyped_property_element_unset.php"),
        include_str!("../../fixtures/php_parity/untyped_property_element_unset.out"),
    );
}

/// Typed static properties refuse conversions under `strict_types`, through late static binding too.
#[test]
fn test_php_parity_typed_static_strict_writes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/typed_static_strict_writes.php"),
        include_str!("../../fixtures/php_parity/typed_static_strict_writes.out"),
    );
}

/// Union-typed instance properties refuse conversions under `strict_types`.
#[test]
fn test_php_parity_typed_instance_strict_writes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/typed_instance_strict_writes.php"),
        include_str!("../../fixtures/php_parity/typed_instance_strict_writes.out"),
    );
}

/// A reference to an untyped property takes a value of any type, whatever the default was.
#[test]
fn test_php_parity_untyped_property_references() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/untyped_property_references.php"),
        include_str!("../../fixtures/php_parity/untyped_property_references.out"),
    );
}

/// A callable call checks each argument against the callee's declared type, whatever the callback form.
#[test]
fn test_php_parity_callable_argument_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/callable_argument_types.php"),
        include_str!("../../fixtures/php_parity/callable_argument_types.out"),
    );
}

/// Declared parameter types refuse and convert like php through every runtime callable call.
#[test]
fn test_php_parity_callable_declared_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/callable_declared_types.php"),
        include_str!("../../fixtures/php_parity/callable_declared_types.out"),
    );
}

/// Named and positional extras of a typed variadic are checked when a callable collects them.
#[test]
fn test_php_parity_callable_named_variadic_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/callable_named_variadic_types.php"),
        include_str!("../../fixtures/php_parity/callable_named_variadic_types.out"),
    );
}

/// Scalar parameters convert or refuse the arguments of a callable call.
#[test]
fn test_php_parity_callable_scalar_argument_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/callable_scalar_argument_types.php"),
        include_str!("../../fixtures/php_parity/callable_scalar_argument_types.out"),
    );
}

/// Elements a typed variadic collects are checked and numbered without a parameter name.
#[test]
fn test_php_parity_callable_variadic_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/callable_variadic_types.php"),
        include_str!("../../fixtures/php_parity/callable_variadic_types.out"),
    );
}

/// A closure's argument `TypeError` names its class, call type, declaration line and arguments.
#[test]
fn test_php_parity_closure_argument_errors() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/closure_argument_errors.php"),
        include_str!("../../fixtures/php_parity/closure_argument_errors.out"),
    );
}

/// `new $class(...)` reports a refused argument with the constructor frame and its arguments.
#[test]
fn test_php_parity_runtime_new_argument_traces() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/runtime_new_argument_traces.php"),
        include_str!("../../fixtures/php_parity/runtime_new_argument_traces.out"),
    );
}

/// `new $class(...)` checks constructor arguments against their declared types.
#[test]
fn test_php_parity_runtime_new_argument_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/runtime_new_argument_types.php"),
        include_str!("../../fixtures/php_parity/runtime_new_argument_types.out"),
    );
}

/// `json_encode()` of an `ArrayObject` or `ArrayIterator` encodes the wrapped storage as an object.
#[test]
fn test_php_parity_json_encode_array_object() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/json_encode_array_object.php"),
        include_str!("../../fixtures/php_parity/json_encode_array_object.out"),
    );
}

/// Untyped date operands compare by their instant with `==`, `in_array()` and nested arrays.
#[test]
fn test_php_parity_datetime_loose_equality() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/datetime_loose_equality.php"),
        include_str!("../../fixtures/php_parity/datetime_loose_equality.out"),
    );
}

/// References to a private property keep working on subclasses that hide it behind their own.
#[test]
fn test_php_parity_hidden_private_references() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/hidden_private_references.php"),
        include_str!("../../fixtures/php_parity/hidden_private_references.out"),
    );
}

/// The conversions between mutable and immutable dates keep the microseconds.
#[test]
fn test_php_parity_datetime_conversion_microseconds() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/datetime_conversion_microseconds.php"),
        include_str!("../../fixtures/php_parity/datetime_conversion_microseconds.out"),
    );
}

/// A local shared with an array element, by append, literal or key, keeps one storage for both.
#[test]
fn test_php_parity_shared_array_elements() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/shared_array_elements.php"),
        include_str!("../../fixtures/php_parity/shared_array_elements.out"),
    );
}

/// `isset()` and `unset()` in a parent's method act on its own private property, not on the
/// private one of the same name a subclass declares.
#[test]
fn test_php_parity_scoped_private_access() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/scoped_private_access.php"),
        include_str!("../../fixtures/php_parity/scoped_private_access.out"),
    );
}

/// An element write turns `null` and `false` into an array and throws on every other scalar, for
/// locals, parameters, loops, nested writes and untyped properties.
#[test]
fn test_php_parity_scalar_becomes_array() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/scalar_becomes_array.php"),
        include_str!("../../fixtures/php_parity/scalar_becomes_array.out"),
    );
}

/// Every value an unpacked source gives a typed variadic is bound to the declared element type:
/// converted, or refused by its position. A reference held by the source is read, not passed on.
#[test]
fn test_php_parity_unpacked_variadic_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/unpacked_variadic_types.php"),
        include_str!("../../fixtures/php_parity/unpacked_variadic_types.out"),
    );
}

/// Verifies that a read refused by the recursion guard of `__get()` is silent under `??`,
/// `isset()` and `empty()`, and that the mode reaches neither the method's body nor later reads.
#[test]
fn test_php_parity_magic_get_quiet_refusal() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/magic_get_quiet_refusal.php"),
        include_str!("../../fixtures/php_parity/magic_get_quiet_refusal.out"),
    );
}

/// Verifies that a stack trace lists the current value of each parameter: written, unset, or taken
/// by a loop, for the by-value containers and mixed values that the prologue copies too.
#[test]
fn test_php_parity_trace_arguments_follow_the_parameter() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/trace_arguments_follow_the_parameter.php"),
        include_str!("../../fixtures/php_parity/trace_arguments_follow_the_parameter.out"),
    );
}

/// Verifies that arithmetic, `++` and `--` over an array, an object, a closure or a resource raise
/// php's TypeError naming that type, and that a resource merged with an integer stays a resource.
#[test]
fn test_php_parity_unsupported_operands_name_their_type() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/unsupported_operands_name_their_type.php"),
        include_str!("../../fixtures/php_parity/unsupported_operands_name_their_type.out"),
    );
}

/// Verifies that an enum's `cases()`, `from()` and `tryFrom()` answer to a class or method name
/// known only at run time, to callable arrays and to first-class callable syntax.
#[test]
fn test_php_parity_enum_methods_named_at_run_time() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/enum_methods_named_at_run_time.php"),
        include_str!("../../fixtures/php_parity/enum_methods_named_at_run_time.out"),
    );
}

/// Verifies that a method's variadic keeps the string keys of an unpacked array: direct, static,
/// interface, trait, constructor, forwarded, run-time class and callable calls.
#[test]
fn test_php_parity_method_variadics_keep_unpacked_names() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/method_variadics_keep_unpacked_names.php"),
        include_str!("../../fixtures/php_parity/method_variadics_keep_unpacked_names.out"),
    );
}

/// Verifies that every argument collected by a typed variadic is bound to the declared type, with
/// php's argument number in a refusal: plain, named and unpacked arguments mixed, after regular
/// parameters, through functions, methods, closures, arrow functions and invokable objects.
#[test]
fn test_php_parity_typed_variadics_bind_each_argument() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/typed_variadics_bind_each_argument.php"),
        include_str!("../../fixtures/php_parity/typed_variadics_bind_each_argument.out"),
    );
}

/// `$name::CONST` resolves enum cases, inherited and interface constants, and refuses hidden,
/// missing and invalid ones with php's errors.
#[test]
fn test_php_parity_class_constant_of_a_runtime_named_class() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/class_constant_of_a_runtime_named_class.php"),
        include_str!("../../fixtures/php_parity/class_constant_of_a_runtime_named_class.out"),
    );
}

/// Properties bound by reference to one variable share its reference with it and each other.
#[test]
fn test_php_parity_properties_bound_to_one_variable_share_it() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/properties_bound_to_one_variable_share_it.php"),
        include_str!("../../fixtures/php_parity/properties_bound_to_one_variable_share_it.out"),
    );
}

/// `$copy[$k] = &$v` replaces the copy's element and leaves the original's reference alone.
#[test]
fn test_php_parity_reference_bound_over_an_element_reference() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/reference_bound_over_an_element_reference.php"),
        include_str!("../../fixtures/php_parity/reference_bound_over_an_element_reference.out"),
    );
}

/// Typed properties join a boxed parameter cell, a constructor's typed parameter and a variable
/// bound again on each loop turn, and every holder reads the same value.
#[test]
fn test_php_parity_typed_properties_sharing_a_boxed_reference() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/typed_properties_sharing_a_boxed_reference.php"),
        include_str!("../../fixtures/php_parity/typed_properties_sharing_a_boxed_reference.out"),
    );
}

/// `foreach (... as &$v)` over a static local, whole or one element, writes into the static.
#[test]
fn test_php_parity_by_reference_foreach_over_a_static() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/by_reference_foreach_over_a_static.php"),
        include_str!("../../fixtures/php_parity/by_reference_foreach_over_a_static.out"),
    );
}

/// Appends and destructuring into `$object->$name`, with the object, name and value read in php's order.
#[test]
fn test_php_parity_runtime_named_property_targets() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/runtime_named_property_targets.php"),
        include_str!("../../fixtures/php_parity/runtime_named_property_targets.out"),
    );
}

/// The exception handler and shutdown functions run from the engine, once the locals of the abandoned frames are destroyed.
#[test]
fn test_php_parity_engine_callbacks_run_on_an_unwound_stack() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/engine_callbacks_run_on_an_unwound_stack.php"),
        include_str!("../../fixtures/php_parity/engine_callbacks_run_on_an_unwound_stack.out"),
    );
}

/// `exit()` destroys locals, runs the shutdown functions, then destroys the script's variables backwards and the rest by handle.
#[test]
fn test_php_parity_exit_destroys_in_php_order() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/exit_destroys_in_php_order.php"),
        include_str!("../../fixtures/php_parity/exit_destroys_in_php_order.out"),
    );
}

/// `exit()` in a destructor of the final destruction ends it.
#[test]
fn test_php_parity_exit_in_a_final_destructor() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/exit_in_a_final_destructor.php"),
        include_str!("../../fixtures/php_parity/exit_in_a_final_destructor.out"),
    );
}

/// A closure names the class it was written in through any nesting, and holds its `$this` even when its body does not read it.
#[test]
fn test_php_parity_nested_closure_reflection() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/nested_closure_reflection.php"),
        include_str!("../../fixtures/php_parity/nested_closure_reflection.out"),
    );
}

/// A trace lists the value a parameter holds when it is taken, whatever type was assigned to it before or after.
#[test]
fn test_php_parity_trace_arguments_of_rebound_parameters() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/trace_arguments_of_rebound_parameters.php"),
        include_str!("../../fixtures/php_parity/trace_arguments_of_rebound_parameters.out"),
    );
}

/// `ReflectionFunction::isStatic()` tells a static closure and a static method's callable apart.
#[test]
fn test_php_parity_closure_is_static() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/closure_is_static.php"),
        include_str!("../../fixtures/php_parity/closure_is_static.out"),
    );
}

/// Every value a typed variadic collects belongs to its declared type, or the call raises the
/// `TypeError` numbered by position. A class element used to store any boxed value and crash.
#[test]
fn test_php_parity_typed_variadic_collects_checked_values() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/typed_variadic_collects_checked_values.php"),
        include_str!("../../fixtures/php_parity/typed_variadic_collects_checked_values.out"),
    );
}

/// A closure lists the variables it captured: values copied, a reference another variable still
/// shares kept as one, `$this` left out; and two closures of one line keep their own reflection.
#[test]
fn test_php_parity_closure_used_variables() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/closure_used_variables.php"),
        include_str!("../../fixtures/php_parity/closure_used_variables.out"),
    );
}

/// An enum that counts its arguments answers calls made through a variadic contract,
/// whether or not the program unpacks run-time arrays (which boxes every method collector).
#[test]
fn test_php_parity_variadic_contract_counts_arguments() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/variadic_contract_counts_arguments.php"),
        include_str!("../../fixtures/php_parity/variadic_contract_counts_arguments.out"),
    );
    assert_php_parity(
        include_str!("../../fixtures/php_parity/variadic_contract_counts_arguments_no_unpack.php"),
        include_str!("../../fixtures/php_parity/variadic_contract_counts_arguments_no_unpack.out"),
    );
}

/// A `file`, `line` or `trace` written through `ReflectionProperty` by a constructor's by-value
/// loop keeps its native type for getters, casts and arithmetic.
#[test]
fn test_php_parity_throwable_location_written_by_reflection() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/throwable_location_written_by_reflection.php"),
        include_str!("../../fixtures/php_parity/throwable_location_written_by_reflection.out"),
    );
}

/// `$code` of an exception holds any type its class or a reflection writes, as the SQLSTATE of a
/// database error.
#[test]
fn test_php_parity_exception_string_codes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/exception_string_codes.php"),
        include_str!("../../fixtures/php_parity/exception_string_codes.out"),
    );
}

/// An array cast lists the inherited exception properties where php does, whether or not the
/// class redeclares one.
#[test]
fn test_php_parity_exception_cast_property_order() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/exception_cast_property_order.php"),
        include_str!("../../fixtures/php_parity/exception_cast_property_order.out"),
    );
}

/// A builtin called through a name built at run time answers its own result type, inside a
/// namespace and through `call_user_func`.
#[test]
fn test_php_parity_builtin_result_through_a_name() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/builtin_result_through_a_name.php"),
        include_str!("../../fixtures/php_parity/builtin_result_through_a_name.out"),
    );
}

/// The same in the global namespace, for list, count and numeric results.
#[test]
fn test_php_parity_builtin_result_through_a_name_global() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/builtin_result_through_a_name_global.php"),
        include_str!("../../fixtures/php_parity/builtin_result_through_a_name_global.out"),
    );
}

/// Reflection of a generator gives the return type as written, not the generator it returns.
#[test]
fn test_php_parity_generator_declared_return_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/generator_declared_return_types.php"),
        include_str!("../../fixtures/php_parity/generator_declared_return_types.out"),
    );
}

/// Sort and map callbacks convert each element to their declared scalar type, or raise the
/// `TypeError`.
#[test]
fn test_php_parity_sort_and_map_callbacks_convert_elements() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/sort_and_map_callbacks_convert_elements.php"),
        include_str!("../../fixtures/php_parity/sort_and_map_callbacks_convert_elements.out"),
    );
}

/// An array handed to a scalar parameter raises php's `TypeError` through every callback form.
#[test]
fn test_php_parity_callback_array_given_to_scalar_parameter() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/callback_array_given_to_scalar_parameter.php"),
        include_str!("../../fixtures/php_parity/callback_array_given_to_scalar_parameter.out"),
    );
}

/// Numeric text reaches a `?int` parameter as an int, whatever the call form.
#[test]
fn test_php_parity_nullable_int_parameter_takes_numeric_text() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/nullable_int_parameter_takes_numeric_text.php"),
        include_str!("../../fixtures/php_parity/nullable_int_parameter_takes_numeric_text.out"),
    );
}

/// A variable that branches leave as different classes answers `instanceof` and dispatches by the
/// object it holds.
#[test]
fn test_php_parity_object_classes_join_after_branches() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/object_classes_join_after_branches.php"),
        include_str!("../../fixtures/php_parity/object_classes_join_after_branches.out"),
    );
}

/// The same inside methods, where the branch tails are not copied: the last branch's class used
/// to win.
#[test]
fn test_php_parity_object_classes_join_after_branches_in_methods() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/object_classes_join_after_branches_in_methods.php"),
        include_str!("../../fixtures/php_parity/object_classes_join_after_branches_in_methods.out"),
    );
}

/// `if (!$e instanceof A) … else …` leaves later `instanceof A` tests to the object: every error
/// was reported as `Fatal`.
#[test]
fn test_php_parity_throwable_class_after_negated_instanceof() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/throwable_class_after_negated_instanceof.php"),
        include_str!("../../fixtures/php_parity/throwable_class_after_negated_instanceof.out"),
    );
}

/// Chains of `instanceof` over a `Throwable` parameter pick the right branch after an earlier
/// chain.
#[test]
fn test_php_parity_throwable_classes_after_instanceof_branches() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/throwable_classes_after_instanceof_branches.php"),
        include_str!("../../fixtures/php_parity/throwable_classes_after_instanceof_branches.out"),
    );
}

/// `wordwrap()` with any break text, which restarts the line where the text already holds it.
#[test]
fn test_php_parity_wordwrap_custom_break() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/wordwrap_custom_break.php"),
        include_str!("../../fixtures/php_parity/wordwrap_custom_break.out"),
    );
}

/// A `PDOException` carries the SQLSTATE as its code and `errorInfo`, with php's members and
/// constructor.
#[test]
fn test_php_parity_pdo_exception_shape() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/pdo_exception_shape.php"),
        include_str!("../../fixtures/php_parity/pdo_exception_shape.out"),
    );
}

/// The array cast of a `PDOException` lists php's properties with their types.
#[test]
fn test_php_parity_pdo_exception_cast() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/pdo_exception_cast.php"),
        include_str!("../../fixtures/php_parity/pdo_exception_cast.out"),
    );
}

/// Directory iterators list entries in the order the directory stream gives them, unsorted.
#[test]
fn test_php_parity_directory_iterator_stream_order() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/directory_iterator_stream_order.php"),
        include_str!("../../fixtures/php_parity/directory_iterator_stream_order.out"),
    );
}

/// `count()` of a value known not to be countable raises the `TypeError` when it runs.
#[test]
fn test_php_parity_count_of_a_scalar_property() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/count_of_a_scalar_property.php"),
        include_str!("../../fixtures/php_parity/count_of_a_scalar_property.out"),
    );
}

/// `exit()` runs destructors as php does: one that throws lands in the enclosing `try`, which then
/// runs on, and the exit status stays the one `exit()` was given.
#[test]
fn test_php_parity_exit_with_throwing_destructors() {
    for (source, expected, status) in [
        (
            include_str!("../../fixtures/php_parity/exit_destructor_throw_is_caught.php"),
            include_str!("../../fixtures/php_parity/exit_destructor_throw_is_caught.out"),
            3,
        ),
        (
            include_str!("../../fixtures/php_parity/exit_unwinds_generators_and_callbacks.php"),
            include_str!("../../fixtures/php_parity/exit_unwinds_generators_and_callbacks.out"),
            6,
        ),
        (
            include_str!("../../fixtures/php_parity/exit_in_a_fiber_destructor_throws.php"),
            include_str!("../../fixtures/php_parity/exit_in_a_fiber_destructor_throws.out"),
            2,
        ),
    ] {
        let output = compile_and_run_capture(source);
        assert_eq!(output.stdout, expected);
        assert_eq!(output.status.code(), Some(status), "{expected}");
    }
}

/// A throw after `exit()` left every `try` is uncaught: a shutdown function's, a global's
/// destructor's, and one raised under an error handler. The dead `try` used to be re-entered.
#[test]
fn test_php_parity_throws_after_exit_are_uncaught() {
    const THROWER: &str = "class D { function __destruct() { echo \"d\\n\"; throw new Exception('late'); } }";
    for (setup, body) in [
        (
            "register_shutdown_function(function () { echo \"d\\n\"; throw new Exception('late'); });".to_string(),
            "exit(3);",
        ),
        (format!("{THROWER} $d = new D;"), "exit(3);"),
        (
            format!("{THROWER} $d = new D; set_error_handler(function () {{ exit(3); }});"),
            "trigger_error('x');",
        ),
    ] {
        let output = compile_and_run_capture_merged(&format!(
            "<?php\n{setup}\nfunction f() {{ try {{ {body} }} catch (Throwable $e) {{ echo 'caught'; }} echo 'after'; }}\nf(); echo 'end';\n"
        ));
        assert!(output.stdout.starts_with("d\n"), "{}", output.stdout);
        assert!(output.stdout.contains("Uncaught Exception: late"), "{}", output.stdout);
        assert!(
            !["caught\n", "after", "end"].iter().any(|word| output.stdout.contains(word)),
            "{}",
            output.stdout
        );
        assert_eq!(output.status.code(), Some(255));
    }
}

/// Element reads, writes, appends and probes through `K::$$name`. The heap must end clean.
#[test]
fn test_php_parity_runtime_named_static_elements() {
    assert_php_parity_without_leaks(
        include_str!("../../fixtures/php_parity/runtime_named_static_elements.php"),
        include_str!("../../fixtures/php_parity/runtime_named_static_elements.out"),
    );
}

/// Copies of a static written through `K::$$name` keep their own value. The heap must end clean.
#[test]
fn test_php_parity_runtime_named_static_copies() {
    assert_php_parity_without_leaks(
        include_str!("../../fixtures/php_parity/runtime_named_static_copies.php"),
        include_str!("../../fixtures/php_parity/runtime_named_static_copies.out"),
    );
}

/// `K::$$name` through `self`, `static`, traits and redeclaring descendants. The heap must end clean.
#[test]
fn test_php_parity_runtime_named_static_receivers() {
    assert_php_parity_without_leaks(
        include_str!("../../fixtures/php_parity/runtime_named_static_receivers.php"),
        include_str!("../../fixtures/php_parity/runtime_named_static_receivers.out"),
    );
}

/// `++`, `--`, compound and list targets written as `K::$$name`. The heap must end clean.
#[test]
fn test_php_parity_runtime_named_static_updates() {
    assert_php_parity_without_leaks(
        include_str!("../../fixtures/php_parity/runtime_named_static_updates.php"),
        include_str!("../../fixtures/php_parity/runtime_named_static_updates.out"),
    );
}

/// The class of `K::$$name` follows namespace and import rules. The heap must end clean.
#[test]
fn test_php_parity_runtime_named_static_in_a_namespace() {
    assert_php_parity_without_leaks(
        include_str!("../../fixtures/php_parity/runtime_named_static_in_a_namespace.php"),
        include_str!("../../fixtures/php_parity/runtime_named_static_in_a_namespace.out"),
    );
}

/// `K::$$name` over scalar, typed, null and missing statics, and static reads in literals. The heap must end clean.
#[test]
fn test_php_parity_runtime_named_static_scalars() {
    assert_php_parity_without_leaks(
        include_str!("../../fixtures/php_parity/runtime_named_static_scalars.php"),
        include_str!("../../fixtures/php_parity/runtime_named_static_scalars.out"),
    );
}

/// Nested `unset()` of a static array in a program that also uses SimpleXML. The heap must end clean.
#[test]
fn test_php_parity_static_nested_unset_with_xml() {
    assert_php_parity_without_leaks(
        include_str!("../../fixtures/php_parity/static_nested_unset_with_xml.php"),
        include_str!("../../fixtures/php_parity/static_nested_unset_with_xml.out"),
    );
}

/// Nested `unset()` of a static array with float and null keys. The heap must end clean.
#[test]
fn test_php_parity_static_nested_unset_converted_keys() {
    assert_php_parity_without_leaks(
        include_str!("../../fixtures/php_parity/static_nested_unset_converted_keys.php"),
        include_str!("../../fixtures/php_parity/static_nested_unset_converted_keys.out"),
    );
}

/// Nested `unset()` of a static array keyed by an object property. The heap must end clean.
#[test]
fn test_php_parity_static_nested_unset_property_keys() {
    assert_php_parity_without_leaks(
        include_str!("../../fixtures/php_parity/static_nested_unset_property_keys.php"),
        include_str!("../../fixtures/php_parity/static_nested_unset_property_keys.out"),
    );
}

/// A builtin whose name a string composes at run time (`"{$k}_exists"`) is found.
#[test]
fn test_php_parity_builtin_name_composed_at_run_time() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/builtin_name_composed_at_run_time.php"),
        include_str!("../../fixtures/php_parity/builtin_name_composed_at_run_time.out"),
    );
}

/// The argument `TypeError` of a callback a builtin runs has no `called in` clause.
#[test]
fn test_php_parity_callback_argument_errors_name_no_call_site() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/callback_argument_errors_name_no_call_site.php"),
        include_str!("../../fixtures/php_parity/callback_argument_errors_name_no_call_site.out"),
    );
}

/// `$o->p[] = v` on a declared scalar raises php's error, or creates the array for `false` and `null`.
#[test]
fn test_php_parity_element_write_on_a_scalar_property() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/element_write_on_a_scalar_property.php"),
        include_str!("../../fixtures/php_parity/element_write_on_a_scalar_property.out"),
    );
}

/// The same writes through a receiver only known to be an object.
#[test]
fn test_php_parity_element_write_on_a_scalar_property_of_an_object() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/element_write_on_a_scalar_property_of_an_object.php"),
        include_str!("../../fixtures/php_parity/element_write_on_a_scalar_property_of_an_object.out"),
    );
}

/// A property declared `iterable` dumps, casts, clones, compares and serializes like the value it holds.
#[test]
fn test_php_parity_iterable_property() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/iterable_property.php"),
        include_str!("../../fixtures/php_parity/iterable_property.out"),
    );
}

/// Binding a position or name the SQLite statement lacks reports SQLite's own range error.
#[test]
fn test_php_parity_pdo_sqlite_binding_out_of_range() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/pdo_sqlite_binding_out_of_range.php"),
        include_str!("../../fixtures/php_parity/pdo_sqlite_binding_out_of_range.out"),
    );
}

/// `isset()`, `empty()` and `??` stay silent for a static property no class declares.
#[test]
fn test_php_parity_undeclared_static_probes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/undeclared_static_probes.php"),
        include_str!("../../fixtures/php_parity/undeclared_static_probes.out"),
    );
}

/// An anonymous class is named after its parent or first interface, whole in values and cut in messages.
#[test]
fn test_php_parity_anonymous_class_names() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/anonymous_class_names.php"),
        include_str!("../../fixtures/php_parity/anonymous_class_names.out"),
    );
}

/// A method writes the private property of its own class, whatever a subclass redeclares under that name.
#[test]
fn test_php_parity_private_property_of_the_calling_scope() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/private_property_of_the_calling_scope.php"),
        include_str!("../../fixtures/php_parity/private_property_of_the_calling_scope.out"),
    );
}

/// An object operand of an arithmetic or bitwise operator raises php's `TypeError` when it runs.
#[test]
fn test_php_parity_object_arithmetic_operands() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/object_arithmetic_operands.php"),
        include_str!("../../fixtures/php_parity/object_arithmetic_operands.out"),
    );
}

/// Builtins called through a name held in a variable answer like their direct call.
#[test]
fn test_php_parity_builtins_called_by_name() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/builtins_called_by_name.php"),
        include_str!("../../fixtures/php_parity/builtins_called_by_name.out"),
    );
}

/// An internal function called by name with collected arguments refuses a wrong count in its own words.
#[test]
fn test_php_parity_internal_function_argument_counts() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/internal_function_argument_counts.php"),
        include_str!("../../fixtures/php_parity/internal_function_argument_counts.out"),
    );
}

/// A private property keeps its own type when a subclass-typed receiver redeclares the name.
#[test]
fn test_php_parity_private_property_redeclared_by_a_subclass() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/private_property_redeclared_by_a_subclass.php"),
        include_str!("../../fixtures/php_parity/private_property_redeclared_by_a_subclass.out"),
    );
}

/// Callables naming an anonymous class by its full name resolve through the shared lookup tables.
#[test]
fn test_php_parity_anonymous_class_callables() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/anonymous_class_callables.php"),
        include_str!("../../fixtures/php_parity/anonymous_class_callables.out"),
    );
}

/// The full name of an anonymous class is accepted wherever PHP takes a class name.
#[test]
fn test_php_parity_anonymous_class_used_by_name() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/anonymous_class_used_by_name.php"),
        include_str!("../../fixtures/php_parity/anonymous_class_used_by_name.out"),
    );
}

/// `[$object, 'method']` is callable when the method is a public static one of the object's class.
#[test]
fn test_php_parity_static_method_through_an_object_callable() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/static_method_through_an_object_callable.php"),
        include_str!("../../fixtures/php_parity/static_method_through_an_object_callable.out"),
    );
}

/// An arrow function captures the variable naming the class of a static property it reads or writes.
#[test]
fn test_php_parity_arrow_function_static_receiver() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/arrow_function_static_receiver.php"),
        include_str!("../../fixtures/php_parity/arrow_function_static_receiver.out"),
    );
}

/// `get_declared_classes()` lists an anonymous class under php's name, and one with an ancestor
/// only once its `new` ran.
#[test]
fn test_php_parity_declared_anonymous_classes() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/declared_anonymous_classes.php"),
        include_str!("../../fixtures/php_parity/declared_anonymous_classes.out"),
    );
}

/// Internal functions called by a run-time name take every parameter they declare, optional
/// flags and stream contexts included.
#[test]
fn test_php_parity_file_builtins_called_by_name() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/file_builtins_called_by_name.php"),
        include_str!("../../fixtures/php_parity/file_builtins_called_by_name.out"),
    );
}

/// An argument `TypeError` is raised on the line of the parameter that refuses it, and names a call
/// site only when the program itself made the call: not for reflection or an internal callback.
#[test]
fn test_php_parity_argument_type_error_site() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/argument_type_error_site.php"),
        include_str!("../../fixtures/php_parity/argument_type_error_site.out"),
    );
}

/// A literal callback an array function runs over literal elements converts or refuses each one like
/// any other call: the bytes of a string never reach an `int` parameter.
#[test]
fn test_php_parity_callback_argument_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/callback_argument_types.php"),
        include_str!("../../fixtures/php_parity/callback_argument_types.out"),
    );
}

/// `ReflectionFunction::invoke()` and `ReflectionMethod::invoke()` bind each argument by the target's
/// own parameter types, and the `TypeError` names no call site.
#[test]
fn test_php_parity_reflected_call_argument_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/reflected_call_argument_types.php"),
        include_str!("../../fixtures/php_parity/reflected_call_argument_types.out"),
    );
}

/// Reflection and internal callbacks bind their arguments in weak mode, whatever the file declares,
/// while the arguments themselves are evaluated in the file's own mode.
#[test]
fn test_php_parity_reflected_call_strict_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/reflected_call_strict_types.php"),
        include_str!("../../fixtures/php_parity/reflected_call_strict_types.out"),
    );
}

/// A reflected argument reaches an undeclared parameter unchanged, whatever type the direct calls
/// gave it, or the checker guessed when there is no direct call.
#[test]
fn test_php_parity_reflected_call_undeclared_parameters() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/reflected_call_undeclared_parameters.php"),
        include_str!("../../fixtures/php_parity/reflected_call_undeclared_parameters.out"),
    );
}

/// `file_put_contents()` with a value only the run decides joins an array, copies a stream and
/// refuses an object that has no string form.
#[test]
fn test_php_parity_file_put_contents_values() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/file_put_contents_values.php"),
        include_str!("../../fixtures/php_parity/file_put_contents_values.out"),
    );
}

/// `ReflectionClass::newInstance()` and `new $class()` check the constructor's declared types: a
/// value of another type converts or is refused, and never reaches the parameter as raw bits.
#[test]
fn test_php_parity_constructor_argument_types() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/constructor_argument_types.php"),
        include_str!("../../fixtures/php_parity/constructor_argument_types.out"),
    );
}

/// A Closure is an object: freeing it gives its handle back, last freed first, so the numbers
/// `spl_object_id()` and `var_dump()` show afterwards are php's.
#[test]
fn test_php_parity_closure_object_handles() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/closure_object_handles.php"),
        include_str!("../../fixtures/php_parity/closure_object_handles.out"),
    );
}

/// php creates an enum case when an initializer that names it is first evaluated, and all the
/// cases of a backed enum when an ordinary expression reads one: the numbers of the objects made
/// afterwards depend on it.
#[test]
fn test_php_parity_enum_case_creation() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/enum_case_creation.php"),
        include_str!("../../fixtures/php_parity/enum_case_creation.out"),
    );
}

/// AppendIterator reads ahead and rewinds the appended iterators in php's order, and dropping it
/// frees it: a storage view pointing back at it used to keep three objects alive for each one.
#[test]
fn test_php_parity_append_iterator() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/append_iterator.php"),
        include_str!("../../fixtures/php_parity/append_iterator.out"),
    );
}

/// A closure kept by a readonly promoted property is freed with its object: the box a readonly
/// write makes of its value used to keep it, and what it captured, for good.
#[test]
fn test_php_parity_readonly_closure_release() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/readonly_closure_release.php"),
        include_str!("../../fixtures/php_parity/readonly_closure_release.out"),
    );
}

/// The value of an include used inside an expression is freed when the expression drops it, not
/// when the script ends.
#[test]
fn test_included_object_is_released_after_the_expression() {
    let main = r#"<?php
class LL { public $a = 0; function me() { return $this; } }
function id() { return spl_object_id(new stdClass); }
echo id();
if (true === (require __DIR__.'/inc.php') || empty($argv)) echo "x"; echo id();
$z = true === (require __DIR__.'/inc.php'); echo id();
if (!(require __DIR__.'/inc.php')) echo "x"; echo id();
(require __DIR__.'/inc.php')->me(); echo id();
$kept = $argc > 0 ? (require __DIR__.'/inc.php') : null; echo id(), $kept->a;
"#;
    let out = compile_and_run_files(&[("main.php", main), ("inc.php", "<?php return new LL;")], "main.php");
    assert_eq!(out, "1111120");
}

/// A class the source names is compiled in from the start, but `get_declared_classes()` lists it
/// where the include of its file declared it, its parent after it.
#[test]
fn test_declared_classes_follow_the_order_of_their_includes() {
    let loader = r#"<?php
spl_autoload_register(function (string $c) { $f = __DIR__ . '/../src/' . str_replace('\\', '/', substr($c, 4)) . '.php'; if (is_file($f)) require $f; });
"#;
    let main = r#"<?php
require __DIR__ . '/vendor/autoload.php';
use App\E\{Post, Tag, User};
function make(int $n) { return match ($n) { 7 => new User, 8 => new Post, 9 => new Tag, default => null }; }
foreach (['Post', 'Tag', 'User'] as $f) { require_once __DIR__ . "/src/E/$f.php"; }
make(9);
echo implode(',', array_filter(get_declared_classes(), fn ($c) => str_starts_with($c, 'App\\')));
"#;
    // The command line runs the autoload pass over the whole project, which the in-process
    // helpers only approximate.
    let out = build_and_run_project("declared_class_order", &[
        ("main.php", main),
        ("composer.json", r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#),
        ("vendor/autoload.php", loader),
        ("src/E/Base.php", "<?php namespace App\\E; class Base { }"),
        ("src/E/Post.php", "<?php namespace App\\E; class Post { public $n = 1; }"),
        ("src/E/Tag.php", "<?php namespace App\\E; class Tag extends Base { public $n = 2; }"),
        ("src/E/User.php", "<?php namespace App\\E; class User { public $n = 3; }"),
    ]);
    assert_eq!(out, "App\\E\\Post,App\\E\\Tag,App\\E\\Base,App\\E\\User");
}

/// A class file reached by a computed path runs its file-scope code, once, whether the include or
/// the first use of its class comes first.
#[test]
fn test_including_a_class_file_runs_its_file_scope_code() {
    let main = r#"<?php
require __DIR__ . '/vendor/autoload.php';
use App\E\{Post, Tag};
function make(int $n) { return match ($n) { 8 => new Post, 9 => new Tag, default => null }; }
make(8);
echo 'used,';
foreach (['Post', 'Tag'] as $f) { echo $f, ':'; require_once __DIR__ . "/src/E/$f.php"; }
make(9);
echo defined('TAG_LOADED') ? 'tag' : 'none';
"#;
    let loader = r#"<?php
spl_autoload_register(function (string $c) { $f = __DIR__ . '/../src/' . str_replace('\\', '/', substr($c, 4)) . '.php'; if (is_file($f)) require_once $f; });
"#;
    let out = build_and_run_project("class_file_scope_code", &[
        ("main.php", main),
        ("composer.json", r#"{"autoload":{"psr-4":{"App\\":"src/"}}}"#),
        ("vendor/autoload.php", loader),
        ("src/E/Base.php", "<?php namespace App\\E; class Base { }"),
        ("src/E/Post.php", "<?php namespace App\\E; echo '[post]'; class Post extends Base { }"),
        ("src/E/Tag.php", "<?php namespace App\\E; if (!\\defined('TAG_LOADED')) \\define('TAG_LOADED', 1); echo '[tag]'; class Tag extends Base { }"),
    ]);
    assert_eq!(out, "[post]used,Post:Tag:[tag]tag");
}

/// A runtime that requires the entry script for its closure runs the entry's own statements again,
/// over the same variables, as php does.
#[test]
fn test_the_entry_script_required_by_its_runtime_runs_again() {
    let out = build_and_run_project("entry_runs_again", &[
        (
            "main.php",
            r#"<?php
if (!is_dir(__DIR__ . '/vendor')) { throw new LogicException('missing'); }
$_SERVER['APP_X'] ??= 'x';
$count = ($count ?? 0) + 1;
for ($i = 0; $i < 2; $i++) { echo $_SERVER['APP_X'], $count, $i, ' '; }
$log = static function (string $m) use (&$count) { $t = strtoupper($m); echo $t, $count, ' '; };
$log('top');
require_once __DIR__ . '/vendor/run.php';
return static function (array $context) use ($log) { $log('in'); return $context['E']; };
"#,
        ),
        (
            "vendor/run.php",
            r#"<?php
$_SERVER['APP_X'] = 'y';
$app = require $_SERVER['SCRIPT_FILENAME'];
echo $app(['E' => 'prod']), $count;
exit(0);
"#,
        ),
    ]);
    assert_eq!(out, "x10 x11 TOP1 y20 y21 TOP2 IN2 prod2");
}

/// Writes `files` under a fresh directory, builds its `main.php` with the command line, runs it
/// and returns what it printed.
fn build_and_run_project(name: &str, files: &[(&str, &str)]) -> String {
    let dir = make_cli_test_dir(name);
    for (path, content) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().expect("a file has a directory")).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let build = elephc_cli_command(&dir).arg("main.php").output().expect("failed to run elephc CLI");
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let run = std::process::Command::new(dir.join("main"))
        .current_dir(&dir)
        .output()
        .expect("failed to run the program");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    String::from_utf8_lossy(&run.stdout).into_owned()
}

/// `nl2br()` treats `\r\n` and `\n\r` as one break, a lone `\r` as one too, and writes `<br>` when
/// `$use_xhtml` is false, in every call form.
#[test]
fn test_php_parity_nl2br_breaks_and_flag() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/nl2br_breaks_and_flag.php"),
        include_str!("../../fixtures/php_parity/nl2br_breaks_and_flag.out"),
    );
}

/// Internal functions convert an integer, flag or length they receive as `mixed`, accept lists of
/// strings with it, and `pow()` answers an int for ints whatever the call form.
#[test]
fn test_php_parity_builtin_mixed_integers() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/builtin_mixed_integers.php"),
        include_str!("../../fixtures/php_parity/builtin_mixed_integers.out"),
    );
}

/// An error the engine raises inside an operator or an internal function reports the statement
/// that ran it, never line 0 nor a line of the compiler's own helpers.
#[test]
fn test_php_parity_engine_error_lines() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/engine_error_lines.php"),
        include_str!("../../fixtures/php_parity/engine_error_lines.out"),
    );
}

/// A trace names the internal function that ran the program's callback, under its php name and
/// with its own arguments, and gives the callback no call site.
#[test]
fn test_php_parity_internal_frames() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/internal_frames.php"),
        include_str!("../../fixtures/php_parity/internal_frames.out"),
    );
}

/// A local container another statement widens to boxed storage is given back when the function
/// returns it, and each write to it retires the box it replaces.
#[test]
fn test_php_parity_local_container_owners() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/local_container_owners.php"),
        include_str!("../../fixtures/php_parity/local_container_owners.out"),
    );
}

/// `DOMDocument::validate()`, `schemaValidate*()` and `relaxNGValidate*()` answer, list and print
/// what php does, for loaded documents and for documents the program built.
#[test]
fn test_php_parity_dom_validation() {
    if skip_without_xml_native("test_php_parity_dom_validation") { return; }
    assert_php_parity(
        include_str!("../../fixtures/php_parity/dom_validation.php"),
        include_str!("../../fixtures/php_parity/dom_validation.out"),
    );
}

/// `iterable &$x` shares the caller's variable, property or static property, reads it and writes
/// an array or an object through it, for direct and runtime-named calls.
#[test]
fn test_php_parity_iterable_reference_parameter() {
    assert_php_parity(
        include_str!("../../fixtures/php_parity/iterable_reference_parameter.php"),
        include_str!("../../fixtures/php_parity/iterable_reference_parameter.out"),
    );
}
