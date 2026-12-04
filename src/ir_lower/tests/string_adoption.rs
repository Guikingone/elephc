//! Covers the adoption of `mixed`-to-`string` argument conversions by their call-operand owner.
//!
//! - x86_64 hands the converted block to the owner (`__rt_str_adopt`) instead of persisting a
//!   second copy; the other targets keep the duplicate.

/// Lowers one source for `target` and returns its user assembly.
fn asm_for(source: &str, target: &str) -> String {
    let module = super::lower_source_at_for_target(
        source,
        std::path::Path::new("main.php"),
        std::path::Path::new("."),
        crate::codegen::platform::Target::parse(target).unwrap(),
    );
    crate::codegen::generate_user_asm_from_ir(&module, false, false)
        .unwrap_or_else(|error| panic!("{target}: {error:?}"))
}

/// `takeStr($cells[1])` adopts the converted string on x86_64 only.
#[test]
fn mixed_string_argument_is_adopted_on_x86_64_only() {
    let source = r#"<?php
function takeStr(string $s): int { return strlen($s); }
function f(array $cells): int { $n = 0; for ($i = 0; $i < 3; $i++) { $n += takeStr($cells[1]); } return $n; }
echo f([1, 'abc']), "\n";
"#;
    assert!(asm_for(source, "linux-x86_64").contains("call __rt_str_adopt"));
    assert!(!asm_for(source, "linux-aarch64").contains("__rt_str_adopt"));
}
