//! Purpose:
//! Verifies that appends follow the final boxed representation of reference-capable locals.
//!
//! Called from:
//! - The AST-to-EIR unit test module.
//!
//! Key details:
//! - Boxed append borrows directly; native layouts transfer the unboxed lease on storeback.

use std::path::Path;

use crate::codegen::platform::Target;

const VIEW_TARGETS: [&str; 5] =
    ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"];

/// Lowers one reference-view fixture for a target and returns its module with the user assembly.
fn lower_view_fixture(source: &str, target: &str) -> (crate::ir::Module, String) {
    let module = super::lower_source_at_for_target(
        source, Path::new("main.php"), Path::new("."), Target::parse(target).unwrap(),
    );
    let assembly = crate::codegen::generate_user_asm_from_ir(&module, false, false).unwrap();
    (module, assembly)
}

/// Returns one lowered function of a fixture by name.
fn view_function<'a>(module: &'a crate::ir::Module, name: &str) -> &'a crate::ir::Function {
    module.functions.iter().find(|function| function.name == name)
        .unwrap_or_else(|| panic!("missing fixture function {name}"))
}

/// Returns the storage representation of a named PHP local.
fn local_repr(function: &crate::ir::Function, name: &str) -> crate::types::PhpType {
    function.locals.iter().find(|local| local.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("missing local {name}"))
        .php_type.codegen_repr()
}

/// Returns the instruction that defines the first operand of the first `consumer` instruction.
fn operand_definition(
    function: &crate::ir::Function,
    consumer: crate::ir::Op,
) -> (&crate::ir::Instruction, crate::ir::Ownership, crate::types::PhpType) {
    let instruction = function.instructions.iter().find(|instruction| instruction.op == consumer)
        .unwrap_or_else(|| panic!("missing {consumer:?}"));
    let value = function.value(instruction.operands[0]).expect("consumer operand");
    let crate::ir::ValueDef::Instruction { inst, .. } = value.def else {
        panic!("{consumer:?} operand must come from an instruction");
    };
    (function.instruction(inst).expect("operand definition"), value.ownership,
        value.php_type.codegen_repr())
}

/// Returns the assembly of one compiled fixture function.
fn function_assembly<'a>(assembly: &'a str, name: &str) -> &'a str {
    assembly.split_once(&format!("@fn name={name} ")).unwrap().1
        .split_once(&format!("@endfn name={name}")).unwrap().0
}

/// Asserts that the boxed write-back in `function` retires the replaced cell value exactly once,
/// and only when the new box is a different one.
pub(super) fn assert_write_back_releases_old_value_once(
    assembly: &str, function: &str, target: &str,
) {
    let body = function_assembly(assembly, function);
    let store = body.split_once("op=store_ref_cell")
        .unwrap_or_else(|| panic!("{target}: {function} has no write-back")).1;
    // The branch over the release targets the label that closes it, so the label line ends it.
    let skip = store.lines()
        .find(|line| line.contains("ref_cell_store_same_pointer") && line.trim_end().ends_with(':'))
        .unwrap_or_else(|| panic!("{target}: {function} must skip releasing an unchanged box"));
    let store = store.split_once(skip).unwrap().0;
    assert_eq!(store.matches("__rt_cleanup_preserve_exception").count(), 1,
        "{target}: one release of the replaced value in {function}:\n{store}");
    assert!(store.contains("__rt_decref_mixed"),
        "{target}: the replaced value is a boxed cell in {function}:\n{store}");
}

