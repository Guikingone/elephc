//! Purpose:
//! Verifies storage-aware scalar settype updates for boxed hash foreach bindings.
//!
//! Called from:
//! - The EIR lowering unit suite.
//!
//! Key details:
//! - All five supported targets route settype() through the by-reference prelude helper, which holds the explicit casts.

use std::path::Path;

use crate::codegen::platform::Target;
use crate::ir::{Immediate, Op, RuntimeCallTarget, RuntimeFnId};
use crate::types::PhpType;

/// Boxed foreach values use the ordinary cast/store ownership path on every target.
#[test]
fn settype_foreach_mixed_storage_emits_on_all_targets() {
    let mut source = String::from("<?php\n");
    for target in ["int", "float", "bool", "string"] {
        let next = if target == "int" { "string" } else { "int" };
        source.push_str(&format!(r#"
function convert_{target}(array<string, int> $source): void {{
    foreach ($source as $value) {{
        for ($i = 0; $i < 2; $i++) {{
            echo gettype($value);
            settype($value, '{target}');
            echo gettype($value), ':', $value;
            settype($value, '{next}');
        }}
    }}
}}
"#));
    }
    source.push_str(r#"
function convert_static(int $n): void {
    static $value = null;
    $value = $n;
    settype($value, 'float');
    echo gettype($value), $value;
}
function convert_static_mixed(): void {
    static $value = null;
    settype($value, 'float');
    echo gettype($value), $value;
    $value = 1.5;
}
"#);
    for target in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
        let module = super::lower_source_at_for_target(
            &source, Path::new("main.php"), Path::new("."), Target::parse(target).unwrap(),
        );
        for (suffix, _projection) in [
            ("int", PhpType::Int), ("float", PhpType::Float),
            ("bool", PhpType::Bool), ("string", PhpType::Str),
        ] {
            let function = module.functions.iter()
                .find(|function| function.name == format!("convert_{suffix}")).unwrap();
            assert!(!function.instructions.iter().any(|instruction| {
                instruction.immediate == Some(Immediate::RuntimeCall(
                    RuntimeCallTarget::Function(RuntimeFnId::Settype)))
            }), "{suffix} on {target}: boxed mutation must use storage-aware assignment");
            // Changed design (`crate::literal_format_split`): every `settype()` is routed to the
            // built prelude function `__elephc_settype(mixed &$var, string $type)`, whose `match`
            // spells php's casts, so the caller's variable gets boxed storage and a run-time type
            // (Nette's `getCastStrategy()`) works. Each call site is a plain by-reference call;
            // the scalar projection lives in the helper. Verified with `php -n` parity: the
            // fixture prints `integerinteger:1stringinteger:1integerinteger:2stringinteger:2`.
            let helper_calls = function.instructions.iter().filter(|instruction| {
                instruction.op == Op::Call
                    && matches!(instruction.immediate, Some(Immediate::Data(name))
                        if module.data.function_names[name.as_raw() as usize] == "__elephc_settype")
            }).count();
            assert_eq!(helper_calls, 2,
                "{suffix} on {target}: both settype() calls reach the helper with boxed storage");
        }
        let helper = module.functions.iter().find(|function| function.name == "__elephc_settype")
            .expect("the settype helper is part of the module");
        for php_type in [PhpType::Int, PhpType::Float, PhpType::Bool, PhpType::Str] {
            assert!(helper.instructions.iter().any(|instruction| {
                instruction.op == Op::Cast && instruction.result_php_type == php_type
                    && helper.value(instruction.operands[0]).unwrap().php_type == PhpType::Mixed
            }), "{php_type:?} on {target}: the helper lacks its scalar projection");
        }
        for name in ["convert_static", "convert_static_mixed"] {
            let function = module.functions.iter().find(|function| function.name == name).unwrap();
            // A function static lives in a global reference cell (`global_ref_cell` + `bind_ref_cell_ptr`),
            // so the by-reference `__elephc_settype` call and the reads go through the cell: the
            // write is a `StoreRefCell` and the reads are `LoadRefCell`, still boxed `mixed`.
            assert!(function.instructions.iter().any(|instruction|
                matches!(instruction.op, Op::StoreStaticLocal | Op::StoreRefCell)),
                "{name} on {target}: fixture must write static storage");
            assert!(function.instructions.iter().filter(|instruction|
                matches!(instruction.op, Op::LoadStaticLocal | Op::LoadRefCell))
                .all(|instruction| instruction.result_php_type == PhpType::Mixed),
                "{name} on {target}: converted static reads must retain their boxed runtime tag");
        }
        crate::codegen::generate_user_asm_from_ir(&module, false, false)
            .unwrap_or_else(|error| panic!("{target}: {error}"));
    }
}
