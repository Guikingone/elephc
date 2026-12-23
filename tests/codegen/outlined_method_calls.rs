//! Purpose:
//! Regression tests for method calls on untyped (`Mixed`/`Union`) receivers going through the
//! shared per-key helper instead of an inline class ladder at every site.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - The behaviour tests compare with the output php prints; the first also demands a clean
//!   `--heap-debug` leak summary, so a helper that changed argument or result ownership fails.
//! - The assembly tests check that many sites call ONE helper per key on both targets, that
//!   by-reference shapes stay inline, and that the environment switch restores the inline ladder.

use crate::support::*;
use std::fs;

/// Arguments of several type shapes, owned temporaries, nested calls, a by-reference method
/// called through an untyped receiver (stays inline) and a `__call` fallback, with a clean leak
/// summary.
#[test]
fn test_untyped_receiver_method_calls_share_helpers_and_stay_leak_free() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
class Box { public $v; function __construct($v) { $this->v = $v; } }
class A { public function run($a, $b) { return $a . '-' . $b . 'A'; } public function one($x) { return $x + 1; } public function arr($x) { return [$x, $x]; } public function make($x) { return new Box($x); } }
class B { public function run($a, $b) { return $a . $b . 'B'; } public function one($x) { return $x * 2; } public function arr($x) { return ['k' => $x]; } public function make($x) { return null; } }
class C { public function run($a, $b = 'dflt') { return strtoupper($a) . $b; } public function one(int $x) { return $x - 1; } public function arr($x) { return []; } public function make($x) { return new A; } }
class D extends A { public function run($a, $b) { return 'D' . parent::run($a, $b); } }
class M { public function __call($n, $a) { return "magic:$n:" . count($a); } }
class T { public function byref(&$x) { $x++; return $x; } public function run($a, $b) { return 'T'; } public function one($x) { return 't'; } }
class U { public function byref(&$x) { $x += 10; return $x; } public function run($a, $b) { return 'U'; } public function one($x) { return 'u'; } }
class V { public function byref(&$x) { $x .= 'v'; return $x; } public function run($a, $b) { return 'V'; } public function one($x) { return 'v'; } }
function run($o, $a, $b) { return $o->run($a, $b); }
function one($o, $x) { return $o->one($x); }
function arr($o, $x) { return $o->arr($x); }
function make($o, $x) { return $o->make($x); }
function byref($o, $x) { $o->byref($x); return $x; }
function chain($o, $x) { return $o->run($o->run($x, 'p'), $o->run('q', $x)); }
function main() {
$objs = [new A, new B, new C, new D];
$acc = '';
for ($i = 0; $i < 200; $i++) {
    foreach ($objs as $o) {
        $acc .= run($o, 'x' . $i, 'y' . ($i % 5)) . '|';
        $acc .= json_encode(arr($o, "v$i")) . '|';
        $r = make($o, $i);
        $acc .= (is_object($r) ? get_class($r) : var_export($r, true)) . '|';
        $acc .= var_export(one($o, $i % 2 ? "$i" : $i), true) . '|';
        $acc .= chain($o, "c$i") . '|';
    }
}
echo strlen($acc), ':', md5($acc), "\n";
echo run(new M, 1, 2), "\n";
$z = 5; echo byref(new T, $z), byref(new U, $z), byref(new V, $z), "\n";

}
main();
"#,
    );
    assert!(out.success, "program failed: {}", out.stderr);
    assert_eq!(out.stdout, "32748:912b2a728778a16c315c1e8ca02b71f2\nmagic:run:2\n6155v\n");
    assert!(
        out.stderr.contains("HEAP DEBUG: leak summary: clean"),
        "{}",
        out.stderr
    );
}