/// Final storage normalization selects boxed or native append coherently on every target.
#[test]
fn ref_local_append_uses_final_storage_on_all_targets() {
    use crate::ir::{Immediate, Op};
    use crate::types::PhpType;
    let source = r#"<?php
function touchUnknown(&$items): void { $items[0] = 7; }
function touchArray(array &$items): void { $items[0] = 8; }
function buildUnknown(int $n): void {
    $items = [];
    for ($i = 0; $i < $n; $i++) { $items[] = $i; }
    touchUnknown($items); echo count($items);
}

function buildArray(int $n): void {
    $items = [];
    for ($i = 0; $i < $n; $i++) { $items[] = $i; }
    touchArray($items); echo count($items);
}
function buildAssoc(int $n): void {
    $items = ["keep" => 1];
    for ($i = 0; $i < $n; $i++) { $items[] = $i; }
    touchUnknown($items); echo count($items);
}
function buildMaybe(int $n, bool $run): void {
    $items = [];
    for ($i = 0; $i < $n; $i++) { $items[] = $i; }
    if ($run) { touchUnknown($items); }
    echo count($items);
}
function buildClosure(int $n): void {
    $run = function () use ($n): void {
        $items = [];
        for ($i = 0; $i < $n; $i++) { $items[] = $i; }
        if ($n < 0) { touchUnknown($items); }
        echo count($items);
    };
    $run();
}
function joinNativeAppend(int $flag): void {
    $items = ["b", "a"];
    if ($flag < 0) { touchUnknown($items); }
    $items[] = "c"; echo count($items);
}
function earlyNativeAppend(int $flag): void {
    $items = ["b", "a"];
    if ($flag < 0) { touchUnknown($items); return; }
    $items[] = "c"; echo count($items);
}

function earlyNativeKey(int $flag): void {
    $items = ["b", "a"];
    if ($flag < 0) { touchUnknown($items); return; }
    $items["k"] = 1;
    echo "key:", count($items), "\n";
}
function earlyNativeAssoc(int $flag): void {
    $items = ["keep" => 1];
    if ($flag < 0) { touchUnknown($items); return; }
    $items["k"] = 2;
    echo "assoc:", $items["keep"], "\n";
}
function earlyNativeForeach(int $flag): void {
    $items = ["b", "a"];
    if ($flag < 0) { touchUnknown($items); return; }
    foreach ($items as &$v) { $v = "z"; }
    echo "each:", $items[0], "\n";
}
function earlyNativeIndex(int $flag): void {
    $items = ["b", "a"];
    if ($flag < 0) { touchUnknown($items); return; }
    $items[0] = "z";
    echo "idx:", $items[0], "\n";
}
function earlyNativeUnset(int $flag): void {
    $items = ["keep" => 1, "drop" => 2];
    if ($flag < 0) { touchUnknown($items); return; }
    unset($items["drop"]);
    echo "unset:", count($items), "\n";
}
function earlyNativeNested(int $flag): void {
    $items = ["keep" => ["a"]];
    if ($flag < 0) { touchUnknown($items); return; }
    $items["keep"][] = "b";
    echo "nested:", count($items["keep"]), "\n";
}
function replaceAppendScalar(&$items, string $pending): string { $items = 7; return $pending; }
function appendReplaced(): void {
    $items = [1];
    try { $items[] = replaceAppendScalar($items, str_repeat("x", 400000)); } catch (Error $e) {}
}
class AppendTarget {
    public function build(int $n): void {
        $items = [];
        for ($i = 0; $i < $n; $i++) { $items[] = $i * $n; }
        $this->touch($items);
        for ($i = $n; $i < $n + 1; $i++) { $items[] = $i; }
        echo count($items);
    }
    public function touch(&$items): void { $items[0] = 9; }
}
buildUnknown($argc); buildArray($argc); buildAssoc($argc); (new AppendTarget())->build($argc);
buildMaybe($argc, $argc < 0);
buildClosure($argc);
appendReplaced();
$items = [];
for ($i = 0; $i < $argc; $i++) { $items[] = $i; }
touchUnknown($items); echo count($items);
"#;
    for target in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
        let module = super::lower_source_at_for_target(
            source, std::path::Path::new("main.php"), std::path::Path::new("."),
            crate::codegen::platform::Target::parse(target).unwrap(),
        );
        let mut boxed = 0;
        let mut native = 0;
        for function in module.functions.iter()
            .chain(module.class_methods.iter())
            .chain(module.closures.iter())
        {
            if function.name == "AppendTarget::build" {
                assert!(!function.instructions.iter().any(|inst| inst.op == Op::MixedClone),
                    "{target}: appending after reference promotion must not clone the boxed array");
                let conversion = function.instructions.iter().find(|inst| {
                    inst.op == Op::ArrayToMixed
                });
                // The flow type of each append statement lets the boxed local take the checked
                // product directly, so the array no longer needs a widening conversion at the
                // by-reference call; when one is still emitted it must release the old box first.
                if let Some(conversion) = conversion {
                let source = function.value(conversion.operands[0]).unwrap();
                let crate::ir::ValueDef::Instruction { block, index, inst } = source.def else {
                    panic!("{target}: conversion source must load the local");
                };
                let load = function.instruction(inst).unwrap();
                let Some(Immediate::LocalSlot(slot)) = load.immediate else {
                    panic!("{target}: conversion source must identify the local slot");
                };
                let conversion_index = function.value(conversion.result.unwrap()).unwrap().def;
                let crate::ir::ValueDef::Instruction { index: conversion_index, .. } = conversion_index else {
                    panic!("{target}: conversion must define a value");
                };
                assert!(function.block(block).unwrap().instructions
                    [index as usize + 1..conversion_index as usize]
                    .iter().any(|id| {
                        let inst = function.instruction(*id).unwrap();
                        inst.op == Op::ReleaseLocalSlot
                            && inst.immediate == Some(Immediate::LocalSlot(slot))
                    }), "{target}: release the old boxed array before converting its owned unbox");
                }
            }
            if function.name == "appendReplaced" {
                assert!(function.instructions.iter().any(|inst| inst.op == Op::TypePredicate),
                    "{target}: RHS replacement must retain the scalar/string parent guards");
                let error = function.blocks.iter().find(|block| {
                    block.name == "nested.write.scalar.error"
                }).expect("the runtime-shaped parent needs a scalar error block");
                let pop = error.instructions.iter().position(|id| {
                    function.instruction(*id).is_some_and(|inst| inst.op == Op::PopCallOperandOwner)
                }).expect("the rejected string result must detach its unwind pin");
                let release = error.instructions.iter().position(|id| {
                    function.instruction(*id).is_some_and(|inst| inst.op == Op::Release)
                }).expect("the rejected string result must be released");
                assert!(pop < release, "{target}: detach the unwind pin before releasing its string");
            }
            for block in &function.blocks {
                for id in &block.instructions {
                    let append = function.instruction(*id).unwrap();
                    if !matches!(append.op, Op::ArrayPush | Op::HashAppend | Op::MixedArrayAppend) { continue; }
                    let value = function.value(append.operands[0]).unwrap();
                    let crate::ir::ValueDef::Instruction { inst, .. } = value.def else { continue; };
                    let load = function.instruction(inst).unwrap();
                    let Some(Immediate::LocalSlot(slot)) = load.immediate else { continue; };
                    if function.locals[slot.as_raw() as usize].php_type.codegen_repr() != PhpType::Mixed { continue; }
                    if append.op == Op::ArrayPush {
                        assert!(matches!(value.php_type.codegen_repr(), PhpType::Array(_)),
                            "{target}: native consumers retain an indexed-array view");
                        native += 1;
                    } else {
                        assert_eq!(append.op, Op::MixedArrayAppend, "{target}: boxed append uses final storage");
                        assert_eq!(value.ownership, crate::ir::Ownership::Borrowed,
                            "{target}: direct boxed append must borrow its receiver");
                        boxed += 1;
                    }
                }
            }
        }
        // Every append over a by-reference-promoted local now goes straight into its box using
        // the flow type of the statement, so the native-view arm (an `ArrayPush` over a Mixed
        // slot) is no longer produced; php parity and a clean heap are covered end to end by
        // `test_append_over_by_ref_local_flow_matches_php`.
        assert!(boxed >= 6 && native == 0,
            "{target}: cover boxed appends in methods, functions, closures and main: {boxed}/{native}");
        crate::codegen::generate_user_asm_from_ir(&module, false, false).unwrap();
    }
}

