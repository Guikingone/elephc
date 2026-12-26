//! Purpose:
//! Regression tests for overrides whose return travels in another representation than the one the
//! caller, typed at an ancestor or an interface, reads.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - A declared `array` result is a boxed cell and an `iterable` one a raw pointer, so a caller
//!   typed `iterable` read an `array` override as null; a generator body returned a raw object
//!   where a `mixed` ancestor promises a cell.
//! - Expected outputs are those of php 8.5; every program must end with a clean heap.

use crate::support::*;

/// Runs `source` and requires php's output and a clean heap.
fn assert_like_php(source: &str, expected: &str) {
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "stdout: {} stderr: {}", out.stdout, out.stderr);
    assert_eq!(out.stdout, expected);
    assert!(out.stderr.contains("leak summary: clean"), "{}", out.stderr);
}

/// `yield from` the `iterable` result of an interface method implemented with `array`, a generator
/// and an iterator, through a decorator: Symfony's `TraceableValueResolver`.
#[test]
fn test_traced_iterable_resolver_forwards_array_and_generator_results() {
    assert_like_php(
        r##"<?php interface VR { public function resolve(string $r, array $a): iterable; }
class Arr implements VR { public function resolve(string $r, array $a): array { return $r === "x" ? [$r, "arr"] : []; } }
class Gen implements VR { public function resolve(string $r, array $a): iterable { if ($r !== "x") return; yield $r; yield "gen"; } }
class GenT implements VR { public function resolve(string $r, array $a): Generator { yield from $a; } }
class It implements VR { public function resolve(string $r, array $a): ArrayIterator { return new ArrayIterator($a); } }
class SW { public array $l = []; function start(string $n, string $c) { $this->l[] = $n; } function stop(string $n) { $this->l[] = "-" . $n; } }
class Tr implements VR { public function __construct(private VR $inner, private SW $stopwatch) {}
  public function resolve(string $r, array $a): iterable { $m = $this->inner::class . '::' . __FUNCTION__; $this->stopwatch->start($m, 'x');
    yield from $this->inner->resolve($r, $a);
    $this->stopwatch->stop($m); } }
$sw = new SW; foreach ([new Arr, new Gen, new GenT, new It] as $i) foreach (["x", "y"] as $r) foreach ((new Tr(new Tr($i, $sw), $sw))->resolve($r, [1, "k" => 2]) as $k => $v) echo $k, "=>", $v, " ";
echo count($sw->l), "\n";"##,
        r##"0=>x 1=>arr 0=>x 1=>gen 0=>1 k=>2 0=>1 k=>2 0=>1 k=>2 0=>1 k=>2 32
"##,
    );
}

/// Every use of an `iterable` result (loop, forward, spread, `iterator_to_array()`, callable) over
/// every kind of implementation, through interfaces, abstract and concrete parents.
#[test]
fn test_iterable_methods_overridden_with_array_generator_and_iterator() {
    assert_like_php(
        r##"<?php
interface VR { public function r(int $n): iterable; public static function s(int $n): iterable; }
class A implements VR { public function r(int $n): array { return $n > 1 ? [$n, "s$n"] : []; } public static function s(int $n): array { return ["k" => $n]; } }
class H implements VR { public function r(int $n): array { return ["k" => $n, 7 => "z"]; } public static function s(int $n): iterable { yield $n; } }
class G implements VR { public function r(int $n): iterable { yield $n; yield "g"; } public static function s(int $n): Generator { yield $n; } }
class I implements VR { public function r(int $n): ArrayIterator { return new ArrayIterator([$n]); } public static function s(int $n): Iterator { return new ArrayIterator([$n]); } }
class AI implements VR { public function r(int $n): iterable { return [$n]; } public static function s(int $n): iterable { return new ArrayIterator([$n]); } }
abstract class P { abstract public function r(int $n): iterable; public function all(int $n) { foreach ($this->r($n) as $k => $v) echo "$k=$v,"; } }
class PA extends P { public function r(int $n): array { return [$n]; } }
class PG extends P { public function r(int $n): iterable { yield $n; } }
class PB { public function r(int $n): iterable { yield $n; } }
class PC extends PB { public function r(int $n): array { return ["c" => $n]; } }
class PD extends PC { public function r(int $n): array { return parent::r($n) + ["d" => 1]; } }
function takes(iterable $i, string $l) { echo $l; foreach ($i as $k => $v) echo $k, "=", $v, " "; }
function fwd(VR $v, int $n): iterable { return $v->r($n); }
function yf(VR $v, int $n): iterable { yield "first"; yield from $v->r($n); }
function sum(...$a) { return count($a); }
function run(VR $v, int $n) {
  foreach ($v->r($n) as $k => $x) echo $k, ":", $x, " ";
  takes($v->r($n), "T"); takes(fwd($v, $n), "F"); takes(yf($v, $n), "Y");
  $r = $v->r($n); echo is_array($r) ? "arr" : "obj", is_iterable($r) ? "i" : "-";
  if ($r instanceof Traversable) { echo count(iterator_to_array($r, false)); } else { echo count($r); }
  echo json_encode(iterator_to_array($v->r($n))), json_encode([...$v->r($n)]), " ";
  foreach ($v::s($n) as $k => $x) echo $k, "/", $x; echo "\n";
}
foreach ([new A, new H, new G, new I, new AI] as $v) { run($v, $argc + 1); } run(new A, $argc);
(new PA)->all(3); (new PG)->all(4); foreach ([new PB, new PC, new PD] as $b) { foreach ($b->r(5) as $k => $v) echo "$k=$v;"; }
echo (new A)->r(4)[1], (new PC)->r(6)["c"], (new PD)->r(6)["d"], count((new PA)->r(1)), "\n";
$c = [new H, 'r']; foreach ($c(8) as $k => $v) echo $k, $v; foreach (call_user_func([new A, 'r'], 9) as $v) echo $v; $f = (new G)->r(...); foreach ($f(3) as $v) echo $v;
$m = 'r'; foreach ((new A)->$m(2) as $v) echo $v; array_map(fn(VR $x) => print(count([...$x->r(2)])), [new A, new G]);"##,
        r##"0:2 1:s2 T0=2 1=s2 F0=2 1=s2 Y0=first 0=2 1=s2 arri2[2,"s2"][2,"s2"] k/2
k:2 7:z Tk=2 7=z Fk=2 7=z Y0=first k=2 7=z arri2{"k":2,"7":"z"}{"k":2,"0":"z"} 0/2
0:2 1:g T0=2 1=g F0=2 1=g Y0=first 0=2 1=g obji2[2,"g"][2,"g"] 0/2
0:2 T0=2 F0=2 Y0=first 0=2 obji1[2][2] 0/2
0:2 T0=2 F0=2 Y0=first 0=2 arri1[2][2] 0/2
TFY0=first arri0[][] k/1
0=3,0=4,0=5;c=5;c=5;d=1;s4611
k87z9s93g2s222"##,
    );
}

