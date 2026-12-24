//! Purpose:
//! End-to-end coverage for the v2 control-flow normalization shell rewrites: `for` loops
//! without an update clause, leading and trailing break guards, trailing `continue` and
//! `return;` removal, final `switch` body `break` removal, `do ... while (true)`, and
//! negated two-way `if` branches.
//!
//! Called from:
//! - `cargo test --test codegen_tests_core optimizer::control_flow_normalization`.
//!
//! Key details:
//! - Every fixture keeps its decisions runtime-unknown through `$argc` (1 when run without
//!   arguments) so the shapes survive constant folding and reach the normalizer.
//! - Expected outputs were cross-checked with the PHP interpreter.

use super::*;

/// A `for` loop without an update clause whose leading break guard carries an `else` block:
/// the guard folds into the loop test and the `else` body leads the remaining body.
#[test]
fn test_normalization_folds_leading_break_guard_with_else_of_for_without_update() {
    let out = compile_and_run(
        r#"<?php
$i = 0;
for ($i = 0; $i < 5;) {
    if ($i == 3) { break; } else { echo "e"; }
    echo $i;
    $i++;
}
echo "|", $i;
"#,
    );

    assert_eq!(out, "e0e1e2|3");
}

/// `while (true)` ending in a break guard rotates into `do ... while`; the body still runs
/// before the first test and the exit test still sees the incremented counter.
#[test]
fn test_normalization_rotates_endless_loop_with_trailing_break_guard() {
    let out = compile_and_run(
        r#"<?php
$i = $argc;
while (true) {
    echo $i;
    $i++;
    if ($i > 3) { break; }
}
echo "|", $i;
"#,
    );

    assert_eq!(out, "123|4");
}

/// A `continue` that targets the loop skips the trailing guard, so rotation must be refused:
/// `$i == 3` continues past `$i >= 3` and the loop only exits at 4.
#[test]
fn test_normalization_keeps_endless_loop_whose_continue_skips_trailing_guard() {
    let out = compile_and_run(
        r#"<?php
$i = 0;
while (true) {
    $i++;
    if ($i % 2 == $argc) { continue; }
    echo $i;
    if ($i >= 3) { break; }
}
echo "|", $i;
"#,
    );

    assert_eq!(out, "24|4");
}

/// A trailing `continue` inside a `for` loop with an update clause is dropped and the update
/// still runs for that iteration.
#[test]
fn test_normalization_drops_trailing_continue_and_keeps_for_update() {
    let out = compile_and_run(
        r#"<?php
for ($i = 0; $i < 3; $i++) {
    echo $i;
    if ($i == $argc) { echo "c"; continue; }
}
echo "|", $i;
"#,
    );

    assert_eq!(out, "01c2|3");
}

/// `do ... while (true)` becomes `while (true)`; the break guard in the middle of the body
/// keeps working and the counter is observed after the loop.
#[test]
fn test_normalization_rewrites_do_while_true() {
    let out = compile_and_run(
        r#"<?php
$i = 0;
do {
    $i++;
    if ($i > 2 + $argc) { break; }
    echo $i;
} while (true);
echo "|", $i;
"#,
    );

    assert_eq!(out, "123|4");
}

/// The trailing `break` of the last `switch` body is dropped, with and without a `default`,
/// and every case still leaves the switch instead of falling through.
#[test]
fn test_normalization_drops_final_switch_break() {
    let out = compile_and_run(
        r#"<?php
function pick($x) {
    switch ($x) {
        case 1: echo "one"; break;
        case 2: echo "two"; break;
        default: echo "many"; break;
    }
    echo ";";
}
function tag($x) {
    switch ($x) {
        case 1: echo "a"; break;
        case 2: echo "b"; break;
    }
    echo "|";
}
pick($argc); pick($argc + 1); pick($argc + 5);
tag($argc); tag($argc + 1); tag($argc + 2);
"#,
    );

    assert_eq!(out, "one;two;many;a|b||");
}

/// `if (!c) { A } else { B }` swaps into `if (c) { B } else { A }`; a side-effecting condition
/// is still evaluated exactly once and the right branch runs for both outcomes.
#[test]
fn test_normalization_swaps_negated_two_way_branches() {
    let out = compile_and_run(
        r#"<?php
function t($v) { echo "t"; return $v; }
if (!($argc > 5)) { echo "small"; } else { echo "big"; }
if (!t($argc > 5)) { echo "A"; } else { echo "B"; }
if (!t($argc == 1)) { echo "C"; } else { echo "D"; }
"#,
    );

    assert_eq!(out, "smalltAtD");
}

