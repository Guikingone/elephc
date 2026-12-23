//! Purpose:
//! Regression coverage for transferring fresh numeric assignment boxes.
//!
//! Called from:
//! - `cargo test --test codegen_tests_core optimizer::fresh_mixed_transfer`.
//!
//! Key details:
//! - Checks allocation scaling, aliases, PHP overflow, and both optimizer modes.
//! - Target-independent ownership rewriting is checked on every supported target.

use super::*;

const SUM: &str = r#"<?php
$n = (int) ($argc * 1000);
$sum = 0;
for ($i = 1; $i <= $n; $i++) { $sum += $i; }
echo $sum;
"#;

/// Compiles and executes one fixture with explicit optimizer and heap diagnostics.
fn run_fixture(source: &str, optimized: bool) -> (String, String) {
    let dir = make_cli_test_dir("elephc_fresh_mixed_transfer");
    let php_path = dir.join("main.php");
    fs::write(&php_path, source).expect("write numeric transfer fixture");
    let mode = if optimized { "--ir-opt=on" } else { "--ir-opt=off" };
    let compile = elephc_cli_command(&dir).args([mode, "--heap-debug", "--gc-stats"])
        .arg(&php_path).output().expect("compile numeric transfer fixture");
    assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
    let run = run_binary(&dir.join("main"), &dir);
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    if std::env::var_os("ELEPHC_PHP_CHECK").is_some() {
        let php = Command::new("php").arg("-n").arg(&php_path).output().expect("run PHP oracle");
        assert!(php.status.success(), "{}", String::from_utf8_lossy(&php.stderr));
        assert_eq!(run.stdout, php.stdout, "PHP mismatch with {mode}");
    }
    let stdout = String::from_utf8(run.stdout).expect("UTF-8 stdout");
    let stderr = String::from_utf8(run.stderr).expect("UTF-8 stderr");
    fs::remove_dir_all(dir).expect("remove numeric transfer fixture");
    (stdout, stderr)
}

/// Reads the runtime allocation counter without depending on fixed startup costs.
fn allocations(stderr: &str) -> usize {
    stderr.split("GC: allocs=").nth(1).expect("GC allocation counter")
        .split_whitespace().next().unwrap().parse().expect("numeric allocation counter")
}

/// A checked accumulator allocates nothing per update once the optimizer runs.
///
/// Without the optimizer each update still boxes its sum on the heap: the assignment copy
/// takes the variable's frame cell (the final `echo` is a numeric observation), not the
/// producer. The transfer stores the producer itself, which lets it take that cell.
#[test]
fn test_fresh_mixed_transfer_removes_per_update_copy() {
    let (plain, plain_heap) = run_fixture(SUM, false);
    let (optimized, optimized_heap) = run_fixture(SUM, true);
    assert_eq!(plain, "500500");
    assert_eq!(optimized, plain);
    assert!(allocations(&optimized_heap) <= 20, "{optimized_heap}");
    // The frame-local numeric cell is a backend storage choice that applies with `--ir-opt` on
    // and off, so the plain run is allocation-free as well: both pipelines share the bound.
    assert!(allocations(&plain_heap) <= 20, "{plain_heap}");
    assert!(optimized_heap.contains("HEAP DEBUG: leak summary: clean"), "{optimized_heap}");
    assert!(plain_heap.contains("HEAP DEBUG: leak summary: clean"), "{plain_heap}");
}

/// Copies and references keep independent cells and retain promoted float values.
#[test]
fn test_fresh_mixed_transfer_preserves_aliases_and_overflow() {
    let source = r#"<?php
function copies(int $seed): void {
    $value = $seed + 10;
    $copy = $value;
    $value += 2;
    echo $value, '|', $copy, '|';
    $reference =& $value;
    $reference += 3;
    echo $value, '|', $copy, "\n";
}
copies($argc);
$positive = PHP_INT_MAX - $argc;
$negative = PHP_INT_MIN + $argc;
for ($i = 0; $i < 3; $i++) {
    $positive += 2;
    $negative -= 2;
    $product = PHP_INT_MAX;
    $product *= 2;
    echo gettype($positive), '|', gettype($negative), '|', gettype($product), "\n";
}
"#;
    let (plain, _) = run_fixture(source, false);
    let (optimized, _) = run_fixture(source, true);
    assert_eq!(optimized, plain);
    assert_eq!(optimized, "13|11|16|11\ndouble|double|double\ndouble|double|double\ndouble|double|double\n");
}

