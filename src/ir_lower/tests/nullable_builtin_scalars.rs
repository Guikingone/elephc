//! Purpose:
//! Pins the code size of run-time null arguments to builtins: a `mktime()` call resolves each
//! nullable field on its own instead of duplicating the call per combination.
//!
//! Called from:
//! - The AST-to-EIR unit suite.
//!
//! Key details:
//! - Five possibly-null arguments used to emit 32 calls.

use std::path::Path;

use crate::codegen::platform::Target;
use crate::ir::{Immediate, RuntimeCallTarget, RuntimeFnId};

/// Five boxed fields of `gmmktime()` leave exactly one call of it.
#[test]
fn mixed_mktime_fields_emit_one_call() {
    let module = super::lower_source_at_for_target(
        r#"<?php
function m(mixed $a, mixed $b, mixed $c, mixed $d, mixed $e) { return gmmktime(1, $a, $b, $c, $d, $e); }
echo m($argc, 2, 3, 4, 2020);
"#,
        Path::new("main.php"),
        Path::new("."),
        Target::parse("linux-x86_64").unwrap(),
    );
    let function = module
        .functions
        .iter()
        .find(|function| function.name.eq_ignore_ascii_case("m"))
        .expect("m is lowered");
    let calls = function
        .instructions
        .iter()
        .filter(|inst| {
            matches!(inst.immediate, Some(Immediate::RuntimeCall(
                RuntimeCallTarget::Function(RuntimeFnId::ElephcGmmktimeRaw | RuntimeFnId::Gmmktime)
                | RuntimeCallTarget::ProfiledFunction {
                    target: RuntimeFnId::ElephcGmmktimeRaw | RuntimeFnId::Gmmktime, ..
                }
            )))
        })
        .count();
    assert_eq!(calls, 1);
}