/// Trailing bare `return;` statements are dropped from function and method bodies, through
/// `if` branches and a `try` body whose `finally` still runs on the way out.
#[test]
fn test_normalization_drops_trailing_bare_returns() {
    let out = compile_and_run(
        r#"<?php
function greet($n) {
    if ($n > 1) { echo "many"; return; }
    echo "one";
    return;
}
function safe($x) {
    try {
        echo intdiv(4, $x);
        return;
    } finally {
        echo "f";
    }
}
class Runner {
    public function run(int $n): void {
        if ($n > 1) { echo "R"; return; } else { echo "r"; return; }
    }
}
greet($argc); echo "|"; greet($argc + 1); echo "|";
safe($argc); echo "|";
(new Runner())->run($argc); (new Runner())->run($argc + 1);
"#,
    );

    assert_eq!(out, "one|many|4f|rR");
}

/// Mixed shapes in one program: a `while` with a leading guard and an inner
/// `continue`-carrying guard, and an endless `for` wrapping an update-less inner `for`.
#[test]
fn test_normalization_keeps_nested_loop_semantics() {
    let out = compile_and_run(
        r#"<?php
$total = 0;
$i = $argc;
while ($i < 10) {
    if ($i == 6) { break; }
    if ($i % 2 == 0) { $i++; continue; }
    $total += $i;
    $i++;
}
echo $total, "|", $i, "|";
$rows = [];
for ($r = 0; ; $r++) {
    if ($r >= 3) { break; }
    for ($c = 0; $c < 3;) {
        if ($c == $r) { $c++; continue; }
        $rows[] = "$r$c";
        $c++;
    }
}
echo implode(",", $rows);
"#,
    );

    assert_eq!(out, "9|6|01,02,10,12,20,21");
}

/// A `default` written between two cases keeps its trailing `break`: EIR lowering places the
/// default at its source position, so dropping the `break` would fall through into `case 2`.
#[test]
fn test_normalization_keeps_break_of_default_written_between_cases() {
    let out = compile_and_run(
        r#"<?php
function f($x) {
    switch ($x) {
        case 1: echo "a"; break;
        default: echo "d"; break;
        case 2: echo "b"; break;
    }
    echo "|";
}
f($argc); f($argc + 1); f($argc + 2);
"#,
    );

    assert_eq!(out, "a|b|d|");
}

/// Regression for #673: a generator whose every `yield` is unreachable is still a generator, and
/// iterating it finishes instead of hanging.
///
/// PHP decides "is this a generator" SYNTACTICALLY, before any folding, and so does the checker —
/// it types `g()` as `Generator` from the `yield` it can see. The AST passes run after checking
/// and stop rewriting a block at its first terminator, so an unreachable `yield` was dropped.
/// That left the two classifications disagreeing: the caller still drove a `Generator` while
/// lowering had produced an ordinary function returning boxed null, and the `foreach` spun
/// forever. The binary never exited — this test hanging IS the regression.
///
/// Both of PHP's ways to spell an immediately-complete generator are here, because they are
/// destroyed by different passes: `if (false) { yield 1; }` by constant-branch pruning, and the
/// idiomatic `return; yield;` by the stop-at-terminator rule the propagation pass applies first.
///
/// All four declaration forms are covered — function, instance method, static method, closure —
/// because each has its own body-rewriting site and its own signature path, and the closure's
/// return type is re-derived at lowering time rather than read from the checker.
///
/// The rows that must NOT change are asserted alongside: a live generator still yields, a
/// conditional `yield` still runs when its branch is taken, and `getReturn()` still carries a
/// value returned before an unreachable `yield`.
///
/// Every expectation is the host PHP 8.5.10 output for the same fixture.
#[test]
fn test_generator_with_only_unreachable_yields_completes_immediately() {
    let out = compile_and_run(
        r#"<?php
function folded() { if (false) { yield 1; } return; }
function idiomatic() { return; yield; }
function dead_after_return() { return 7; yield 1; }
function declared(): Generator { if (false) { yield 1; } return; }
function live() { yield 1; yield 2; }
function conditional(bool $on) { if ($on) { yield 1; } return; }

class Box {
    public function folded() { if (false) { yield 1; } return; }
    public static function idiomatic() { return; yield; }
}

$closure = function () { if (false) { yield 1; } return; };
$closure2 = function () { return; yield; };

function drain(string $label, $gen): void {
    $seen = [];
    foreach ($gen as $v) { $seen[] = $v; }
    echo $label, "=[", implode(",", $seen), "] ret=", var_export($gen->getReturn(), true), "\n";
}

drain("folded", folded());
drain("idiomatic", idiomatic());
drain("dead_after_return", dead_after_return());
drain("declared", declared());
drain("method", (new Box())->folded());
drain("static", Box::idiomatic());
drain("closure", $closure());
drain("closure2", $closure2());
drain("live", live());
drain("cond-off", conditional(false));
drain("cond-on", conditional(true));

var_dump(iterator_to_array(folded()));
$manual = idiomatic();
var_dump($manual->valid());
var_dump($manual->current());
"#,
    );
    assert_eq!(
        out,
        concat!(
            "folded=[] ret=NULL\n",
            "idiomatic=[] ret=NULL\n",
            "dead_after_return=[] ret=7\n",
            "declared=[] ret=NULL\n",
            "method=[] ret=NULL\n",
            "static=[] ret=NULL\n",
            "closure=[] ret=NULL\n",
            "closure2=[] ret=NULL\n",
            "live=[1,2] ret=NULL\n",
            "cond-off=[] ret=NULL\n",
            "cond-on=[1] ret=NULL\n",
            "array(0) {\n}\n",
            "bool(false)\n",
            "NULL\n",
        )
    );
}

