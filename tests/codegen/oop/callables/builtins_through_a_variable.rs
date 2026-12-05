//! Purpose:
//! Regression tests for builtins called through a name held in a variable (`$n = 'name'; $n(...)`),
//! the shapes the variable-name builtin sweep refused or miscompiled.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected output is what `php -n` prints for the same program.

use super::*;

/// Variadic builtins (`array_map`, `array_merge_recursive`, `array_merge`), the literal-selector
/// builtins (`count_chars` mode, `str_word_count` format) and `json_validate` over gradual
/// operands answer like php when reached through a variable name.
#[test]
fn test_builtins_through_a_variable_name_match_php() {
    let out = compile_and_run(
        r##"<?php
function mode(int $m) { return $m; }
$m = mode(1);
$n = 'count_chars';
echo json_encode($n("abca", $m)), "\n";
echo json_encode($n("abca", mode(3))), "\n";
echo count($n("abca")), "\n";
try { $n("abca", mode(7)); } catch (ValueError $e) { echo $e->getMessage(), "\n"; }
$n = 'str_word_count';
echo json_encode($n("Hello big World", mode(1))), "\n";
echo json_encode($n("Hello big World", mode(2))), "\n";
echo $n("Hello big World"), "\n";
try { $n("a b", mode(9)); } catch (ValueError $e) { echo $e->getMessage(), "\n"; }
$n = 'json_validate';
$depth = json_decode("5");
var_dump($n("[[1]]", $depth), $n("[[1]]", 1), $n("[[1]]", $depth, json_decode("0")));
$f = json_decode("2");
var_dump($n("[[1]]", $f, 0));
$n = 'array_map';
echo json_encode($n(fn($a, $b) => $a + $b, [1, 2], [3, 4])), "\n";
$n = 'array_merge_recursive';
echo json_encode($n(["a" => [1]], ["a" => [2]], ["b" => 3])), "\n";
$n = 'array_merge';
echo json_encode($n([1], [2], [3])), "\n";
"##,
    );
    assert_eq!(
        out,
        "{\"97\":2,\"98\":1,\"99\":1}\n\"abc\"\n256\ncount_chars(): Argument #2 ($mode) must be between 0 and 4 (inclusive)\n[\"Hello\",\"big\",\"World\"]\n{\"0\":\"Hello\",\"6\":\"big\",\"10\":\"World\"}\n3\nstr_word_count(): Argument #2 ($format) must be a valid format value\nbool(true)\nbool(false)\nbool(true)\nbool(false)\n[4,6]\n{\"a\":[1,2],\"b\":3}\n[1,2,3]\n"
    );
}

/// Verifies a builtin whose result is a fresh `array|false` (`file`) can be stored as a callable
/// name and called through the variable: its wrapper states the result ownership.
#[test]
fn test_file_called_through_a_variable_name() {
    let out = compile_and_run(
        r##"<?php
$n = "file";
$lines = $n(__FILE__);
echo is_array($lines) ? "array" : "other", "|", count($lines) > 3 ? "many" : "few", "\n";
var_dump(@$n("/nonexistent/elephc-file"));
"##,
    );
    assert_eq!(out, "array|many\nbool(false)\n");
}
