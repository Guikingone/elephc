//! Purpose:
//! Regression tests for the values a `catch` or `finally` reads from locals the `try` body wrote.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - A throw leaves the body between any two statements, so a local may hold its entry value or
//!   any value the body gave it, whatever type the body gives it last.
//! - `$argc` (1 here) decides at run time whether the body throws; each function also runs without
//!   the throw. Expected outputs are those of php 8.5.

use crate::support::*;

/// Runs `source` and requires php's output and a clean heap.
fn assert_like_php(source: &str, expected: &str) {
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "stdout: {} stderr: {}", out.stdout, out.stderr);
    assert_eq!(out.stdout, expected);
    assert!(out.stderr.contains("leak summary: clean"), "{}", out.stderr);
}

/// A handler that renders, rethrows and inspects its result in a `finally`, nested as an HTTP
/// kernel nests its error sub-request.
#[test]
fn test_kernel_shaped_handler_rethrows_through_a_finally() {
    assert_like_php(
        r##"<?php
interface RE extends Throwable {}
class HE extends RuntimeException { function code2() { return 404; } }
class Stack2 { public array $r = []; function push($x): void { $this->r[] = $x; } function pop() { return array_pop($this->r); } }
class Resp { public ?Closure $cb = null; function __construct(public string $b) {} }
class SResp extends Resp { function getCallback(): ?Closure { return $this->cb; } function setCallback(callable $c): static { $this->cb = $c(...); return $this; } }
class Ev { public ?Resp $resp = null; function __construct(public K $k, public string $req, private Throwable $t) {} function getThrowable(): Throwable { return $this->t; } function setThrowable(Throwable $t): void { $this->t = $t; } }
class K {
  public array $l = [];
  function __construct(protected Stack2 $s, private bool $all = true) {}
  function handle(string $req, int $type = 1, bool $catch = true): Resp {
    $this->s->push($req); $response = null;
    try { return $response = $this->raw($req, $type, $meta); }
    catch (\Throwable $e) {
      if ($e instanceof \Error && !$this->all) throw $e;
      if ($e instanceof RE) { $e = new HE($e->getMessage(), 0, $e); }
      if (false === $catch) { $this->finish($req, $type, $meta); throw $e; }
      return $response = $this->ht($e, $req, $type, $meta);
    } finally {
      $this->s->pop();
      if ($response instanceof SResp && $callback = $response->getCallback()) { $st = $this->s; $response->setCallback(static function () use ($req, $callback, $st) { $st->push($req); try { $callback(); } finally { $st->pop(); } }); }
    }
  }
  private function finish(string $r, int $t, ?array $m = null): void { echo "finish $r;"; }
  private function raw(string $r, int $t, ?array &$m = null): Resp { $m = ["r" => $r]; if ($r === "ok") return new Resp("fine"); if ($r === "stream") { $x = new SResp("st"); $x->cb = function () { echo "cb;"; }; return $x; } if ($r === "err") throw new TypeError("type " . $r); throw new HE("raw " . $r); }
  private function ht(\Throwable $e, string $req, int $type, ?array $m = null): Resp {
    $ev = new Ev($this, $req, $e); foreach ($this->l as $l) $l($ev); $e = $ev->getThrowable();
    if (!$ev->resp) { $this->finish($req, $type, $m); throw $e; }
    try { return $ev->resp; } catch (\Throwable $e) { if ($e instanceof \Error && !$this->all) throw $e; return $ev->resp; }
  }
}
class L { function __construct(private string $sub) {} function on(Ev $event): void { $throwable = $event->getThrowable();
  try { $response = $event->k->handle($this->sub, 2, false); }
  catch (\Exception $e) { echo "log ", $e->getMessage(), ";"; $prev = $e; do { if ($throwable === $wrapper = $prev) throw $e; } while ($prev = $wrapper->getPrevious());
    $prev = new \ReflectionProperty($wrapper instanceof \Exception ? \Exception::class : \Error::class, 'previous'); $prev->setValue($wrapper, $throwable); throw $e; }
  $event->resp = $response; } }
foreach ([["ok", "ok"], ["stream", "ok"], ["bad", "ok"], ["bad", "bad2"], ["err", "ok"], ["err", "err"], ["bad", "err"], ["err", "bad"]] as [$m, $s]) {
  $k = new K(new Stack2); $k->l[] = [new L($s), 'on'];
  try { $r = $k->handle($m); echo $r->b; if ($r instanceof SResp) ($r->getCallback())(); } catch (Throwable $e) { echo get_class($e), ":", $e->getMessage(), " prev=", $e->getPrevious()?->getMessage(); }
  echo "\n";
}"##,
        r##"fine
stcb;
fine
finish bad2;log raw bad2;HE:raw bad2 prev=raw bad
fine
finish err;TypeError:type err prev=
finish err;TypeError:type err prev=
finish bad;log raw bad;HE:raw bad prev=type err
"##,
    );
}