/// php reads `iterable` as `array|Traversable`: an override may declare either one.
#[test]
fn test_array_or_traversable_methods_accept_iterable_overrides() {
    assert_like_php(
        r##"<?php
interface VR { public function r(int $n): array|Traversable; public static function s(int $n): array|Traversable; }
class A implements VR { public function r(int $n): array { return $n > 1 ? [$n, "s$n"] : []; } public static function s(int $n): array { return ["k" => $n]; } }
class H implements VR { public function r(int $n): array { return ["k" => $n, 7 => "z"]; } public static function s(int $n): iterable { yield $n; } }
class G implements VR { public function r(int $n): iterable { yield $n; yield "g"; } public static function s(int $n): Generator { yield $n; } }
class I implements VR { public function r(int $n): ArrayIterator { return new ArrayIterator([$n]); } public static function s(int $n): Iterator { return new ArrayIterator([$n]); } }
class AI implements VR { public function r(int $n): iterable { return [$n]; } public static function s(int $n): iterable { return new ArrayIterator([$n]); } }
abstract class P { abstract public function r(int $n): array|Traversable; public function all(int $n) { foreach ($this->r($n) as $k => $v) echo "$k=$v,"; } }
class PA extends P { public function r(int $n): array { return [$n]; } }
class PG extends P { public function r(int $n): iterable { yield $n; } }
class PB { public function r(int $n): array|Traversable { yield $n; } }
class PC extends PB { public function r(int $n): array { return ["c" => $n]; } }
class PD extends PC { public function r(int $n): array { return parent::r($n) + ["d" => 1]; } }
function takes(iterable $i, string $l) { echo $l; foreach ($i as $k => $v) echo $k, "=", $v, " "; }
function fwd(VR $v, int $n): iterable { return $v->r($n); }
function yf(VR $v, int $n): iterable { yield "first"; yield from $v->r($n); }
function sum(...$a) { return count($a); }
function run(VR $v, int $n) {
  foreach ($v->r($n) as $k => $x) echo $k, ":", $x, " ";
  takes($v->r($n), "T"); takes(fwd($v, $n), "F"); takes(yf($v, $n), "Y");
  $r = $v->r($n); echo is_array($r) ? "arr" : "obj", is_iterable($r) ? "i" : "-";
  if ($r instanceof Traversable) { echo count(iterator_to_array($r, false)); } else { echo count($r); }
  echo json_encode(iterator_to_array($v->r($n))), json_encode([...$v->r($n)]), " ";
  foreach ($v::s($n) as $k => $x) echo $k, "/", $x; echo "\n";
}
foreach ([new A, new H, new G, new I, new AI] as $v) { run($v, $argc + 1); } run(new A, $argc);
(new PA)->all(3); (new PG)->all(4); foreach ([new PB, new PC, new PD] as $b) { foreach ($b->r(5) as $k => $v) echo "$k=$v;"; }
echo (new A)->r(4)[1], (new PC)->r(6)["c"], (new PD)->r(6)["d"], count((new PA)->r(1)), "\n";
$c = [new H, 'r']; foreach ($c(8) as $k => $v) echo $k, $v; foreach (call_user_func([new A, 'r'], 9) as $v) echo $v; $f = (new G)->r(...); foreach ($f(3) as $v) echo $v;
$m = 'r'; foreach ((new A)->$m(2) as $v) echo $v; array_map(fn(VR $x) => print(count([...$x->r(2)])), [new A, new G]);"##,
        r##"0:2 1:s2 T0=2 1=s2 F0=2 1=s2 Y0=first 0=2 1=s2 arri2[2,"s2"][2,"s2"] k/2
k:2 7:z Tk=2 7=z Fk=2 7=z Y0=first k=2 7=z arri2{"k":2,"7":"z"}{"k":2,"0":"z"} 0/2
0:2 1:g T0=2 1=g F0=2 1=g Y0=first 0=2 1=g obji2[2,"g"][2,"g"] 0/2
0:2 T0=2 F0=2 Y0=first 0=2 obji1[2][2] 0/2
0:2 T0=2 F0=2 Y0=first 0=2 arri1[2][2] 0/2
TFY0=first arri0[][] k/1
0=3,0=4,0=5;c=5;c=5;d=1;s4611
k87z9s93g2s222"##,
    );
}