/// Exceptions thrown inside the method, a missing method, a non-object receiver and a null
/// receiver behave as php prints them, and the exception's line and trace depth are the call's.
#[test]
fn test_untyped_receiver_method_call_errors_and_exceptions_match_php() {
    let out = compile_and_run(
        r#"<?php
class Box { public $v; function __construct($v) { $this->v = $v; } }
class A { public function run($a, $b) { return $a . '-' . $b . 'A'; } public function one($x) { return $x + 1; } public function arr($x) { return [$x, $x]; } public function make($x) { return new Box($x); } public function boom($x) { throw new RuntimeException("A:$x"); } }
class B { public function run($a, $b) { return $a . $b . 'B'; } public function one($x) { return $x * 2; } public function arr($x) { return ['k' => $x]; } public function make($x) { return null; } public function boom($x) { return $x; } }
class C { public function run($a, $b = 'dflt') { return strtoupper($a) . $b; } public function one(int $x) { return $x - 1; } public function arr($x) { return []; } public function make($x) { return new A; } public function boom($x) { return $x; } }
class D extends A { public function run($a, $b) { return 'D' . parent::run($a, $b); } }
class M { public function __call($n, $a) { return "magic:$n:" . count($a); } }
class T { public function byref(&$x) { $x++; return $x; } public function run($a, $b) { return 'T'; } public function one($x) { return 't'; } }
class U { public function byref(&$x) { $x += 10; return $x; } public function run($a, $b) { return 'U'; } public function one($x) { return 'u'; } }
class V { public function byref(&$x) { $x .= 'v'; return $x; } public function run($a, $b) { return 'V'; } public function one($x) { return 'v'; } }
function run($o, $a, $b) { return $o->run($a, $b); }
function run1($o, $a) { return $o->run($a); }
function one($o, $x) { return $o->one($x); }
function arr($o, $x) { return $o->arr($x); }
function make($o, $x) { return $o->make($x); }
function boom($o, $x) { return $o->boom($x); }
function byref($o, $x) { $o->byref($x); return $x; }
function chain($o, $x) { return $o->run($o->run($x, 'p'), $o->run('q', $x)); }
$objs = [new A, new B, new C, new D];
$acc = '';
for ($i = 0; $i < 200; $i++) {
    foreach ($objs as $o) {
        $acc .= run($o, 'x' . $i, 'y' . ($i % 5)) . '|';
        $acc .= json_encode(arr($o, "v$i")) . '|';
        $r = make($o, $i);
        $acc .= (is_object($r) ? get_class($r) : var_export($r, true)) . '|';
        $acc .= var_export(one($o, $i % 2 ? "$i" : $i), true) . '|';
        $acc .= chain($o, "c$i") . '|';
        try { $acc .= boom($o, $i) . '|'; } catch (RuntimeException $e) { $acc .= $e->getMessage() . '|'; }
    }
}
echo strlen($acc), ':', md5($acc), "\n";
echo run1(new C, 'z'), "\n";
echo run(new M, 1, 2), "\n";
try { run(new stdClass, 1, 2); } catch (Error $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
try { run(null, 1, 2); } catch (Error $e) { echo get_class($e), ": ", $e->getMessage(), "\n"; }
$z = 5; echo byref(new T, $z), byref(new U, $z), byref(new V, $z), "\n";
try { boom(new A, 'x'); } catch (RuntimeException $e) { echo $e->getMessage(), ' ', $e->getLine(), ' ', count($e->getTrace()), "\n"; }
"#,
    );
    assert_eq!(out, "36308:a878339d8365b33222f1665a8735cc10\nZdflt\nmagic:run:2\nError: Call to undefined method stdClass::run()\nError: Call to a member function run() on null\n6155v\nA:x 3 2\n");
}

/// Compiles `source` with `--emit-asm` for `target`, with extra environment, and returns the
/// assembly text.
fn emit_asm_with_env(prefix: &str, source: &str, target: &str, env: &[(&str, &str)]) -> String {
    let dir = make_cli_test_dir(prefix);
    let php_path = dir.join("main.php");
    fs::write(&php_path, source).unwrap();
    let mut command = elephc_cli_command(&dir);
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command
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

/// Counts the assembly lines that define a label starting with `prefix`.
fn count_definitions(asm: &str, prefix: &str) -> usize {
    asm.lines()
        .filter(|line| line.starts_with(prefix) && line.trim_end().ends_with("_0:"))
        .count()
}

/// Counts the assembly lines that call a label starting with `prefix`.
fn count_calls(asm: &str, prefix: &str) -> usize {
    asm.lines()
        .filter(|line| {
            let line = line.trim();
            (line.starts_with("bl ") || line.starts_with("call ")) && line.contains(prefix)
        })
        .count()
}

/// Four classes declare `m`/`k`/`bump`; six sites call `m` with the same operand shapes, two call
/// `k`, and `bump` takes its argument by reference.
const MANY_SITES: &str = r#"<?php
class One { public function m($a, $b) { return $a . $b . "1"; } public function k($x) { return $x + 1; } public function bump(&$x) { $x++; } }
class Two { public function m($a, $b) { return $a . $b . "2"; } public function k($x) { return $x + 2; } public function bump(&$x) { $x += 2; } }
class Three { public function m($a, $b) { return $a . $b . "3"; } public function k($x) { return $x + 3; } public function bump(&$x) { $x += 3; } }
class Four { public function m($a, $b) { return $a . $b . "4"; } public function k($x) { return $x + 4; } public function bump(&$x) { $x += 4; } }
function m1($o, $x) { return $o->m("a", $x); }
function m2($o, $x) { return $o->m("b", $x); }
function m3($o, $x) { return $o->m("c", $x); }
function m4($o, $x) { return $o->m("d", $x); }
function m5($o, $x) { return $o->m("e", $x); }
function m6($o, $x) { return $o->m("f", $x); }
function k1($o) { return $o->k(1); }
function k2($o) { return $o->k(2); }
function bump($o, $x) { $o->bump($x); return $x; }
foreach ([new One, new Two, new Three, new Four] as $o) {
    echo m1($o, 1), m2($o, 2), m3($o, 3), m4($o, 4), m5($o, 5), m6($o, 6), k1($o), k2($o), bump($o, 10), "\n";
}
"#;

/// Every site with the same key calls the one helper, on both targets.
#[test]
fn test_untyped_receiver_method_call_sites_share_one_helper_per_key() {
    for target in ["macos-aarch64", "linux-x86_64"] {
        let asm = emit_asm_with_env("elephc_method_call_shared", MANY_SITES, target, &[]);
        let prefix = "_eir_shared_mixed_method_call_";
        let defs = count_definitions(&asm, prefix);
        let calls = count_calls(&asm, prefix);
        // `m` (string, mixed) and `k` (int): two keys, whatever the number of sites. The built-in
        // `IteratorIterator::__construct` site the open world adds is not compiled: the closed
        // world keeps only the built-in classes the program reaches.
        assert_eq!(defs, 2, "{target}: expected one helper per key, found {defs}");
        assert_eq!(calls, 8, "{target}: expected every `m`/`k` site to call a helper, found {calls}");
    }
}

/// Three `ArrayAccess`/`Countable` classes answered through `int`, `bool` and `float` results:
/// `isset($a[$k])` dispatching `offsetExists()`, `$a->count()`, `$a->ratio()`.
const SCALAR_SITES: &str = r#"<?php
class Bag implements ArrayAccess, Countable {
    public function __construct(private array $d = []) {}
    public function offsetExists(mixed $k): bool { return isset($this->d[$k]); }
    public function offsetGet(mixed $k): mixed { return $this->d[$k] ?? null; }
    public function offsetSet(mixed $k, mixed $v): void { $this->d[$k] = $v; }
    public function offsetUnset(mixed $k): void { unset($this->d[$k]); }
    public function count(): int { return count($this->d); }
    public function ratio(): float { return count($this->d) / 4; }
}
class Box implements ArrayAccess, Countable {
    public function offsetExists(mixed $k): bool { return $k === 'box'; }
    public function offsetGet(mixed $k): mixed { return 'B'; }
    public function offsetSet(mixed $k, mixed $v): void {}
    public function offsetUnset(mixed $k): void {}
    public function count(): int { return 7; }
    public function ratio(): float { return 0.5; }
}
class Tri { public function count(): int { return 3; } public function ratio(): float { return 1.5; } public function offsetExists($k): bool { return false; } }
function has(mixed $a, string $k): bool { return isset($a[$k]); }
function cnt(mixed $a): int { return $a->count(); }
function cnt2(mixed $a): int { return $a->count(); }
function rt(mixed $a): float { return $a->ratio(); }
function same(mixed $a, string $k): string { return var_export($a->offsetExists($k), true); }
$items = $argc > 5 ? [] : [new Bag(['x' => 1, 'y' => null]), new Box(), new Tri()];
foreach ($items as $i) {
    if (!($i instanceof Tri)) { echo var_export(has($i, 'x'), true), var_export(has($i, 'y'), true), var_export(has($i, 'box'), true), ' '; }
    echo same($i, 'box'), ' ', cnt($i), ' ', cnt2($i), ' ', rt($i), "\n";
}
parse_str("a[b][c]=1&a[b][d]=2&x=3&a[]=4", $out);
echo json_encode($out), "\n";
"#;

/// A call whose result is a plain `int`, `bool` or `float` goes through the shared helper too.
/// The `parse_str()` prelude asks `offsetExists()` of an untyped container and gets a `bool`:
/// that site kept its whole `ArrayAccess` class ladder (892 such sites, part of the 5 MB of inline
/// method ladders in the compiled Symfony console). The answers match php with a clean heap.
#[test]
fn test_untyped_receiver_scalar_result_calls_share_helpers() {
    for target in ["macos-aarch64", "linux-x86_64"] {
        let asm = emit_asm_with_env("elephc_method_call_scalar", SCALAR_SITES, target, &[]);
        assert!(
            !asm.lines().any(|line| line.contains("_parse_str_inser_mixed_method_")),
            "{target}: the parse_str() prelude kept its inline offsetExists() ladder"
        );
        assert!(
            count_calls(&asm, "_eir_shared_mixed_method_call_") > 0,
            "{target}: no site calls a shared method-call helper"
        );
    }
    let out = compile_and_run_with_heap_debug(SCALAR_SITES);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(
        out.stdout,
        "truefalsefalse false 2 2 0.5\nfalsefalsetrue true 7 7 0.5\nfalse 3 3 1.5\n{\"a\":{\"b\":{\"c\":\"1\",\"d\":\"2\"},\"0\":\"4\"},\"x\":\"3\"}\n"
    );
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// A by-reference method cannot be reached from a helper, so its site keeps the inline ladder;
/// the switch brings every site back to an inline ladder.
#[test]
fn test_untyped_receiver_method_call_inline_fallbacks() {
    let asm = emit_asm_with_env("elephc_method_call_inline", MANY_SITES, "macos-aarch64", &[]);
    let by_ref_arms = asm
        .lines()
        .filter(|line| line.contains("_bump_mixed_method_One_") && line.trim_end().ends_with(':'))
        .count();
    assert!(by_ref_arms >= 1, "the by-reference site must keep its inline ladder");
    let off = emit_asm_with_env(
        "elephc_method_call_off",
        MANY_SITES,
        "macos-aarch64",
        &[("ELEPHC_NO_OUTLINED_METHOD_CALLS", "1")],
    );
    assert_eq!(count_definitions(&off, "_eir_shared_mixed_method_call_"), 0);
    assert_eq!(count_calls(&off, "_eir_shared_mixed_method_call_"), 0);
}

/// Builds a program with `n` classes that all declare `m()` and `k()`, called through four untyped
/// receiver sites (two helper keys) that cycle through every class.
fn many_class_program(n: usize) -> String {
    let mut src = String::from("<?php\n");
    for i in 0..n {
        src.push_str(&format!(
            "class C{i} {{ public function m(string $a, int $x) {{ return $x + {i}; }} public function k(int $x) {{ return $x * {}; }} }}\n",
            i % 7 + 1
        ));
    }
    for s in 0..4 {
        src.push_str(&format!("function s{s}($o, $x) {{ return $o->m('s{s}', $x) + $o->k($x); }}\n"));
    }
    src.push_str("class Bare {}\n$objs = [");
    src.push_str(&(0..n).map(|i| format!("new C{i}")).collect::<Vec<_>>().join(","));
    src.push_str("];\n$t = 0;\nforeach ($objs as $o) { $t += s0($o, 1) + s1($o, 2) + s2($o, 3) + s3($o, 4); }\necho $t, \"\\n\";\n");
    src.push_str("try { s0(new Bare, 1); } catch (Error $e) { echo $e->getMessage(), \"\\n\"; }\n");
    src
}

/// Counts the assembly lines between a shared method-call helper's entry label and the next
/// non-local label, summed over every helper, ignoring comments and directives.
fn helper_instruction_lines(asm: &str) -> usize {
    let mut total = 0;
    let mut inside = false;
    for line in asm.lines() {
        if line.starts_with("_eir_shared_mixed_method_call_") && line.ends_with(':') {
            inside = true;
            continue;
        }
        if inside && !line.starts_with(' ') && line.ends_with(':') && !line.starts_with("L") && !line.starts_with(".L") && !line.starts_with("_eir_") {
            inside = false;
        }
        if inside && line.starts_with("    ") && !line.trim_start().starts_with(['.', '/']) {
            total += 1;
        }
    }
    total
}

/// With many classes a helper searches one class-id table instead of comparing against every
/// class: the helper's instruction count must not depend on the number of classes, on both targets.
#[test]
fn test_many_class_method_call_helper_size_is_independent_of_class_count() {
    for target in ["macos-aarch64", "linux-x86_64"] {
        let small = helper_instruction_lines(&emit_asm_with_env("elephc_mc_table_48", &many_class_program(48), target, &[]));
        let large = helper_instruction_lines(&emit_asm_with_env("elephc_mc_table_200", &many_class_program(200), target, &[]));
        assert!(small > 0, "{target}: no helper found");
        assert_eq!(small, large, "{target}: helper size grew with the class count ({small} vs {large})");
    }
}

/// Dispatch through the table reaches the right class for every class and still reports a class
/// without the method as PHP does; output equals `php -n`.
#[test]
fn test_many_class_method_call_table_dispatch_runs_every_class() {
    let n = 40;
    let out = compile_and_run(&many_class_program(n));
    let mut total = 0i64;
    for i in 0..n as i64 {
        let k = i % 7 + 1;
        for (x, _) in [(1, 0), (2, 1), (3, 2), (4, 3)] {
            total += x + i + x * k;
        }
    }
    assert_eq!(out, format!("{total}\nCall to undefined method Bare::m()\n"));
}

/// Below the measured break-even (about 34 classes) the inline compare chain is cheaper per call
/// than the table search, so a 24-class ladder must not call `__rt_class_table_search`; a 48-class
/// one must.
#[test]
fn test_method_call_table_dispatch_threshold_follows_the_measured_break_even() {
    for target in ["macos-aarch64", "linux-x86_64"] {
        let below = emit_asm_with_env("elephc_mc_thr_24", &many_class_program(24), target, &[]);
        let above = emit_asm_with_env("elephc_mc_thr_48b", &many_class_program(48), target, &[]);
        assert_eq!(count_calls(&below, "__rt_class_table_search"), 0, "{target}: 24 classes must stay inline");
        assert!(count_calls(&above, "__rt_class_table_search") > 0, "{target}: 48 classes must use the table");
    }
}

/// `n` classes that each declare public `$p` and `$q`, read and written through untyped receivers,
/// plus a `stdClass` and a class without the properties (the dispatch's fall-through routes).
fn many_class_property_program(n: usize) -> String {
    let mut src = String::from("<?php\n");
    for i in 0..n {
        src.push_str(&format!("class P{i} {{ public $p = {i}; public $q = 'x'; }}\n"));
    }
    src.push_str("class NoProps {}\n");
    src.push_str("function g0($o) { return $o->p; }\nfunction g1($o) { return $o->p + 1; }\n");
    src.push_str("function w0($o, $v) { $o->p = $v; }\nfunction w1($o, $v) { $o->q = $v; }\n");
    src.push_str("$objs = [");
    src.push_str(&(0..n).map(|i| format!("new P{i}")).collect::<Vec<_>>().join(","));
    src.push_str("];\n$t = 0;\nforeach ($objs as $o) { $t += g0($o) + g1($o); w0($o, 3); w1($o, 'z'); $t += g0($o); }\necho $t, \"\\n\";\n");
    src.push_str("$s = new stdClass; $s->p = 5; echo g0($s), \"\\n\";\n");
    src.push_str("echo @g0(new NoProps) === null ? \"null\" : \"set\", \"\\n\";\n");
    src
}

/// Counts the assembly lines inside every `_eir_shared_named_prop_get_*` helper.
fn named_get_helper_lines(asm: &str) -> usize {
    let mut total = 0;
    let mut inside = false;
    for line in asm.lines() {
        if line.starts_with("_eir_shared_named_prop_get_") && line.ends_with(':') {
            inside = true;
            continue;
        }
        if inside && line.starts_with('_') && line.ends_with(':') {
            inside = false;
        }
        if inside && line.starts_with("    ") {
            total += 1;
        }
    }
    total
}

/// A named property read over many classes costs one table line per class, not one ladder entry
/// plus one arm: 152 more classes add far fewer lines than the 9 per class the ladder needed.
#[test]
fn test_many_class_named_property_read_grows_one_table_line_per_class() {
    for target in ["macos-aarch64", "linux-x86_64"] {
        let small = named_get_helper_lines(&emit_asm_with_env("elephc_pg_48", &many_class_property_program(48), target, &[]));
        let large = named_get_helper_lines(&emit_asm_with_env("elephc_pg_200", &many_class_property_program(200), target, &[]));
        assert!(small > 0, "{target}: no named-read helper found");
        assert!(large - small <= 152 * 2, "{target}: helper grew by {} lines for 152 classes", large - small);
    }
}

/// Reads and writes through the table reach every class, the stdClass hash and the miss route.
#[test]
fn test_many_class_named_property_read_runs_every_class() {
    let n = 40;
    let out = compile_and_run(&many_class_property_program(n));
    let total: i64 = (0..n as i64).map(|i| i + (i + 1) + 3).sum();
    assert_eq!(out, format!("{total}\n5\nnull\n"));
}

/// `n` classes with public `$p`/`$q`, read and written by closures that are rebound to each object.
fn many_class_closure_program(n: usize) -> String {
    let mut src = String::from("<?php\n");
    for i in 0..n {
        src.push_str(&format!("class K{i} {{ public $p = {i}; public $q = 'x'; }}\n"));
    }
    src.push_str("$rd = function() { return $this->p + 1; };\n$wr = function($v) { $this->q = $v; };\n$objs = [");
    src.push_str(&(0..n).map(|i| format!("new K{i}")).collect::<Vec<_>>().join(","));
    src.push_str("];\n$t = 0;\nforeach ($objs as $o) { $g = Closure::bind($rd, $o, get_class($o)); $t += $g(); $h = Closure::bind($wr, $o, get_class($o)); $h('z'); }\necho $t, \"\\n\";\n");
    src
}

/// A rebindable closure reading `$this->p` over many classes: below the helper break-even the read
/// stays inline (no per-read call cost), from about 100 classes it shares the table-dispatched helper;
/// both forms answer like php for every class.
#[test]
fn test_rebindable_closure_property_read_uses_table_dispatch() {
    for target in ["macos-aarch64", "linux-x86_64"] {
        let small = emit_asm_with_env("elephc_cl_24", &many_class_closure_program(24), target, &[]);
        assert_eq!(named_get_helper_lines(&small), 0, "{target}: 24 classes must stay inline");
        let large = emit_asm_with_env("elephc_cl_200", &many_class_closure_program(200), target, &[]);
        assert!(named_get_helper_lines(&large) > 0, "{target}: 200 classes must share the helper");
        assert!(count_calls(&large, "__rt_class_table_search") > 0, "{target}: the helper must search the table");
    }
    let n = 40;
    let out = compile_and_run(&many_class_closure_program(n));
    let expected: i64 = (0..n as i64).map(|i| i + 1).sum();
    assert_eq!(out, format!("{expected}\n"));
}

/// The class-id table of a dispatch is placed behind its arms, so it must be addressed with a
/// relocation that reaches past them: arms larger than 1 MiB used to stop the assembler with
/// `fixup value out of range`. Forty classes with distinct defaults keep forty distinct arms.
#[test]
fn test_class_table_dispatch_reaches_a_table_past_one_mebibyte_of_arms() {
    let (classes, params) = (40, 650);
    let mut source = String::from("<?php\n");
    for class in 0..classes {
        let declared: Vec<String> = (0..params)
            .map(|param| format!("int $p{param} = {}", param + class))
            .collect();
        source.push_str(&format!(
            "class K{class} {{ public function run(int $a, {}): int {{ return $a + $p{}; }} }}\n",
            declared.join(", "),
            params - 1
        ));
    }
    source.push_str("function pick(mixed $o, int $a): int { return $o->run($a); }\n");
    source.push_str("$k = \"K\" . ($argc + 6); echo pick(new $k, $argc), \"\\n\";\n");
    assert_eq!(compile_and_run(&source), "657\n");
}

/// A method name declared by reference on one class and by value on another keeps the caller's
/// array writable through an untyped receiver, while a name no class binds by reference (called
/// positionally and with named arguments) leaves the argument alone. This pins the checker's
/// memoized per-position by-reference flags.
#[test]
fn test_untyped_receiver_by_ref_positions_follow_every_class_of_the_method_name() {
    let out = compile_and_run(
        r#"<?php
class Appender { public function touch(array &$items, int $n): void { $items[] = "a" . $n; } }
class Reader { public function touch(array $items, int $n): void { $items[] = "r" . $n; echo count($items), "\n"; } }
class Plain { public function peek(array $items, int $n): void { echo count($items) + $n, "\n"; } }
function run(mixed $o, mixed $p): void {
    $list = [1, 2];
    $o->touch($list, 3);
    echo implode(",", $list), "\n";
    $other = [5];
    $p->peek($other, 1);
    $p->peek(n: 2, items: $other);
    echo implode(",", $other), "\n";
}
run($argc > 5 ? new Reader() : new Appender(), new Plain());
run($argc > 5 ? new Appender() : new Reader(), new Plain());
"#,
    );
    assert_eq!(out, "1,2,a3\n2\n3\n5\n3\n1,2\n2\n3\n5\n");
}
