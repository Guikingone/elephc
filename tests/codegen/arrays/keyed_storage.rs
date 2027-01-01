//! Purpose:
//! PHP-differential regression tests for values that reach a builtin or a call through keyed or
//! boxed array storage: positional mutators, edge reads, unpacked arguments, rendered elements.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Every expected string is verbatim php 8.5 output for the same fixture.
//! - Every fixture runs with the heap debugger: each conversion between storages must leave the
//!   source with its own owner and release what it made.

use crate::support::*;

/// Runs `source` with the heap debugger and compares its output with php's.
fn assert_output_and_clean_heap(source: &str, expected: &str) {
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, expected, "{}", out.stderr);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// `array_unshift()` on an array with keys: aliases keep their own storage, a list promoted to a hash
/// at run time keeps its values, and a spread or a parameter goes the same way.
#[test]
fn test_array_unshift_on_keyed_arrays_follows_php() {
    assert_output_and_clean_heap(
        r#"<?php
$a = ["k" => "v", 4 => "w"]; $b = $a; array_unshift($a, "z", "y");
echo json_encode($a), json_encode($b), "\n";
$loop = ["k" => "v"];
for ($i = 0; $i < 3; $i++) { array_unshift($loop, "n" . $i); }
echo json_encode($loop), "\n";
$source = ["k" => 1]; $alias = &$source; array_unshift($alias, 2);
echo json_encode($source), json_encode($alias), "\n";
$list = [1, 2]; $list[7] = 3;
echo array_unshift($list, 9), json_encode($list), "\n";
$grown = [1, 2]; $grown[7] = 3; $more = [8, 9]; array_unshift($grown, ...$more);
echo json_encode($grown), "\n";
$keyed = ["k" => "v"]; $letters = ["p", "q"]; array_unshift($keyed, ...$letters);
echo json_encode($keyed), "\n";
function prepended(array $p) { array_unshift($p, "f"); return $p; }
$kept = ["k" => "v"];
echo json_encode(prepended($kept)), json_encode($kept), "\n";
$other = ["k" => "v"]; array_unshift($other, 5); array_unshift($other, 1.5, null);
echo json_encode($other), "\n";
unset($a, $b, $loop, $source, $alias, $list, $grown, $more, $keyed, $letters, $kept, $other);
"#,
        "{\"0\":\"z\",\"1\":\"y\",\"k\":\"v\",\"2\":\"w\"}{\"k\":\"v\",\"4\":\"w\"}\n\
         {\"0\":\"n2\",\"1\":\"n1\",\"2\":\"n0\",\"k\":\"v\"}\n\
         {\"0\":2,\"k\":1}{\"0\":2,\"k\":1}\n\
         4[9,1,2,3]\n\
         [8,9,1,2,3]\n\
         {\"0\":\"p\",\"1\":\"q\",\"k\":\"v\"}\n\
         {\"0\":\"f\",\"k\":\"v\"}{\"k\":\"v\"}\n\
         {\"0\":1.5,\"1\":null,\"2\":5,\"k\":\"v\"}\n",
    );
}

/// A closure that captures the sorted or pushed array by reference leaves it in boxed storage: the
/// builtin reads that storage, not the one the array had before the capture.
#[test]
fn test_a_callback_that_captures_the_receiver_reads_its_storage() {
    assert_output_and_clean_heap(
        r#"<?php
$a = ["b" => 2, "a" => 1]; $calls = 0;
usort($a, function ($x, $y) use (&$a, &$calls) { $calls += count($a); return $x <=> $y; });
echo json_encode($a), $calls > 0 ? "seen" : "none", "\n";
$list = [3, 1, 2];
usort($list, function ($x, $y) use (&$list) { return $x <=> $y; });
echo json_encode($list), "\n";
$pushed = [1, 2]; $count = function () use (&$pushed) { return count($pushed); };
array_push($pushed, $count());
echo json_encode($pushed), "\n";
unset($a, $calls, $list, $pushed, $count);
"#,
        "[1,2]seen\n\
         [1,2,3]\n\
         [1,2,2]\n",
    );
}

