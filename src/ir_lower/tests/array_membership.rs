//! Purpose:
//! Pins declared-array and callable membership lowering across every supported target.
//!
//! Called from:
//! - `crate::ir_lower::tests` through the Rust test harness.
//!
//! Key details:
//! - Dynamic haystacks require a checked runtime traversal, never a raw array reinterpretation.

/// Mixed needles, boxed arrays, floating needles and opaque callables all select a checked scan.
#[test]
fn boxed_array_membership_lowers_on_every_target() {
    let source = r#"<?php
function memberOnTarget(mixed $needle, array $items, bool $strict): bool {
    return in_array($needle, $items, $strict);
}
function floatMemberOnTarget(float $needle, array $items): bool {
    return in_array($needle, $items, true);
}
function stringMemberOnTarget(string $needle, array $items): bool {
    return in_array($needle, $items, true);
}
function opaqueMemberOnTarget(callable $probe, array $items): bool {
    return $probe(1, $items, true);
}
echo memberOnTarget($argc, ['one' => 1], $argc > 0),
    floatMemberOnTarget(1.0, [1.0]), stringMemberOnTarget('one', ['one']),
    opaqueMemberOnTarget(in_array(...), [1]);
"#;
    for target in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
        let module = super::lower_source_at_for_target(
            source, std::path::Path::new("main.php"), std::path::Path::new("."),
            crate::codegen::platform::Target::parse(target).unwrap(),
        );
        let asm = crate::codegen::generate_user_asm_from_ir(&module, false, false).unwrap();
        assert!(asm.contains("__rt_in_array_boxed"), "{target}");
        assert!(asm.contains("in_array(): Argument #2 ($haystack) must be of type array"), "{target}");
    }
}

/// A strict scan of a literal scalar list is comparisons: no array is allocated per call.
#[test]
fn literal_strict_membership_builds_no_array() {
    let source = r#"<?php
function isContentKey(string $key): bool {
    return in_array($key, ['CONTENT_TYPE', 'CONTENT_LENGTH', 'CONTENT_MD5'], true);
}
echo isContentKey($argv[0]);
"#;
    let module = super::lower_source(source);
    let function = module.functions.iter().find(|f| f.name == "iscontentkey" || f.name == "isContentKey").expect("function");
    let ops: Vec<_> = function.instructions.iter().map(|inst| inst.op).collect();
    assert!(!ops.contains(&crate::ir::Op::ArrayNew), "{ops:?}");
    assert!(!ops.contains(&crate::ir::Op::RuntimeCall), "{ops:?}");
    assert_eq!(ops.iter().filter(|op| **op == crate::ir::Op::StrictEq).count(), 3, "{ops:?}");
}

/// A boxed value compared with a string boxes no temporary partner, on every target.
#[test]
fn boxed_value_strict_string_comparison_allocates_no_box_on_every_target() {
    let source = r#"<?php
function isHost(mixed $key): bool {
    return $key === 'HTTP_HOST' || 'CONTENT_TYPE' !== $key;
}
echo isHost($argv[0]);
"#;
    for target in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
        let module = super::lower_source_at_for_target(
            source, std::path::Path::new("main.php"), std::path::Path::new("."),
            crate::codegen::platform::Target::parse(target).unwrap(),
        );
        let asm = crate::codegen::generate_user_asm_from_ir(&module, false, false).unwrap();
        // Only the body of `isHost`: the injected PHP functions keep their own comparisons.
        let body = asm.split_once("fn_isHost:").expect(target).1;
        let body = body.split_once("fn_isHost_epilogue").expect(target).0;
        assert_eq!(body.matches("__rt_str_eq").count(), 2, "{target}\n{body}");
        assert_eq!(body.matches("__rt_mixed_unbox_lenient").count(), 2, "{target}\n{body}");
        assert!(!body.contains("__rt_mixed_strict_eq"), "{target}\n{body}");
    }
}