/// Verifies a `break` or `continue` ahead of a `return` in a loop body keeps the code after the
/// loop: a later exit in the body does not make the loop a function exit.
#[test]
fn test_jump_before_return_in_a_loop_keeps_the_code_after_it() {
    let source = r#"<?php
function a(int $n) { do { switch ($n) { case 1: continue 2; } while (true) { return 'loop'; } } while (false); return 'after'; }
function b(int $n) { while (true) { if ($n > 0) { break; } return 'ret'; } return 'broke'; }
function c(int $n) { do { if ($n > 0) { continue; } return 'ret'; } while (false); return 'continued'; }
function d(int $n) { for (;;) { try { if ($n > 0) { break; } return 'ret'; } finally { echo 'f '; } } return 'broke'; }
function e(int $n) { do { try { if ($n > 0) { break; } return 'ret'; } catch (Exception $x) { return 'caught'; } } while (false); return 'broke'; }
function g(int $n) { while (true) { foreach ([1] as $v) { if ($n > 0) { break 2; } } return 'ret'; } return 'broke2'; }
function h(int $n) { do { while (true) { if ($n > 0) { continue 2; } return 'ret'; } } while (false); return 'cont2'; }
function i(int $n) { do { if ($n > 0) { if ($n > 0) { break; } return 'x'; } return 'ret'; } while (false); return 'nested'; }
function j(int $n) { while (true) { switch ($n) { case 1: break 2; default: return 'def'; } return 'r'; } return 'sw'; }
echo a($argc), ' ', a($argc - 1), "\n";
echo b($argc), ' ', b($argc - 1), "\n";
echo c($argc), ' ', c($argc - 1), "\n";
echo d($argc), ' ', d($argc - 1), "\n";
echo e($argc), ' ', e($argc - 1), "\n";
echo g($argc), ' ', g($argc - 1), "\n";
echo h($argc), ' ', h($argc - 1), "\n";
echo i($argc), ' ', i($argc - 1), "\n";
echo j($argc), ' ', j($argc - 1), "\n";
"#;
    let expected = "after loop\nbroke ret\ncontinued ret\nf broke f ret\nbroke ret\nbroke2 ret\ncont2 ret\nnested ret\nsw def\n";
    assert_eq!(compile_and_run(source), expected);
    assert_eq!(without_ir_opt(|| compile_and_run(source)), expected);
}