/// An object local that is `null` on some of the paths into the handler.
#[test]
fn test_handler_reads_an_object_local_that_may_be_null() {
    assert_like_php(
        r##"<?php class R { public $b = 1; } class SR extends R {} function raw(int $n): R { if ($n) throw new Exception("x$n"); return new R; } function boom(int $n) { if ($n) throw new Exception("b$n"); } function o(int $n) { $r = null; try { $r = raw(0); boom($n); $r = null; $r = raw($n); } catch (Exception $e) { var_dump($r === null, $r?->b, $r instanceof R); } } o($argc); o(0);
function o1(int $n) { $r = null; try { $r = raw($n); } catch (Exception $e) { var_dump($r === null, isset($r), $r?->b, $r instanceof R, $r instanceof SR); echo $r ? "T" : "F"; } } o1($argc); o1(0);
function o2(int $n) { $r = new R; try { boom($n - 1); $r = null; boom($n); $r = raw(0); } catch (Exception $e) { var_dump($r === null); echo $r ? "T" : "F"; } } o2($argc);"##,
        r##"bool(false)
int(1)
bool(true)
bool(true)
bool(false)
NULL
bool(false)
bool(false)
Fbool(true)
F"##,
    );
}

/// A string, int or array local that is `null`, or another scalar, on some of those paths.
#[test]
fn test_handler_reads_scalars_and_arrays_that_may_be_null() {
    assert_like_php(
        r##"<?php class R { public $b = 1; } class SR extends R {} function raw(int $n): R { if ($n) throw new Exception("x$n"); return new R; } function boom(int $n) { if ($n) throw new Exception("b$n"); } function s(int $n) { $r = null; try { $r = "s" . $n; boom(0); $r = null; boom($n); $r = "z"; } finally { var_dump($r); } } try { s($argc); } catch (Exception $e) { echo "c
"; }
function a(int $n) { $r = null; try { boom($n); $r = [1, $n]; } catch (Exception $e) { var_dump($r); var_dump(is_array($r)); foreach ($r ?? [] as $x) echo $x; } } a($argc); a(0);
function i(int $n) { $r = null; try { boom($n); $r = $n; } catch (Exception $e) { var_dump($r); } var_dump($r); } i($argc); i(0);
function fl(int $n) { $r = 5; try { $r = "a$n"; boom($n); $r = 7; } catch (Exception $e) { var_dump($r); } finally { var_dump($r); } } fl($argc); fl(0);
function ar(int $n) { $r = [1]; try { $r = ["k" => "v$n"]; boom($n); $r = [2]; } catch (Exception $e) { var_dump($r); } } ar($argc);"##,
        r##"NULL
c
NULL
bool(false)
NULL
NULL
int(0)
string(2) "a1"
string(2) "a1"
int(7)
array(1) {
  ["k"]=>
  string(2) "v1"
}
"##,
    );
}