/// A local handed to an untyped or `iterable` `&` parameter is boxed, so its `foreach` dispatches
/// on the box and splits the container inside it.
#[test]
fn ref_local_dynamic_iterable_foreach_owns_writeback_on_all_targets() {
    use crate::ir::{Op, Ownership};
    use crate::types::PhpType;

    let fixture = |parameter: &str, replacement: &str| format!(r#"<?php
function keepDynamicIterable(iterable $items): iterable {{ return $items; }}
function touchDynamicIterable({parameter} &$items): void {{ $items = {replacement}; }}
function mutateDynamicIterable(iterable $input, int $flag): void {{
    $items = keepDynamicIterable($input);
    if ($flag < 0) {{
        touchDynamicIterable($items);
        return;
    }}
    foreach ($items as &$value) {{ $value = 1; }}
    unset($value);
}}
"#);
    for name in VIEW_TARGETS {
        let (module, assembly) = lower_view_fixture(&fixture("", "123"), name);
        let function = view_function(&module, "mutateDynamicIterable");
        assert_eq!(local_repr(function, "items"), PhpType::Mixed, "{name}: boxed for the callee");
        let (load, ownership, view) = operand_definition(function, Op::IterStart);
        assert_eq!((load.op, view), (Op::LoadRefCell, PhpType::Mixed), "{name}");
        assert_eq!(ownership, Ownership::Borrowed, "{name}: the reference cell keeps the box");
        assert!(!function.instructions.iter().any(|inst| inst.op == Op::ArrayToHash),
            "{name}: iterable source must stay dynamic until backend dispatch");

        let body = function_assembly(&assembly, "mutateDynamicIterable");
        let body = body.split_once("op=iter_start").expect("iterator assembly").1;
        let label = |needle: &str| {
            let line = body.lines()
                .find(|line| line.contains(needle) && line.trim_end().ends_with(':'))
                .unwrap_or_else(|| panic!("{name}: missing {needle}"));
            body.find(line).unwrap()
        };
        let indexed = &body[label("iter_start_mixed_indexed")..label("iter_start_mixed_hash")];
        let hash = &body[label("iter_start_mixed_hash")..label("iter_start_mixed_object")];
        for branch in [indexed, hash] {
            for forbidden in ["__rt_incref", "__rt_decref_mixed", "__rt_mixed_from_value"] {
                assert!(!branch.contains(forbidden),
                    "{name}: the box keeps its owner, no {forbidden}:\n{branch}");
            }
            assert!(branch.contains("__rt_hash_to_mixed"), "{name}: {branch}");
        }
        assert_eq!(indexed.matches("__rt_decref_array").count(), 1,
            "{name}: the replaced packed array is released once:\n{indexed}");
        assert!(indexed.find("__rt_array_to_hash").unwrap()
            < indexed.find("__rt_decref_array").unwrap(), "{name}: {indexed}");
        assert!(!hash.contains("__rt_decref"), "{name}: a hash is converted in place:\n{hash}");

        // `iterable &` shares the caller's boxed cell too: the callee may swap list and object.
        let (typed, _) = lower_view_fixture(&fixture("iterable", "[]"), name);
        let function = view_function(&typed, "mutateDynamicIterable");
        assert_eq!(local_repr(function, "items"), PhpType::Mixed, "{name}: boxed for `iterable &`");
        let (load, _, view) = operand_definition(function, Op::IterStart);
        // The declared type still types the read: the loop walks the container inside the box.
        assert_eq!((load.op, view), (Op::LoadRefCell, PhpType::Iterable), "{name}");
    }
}

/// Mixed-backed nested writes clear their source slot before every consuming fetch.
#[test]
fn mixed_nested_writes_retire_source_slots_on_all_targets() {
    use crate::ir::{Immediate, LocalKind, Op, RuntimeCallTarget, ValueDef};
    use crate::types::PhpType;

    let source = r#"<?php
function mixedNestedItems(): mixed { return [10, 20, 30]; }
function branchingKey(int $condition): void {
    $items = mixedNestedItems();
    $copy = $items;
    try { $items[$condition ? "1" : "0"]["x"] = 1; }
    catch (Throwable $error) {}
}
function republishedKey(int $condition): void {
    $items = [[0], [0]];
    $items["seed"] = [0];
    $copy = $items;
    $items[($items = mixedNestedItems()) ? ($condition ? 1 : 0) : 0][0] = 1;
}
"#;
    for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
        let module = super::lower_source_at_for_target(
            source, Path::new("main.php"), Path::new("."), Target::parse(name).unwrap(),
        );
        for function_name in ["branchingKey", "republishedKey"] {
            let function = module.functions.iter()
                .find(|function| function.name == function_name)
                .unwrap_or_else(|| panic!("{name}: missing {function_name}"));
            let mut witnessed = false;
            for block in &function.blocks {
                for fetch_id in block.instructions.iter().copied() {
                    let fetch = function.instruction(fetch_id).unwrap();
                    if !matches!(fetch.immediate,
                        Some(Immediate::RuntimeCall(RuntimeCallTarget::ArrayFetchForWrite
                            | RuntimeCallTarget::ArrayFetchForWriteAlreadyDiagnosed)))
                    {
                        continue;
                    }
                    // The receiver may be a transparent `borrow` of the Mixed source load; follow
                    // those projections to the load that owns the frame slot.
                    let Some(mut receiver) = fetch.operands.first().copied() else { continue; };
                    let load = loop {
                        let Some(receiver_value) = function.value(receiver) else { break None; };
                        let ValueDef::Instruction { inst: load_id, .. } = receiver_value.def else {
                            break None;
                        };
                        let Some(inst) = function.instruction(load_id) else { break None; };
                        match inst.op {
                            Op::Borrow | Op::Acquire => {
                                let Some(next) = inst.operands.first().copied() else { break None; };
                                receiver = next;
                            }
                            Op::LoadLocal => break Some(inst),
                            _ => break None,
                        }
                    };
                    let Some(load) = load else { continue; };
                    let Some(Immediate::LocalSlot(slot)) = load.immediate else { continue; };
                    let local = &function.locals[slot.as_raw() as usize];
                    // Compiler temporaries have their own cleanup schedule; this regression is
                    // about the PHP source slot the nested write consumes.
                    if local.kind != LocalKind::PhpLocal
                        || !matches!(local.php_type.codegen_repr(),
                            PhpType::Mixed | PhpType::Union(_))
                    {
                        continue;
                    }
                    // The retirement may sit in a predecessor block (a ternary arm republishes
                    // the receiver before the nested store block), so compare emission order.
                    let fetch_position = fetch_id.as_raw() as usize;
                    assert!(function.instructions[..fetch_position].iter().any(|inst| {
                        inst.op == Op::ReleaseLocalSlot
                            && inst.immediate == Some(Immediate::LocalSlot(slot))
                    }), "{name}: {function_name} must clear the Mixed source slot before fetch");
                    witnessed = true;
                }
            }
            assert!(witnessed, "{name}: {function_name} must cover a Mixed-backed concrete fetch");
        }
        crate::codegen::generate_user_asm_from_ir(&module, false, false).unwrap();
    }
}