/// `array_push()` in a loop keeps one element storage for the values it adds, whether they are all
/// integers, of several types, or read back from another array.
#[test]
fn test_array_push_in_a_loop_keeps_every_value() {
    assert_output_and_clean_heap(
        r#"<?php
$t = []; for ($i = 0; $i < 5; $i++) { array_push($t, $i); }
echo array_sum($t), json_encode($t), "\n";
$mixed = []; for ($i = 0; $i < 3; $i++) { array_push($mixed, $i); array_push($mixed, "s" . $i); }
echo json_encode($mixed), "\n";
$from = []; $to = [];
for ($i = 0; $i < 3; $i++) { array_push($from, $i); array_push($to, $from[$i]); }
echo json_encode([$from, $to]), "\n";
unset($t, $mixed, $from, $to);
"#,
        "10[0,1,2,3,4]\n\
         [0,\"s0\",1,\"s1\",2,\"s2\"]\n\
         [[0,1,2],[0,1,2]]\n",
    );
}

/// `array_first()` and `array_last()` on an array with keys answer a nested array or a referenced value
/// whole, and a write to the answer leaves the source as it was.
#[test]
fn test_array_first_and_last_read_nested_and_referenced_values() {
    assert_output_and_clean_heap(
        r#"<?php
$a = ["x" => [1, 2], "y" => [3]];
echo json_encode(array_first($a)), json_encode(array_last($a)), json_encode(array_last([])), "\n";
$first = array_first($a); $first[] = 9;
echo json_encode([$a, $first]), "\n";
$scalars = ["x" => "s" . $argc, "y" => 1.5];
echo array_first($scalars), array_last($scalars), "\n";
$value = 3; $refs = ["r" => &$value];
echo array_first($refs); $value = 4; echo array_last($refs), "\n";
unset($a, $first, $scalars, $refs);
"#,
        "[1,2][3]null\n\
         [{\"x\":[1,2],\"y\":[3]},[1,2,9]]\n\
         s11.5\n\
         34\n",
    );
}

/// String keys unpacked ahead of a variadic name parameters, and the names no parameter has are
/// collected with their keys, whatever expression answers the array.
#[test]
fn test_unpacked_string_keys_reach_the_variadic_as_names() {
    assert_output_and_clean_heap(
        r#"<?php
function swapped() { return [2 => 3, 0 => "10", 1 => 20]; }
function named() { return ["p" => 3, "q" => 4]; }
function reversed() { return ["q" => 3, "p" => 4]; }
function partly() { return [3, 5, "q" => 4]; }
function boxed(): mixed { return ["p" => 3, "q" => 4]; }
function listed(): array { return ["p" => 3, "q" => 4]; }
function typed(int $p, int ...$r) { return $p . ":" . json_encode($r); }
function onlyTyped(int ...$r) { return json_encode($r); }
function untyped(int $p, ...$r) { return $p . ":" . json_encode($r); }
echo typed(...swapped()), "\n", typed(...named()), "\n", typed(...reversed()), "\n";
echo typed(...partly()), "\n", typed(...boxed()), "\n", typed(...listed()), "\n";
echo typed(...array_filter(["p" => 3, "q" => 4, "z" => 0])), "\n";
echo onlyTyped(...boxed()), "\n", untyped(...boxed()), "\n";
class Caller {
    public function run(): string { return fromMethod(...["a" => 1] + named()); }
}
function fromMethod(int $p, int ...$r) { return $p . ":" . json_encode($r); }
echo (new Caller())->run(), "\n";
"#,
        "3:[10,20]\n\
         3:{\"q\":4}\n\
         4:{\"q\":3}\n\
         3:{\"0\":5,\"q\":4}\n\
         3:{\"q\":4}\n\
         3:{\"q\":4}\n\
         3:{\"q\":4}\n\
         {\"p\":3,\"q\":4}\n\
         3:{\"q\":4}\n\
         3:{\"a\":1,\"q\":4}\n",
    );
}