/// Every target removes the assignment clone while retaining checked arithmetic.
#[test]
fn test_fresh_mixed_transfer_all_target_eir() {
    let dir = make_cli_test_dir("elephc_fresh_mixed_transfer_targets");
    let php_path = dir.join("main.php");
    fs::write(&php_path, SUM).expect("write target fixture");
    for target in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
        let result = elephc_cli_command(&dir).args(["--emit-ir", "--target", target])
            .arg(&php_path).output().expect("emit target EIR");
        assert!(result.status.success(), "{target}: {}", String::from_utf8_lossy(&result.stderr));
        let ir = String::from_utf8(result.stdout).expect("UTF-8 EIR");
        let main = ir.split("function {main}(").nth(1).expect("main EIR")
            .split("\n  function ").next().unwrap();
        let numeric_add = main.contains(" = ichecked_add ") || main.lines().any(|line| {
            line.contains(" = mixed_numeric_binop ") && line.contains(" add ")
        });
        assert!(numeric_add, "{target}: promotion-aware numeric addition must remain: {main}");
        assert!(!main.contains(" = mixed_clone "), "{target}: {main}");
    }
    fs::remove_dir_all(dir).expect("remove target fixture");
}

/// Dynamic closure arithmetic keeps PHP overflow and value/reference ownership semantics.
#[test]
fn test_fresh_mixed_transfer_dynamic_closure_arithmetic() {
    let source = r#"<?php
function arithmetic($seed): void {
    $f = function($x) { return $x + 1; };
    $sum = $seed;
    for ($i = 0; $i < 3; $i++) { $sum += $f($i); }
    $copy = $sum;
    $sum += 2;
    echo gettype($sum), '|', $sum, '|', $copy, "\n";
    $reference =& $sum;
    $reference *= 2;
    echo gettype($sum), '|', $sum, '|', $copy, "\n";
}


arithmetic($argc);
arithmetic(1.5);
arithmetic(PHP_INT_MAX);
$left = json_decode('2');
$right = json_decode('3');
$difference = $left - $right;
$product = $left * $right;
echo $difference, '|', $product, '|', $left, '|', $right, "\n";
"#;
    let (plain, plain_heap) = run_fixture(source, false);
    let (optimized, optimized_heap) = run_fixture(source, true);
    assert_eq!(optimized, plain);
    assert!(optimized.starts_with("integer|9|7\ninteger|18|7\ndouble|9.5|7.5\ndouble|19|7.5\n"), "{optimized}");
    assert!(optimized.ends_with("-1|6|2|3\n"), "{optimized}");
    assert!(optimized_heap.contains("HEAP DEBUG: leak summary: clean"), "{optimized_heap}");
    assert!(plain_heap.contains("HEAP DEBUG: leak summary: clean"), "{plain_heap}");
}

/// Every target keeps dynamic arithmetic while the finalizer removes only its assignment copy.
#[test]
fn test_fresh_mixed_transfer_dynamic_all_target_eir() {
    let dir = make_cli_test_dir("elephc_dynamic_transfer_targets");
    let path = dir.join("main.php");
    fs::write(&path, "<?php function add($x) { $sum = $x + 1; return $sum; } echo add($argc);")
        .expect("write dynamic transfer fixture");
    for target in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
        for mode in ["on", "off"] {
            let result = elephc_cli_command(&dir).args(["--emit-ir", "--target", target,
                &format!("--ir-opt={mode}")]).arg(&path).output().expect("emit dynamic target EIR");
            assert!(result.status.success(), "{target}: {}", String::from_utf8_lossy(&result.stderr));
            let ir = String::from_utf8(result.stdout).expect("UTF-8 EIR");
            let function = ir.split("function add(").nth(1).expect("add EIR")
                .split("\n  }\n").next().unwrap();
            let numeric_tail = function.split(" = mixed_numeric_binop ").nth(1).expect("dynamic arithmetic");
            assert_eq!(numeric_tail.contains(" = mixed_clone "), mode == "off", "{target}, {mode}: {function}");
        }
    }
    fs::remove_dir_all(dir).expect("remove dynamic target fixture");
}

/// A dynamic accumulator allocates its result and raw-operand box without an assignment copy.
#[test]
fn test_fresh_mixed_transfer_dynamic_allocation_budget() {
    let source = r#"<?php
function accumulate($seed, int $n): int {
    $sum = $seed;
    for ($i = 0; $i < $n; $i++) { $sum += $i; }
    return (int)$sum;
}
echo accumulate($argc, 1000);
"#;
    let (out, heap) = run_fixture(source, true);
    assert_eq!(out, "499501");
    assert!(allocations(&heap) <= 2024, "{heap}");
    assert!(heap.contains("HEAP DEBUG: leak summary: clean"), "{heap}");
}