/// Handlers nested in each other, in a loop, and after a `catch` that assigns the local.
#[test]
fn test_nested_and_looping_handlers_see_every_path() {
    assert_like_php(
        r##"<?php class R { public $b = 1; } class SR extends R {} function raw(int $n): R { if ($n) throw new Exception("x$n"); return new R; } function boom(int $n) { if ($n) throw new Exception("b$n"); } function n(int $n) { $r = null; try { try { $r = raw($n); } finally { echo $r === null ? "N" : "O"; } } catch (Exception $e) { echo $r === null ? "N" : "O"; } echo $r === null ? "N" : "O", "
"; } n($argc); n(0);
function l(int $n) { for ($i = 0; $i < 3; $i++) { $r = null; try { $r = raw($i % 2 ? $n : 0); } catch (Exception $e) { echo "c"; } finally { echo $r instanceof R ? "O" : "N"; } echo $r?->b ?? "-"; } echo "
"; } l($argc);
function cc(int $n) { $r = null; try { boom($n); } catch (Exception $e) { $r = raw(0); boom($n); } finally { echo $r instanceof R ? "O" : "N"; } } try { cc($argc); } catch (Exception $e) { echo "c
"; }
function cb(int $n) { $r = null; try { boom($n); } catch (Exception $e) { $r = raw($n); } finally { echo $r instanceof R ? "O" : "N"; } } try { cb($argc); } catch (Exception $e) { echo "c
"; }
class P { public ?R $p = null; } function pp(int $n) { $o = new P; $r = null; try { return $r = raw($n); } catch (Exception $e) { $o->p = $r; var_dump($o->p); return null; } } pp($argc);"##,
        r##"NNN
OO
O1cN-O1
Oc
Nc
NULL
"##,
    );
}

/// Another class, another scalar, an unset local, a reference, a static, a global, a closure
/// and a generator.
#[test]
fn test_handler_reads_a_local_reassigned_to_another_type() {
    assert_like_php(
        r##"<?php function boom(int $n) { if ($n) throw new Exception("b$n"); } class A { public $x = 1; function m() { return "A" . $this->x; } } class B { public $y = "q"; function m() { return "B" . $this->y; } }
function cls(int $n) { $r = new A; try { boom($n); $r = new B; } catch (Exception $e) { echo $r->m(), get_class($r); } echo $r->m(), "
"; } cls($argc); cls(0);
function arr(int $n) { $r = [1, 2]; try { boom($n); $r = ["a", "b"]; } catch (Exception $e) { var_dump($r); } var_dump($r); } arr($argc); arr(0);
function arh(int $n) { $r = [1, 2]; try { boom($n); $r = ["k" => "b"]; } catch (Exception $e) { var_dump($r); foreach ($r as $k => $v) echo $k, $v; } echo count($r), "
"; } arh($argc); arh(0);
function app(int $n) { $r = [1]; try { $r[] = "x"; boom($n); $r["k"] = 2.5; } catch (Exception $e) { var_dump($r); $r[] = 3; } finally { echo count($r); } var_dump($r); } app($argc); app(0);
function bi(int $n) { $r = true; try { $r = 5; boom($n); $r = false; } catch (Exception $e) { var_dump($r); } var_dump($r); } bi($argc); bi(0);
function fi(int $n) { $r = 1.5; try { $r = 5; boom($n); $r = 2.5; } finally { var_dump($r); } } try { fi($argc); } catch (Exception $e) {} fi(0);
function un(int $n) { try { $q = "s$n"; boom($n); $q = null; } catch (Exception $e) { var_dump($q); } var_dump($q); } un($argc); un(0);
function un2(int $n) { try { $q = "s$n"; unset($q); boom($n); $q = 4; } catch (Exception $e) { var_dump(isset($q)); } var_dump($q ?? "none"); } un2($argc); un2(0);
function rf(int $n) { $r = null; $z = &$r; try { $z = "s$n"; boom($n); $r = 3; } catch (Exception $e) { var_dump($r); } var_dump($z); } rf($argc); rf(0);
function st(int $n) { static $s = null; try { $s = $s === null ? new A : $s; boom($n); $s = null; } catch (Exception $e) { var_dump($s === null); } } st($argc); st(0); st($argc);
$g = null; try { $g = new A; boom($argc); $g = null; } catch (Exception $e) { echo $g->m(), "
"; }
$h = null; $f = function () use ($argc, &$h) { $l = null; try { $l = new B; $h = $l; boom($argc); } finally { echo $l->m(), $h->m(); $l = null; } }; try { $f(); } catch (Exception $e) { echo "c
"; }
function gen(int $n) { $r = null; try { $r = new A; yield 1; boom($n); $r = null; yield 2; } catch (Exception $e) { yield $r->m(); } finally { echo $r === null ? "N" : "O"; } } foreach (gen($argc) as $v) echo $v; foreach (gen(0) as $v) echo $v; echo "
";"##,
        r##"A1AA1
Bq
array(2) {
  [0]=>
  int(1)
  [1]=>
  int(2)
}
array(2) {
  [0]=>
  int(1)
  [1]=>
  int(2)
}
array(2) {
  [0]=>
  string(1) "a"
  [1]=>
  string(1) "b"
}
array(2) {
  [0]=>
  int(1)
  [1]=>
  int(2)
}
01122
1
array(2) {
  [0]=>
  int(1)
  [1]=>
  string(1) "x"
}
3array(3) {
  [0]=>
  int(1)
  [1]=>
  string(1) "x"
  [2]=>
  int(3)
}
3array(3) {
  [0]=>
  int(1)
  [1]=>
  string(1) "x"
  ["k"]=>
  float(2.5)
}
int(5)
int(5)
bool(false)
int(5)
float(2.5)
string(2) "s1"
string(2) "s1"
NULL
bool(false)
string(4) "none"
int(4)
string(2) "s1"
string(2) "s1"
int(3)
bool(false)
bool(false)
A1
BqBqc
1A1O12N
"##,
    );
}

/// An array whose layout changes in place while the body fills it.
#[test]
fn test_handler_reads_an_array_grown_in_the_body() {
    assert_like_php(
        r##"<?php function boom(int $n) { if ($n) throw new Exception("b$n"); } class A { public $x = 1; }
function p1(int $n) { $r = [1, 2]; try { boom($n); $r[] = "x"; } catch (Exception $e) { var_dump($r); $r[] = "after"; } var_dump($r); } p1($argc); p1(0);
function p2(int $n) { $r = [1, 2]; try { boom($n); $r["k"] = "x"; } catch (Exception $e) { var_dump($r); $r[] = "after"; } var_dump($r); } p2($argc); p2(0);
function p3(int $n) { $r = []; try { $r[] = "a"; boom($n); $r["k"] = new A; } catch (Exception $e) { var_dump($r); $r["z"] = 1; } finally { echo count($r); } var_dump($r); } p3($argc); p3(0);
function p4(int $n) { $r = []; try { boom($n); $r["k"] = "x"; } catch (Exception $e) { foreach ($r as $k => $v) echo $k, $v; var_dump($r); $r["z"] = "p"; } var_dump($r); } p4($argc); p4(0);
function p5(int $n) { $r = []; for ($i = 0; $i < 4; $i++) { try { boom($i % 2 ? $n : 0); $r[] = "s$i"; } catch (Exception $e) { $r[] = $i; } finally { echo count($r), ";"; } } var_dump($r); } p5($argc);
function p6(int $n) { $r = null; try { $r[] = 1; boom($n); $r = null; } catch (Exception $e) { var_dump($r); } var_dump($r); } p6($argc); p6(0);
function p7(array $r, int $n) { try { boom($n); $r = ["n" => $r]; } catch (Exception $e) { echo count($r); $r = [$e->getMessage()]; } var_dump($r); } p7([1, 2], $argc); p7(["a" => 1], 0);"##,
        r##"array(2) {
  [0]=>
  int(1)
  [1]=>
  int(2)
}
array(3) {
  [0]=>
  int(1)
  [1]=>
  int(2)
  [2]=>
  string(5) "after"
}
array(3) {
  [0]=>
  int(1)
  [1]=>
  int(2)
  [2]=>
  string(1) "x"
}
array(2) {
  [0]=>
  int(1)
  [1]=>
  int(2)
}
array(3) {
  [0]=>
  int(1)
  [1]=>
  int(2)
  [2]=>
  string(5) "after"
}
array(3) {
  [0]=>
  int(1)
  [1]=>
  int(2)
  ["k"]=>
  string(1) "x"
}
array(1) {
  [0]=>
  string(1) "a"
}
2array(2) {
  [0]=>
  string(1) "a"
  ["z"]=>
  int(1)
}
2array(2) {
  [0]=>
  string(1) "a"
  ["k"]=>
  object(A)#1 (1) {
    ["x"]=>
    int(1)
  }
}
array(0) {
}
array(1) {
  ["z"]=>
  string(1) "p"
}
array(1) {
  ["k"]=>
  string(1) "x"
}
1;2;3;4;array(4) {
  [0]=>
  string(2) "s0"
  [1]=>
  int(1)
  [2]=>
  string(2) "s2"
  [3]=>
  int(3)
}
array(1) {
  [0]=>
  int(1)
}
array(1) {
  [0]=>
  int(1)
}
NULL
2array(1) {
  [0]=>
  string(2) "b1"
}
array(1) {
  ["n"]=>
  array(1) {
    ["a"]=>
    int(1)
  }
}
"##,
    );
}

/// An array replaced by one with other elements, or by a hash.
#[test]
fn test_handler_reads_an_array_replaced_by_another_layout() {
    assert_like_php(
        r##"<?php function boom(int $n) { if ($n) throw new Exception("b$n"); }
function h1(int $n) { $r = [1, 2]; try { boom($n); $r = ["k" => 3]; } catch (Exception $e) { var_dump($r); $r[] = 9; } var_dump($r); } h1($argc); h1(0);
function h2(int $n) { $r = ["a" => "x"]; try { boom($n); $r = ["y"]; } catch (Exception $e) { foreach ($r as $k => $v) echo $k, $v; } finally { echo count($r); } var_dump($r); } h2($argc); h2(0);
function h3(int $n) { $r = [1.5]; try { try { boom($n); $r = ["y"]; } finally { var_dump($r); } } catch (Exception $e) { var_dump($r); } } h3($argc); h3(0);
function h4(int $n) { $r = [[1]]; try { boom($n); $r = [["s"]]; $r[0][] = 1; } catch (Exception $e) { var_dump($r); $r[0][] = "q"; } var_dump($r); } h4($argc); h4(0);"##,
        r##"array(2) {
  [0]=>
  int(1)
  [1]=>
  int(2)
}
array(3) {
  [0]=>
  int(1)
  [1]=>
  int(2)
  [2]=>
  int(9)
}
array(1) {
  ["k"]=>
  int(3)
}
ax1array(1) {
  ["a"]=>
  string(1) "x"
}
1array(1) {
  [0]=>
  string(1) "y"
}
array(1) {
  [0]=>
  float(1.5)
}
array(1) {
  [0]=>
  float(1.5)
}
array(1) {
  [0]=>
  string(1) "y"
}
array(1) {
  [0]=>
  array(1) {
    [0]=>
    int(1)
  }
}
array(1) {
  [0]=>
  array(2) {
    [0]=>
    int(1)
    [1]=>
    string(1) "q"
  }
}
array(1) {
  [0]=>
  array(2) {
    [0]=>
    string(1) "s"
    [1]=>
    int(1)
  }
}
"##,
    );
}