/// A generator overriding a `mixed` method hands back a boxed object.
#[test]
fn test_mixed_methods_overridden_with_a_generator_or_a_string() {
    assert_like_php(
        r##"<?php class P { function r(int $n): mixed { return $n; } static function s(int $n): mixed { return $n; } static function t(int $n) { return static::s($n); } } class G extends P { function r(int $n): Generator { yield $n; } static function s(int $n): Generator { yield $n; } } class U extends P { function r(int $n): string { return "s$n"; } static function s(int $n): string { return "t$n"; } }
function f(P $p, int $n) { $r = $p->r($n); if (is_int($r) || is_string($r)) echo $r; else foreach ($r as $x) echo "g", $x; $r = $p::s($n); if (is_int($r) || is_string($r)) echo $r; else foreach ($r as $x) echo "g", $x; $r = $p::t($n); if (is_int($r) || is_string($r)) echo $r; else foreach ($r as $x) echo "g", $x; }
f(new P, 1); f(new G, 3); f(new U, 4); foreach ((new G)->r(8) as $x) echo $x; echo (new G)->r(9)->current();"##,
        r##"111g3g3g3s4t4t489"##,
    );
}

/// `static::m()` and `$object::m()` read a static override in the ancestor's representation.
#[test]
fn test_static_overrides_return_what_the_ancestor_callers_read() {
    assert_like_php(
        r##"<?php class P { static function s(int $n): mixed { return $n; } static function t(int $n) { return static::s($n); } static function i(int $n): iterable { return [$n]; } static function j(int $n) { foreach (static::i($n) as $x) echo "[$x]"; } }
class G extends P { static function s(int $n): Generator { yield $n; } static function i(int $n): iterable { yield $n; } }
class U extends P { static function s(int $n): string { return "t$n"; } static function i(int $n): array { return ["u$n"]; } }
class V extends P { static function s(int $n): int { return $n * 2; } static function i(int $n): ArrayIterator { return new ArrayIterator(["v"]); } }
function show(mixed $r) { if (is_iterable($r)) foreach ($r as $x) echo "g", $x; else echo $r; echo " "; }
function f(P $p, int $n) { show($p::s($n)); show($p::t($n)); $p::j($n); show($p::i($n)); }
f(new P, 1); f(new G, 3); f(new U, 4); f(new V, 5); echo U::s(1), V::s(2); foreach (G::s(8) as $x) echo $x;"##,
        r##"1 1 [1]g1 g3 g3 [3]g3 t4 t4 [u4]gu4 10 10 [v]gv t148"##,
    );
}

/// `$object::m()` runs the method of the object's class, and `static` is that class.
#[test]
fn test_static_call_on_an_object_runs_its_class_override() {
    assert_like_php(
        r##"<?php class P { static function s(int $n): int { return $n; } static function t(): string { return static::class; } } class U extends P { static function s(int $n): int { return $n * 2; } } function f(P $p) { echo $p::s(4), $p::t(), "
"; } f(new P); f(new U); $u = $argc > 0 ? new U : new P; echo $u::s(5), $u::t(); class H { public function __construct(public P $p) {} function r() { return $this->p::s(6) . $this->p::t(); } } echo (new H(new U))->r();"##,
        r##"4P
8U
10U12U"##,
    );
}

/// An untyped parameter of a static override receives what an ancestor-typed call passes.
#[test]
fn test_untyped_static_override_parameter_keeps_the_ancestor_storage() {
    assert_like_php(
        r##"<?php class P { static function s(string $n): string { return "p$n"; } static function t(string $n) { return static::s($n); } } class U extends P { static function s($n): string { return "u" . $n . strlen($n); } } function f(P $p) { echo $p->s("abc"), $p->t("de"), "
"; } f(new P); f(new U); echo U::t("q"); $o = [new U, "s"]; echo $o("w"); echo call_user_func(["U", "s"], "y"); "##,
        r##"pabcpde
uabc3ude2
uq1uw1uy1"##,
    );
}