/// A string handed to an untyped `&` parameter is boxed and read as a borrowed box; with a
/// never-widened `string &` parameter the local keeps its native string.
#[test]
fn ref_local_mixed_string_reads_borrow_on_all_targets() {
    use crate::ir::{Op, Ownership};
    use crate::types::PhpType;

    let fixture = |parameter: &str, replacement: &str| format!(r#"<?php
function replace_ref_string({parameter} &$value): void {{ $value = {replacement}; }}
function read_unpromoted_ref_string(int $flag): void {{
    $text = str_repeat("Z", 64);
    if ($flag < 0) {{ replace_ref_string($text); return; }}
    echo $text;
}}
"#);
    for name in VIEW_TARGETS {
        let (module, assembly) = lower_view_fixture(&fixture("", "123"), name);
        let function = view_function(&module, "read_unpromoted_ref_string");
        assert_eq!(local_repr(function, "text"), PhpType::Mixed, "{name}: boxed for the callee");
        let (load, ownership, view) = operand_definition(function, Op::EchoValue);
        assert_eq!((load.op, view), (Op::LoadRefCell, PhpType::Mixed), "{name}");
        assert_eq!(ownership, Ownership::Borrowed, "{name}: the read borrows the box");
        let body = function_assembly(&assembly, "read_unpromoted_ref_string");
        let read = body.split_once("op=echo_value").unwrap().0
            .rsplit_once("op=load_ref_cell").unwrap().1;
        for forbidden in ["__rt_incref", "__rt_mixed_cast_string", "__rt_str_persist"] {
            assert!(!read.contains(forbidden), "{name}: a borrowed read, no {forbidden}: {read}");
        }
        assert_write_back_releases_old_value_once(&assembly, "replace_ref_string", name);

        let (typed, _) = lower_view_fixture(&fixture("string", "\"q\""), name);
        let function = view_function(&typed, "read_unpromoted_ref_string");
        assert_eq!(local_repr(function, "text"), PhpType::Str, "{name}: native local");
        let (load, _, view) = operand_definition(function, Op::EchoValue);
        assert_eq!((load.op, view), (Op::LoadLocal, PhpType::Str), "{name}");
    }
}

/// An object handed to an untyped `&` parameter is boxed and read as a borrowed box; with a
/// never-widened class `&` parameter the surviving branch unboxes a borrowed native view.
#[test]
fn ref_local_mixed_object_reads_unbox_on_all_targets() {
    use crate::ir::{Op, Ownership};
    use crate::types::PhpType;

    let fixture = |parameter: &str| format!(r#"<?php
class ReferenceViewObject {{ public string $name = 'value'; }}
function replace_ref_object({parameter} &$value): void {{ $value = new ReferenceViewObject(); }}
function read_unpromoted_ref_object(int $flag): void {{
    $value = new ReferenceViewObject();
    if ($flag < 0) {{ replace_ref_object($value); return; }}
    echo $value->name;
}}
"#);
    for name in VIEW_TARGETS {
        for (parameter, expected) in [
            ("", PhpType::Mixed),
            ("ReferenceViewObject", PhpType::Object("ReferenceViewObject".into())),
        ] {
            let (module, assembly) = lower_view_fixture(&fixture(parameter), name);
            let function = view_function(&module, "read_unpromoted_ref_object");
            assert_eq!(local_repr(function, "value"), PhpType::Mixed, "{name}: shared boxed cell");
            let (load, ownership, view) = operand_definition(function, Op::PropGet);
            assert_eq!((load.op, view), (Op::LoadRefCell, expected.clone()), "{name}");
            assert_eq!(ownership, Ownership::Borrowed, "{name}: the read borrows");
            let body = function_assembly(&assembly, "read_unpromoted_ref_object");
            let read = body.split_once("op=prop_get").unwrap().0
                .rsplit_once("op=load_ref_cell").unwrap().1;
            assert!(!read.contains("__rt_incref"), "{name}: {read}");
            assert_eq!(read.contains("__rt_mixed_unbox"), expected != PhpType::Mixed,
                "{name}: only the native view unboxes: {read}");
            if expected == PhpType::Mixed {
                assert_write_back_releases_old_value_once(&assembly, "replace_ref_object", name);
            }
        }
    }
}
