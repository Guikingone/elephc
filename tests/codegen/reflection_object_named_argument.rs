//! Purpose:
//! Regression test for the parameter name of `ReflectionObject::__construct`.
//!
//! Called from:
//! - `cargo test --test codegen_tests_oop reflection_object_named_argument` through Rust's test
//!   harness.
//!
//! Key details:
//! - php declares `ReflectionObject::__construct(object $object)`, so `object:` binds (the
//!   `ReflectionClass` spelling `class_name:` is an unknown named parameter in php). Expected
//!   output is php 8.5.10's.

use crate::support::*;

/// `new ReflectionObject(object: $o)` binds.
#[test]
fn test_reflection_object_constructor_names_its_parameter_object() {
    let out = compile_and_run(
        r#"<?php
class A {}
echo (new ReflectionObject(object: new A))->name, "\n";
"#,
    );
    assert_eq!(out, "A\n");
}