/// Nested array reads through a bare `array` parameter move the element box into its
/// destination instead of copying it (and the string in it). Indexing drops from 6 to 4
/// allocations per read; destructuring and `foreach` never cloned and keep their counts.
/// Measured total: 27010 allocations before the take, 23010 with it.
#[test]
fn test_fresh_mixed_transfer_takes_temporaries_of_array_reads() {
    let source = r#"<?php
function index(array $l): int { $n = 0; for ($i = 0; $i < 1000; $i++) { $id = $l[0][0]; $m = $l[0][1]; $n += strlen($id) + strlen($m); } return $n; }
function destructure(array $l): int { $n = 0; for ($i = 0; $i < 1000; $i++) { [$id, $m] = $l[0]; $n += strlen($id) + strlen($m); } return $n; }
function each_value(array $l): int { $n = 0; for ($i = 0; $i < 1000; $i++) { foreach ($l[0] as $v) { $n += strlen($v); } } return $n; }
$l = [['ab', 'c']];
echo index($l), '|', destructure($l), '|', each_value($l);
"#;
    let (plain, plain_heap) = run_fixture(source, false);
    let (optimized, heap) = run_fixture(source, true);
    assert_eq!(optimized, "3000|3000|3000");
    assert_eq!(plain, optimized);
    assert!(allocations(&heap) <= 23_100, "{heap}");
    assert!(heap.contains("HEAP DEBUG: leak summary: clean"), "{heap}");
    assert!(plain_heap.contains("HEAP DEBUG: leak summary: clean"), "{plain_heap}");
}

/// A box another holder still reaches is copied, not moved: values read out of an array, a
/// static, a global and a reference stay independent when their source changes, including when a
/// warning handler or `offsetGet` changes the container during the read.
#[test]
fn test_fresh_mixed_transfer_take_keeps_values_independent() {
    let source = r#"<?php
class Box implements ArrayAccess {
    public array $data = ['k' => ['a']];
    public function offsetExists($o): bool { return isset($this->data[$o]); }
    public function offsetGet($o): mixed { $v = $this->data[$o] ?? null; $this->data[$o] = ['changed']; return $v; }
    public function offsetSet($o, $v): void { $this->data[$o] = $v; }
    public function offsetUnset($o): void { unset($this->data[$o]); }
}
function stat_value(mixed $set = null): mixed { static $s = ['s']; if ($set !== null) { $s = $set; } return $s; }
function read(array $l): void {
    $first = $l[0];
    $l[0] = ['replaced'];
    echo $first[0], $l[0][0], ' ';
    set_error_handler(function () use (&$l) { $l = []; echo 'warned '; return true; });
    $missing = $l[5][0] ?? 'none';
    $gone = $l[7];
    restore_error_handler();
    echo $missing, ' ', var_export($gone, true), ' ', count($l), ' ';
}
read([['orig']]);
$box = new Box();
$got = $box['k'];
echo $got[0], $box->data['k'][0], ' ';
$a = stat_value();
stat_value(['t']);
echo $a[0], stat_value()[0], ' ';
$g = [['g']];
function peek(): array { global $g; $x = $g[0]; $g[0] = ['h']; return $x; }
echo peek()[0], $g[0][0], ' ';
$v = [1, 'two'];
$r = &$v[1];
$copy = $v[1];
$r = 'three';
echo $copy, $v[1];
"#;
    let (plain, plain_heap) = run_fixture(source, false);
    let (optimized, heap) = run_fixture(source, true);
    assert_eq!(optimized, "origreplaced warned none NULL 0 achanged st gh twothree");
    assert_eq!(plain, optimized);
    assert!(heap.contains("HEAP DEBUG: leak summary: clean"), "{heap}");
    assert!(plain_heap.contains("HEAP DEBUG: leak summary: clean"), "{plain_heap}");
}

/// A moved box keeps its string pointer, so a string the box does not own must still be copied:
/// values read from functions, array reads, string functions and offsets survive later
/// concatenations that reuse the scratch buffer.
#[test]
fn test_fresh_mixed_transfer_take_keeps_string_bytes() {
    let source = r#"<?php
function pick(array $l, int $i): mixed { return $l[0][$i]; }
function made(int $n): mixed { $s = str_repeat('m', $n) . 'n'; return $s; }
function offset(mixed $s): mixed { return $s[1]; }
function trimmed(mixed $s): mixed { return trim($s); }
function joined(mixed $a, mixed $b): mixed { return $a . $b; }
function run(array $l, int $n): void {
    $a = pick($l, 0);
    $b = made($n);
    $c = offset($a . 'xyz');
    $d = trimmed('  padded' . $n . '  ');
    $e = joined($a, $b);
    $f = $l[0][1];
    $g = $l[1]['k'] ?? 'none';
    $h = ['q' . $n, 'r'];
    [$i, $j] = $h;
    for ($k = 0; $k < 50; $k++) { $scratch = str_repeat('#', 40) . $k . strtoupper('zzzzzzzz' . $k); }
    echo $a, '|', $b, '|', $c, '|', $d, '|', $e, '|', $f, '|', $g, '|', $i, $j, '|', strlen($scratch);
}
run([['lit', 'two'], ['k' => 'kv']], $argc + 2);
"#;
    let (plain, plain_heap) = run_fixture(source, false);
    let (optimized, heap) = run_fixture(source, true);
    assert_eq!(optimized, "lit|mmmn|i|padded3|litmmmn|two|kv|q3r|52");
    assert_eq!(plain, optimized);
    assert!(heap.contains("HEAP DEBUG: leak summary: clean"), "{heap}");
    assert!(plain_heap.contains("HEAP DEBUG: leak summary: clean"), "{plain_heap}");
}