/// Verifies code after a `switch` survives a `break` nested in a case, and code after a `try`
/// or ahead of a `finally` never moves into the protected body.
#[test]
fn test_tail_sinking_keeps_every_path_and_leaves_protected_bodies_alone() {
    let source = r#"<?php
function boom(int $n): void { if ($n > 0) { throw new Exception('b'); } }
function a(int $n) { switch ($n) { case 1: if ($n) { break; } default: echo 'd '; } return 'v'; }
function b(int $n) { switch ($n) { case 1: if (true) { $x = 730; break; } default: $x = 733; } return "v$x"; }
function c(int $n) { try { boom(0); echo 't '; } catch (Exception $e) { return 'caught'; } boom($n); return 'x'; }
function d(int $n) { switch ($n) { case 9: echo 'nine '; break; default: try { echo 't '; } finally { echo 'f '; } } echo 'tail '; return 'v'; }
function e(int $n) { switch ($n) { case 9: echo 'nine '; break; default: try { boom(0); echo 't '; } catch (Exception $x) { return 'caught'; } } boom($n); return 'v'; }
function f(int $n) { switch ($n) { case 9: echo 'nine '; break; default: if ($n > 0) { echo 'pos '; } } return 'v'; }
echo a($argc), '|', a($argc - 1), "\n";
echo b($argc), '|', b($argc - 1), "\n";
try { echo c($argc); } catch (Exception $x) { echo 'out'; } echo "\n";
echo d($argc - 1), "\n";
try { echo e($argc); } catch (Exception $x) { echo 'out'; } echo "\n";
echo f($argc - 1), '|', f($argc), "\n";
"#;
    let expected = "v|d v\nv730|v733\nt out\nt f tail v\nt out\nv|pos v\n";
    assert_eq!(compile_and_run(source), expected);
    assert_eq!(without_ir_opt(|| compile_and_run(source)), expected);
}

/// Builds one function per case and per way of discarding its value, each wrapping the expression in
/// a `try`, and prints a line per case with the class that was caught in every form (`R`
/// RuntimeException, `T` TypeError, `D` DivisionByZeroError, `A` ArithmeticError, `W`
/// ErrorException, `n` nothing). php -n prints the same five letters on each line.
fn operator_throw_matrix(preamble: &str, cases: &[(&str, &str, &str, char)]) -> (String, String) {
    let forms = [
        "{e};",
        "$x = {e}; echo \"\";",
        "$x = {e};",
        "if ({e}) {}",
        "if ({e}) { $y = 1; } else { $y = 2; }",
    ];
    let mut source = format!(
        "<?php\n{preamble}function t(Throwable $t): string {{ return $t instanceof TypeError ? \"T\" : ($t instanceof DivisionByZeroError ? \"D\" : ($t instanceof ArithmeticError ? \"A\" : ($t instanceof ErrorException ? \"W\" : \"R\"))); }}\n"
    );
    let mut calls = String::new();
    let mut expected = String::new();
    for (index, (expr, a, b, caught)) in cases.iter().enumerate() {
        for (form, template) in forms.iter().enumerate() {
            let statement = template.replace("{e}", expr);
            source.push_str(&format!(
                "function c{index}_{form}(mixed $a, mixed $b): void {{ try {{ {statement} echo \"n\"; }} catch (Throwable $t) {{ echo t($t); }} }}\n"
            ));
            calls.push_str(&format!("c{index}_{form}({a}, {b}); "));
        }
        calls.push_str("echo \"\\n\";\n");
        expected.push_str(&caught.to_string().repeat(forms.len()));
        expected.push('\n');
    }
    source.push_str(&calls);
    (source, expected)
}

/// An operator that can throw because of what its operands are at run time keeps the `catch`
/// around it, whatever happens to its value.
#[test]
fn test_operators_that_can_throw_keep_their_catch() {
    let mut cases: Vec<(String, &str, &str, char)> = Vec::new();
    for op in ["==", "!=", "<", "<=", ">", ">=", "<=>"] {
        cases.push((format!("$a {op} $b"), "new S", "\"x\"", 'R'));
    }
    for op in ["+", "-", "*", "/", "%", "**", "<<", ">>"] {
        cases.push((format!("$a {op} $b"), "[]", "1", 'T'));
        cases.push((format!("$a {op} $b"), "\"abc\"", "1", 'T'));
    }
    for op in ["/", "%"] {
        cases.push((format!("$a {op} $b"), "1", "0", 'D'));
    }
    for op in ["<<", ">>"] {
        cases.push((format!("$a {op} $b"), "1", "-1", 'A'));
    }
    for (expr, a, b, caught) in [
        ("-$a", "[]", "0", 'T'),
        ("~$a", "[]", "0", 'T'),
        ("$a . $b", "new S", "\"\"", 'R'),
        ("\"v$a\"", "new S", "0", 'R'),
        ("(string) $a", "new S", "0", 'R'),
    ] {
        cases.push((expr.to_string(), a, b, caught));
    }
    let cases: Vec<(&str, &str, &str, char)> = cases.iter().map(|(e, a, b, c)| (e.as_str(), *a, *b, *c)).collect();
    let (source, expected) = operator_throw_matrix(
        "class S { function __toString(): string { throw new RuntimeException(\"toString\"); } }\n",
        &cases,
    );
    assert_eq!(compile_and_run(&source), expected);
}

