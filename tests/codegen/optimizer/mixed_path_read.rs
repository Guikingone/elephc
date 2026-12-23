//! Purpose:
//! Regression coverage for chained reads over boxed arrays that walk intermediate levels
//! without boxing them.
//!
//! Called from:
//! - `cargo test --test codegen_tests_core optimizer::mixed_path_read`.
//!
//! Key details:
//! - Expected output is php's. The counter proves intermediate levels allocate nothing.

use super::*;

const SHAPES: &str = r#"<?php
class Box implements ArrayAccess {
    public function offsetExists($o): bool { echo "exists $o;"; return true; }
    public function offsetGet($o): mixed { echo "get $o;"; return ['x' => "got $o"]; }
    public function offsetSet($o, $v): void {}
    public function offsetUnset($o): void {}
}
function read(array $l, int $i): void {
    echo $l[0][0], $l[0][1], '|', $l['h']['a']['b'], '|', $l['h']['a']['n'][$i], '|', $l[0][$i], '|';
    echo var_export($l['h']['a'], true), '|', $l['o']['k']['x'], '|', $l['h']['s'][1], '|';
    echo var_export($l['h']['a']['z'], true), var_export($l[9][0], true), var_export($l['n'][0][1], true), '|';
    echo $l['r'][0], $l['h']['1']['2'], "\n";
}
function main(int $n): void {
    set_error_handler(function (int $no, string $m) { echo "[$m]"; return true; });
    $x = 'ref';
    $data = [['ab', 'c' . $n], 'h' => ['a' => ['b' => 'deep' . $n, 'n' => [10, 20, 30]], 's' => 'str', 1 => [2 => 'num']], 'o' => ['k' => new Box], 'n' => null, 'r' => [&$x]];
    read($data, $n);
    $x = 'changed';
    read($data, $n);
}
main($argc);
restore_error_handler();
"#;

const EXPECTED: &str = r#"abc1|deep1|20|c1|array (
  'b' => 'deep1',
  'n' => 
  array (
    0 => 10,
    1 => 20,
    2 => 30,
  ),
)|get x;[Array to string conversion]Array|t|[Undefined array key "z"]NULL[Undefined array key 9][Trying to access array offset on null]NULL[Trying to access array offset on null][Trying to access array offset on null]NULL|refnum
abc1|deep1|20|c1|array (
  'b' => 'deep1',
  'n' => 
  array (
    0 => 10,
    1 => 20,
    2 => 30,
  ),
)|get x;[Array to string conversion]Array|t|[Undefined array key "z"]NULL[Undefined array key 9][Trying to access array offset on null]NULL[Trying to access array offset on null][Trying to access array offset on null]NULL|changednum
"#;

/// Compiles and runs one fixture with heap diagnostics, returning stdout and stderr.
fn run_fixture(source: &str, optimized: bool) -> (String, String) {
    let dir = make_cli_test_dir("elephc_mixed_path_read");
    let php_path = dir.join("main.php");
    fs::write(&php_path, source).expect("write path read fixture");
    let mode = if optimized { "--ir-opt=on" } else { "--ir-opt=off" };
    let compile = elephc_cli_command(&dir).args([mode, "--heap-debug", "--gc-stats"])
        .arg(&php_path).output().expect("compile path read fixture");
    assert!(compile.status.success(), "{}", String::from_utf8_lossy(&compile.stderr));
    let run = run_binary(&dir.join("main"), &dir);
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let stdout = String::from_utf8(run.stdout).expect("UTF-8 stdout");
    let stderr = String::from_utf8(run.stderr).expect("UTF-8 stderr");
    fs::remove_dir_all(dir).expect("remove path read fixture");
    (stdout, stderr)
}

/// Hits, misses, nulls, strings, objects and references through chains keep php's values,
/// warnings and order, with clean heaps.
#[test]
fn test_mixed_path_read_matches_php_over_every_shape() {
    for optimized in [false, true] {
        let (stdout, heap) = run_fixture(SHAPES, optimized);
        assert_eq!(stdout, EXPECTED, "optimized: {optimized}");
        assert!(heap.contains("HEAP DEBUG: leak summary: clean"), "{heap}");
    }
}

/// A three-level read allocates only its result: no box for the levels it walks through.
/// Measured total for 1000 reads: 4008 allocations before the walk, 1008 with it.
#[test]
fn test_mixed_path_read_allocates_nothing_for_intermediate_levels() {
    let source = r#"<?php
function index(array $l): int { $n = 0; for ($i = 0; $i < 1000; $i++) { $id = $l[0][0][0]; $n += $id; } return $n; }
echo index([[[7]]]);
"#;
    let (stdout, heap) = run_fixture(source, true);
    assert_eq!(stdout, "7000");
    let allocations: usize = heap.split("GC: allocs=").nth(1).expect("GC allocation counter")
        .split_whitespace().next().unwrap().parse().expect("numeric allocation counter");
    assert!(allocations <= 1_100, "{heap}");
    assert!(heap.contains("HEAP DEBUG: leak summary: clean"), "{heap}");
}
