//! Purpose:
//! Verifies that a two-dimensional element write into a typed list of lists keeps PHP results,
//! copy-on-write isolation and a clean heap, whether or not the typed in-place path applies.
//!
//! Called from:
//! - The runtime/GC codegen integration suite.
//!
//! Key details:
//! - Covers the proven in-place shapes (an nbody-style nested `for` over `count()`, a `while`
//!   counter, a literal row and column, `int` and `float` rows, a copy taken before the loop)
//!   and the shapes that must keep the ordinary write-context path: a row past the end, a
//!   column past the end, a string value, an `int` sum that overflows to float, a string key, a
//!   list shrunk inside the loop, a snapshot copy per iteration and a throwing compound update.
//! - Runs in both optimizer modes, through the library fixtures and through the real CLI (only
//!   the CLI installs the integer-range facts the typed path needs); with EIR optimizations on,
//!   the loop that only rewrites existing elements must no longer box the root to `array<mixed>`.
//! - Also pins the review reproducers: a boxed frame slot (no leak), a resource row (no int
//!   conflation), a statically dead branch (no changed overflow verdict), and roots whose other
//!   uses (out-of-range or row reads, copies, row replacement) must keep the baseline path,
//!   and parameter roots (boxed frame slots, callers passing pre-widened storage).

use crate::support::*;