/// A warning an error handler turns into an exception is a throw too.
#[test]
fn test_operator_warnings_turned_into_exceptions_keep_their_catch() {
    let (source, expected) = operator_throw_matrix(
        "set_error_handler(function (int $no, string $msg) { throw new ErrorException($msg); });\nclass P { public $v = 1; }\n",
        &[
            ("$a + $b", "\"5a\"", "1", 'W'),
            ("-$a", "\"5a\"", "0", 'W'),
            ("(string) $a", "[]", "0", 'W'),
            ("$a . $b", "[]", "\"\"", 'W'),
            ("\"v$a\"", "[]", "0", 'W'),
            ("$a == $b", "new P", "1", 'W'),
        ],
    );
    assert_eq!(compile_and_run(&source), expected);
}

/// A `++`/`--` of an array and a `switch` whose comparison runs `__toString` keep
/// their `catch`, and a `switch` of empty cases still evaluates what it compares.
#[test]
fn test_increment_and_switch_that_can_throw_keep_their_catch() {
    let out = compile_and_run(
        r#"<?php
class S { function __toString(): string { throw new RuntimeException("ts"); } }
class N { public $n; public static $s; }
function v(string $json) { return json_decode($json, true); }
function c(Throwable $t): string { return $t instanceof TypeError ? "T" : "R"; }
function inc_pre($a) { try { ++$a; echo "n"; } catch (\Throwable $t) { echo c($t); } }
function inc_post($a) { try { $a++; echo "n"; } catch (\Throwable $t) { echo c($t); } }
function dec_pre($a) { try { --$a; echo "n"; } catch (\Throwable $t) { echo c($t); } }
function dec_post($a) { try { $a--; echo "n"; } catch (\Throwable $t) { echo c($t); } }
function inc_prop($o) { try { $o->n++; echo "n"; } catch (\Throwable $t) { echo c($t); } }
function inc_static() { try { N::$s++; echo "n"; } catch (\Throwable $t) { echo c($t); } }
function inc_element(array $a) { try { $a[0]++; echo "n"; } catch (\Throwable $t) { echo c($t); } }
function sw_empty($a) { try { switch ($a) { case "x": break; } echo "n"; } catch (\Throwable $t) { echo c($t); } }
function sw_bare($a) { try { switch ($a) { case "x": } echo "n"; } catch (\Throwable $t) { echo c($t); } }
function sw_default($a) { try { switch ($a) { case "x": break; default: break; } echo "n"; } catch (\Throwable $t) { echo c($t); } }
foreach ([[], [1], 1] as $v) { inc_pre($v); inc_post($v); dec_pre($v); dec_post($v); echo "\n"; }
$o = new N; $o->n = v("[]"); N::$s = v("[]");
inc_prop($o); inc_static(); inc_element(v("[[]]")); inc_element(v("[1]")); echo "\n";
foreach ([new S, "x", 1] as $v) { sw_empty($v); sw_bare($v); sw_default($v); echo "\n"; }
function label(int $i): int { echo "l$i "; return $i; }
function boom(): int { throw new LogicException("b"); }
function sw_calls(int $a) { switch ($a) { case label(1): case label(2): break; case label(3): } echo "n "; }
function sw_boom(int $a) { try { switch ($a) { case boom(): break; } echo "n"; } catch (\Throwable $t) { echo c($t); } }
function sw_throw(int $a) { try { switch ($a) { case throw new LogicException("e"): break; } echo "n"; } catch (\Throwable $t) { echo c($t); } }
sw_calls(2); sw_calls(9); echo "\n"; sw_boom(1); sw_throw(1); echo "\n";
"#,
    );
    assert_eq!(out, "TTTT\nTTTT\nnnnn\nTTTn\nRRR\nnnn\nnnn\nl1 l2 n l1 l2 l3 n \nRR\n");
}