/// Unpacking the null a missing key answers is a `TypeError` for every kind of callee, also one that
/// requires no argument.
#[test]
fn test_unpacking_a_missing_element_is_refused() {
    assert_output_and_clean_heap(
        r#"<?php
function typed(int ...$a): void { echo count($a); }
function untyped(...$a): void { echo count($a); }
function after(int $x, int ...$a): void { echo count($a); }
function optional(int $a = 1, string ...$b): void { echo $a, count($b); }
function fixed(int $a, int $b): void { echo $a, $b; }
$r = [[1, 2]];
try { typed(...@$r[7]); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { untyped(...@$r[7]); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { after(1, ...@$r[7]); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { optional(...@$r[7]); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { echo max(...@$r[7]); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
try { fixed(...@$r[0]); fixed(...@$r[3], ...@$r[0]); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
unset($e, $r);
"#,
        "Only arrays and Traversables can be unpacked, null given\n\
         Only arrays and Traversables can be unpacked, null given\n\
         Only arrays and Traversables can be unpacked, null given\n\
         Only arrays and Traversables can be unpacked, null given\n\
         Only arrays and Traversables can be unpacked, null given\n\
         12Only arrays and Traversables can be unpacked, null given\n",
    );
}

/// String builtins called through a name known only at run time release what they convert.
#[test]
fn test_string_builtins_called_by_name_keep_their_owners() {
    assert_output_and_clean_heap(
        r#"<?php
function call(callable $f, ...$args) { return $f(...$args); }
foreach ([["implode", ",", ["a", "b"]], ["strtr", "abc", "b", "x"], ["htmlspecialchars", "<a>"]] as $c) {
    $f = array_shift($c);
    echo call($f, ...$c), "|";
}
unset($c, $f);
"#,
        "a,b|axc|&lt;a&gt;|",
    );
}

/// `strip_tags()` renders each object of its allow list through `__toString()`, in a list or under
/// keys, and a refusal there leaves the list to its owner.
#[test]
fn test_strip_tags_renders_an_array_of_objects() {
    assert_output_and_clean_heap(
        r#"<?php
class Tag { public function __toString(): string { echo "T"; return "p"; } }
class Bad { public function __toString(): string { throw new Exception("refused"); } }
echo strip_tags("<p>x</p><b>y</b>", [new Tag()]), "|";
$tags = [new Tag(), new Tag()];
echo strip_tags("<p>x</p>", $tags), count($tags), "|";
echo strip_tags("<p>x</p>", ["k" => new Tag()]), "|";
try { echo strip_tags("<p>x</p>", ["b", new Bad()]); } catch (Exception $e) { echo $e->getMessage(); }
unset($e, $tags);
"#,
        "T<p>x</p>y|TT<p>x</p>2|T<p>x</p>|refused",
    );
}

/// A declared `array<int, int>` return takes a hash whose values are all integers, however they are
/// stored (boxed, referenced, a property's), and refuses any other value. The element types are an
/// elephc extension, so php is no oracle for the declaration.
#[test]
fn test_a_declared_element_type_checks_a_boxed_hash_on_return() {
    assert_output_and_clean_heap(
        r#"<?php
function bad(): array<int, int> { $x="s"; $b=[0=>1,1=>2]; $b[0]=&$x; return $b; }
function att(int &$y): array<int, int> { $b=[0=>1,1=>2]; $b[0]=&$y; return $b; }
function strs(array<string> $a): array<int, string> { return array_diff($a, ["b"]); }
class K { private array<int, mixed> $h = [3=>4]; function g(): array<int, int> { return $this->h; } }
try { bad(); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
$y = 5; $a = att($y); $a[0] = 7; echo $y, $a[0], $a[1], "\n"; $y = 9; echo $a[0], "\n";
foreach ($a as $k => $v) { echo $k, $v; } echo array_sum($a), implode(",", $a), "\n";
foreach (strs(["a","b","c"]) as $k => $v) { echo $k, $v; }
$k = new K; echo $k->g()[3], $k->g()[3], "\n";
"#,
        "bad(): Return value must be of type array<int, int>, array with a value of another type returned\n\
         772\n\
         9\n\
         0912119,2\n\
         0a2c44\n",
    );
}