/// Compiles `source` with the real `elephc build --heap-debug` (plus `flags`) and runs it.
///
/// The library fixtures do not install the integer-range facts the typed list write depends
/// on, so the optimized path is only exercised through the CLI pipeline.
fn cli_run_with_heap_debug(source: &str, flags: &[&str]) -> (bool, String, String) {
    let dir = make_cli_test_dir("elephc_nested_list_writes");
    let php_path = dir.join("main.php");
    std::fs::write(&php_path, source).unwrap();
    let mut command = elephc_cli_command(&dir);
    command.arg("--heap-debug");
    for flag in flags {
        command.arg(flag);
    }
    let compile = command.arg(&php_path).output().expect("failed to run elephc CLI");
    assert!(compile.status.success(), "{}\n{}", source, String::from_utf8_lossy(&compile.stderr));
    let output = run_binary(&dir.join("main"), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Asserts the CLI-compiled program prints `expected` and frees every block.
fn assert_cli_matches(source: &str, expected: &str, flags: &[&str]) {
    let (success, stdout, stderr) = cli_run_with_heap_debug(source, flags);
    assert!(success, "{}\n{}", source, stderr);
    assert_eq!(stdout, expected, "{}\n{}", source, stderr);
    assert!(stderr.contains("HEAP DEBUG: leak summary: clean"), "{}\n{}", source, stderr);
}

/// Two-dimensional list writes match PHP on the typed in-place path and on every fallback.
#[test]
fn test_nested_list_writes_match_php_on_typed_and_fallback_paths() {
    let source = r#"<?php
function body(): void {
    $b = [[1.0, 2.0], [3.0, 4.0]];
    $copy = $b;
    $n = count($b);
    for ($s = 0; $s < 3; $s++) {
        for ($i = 0; $i < $n; $i++) {
            for ($j = $i + 1; $j < $n; $j++) {
                $b[$i][1] -= $b[$j][0] * 0.5;
                $b[$j][0] += 0.25;
            }
        }
    }
    $b[0][0] = -$b[1][1];
    echo json_encode($b), " ", json_encode($copy), "\n";
    $m = [[1, 2, 3], [4, 5, 6]];
    for ($i = 0; $i < 2; $i++) { $m[$i][2] = $m[$i][0] * 10; }
    echo json_encode($m), "\n";
}
body();
$b = [[1.0, 2.0], [3.0, 4.0]];
$i = 0;
while ($i < 2) { $b[0][1] -= 5.0; $i++; }
echo $b[0][1], "\n";
$grow = [[1.0, 2.0], [3.0, 4.0]];
for ($i = 0; $i < 3; $i++) { $grow[$i][1] = 7.5; }
for ($i = 0; $i < 2; $i++) { $grow[$i][3] = 1.5; }
echo json_encode($grow), "\n";
$mixed = [[1.0, 2.0], [3.0, 4.0]];
for ($i = 0; $i < 2; $i++) { $mixed[$i][0] = "s$i"; $mixed[$i][1] += $i; }
echo json_encode($mixed), "\n";
$ints = [[1, 2], [3, 4]];
for ($i = 0; $i < 2; $i++) { $ints[$i][1] += PHP_INT_MAX; }
var_dump($ints[0][1], $ints[1][0]);
$keyed = [[1.0, 2.0], [3.0, 4.0]];
for ($i = 0; $i < 2; $i++) { $keyed[$i]["x"] = 0.5; }
echo json_encode($keyed), "\n";
$shrunk = [[1.0, 2.0], [3.0, 4.0], [5.0, 6.0]];
$n = count($shrunk);
for ($i = 0; $i < $n; $i++) { $shrunk[$i][0] = 9.0; if ($i == 0) { array_pop($shrunk); } }
echo json_encode($shrunk), "\n";
$snap = [[1.0, 2.0], [3.0, 4.0]];
for ($i = 0; $i < 2; $i++) { $before = $snap; $snap[$i][0] = 0.0; echo json_encode($before), "\n"; }
$e = [[1.0, 2.0]];
try { $e[0][1] /= 0.0; } catch (DivisionByZeroError $x) { echo $x->getMessage(), "\n"; }
echo json_encode($e), "\n";
"#;
    let expected = r#"[[-4,-2.875],[3.75,4]] [[1,2],[3,4]]
[[1,2,10],[4,5,40]]
-8
[{"0":1,"1":7.5,"3":1.5},{"0":3,"1":7.5,"3":1.5},{"1":7.5}]
[["s0",2],["s1",5]]
float(9.223372036854776E+18)
int(3)
[{"0":1,"1":2,"x":0.5},{"0":3,"1":4,"x":0.5}]
[[9,2],[9,4],[9]]
[[1,2],[3,4]]
[[0,2],[3,4]]
Division by zero
[[1,2]]
"#;
    for off in [false, true] {
        let run = || {
            let out = compile_and_run_with_heap_debug(source);
            assert!(out.success, "{}", out.stderr);
            assert_eq!(out.stdout, expected, "{}", out.stderr);
            assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
        };
        if off { without_ir_opt(run); } else { run(); }
    }
    assert_cli_matches(source, expected, &[]);
    assert_cli_matches(source, expected, &["--ir-opt=off"]);
}

/// Returns the `--emit-ir` text of a PHP source.
fn emit_ir_text(source: &str) -> String {
    let dir = std::env::temp_dir().join(format!(
        "elephc_nested_list_writes_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let php_path = dir.join("nested_list_writes.php");
    std::fs::write(&php_path, source).unwrap();
    let out = std::process::Command::new(elephc_cli_bin())
        .arg("build")
        .arg("--emit-ir")
        .arg(&php_path)
        .output()
        .expect("emit-ir");
    assert!(out.status.success(), "emit-ir failed");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A loop that only rewrites existing elements of an `array<array<float>>` keeps its storage.
#[test]
fn test_in_range_nested_list_write_in_loop_keeps_typed_storage() {
    let source = "<?php\n$b = [[1.0, 2.0], [3.0, 4.0]];\n$i = 0;\nwhile ($i < 2) { $b[0][1] -= 5.0; $i++; }\nfor ($i = 0; $i < 2; $i++) { $b[$i][1] = $b[$i][0] * 2.0; }\necho json_encode($b);\n";
    let ir = emit_ir_text(source);
    let main = ir.split("function main(").nth(1).expect("main present");
    assert!(!main.contains("array_to_mixed"), "the root must stay typed:\n{main}");
    assert!(!main.contains("fetch_for_write"), "the write must not box the row:\n{main}");
    assert_eq!(compile_and_run(source), "[[1,2],[3,6]]");
}

/// Shapes that must keep their baseline storage: a root whose frame slot ends up boxed, a
/// resource row, a length fact that makes a branch dead, and roots read past the end, copied
/// or replaced row-wise, where typed storage would expose the typed-read hazards.
///
/// The last two cases fail on the baseline compiler too when EIR optimizations are off (a
/// compile error and a crash, also through the library fixtures, which install no integer-range
/// facts), so they only run through the optimizing CLI, the mode this change affects.
#[test]
fn test_nested_list_writes_keep_baseline_storage_for_unsafe_roots() {
    let cases: &[(&str, &str, bool)] = &[
        // leak_boxed_slot
        (r#"<?php
function idt(array $m) { return $m; }
function f(int $n) {
    $a = [[4.0, 4.0], [1.5, 1.5]];
    for ($i = 0; $i < $n; $i++) {
        $a[1][1] = 2.5;          // proven in-range write, typed lowering
    }
    for ($j = 0; $j < 1; $j++) {
        $a = idt($a);            // makes the frame slot of $a a boxed Mixed slot for the whole function
    }
    echo json_encode($a), "\n";
}
f(1000);
"#, r#"[[4,4],[1.5,2.5]]
"#, true),
        // leak_hash_promoted_slot
        (r#"<?php
// Minimal: proven write, then the same local changes storage later in the function.
function f() {
    $a = [[2.0, 1.5, 1.5], [1.5, 0.5, -3.25]];
    $a[1][1] = 7.0;      // typed path: load_local of a boxed slot is never released
    $a[1] = [2.5];       // retypes $a's slot (array_to_hash), so the slot is boxed function-wide
    echo json_encode($a), "\n";
}
f();
"#, r#"[[2,1.5,1.5],[2.5]]
"#, true),
        // leak_branch_widened_slot
        (r#"<?php
function f() { $b = [[0, 0], [2, 10], [0, 0]]; $a = [[2, 4, 2], [10, 0, -3]]; $b[1][0] ^= 3; if (count($a) > 2) { for ($j = 0; $j < count($a); $j++) { $b[$j][1] = 0; } } echo json_encode($b), "\n"; } f();
"#, r#"[[0,0],[1,10],[0,0]]
"#, true),
        // resource_int_conflation
        (r#"<?php
function f() {
    $b = [[STDOUT, STDERR], [STDIN, STDOUT]];
    $b[0][0] = 7;
    var_dump(is_resource($b[0][0]), is_int($b[0][0]), gettype($b[0][0]));
    var_dump($b[0][0]);
}
f();
"#, r#"bool(false)
bool(true)
string(7) "integer"
int(7)
"#, true),
        // exposed_segv_row_replace_loop
        (r#"<?php
function f() {
  $a = [[2, 1], [10, 10]];
  $b = [[4, 1], [4, 0]];
  $b[1][1] = 7;
  $b[1] = [2, 4];
  for ($i = 1; $i < 3; $i++) {
    $b[1][1] ^= $i;
    $b = $a;
  }
  echo json_encode([$a, $b]), "\n";
}
f();
"#, r#"[[[2,1],[10,10]],[[2,1],[10,10]]]
"#, true),
        // exposed_segv_oob_row_read
        (r#"<?php
function f() { $keep = []; $a = [[0.5, 0.5, 10.0], [1.5, 0.5, 1.5]]; for ($i = 0; $i < count($a[0]); $i++) { $r = $a[$i]; $keep[] = $r; $a[1][1] -= 0.5; } echo json_encode([$a, $keep]), "\n"; } f();
"#, r#"[[[0.5,0.5,10],[1.5,-1,1.5]],[[0.5,0.5,10],[1.5,0,1.5],null]]
"#, true),
        // exposed_float_zero_missing_read
        (r#"<?php
function f($i, $j) { $a = [[0.5, 1.5], [10.0, 10.0]]; $a[1][1] = 3.5; $x = $a[$i][$j]; var_dump($x); var_dump($a[$i][$j] + 1); var_dump($a[$j] ?? "none"); var_dump(@$a[$j][0]); $y = $a[$i]; var_dump($y[$j] ?? "dflt"); } f(1, 5); f(5, 1);
"#, r#"NULL
int(1)
string(4) "none"
NULL
string(4) "dflt"
NULL
int(1)
array(2) {
  [0]=>
  float(10)
  [1]=>
  float(3.5)
}
float(10)
string(4) "dflt"
"#, true),
        // dead_branch_compile_error
        (r#"<?php
function f() {
    $b = [[1.5, 2.0], [2.0, -3.25]];
    if (count($b) > 2) {                      // now statically dead: count() of a list fact is exact
        for ($j = 0; $j < 2; $j++) { echo $j; }   // so this $j++ is never recorded => "unproven"
    }
    for ($i = 1; $i < 2; $i++) {
        for ($j = $i; $j < count($b); $j++) { echo $j, "\n"; }
    }
}
f();
"#, r#"1
"#, false),
        // exposed_segv_dead_branch
        (r#"<?php
function f() { $a = [[4.0, 2.0], [10.0, 4.0]]; $b = [[1.5, 10.0, -3.25], [-3.25, 0.5, 2.0]]; if (count($b) > 2) { for ($j = 0; $j < count($a); $j++) { $b[$j][0] = 2.0; } } for ($i = 0; $i < 3; $i++) { $a[0][$i] += $b[1][0]; $b = $a; } echo json_encode([$a, $b]), "\n"; } f();
"#, r#"[[[0.75,12,10],[10,4]],[[0.75,12,10],[10,4]]]
"#, false),
    ];
    for (source, expected, both_modes) in cases {
        assert_cli_matches(source, expected, &[]);
        if *both_modes {
            assert_cli_matches(source, expected, &["--ir-opt=off"]);
            let run = || {
                let out = compile_and_run_with_heap_debug(source);
                assert!(out.success, "{}\n{}", source, out.stderr);
                assert_eq!(out.stdout, *expected, "{}\n{}", source, out.stderr);
                assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}\n{}", source, out.stderr);
            };
            run();
            without_ir_opt(run);
        }
    }
}

/// Roots whose frame slot or incoming layout is not the typed list keep the baseline path: a
/// parameter (untyped, `mixed`, nullable, a method's, or one declared `array<array<T>>` whose
/// caller passes storage a widening write already boxed) that is written after a literal
/// reassignment or directly, including the fuzzer's reduced reproducers.
#[test]
fn test_nested_list_writes_never_type_parameter_roots() {
    let cases: &[(&str, &str)] = &[
        // param_reassigned_literal_boxed_slot
        (r#"<?php
function h($p) {
    $p = [[4, -3], [4, 2]];
    $p[0][1] = 13;
    echo json_encode($p), "\n";
}
h([[1, 4], [0, 0]]);
"#, r#"[[4,13],[4,2]]
"#),
        // boxed_slot_method_param
        (r#"<?php
class M { function m($p) { $p = [[4, -3], [4, 2]]; $p[1][0] = 13; return json_encode($p); } }
$m = new M; echo $m->m(1), $m->m("s"), $m->m([[1]]), $m->m(null), "\n";
"#, r#"[[4,-3],[13,2]][[4,-3],[13,2]][[4,-3],[13,2]][[4,-3],[13,2]]
"#),
        // boxed_slot_default_null_param
        (r#"<?php
function h($p = null) { $p = [[4, -3], [4, 2]]; $p[1][0] = 13; echo json_encode($p), "\n"; }
h(); h(5);
"#, r#"[[4,-3],[13,2]]
[[4,-3],[13,2]]
"#),
        // fuzz42_param_reassign_segv
        (r#"<?php
function h0($p, int $q) {
  for ($i = 0; $i < 2; $i++) {
    for ($j = 0; $j < count($p); $j++) {
      $p = [[4, -3], [4, 2]];
      $p[0][1] = (((-3) ^ (0)) & 15);
      $p[1][$i] = (((($i + 1 + $p[$i][$j])) ^ (true)) & 15);
    }
  }
}
function f() {
  $a = [[1, 4], [0, 0]];
  for ($i = 1; $i < count($a); $i++) {
    if ($i % 2 == 0) {
    } else {
      h0($a, $i);
    }
  }
}
f();
"#, r#""#),
        // typed_param_mixed_layout
        (r#"<?php
// elephc generic parameter syntax; strip "<array<float>>" to run under php.
function g(array<array<float>> $p) { $p[1][1] = 2.5; echo json_encode($p), "\n"; }
function t() {
    $b = [[1.0, 2.0], [3.0, 4.0]];
    $r = $b[0];          // unclean root: the write below widens $b to array<mixed> storage (baseline path)
    $b[0][0] = 5.5;
    g($b);               // list shape (2 x 2) still seeds g's $p; storage layout is array<mixed>
    echo json_encode($b), json_encode($r), "\n";
}
t();
"#, r#"[[5.5,2],[3,2.5]]
[[5.5,2],[3,4]][1,2]
"#),
        // typed_param_mixed_layout_b
        (r#"<?php
function g(array<array<int>> $p) { $p[0][0] = 7; var_dump($p); }
function t() {
    $b = [[1, 2], [3, 4]];
    $b[1][1] = "s";
    $b[1][1] = 4;
    g($b);
    var_dump($b);
}
t();
"#, r#"array(2) {
  [0]=>
  array(2) {
    [0]=>
    int(7)
    [1]=>
    int(2)
  }
  [1]=>
  array(2) {
    [0]=>
    int(3)
    [1]=>
    int(4)
  }
}
array(2) {
  [0]=>
  array(2) {
    [0]=>
    int(1)
    [1]=>
    int(2)
  }
  [1]=>
  array(2) {
    [0]=>
    int(3)
    [1]=>
    int(4)
  }
}
"#),
        // fuzz70_typed_callee_prewidened
        (r#"<?php
function h0(array<array<int>> $p, int $q) {
  $p[$q][$q] = 4;
}
function f() {
  $a = [[0, 4], [-3, 0], [10, 10]];
  $b = [[4, 2], [0, 1]];
  if (count($b) > 2) {
  } else {
    h0($a, 0);
    $a[0][0] = 0;
  }
  echo json_encode([$a, $b, $keep, $s]), "\n";
}
f();
"#, r#"[[[0,4],[-3,0],[10,10]],[[4,2],[0,1]],null,null]
"#),
    ];
    for (source, expected) in cases {
        assert_cli_matches(source, expected, &[]);
        assert_cli_matches(source, expected, &["--ir-opt=off"]);
    }
}

/// A fresh root whose rows come from a generic-typed parameter (or a copy of one) keeps the
/// baseline path: the caller may pass boxed `array<mixed>`-layout storage that the parameter's
/// static type does not normalise, so only roots built from literal rows are typed.
#[test]
fn test_nested_list_writes_never_type_rows_taken_from_parameters() {
    let cases: &[(&str, &str)] = &[
        // row_from_typed_param_garbage
        (r#"<?php
function h(array<float> $r) { $b = [$r, $r]; $b[0][1] = 7.5; echo json_encode($b), json_encode($r), "\n"; }
function t() { $q = [[1.0, 2.0], [3.0, 4.0]]; $x = $q[0]; $q[0][0] = 5.5; h($q[0]); }
t();
"#, r#"[[5.5,7.5],[5.5,2]][5.5,2]
"#),
        // row_from_typed_param_segv
        (r#"<?php
function h(array<int> $r) { $b = [$r, $r]; $b[0][1] = 7; echo json_encode($b), json_encode($r), "\n"; }
function t() { $q = [[1, 2], [3, 4]]; $x = $q[0]; $q[0][0] = 5; h($q[0]); }
t();
"#, r#"[[5,7],[5,2]][5,2]
"#),
        // row_from_typed_2d_param
        (r#"<?php
function h(array<array<float>> $p) { $r = $p[0]; $b = [$r, $r]; $b[0][1] = 7.5; $b[1][0] = 8.5; echo json_encode($b), json_encode($p), "\n"; }
function t() { $q = [[1.0, 2.0], [3.0, 4.0]]; $x = $q[0]; $q[0][0] = 5.5; h($q); }
t();
"#, r#"[[5.5,7.5],[8.5,2]][[5.5,2],[3,4]]
"#),
        // row_from_typed_param_single_row
        (r#"<?php
function h(array $r) { echo json_encode($r[0] + $r[1]), "\n"; }
function mid(array<float> $r) { $b = [$r]; $b[0][0] = 1.5; h($r); echo json_encode($b), "\n"; }
function t() { $q = [[1.0, 2.0], [3.0, 4.0]]; $x = $q[0]; $q[0][0] = 5.5; mid($q[0]); mid($x); }
t();
"#, r#"7.5
[[1.5,2]]
3
[[1.5,2]]
"#),
    ];
    for (source, expected) in cases {
        assert_cli_matches(source, expected, &[]);
        assert_cli_matches(source, expected, &["--ir-opt=off"]);
    }
}
