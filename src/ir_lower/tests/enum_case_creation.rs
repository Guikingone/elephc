//! Purpose:
//! Tests which enum cases a class's initialization creates and which routines the backend emits
//! for them.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - The expected order is the one PHP 8.5 shows through `spl_object_id()`; the end-to-end check
//!   is `test_php_parity_enum_case_creation`.

use std::path::Path;

use crate::codegen::platform::{Arch, Platform, Target};

const SOURCE: &str = r#"<?php
enum Pure { case A; case B; }
enum Backed: string { case X = 'x'; case Y = 'y'; }
enum Whole: int { case One = 1; case Two = 2; }
interface HasIt { const I = Pure::B; }
class Base implements HasIt { const SAME = self::OWN; const OWN = Backed::Y; public $n = 1; }
class Child extends Base { public Pure $p = Pure::A; }
class Plain { const N = 1; public $q = 2; }
new Child; new Plain;
$whole = Whole::Two; $backed = Backed::X;
echo $whole->value, $backed->value;
"#;

/// The cases follow the chain from the first ancestor down, constants before property defaults,
/// each once and through constant references; a class that names none has no entry.
#[test]
fn class_initialization_lists_the_named_cases() {
    let module = super::lower_source(SOURCE);
    let cases_of = |class: &str| {
        let id = module.class_infos[class].class_id;
        let mut cases = module.class_enum_cases.get(&id).cloned().unwrap_or_default();
        cases.sort();
        cases.into_iter().map(|(name, case)| format!("{name}::{case}")).collect::<Vec<_>>()
    };
    assert_eq!(cases_of("Base"), ["Backed::Y", "Pure::B"]);
    assert_eq!(cases_of("Child"), ["Backed::Y", "Pure::A", "Pure::B"]);
    assert!(cases_of("Plain").is_empty());
    // Only a backed enum an initializer names can have some of its cases without the others.
    assert_eq!(module.partially_created_enums.iter().collect::<Vec<_>>(), ["Backed"]);
}

/// Both architectures emit the class routine behind its flag, one materializer per case of the
/// partially created enum, and the routine that creates the cases still missing.
#[test]
fn both_architectures_emit_the_case_routines() {
    for target in [
        Target::new(Platform::MacOS, Arch::AArch64),
        Target::new(Platform::Linux, Arch::AArch64),
        Target::new(Platform::Linux, Arch::X86_64),
    ] {
        let module = super::lower_reachable_source_at_for_target(SOURCE, Path::new("main.php"), Path::new("."), target);
        let id = module.class_infos["Child"].class_id;
        let backed = module.class_infos["Backed"].class_id;
        let asm = crate::codegen::generate_user_asm_from_ir(&module, false, false).expect("codegen failed");
        for label in [
            format!("_class_enum_cases_{id}:"),
            "_enum_init_Backed_X:".to_string(),
            "_enum_init_Backed_Y:".to_string(),
            "_enum_init_all_Backed_X:".to_string(),
            "_enum_init_all_Whole_One:".to_string(),
        ] {
            assert!(asm.lines().any(|line| line.trim() == label), "{target:?} misses {label}");
        }
        assert!(asm.contains(&format!("_class_enum_cases_done_{id}")), "{target:?}: no class flag");
        assert!(asm.contains(&format!("_enum_all_cases_done_{backed}")), "{target:?}: no enum flag");
    }
}
