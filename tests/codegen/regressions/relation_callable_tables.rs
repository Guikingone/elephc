//! Purpose:
//! Regression tests for table-backed runtime relation lookups, callable scope prefixes and
//! dynamic-new property initializer thunks.
//!
//! Called from:
//! - `cargo test` through the codegen regression suite.
//!
//! Key details:
//! - Relation and callable tests compare the emitted instruction count across two class/member
//!   counts on every supported target instead of hardcoding a size.
//! - The dynamic-new test checks that thunk-initialized properties still run and keep the
//!   shared constructor helper independent of the class count, with a clean heap summary.

use crate::support::*;
use std::fs;

/// Compiles `source` with `--emit-asm` and returns the assembly text.
fn emit_asm(prefix: &str, source: &str, target: &str) -> String {
    let dir = make_cli_test_dir(prefix);
    let php_path = dir.join("main.php");
    fs::write(&php_path, source).unwrap();
    let output = elephc_cli_command(&dir)
        .arg("--target")
        .arg(target)
        .arg("--emit-asm")
        .arg(&php_path)
        .output()
        .expect("failed to run elephc CLI with --emit-asm");
    assert!(
        output.status.success(),
        "elephc --emit-asm failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let asm = fs::read_to_string(dir.join("main.s")).expect("failed to read emitted assembly");
    let _ = fs::remove_dir_all(&dir);
    asm
}

/// Counts instruction lines inside the named function's source-map block.
fn instructions_in_function(asm: &str, name: &str) -> usize {
    let Some(start) = asm.find(&format!("@fn name={name} symbol=")) else {
        return 0;
    };
    let rest = &asm[start..];
    let Some(end) = rest.find(&format!("@endfn name={name}")) else {
        return 0;
    };
    rest[..end]
        .lines()
        .filter(|line| {
            line.starts_with("    ")
                && !line.trim_start().is_empty()
                && !line.trim_start().starts_with(['.', ';', '@', '#'])
        })
        .count()
}

/// Sums instruction lines in shared `@helper` blocks that mention `symbol_fragment`.
fn helper_instructions_matching(asm: &str, symbol_fragment: &str) -> usize {
    let lines: Vec<&str> = asm.lines().collect();
    let mut total = 0;
    let mut index = 0;
    while index < lines.len() {
        if !lines[index].contains("@helper key=") {
            index += 1;
            continue;
        }
        let start = index;
        index += 1;
        while index < lines.len() && !lines[index].contains("@endhelper") {
            index += 1;
        }
        let block = &lines[start..index.min(lines.len())];
        if block.iter().any(|line| line.contains(symbol_fragment)) {
            total += block
                .iter()
                .filter(|line| {
                    line.starts_with("    ")
                        && !line.trim_start().is_empty()
                        && !line.trim_start().starts_with(['.', ';', '@', '#'])
                })
                .count();
        }
    }
    total
}

/// Builds a probe program with `classes` empty classes and runtime relation names.
fn relation_program(classes: usize) -> String {
    let mut source = String::from("<?php\n");
    for index in 0..classes {
        source.push_str(&format!("class C{index} {{}}\n"));
    }
    source.push_str(
        "function probe(mixed $x, string $name, string $target): string { \
         return (is_a($x, $name, true) ? '1' : '0') . \
         (is_subclass_of($x, $target) ? '1' : '0') . \
         (is_a($name, $target, true) ? '1' : '0'); }\n\
         $a = $argv[1] ?? 'C0'; $b = $argv[2] ?? 'C1'; \
         $c = $argc > 9 ? new C1() : 'C1'; \
         echo probe($c, $a, $b), \"\\n\";\n",
    );
    source
}

/// Runtime relation targets use the shared lookup helpers rather than an inlined class table,
/// so the probe body does not grow with the program's class count on every target.
#[test]
fn test_runtime_class_relations_do_not_inline_the_class_table() {
    for target in ["macos-aarch64", "linux-x86_64"] {
        let small = emit_asm("elephc_rel_small", &relation_program(10), target);
        let large = emit_asm("elephc_rel_large", &relation_program(100), target);
        let before = instructions_in_function(&small, "probe");
        let after = instructions_in_function(&large, "probe");
        assert!(before > 0, "{target}: found no probe body");
        assert_eq!(before, after, "{target}: probe grew with the class count");
    }
}

/// Builds a callable-normalizing probe whose lexical scope reaches `static_methods` protected
/// static methods on its parent class.
fn scope_callable_program(static_methods: usize) -> String {
    let mut source = String::from(
        "<?php\nfunction accept(callable $f) { return $f(); }\nclass Base {\n",
    );
    for index in 0..static_methods {
        source.push_str(&format!(
            "    protected static function p{index}(): int {{ return {index}; }}\n"
        ));
    }
    source.push_str(
        "}\nclass Child extends Base { \
         public static function run(mixed $cb): mixed { return accept($cb); } }\n\
         echo Child::run(fn() => 1);\n",
    );
    source
}

/// The scope-only callable prefix resolves its static cases through a table instead of one
/// compare-and-bind block per reachable protected method.
#[test]
fn test_callable_scope_prefix_does_not_unroll_static_cases() {
    for target in ["macos-aarch64", "linux-x86_64"] {
        let small = emit_asm("elephc_scope_small", &scope_callable_program(5), target);
        let large = emit_asm("elephc_scope_large", &scope_callable_program(50), target);
        let before = instructions_in_function(&small, "Child::run");
        let after = instructions_in_function(&large, "Child::run");
        assert!(before > 0, "{target}: found no Child::run body");
        assert_eq!(before, after, "{target}: Child::run grew with the static method count");
    }
}

/// Builds a dynamic-new probe over `classes` classes whose properties need initializer thunks.
fn thunk_dynamic_new_program(classes: usize) -> String {
    let mut source = String::from("<?php\n");
    for index in 0..classes {
        source.push_str(&format!(
            "class T{index} {{ private const D = 'v{index}'; public $v = self::D; \
             public function __construct(public int $n = {index}) {{}} }}\n"
        ));
    }
    source.push_str(
        "function build(string $c, array $xs) { return new $c(...$xs); }\n",
    );
    for index in 0..classes {
        source.push_str(&format!(
            "$o = build('T{index}', [{index}]); echo $o->v, ':', $o->n, \"\\n\";\n"
        ));
    }
    source
}

/// Classes whose defaults need their EIR initializer thunk ride the shared dynamic-new table and
/// still initialize every property, independent of how many such classes the program declares.
#[test]
fn test_dynamic_new_table_runs_property_initializer_thunks() {
    for target in ["macos-aarch64", "linux-x86_64"] {
        let small = emit_asm("elephc_thunk_new_small", &thunk_dynamic_new_program(5), target);
        let large = emit_asm("elephc_thunk_new_large", &thunk_dynamic_new_program(40), target);
        let before = helper_instructions_matching(&small, "_eir_shared_dyn_new_args_");
        let after = helper_instructions_matching(&large, "_eir_shared_dyn_new_args_");
        assert!(before > 0, "{target}: found no shared dynamic-new constructor helper");
        assert_eq!(before, after, "{target}: thunk-initialized classes stayed outside the table");
    }
    let source = thunk_dynamic_new_program(5);
    let out = compile_and_run_with_heap_debug(&source);
    assert!(out.success, "stdout: {}\nstderr: {}", out.stdout, out.stderr);
    assert_eq!(out.stdout, "v0:0\nv1:1\nv2:2\nv3:3\nv4:4\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// Builds a dynamic-new probe whose table-selected class hides a parent's private array default.
fn hidden_private_default_program() -> String {
    let mut source = String::from(
        "<?php\nclass ParentBox { private array $v = ['p' => 1]; \
         public function pv(): array { return $this->v; } }\n\
         class ChildBox extends ParentBox { public array $v = ['c' => 2]; \
         public function cv(): array { return $this->v; } }\n",
    );
    for index in 0..5 {
        source.push_str(&format!(
            "class H{index} {{ private array $items = [{index}]; \
             public function items(): array {{ return $this->items; }} }}\n"
        ));
    }
    source.push_str(
        "function make(string $c, array $args) { return new $c(...$args); }\n\
         $child = make('ChildBox', []); \
         echo json_encode($child->pv()), json_encode($child->cv()), \"|\";\n\
         foreach (['H0', 'H1', 'H2', 'H3', 'H4'] as $name) { \
             echo json_encode(make($name, [])->items()), \",\"; } \
         echo \"\\n\";\n",
    );
    source
}

/// A class that hides a private ancestor slot with its own declaration still runs the ancestor's
/// hidden-private default thunk through the shared dynamic-new table.
#[test]
fn test_dynamic_new_table_runs_hidden_private_property_thunks() {
    let out = compile_and_run_with_heap_debug(&hidden_private_default_program());
    assert!(out.success, "stdout: {}\nstderr: {}", out.stdout, out.stderr);
    assert_eq!(out.stdout, "{\"p\":1}{\"c\":2}|[0],[1],[2],[3],[4],\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// Builds a dynamic-new probe over `classes` classes whose constructors take a reference to an
/// object-owned property, so their layouts carry managed reference-cell slots.
fn reference_cell_dynamic_new_program(classes: usize) -> String {
    let mut source = String::from("<?php\n");
    for index in 0..classes {
        source.push_str(&format!(
            "class R{index} {{ public array $v = [{index}, {}]; \
             public function __construct(public int $n = {index}) {{ \
                 $r = &$this->v; $r[] = 9; }} \
             public function vals(): array {{ return $this->v; }} }}\n",
            index + 1
        ));
    }
    source.push_str(
        "function make_ref(string $c, array $args) { return new $c(...$args); }\n",
    );
    for index in 0..classes {
        source.push_str(&format!(
            "$o = make_ref('R{index}', [{index}]); echo $o->n, ':', json_encode($o->vals()), \"\\n\";\n"
        ));
    }
    source
}

/// Classes with object-owned reference property cells stay on the shared dynamic-new table and
/// receive initialized reference cells through the runtime helper, with a clean heap summary.
#[test]
fn test_dynamic_new_table_initializes_owned_reference_property_cells() {
    for target in ["macos-aarch64", "linux-x86_64"] {
        let small = emit_asm("elephc_ref_small", &reference_cell_dynamic_new_program(5), target);
        let large = emit_asm("elephc_ref_large", &reference_cell_dynamic_new_program(40), target);
        let before = helper_instructions_matching(&small, "_eir_shared_dyn_new_args_");
        let after = helper_instructions_matching(&large, "_eir_shared_dyn_new_args_");
        assert!(before > 0, "{target}: found no shared dynamic-new constructor helper");
        assert_eq!(
            before, after,
            "{target}: reference-cell classes stayed outside the dynamic-new table"
        );
    }
    let source = reference_cell_dynamic_new_program(5);
    let out = compile_and_run_with_heap_debug(&source);
    assert!(out.success, "stdout: {}\nstderr: {}", out.stdout, out.stderr);
    assert_eq!(
        out.stdout,
        "0:[0,1,9]\n1:[1,2,9]\n2:[2,3,9]\n3:[3,4,9]\n4:[4,5,9]\n"
    );
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
