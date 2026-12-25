//! Purpose:
//! End-to-end `new $class(...)` behaviour in a program with more classes than the planned
//! per-class ladder handles, where every constructor is bound by the shared runtime table.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - The expected output is `php -n`'s own output of the same program.
//! - The filler classes must stay above the planned-ladder floor (256) so the sites under test
//!   go through the table: Throwables, by-reference and reference-promoting constructors included.

use super::*;

/// Cases run against the filler classes: Throwable creation sites, named, unpacked and default
/// arguments, by-reference arguments on variables, elements and properties, and refusals.
const CASES: &str = r#"class Plain { public function __construct(public string $a = 'x', public array $b = []) {} }
class MyErr extends RuntimeException { public function __construct(string $msg = 'boom', ?Throwable $prev = null, public array $extra = []) { parent::__construct($msg, 7, $prev); } }
class Ref { public function __construct(array &$sink, string $v = 'v') { $sink[] = $v; } }
class Keeps { private array $r; public function __construct(public array &$x) { } public function add($v) { $this->x[] = $v; } }
class Req { public function __construct(string $a, int $b) { echo "Req $a $b\n"; } }
class Priv { private function __construct($a = 1) {} }
class Prot { protected function __construct($a = 1) {} }
abstract class Abs { public function __construct($a = 1) {} }
interface Iface {}
enum Suit { case H; }
class Thrower { public function __construct(string $why) { throw new LogicException("thrown $why"); } }
class RefThrow { public function __construct(array &$a) { $a[] = 'before'; throw new Exception('refthrow'); } }
class Raw { public function __construct($a = null) { var_dump($a); } }
class Holder { public array $items = []; public static array $s = []; public $obj; }
function make(string $c, ...$args) { return new $c(...$args); }
function run(string $c) {
    $msg = 'a' . str_repeat('b', 3);
    $line = __LINE__ + 1;
    $e = new $c($msg);
    if ($e instanceof Throwable) {
        echo get_class($e), " ", $e->getMessage(), " ", basename($e->getFile()), " ", $e->getLine() - $line, " ", count($e->getTrace()), " ", $e->getTrace()[0]['function'], "\n";
    } else { echo get_class($e), " ", $e->a, " ", $e->b, "\n"; }
    return $e;
}
$c = $argc > 100 ? 'x' : 'MyErr';
$prev = new LogicException('p' . $argc);
$e = new $c('top', $prev, ['k' . $argc]);
echo $e->getMessage(), " ", $e->getCode(), " ", $e->getPrevious()->getMessage(), " ", $e->extra[0], " ", $e->getLine(), "\n";
run($c);
run('E3');
run('C1');
run('InvalidArgumentException');
$d = new $c(prev: $prev, msg: 'named' . $argc);
echo $d->getMessage(), " ", $d->getPrevious()->getMessage(), " ", count($d->extra), "\n";
$u = ['unp' . $argc, null];
$f = new $c(...$u);
echo $f->getMessage(), "\n";
$g = new $c(...['extra' => [1], 'msg' => 'sk' . $argc]);
echo $g->getMessage(), " ", count($g->extra), "\n";
$p = make('Plain');
echo $p->a, count($p->b), "\n";
$r = 'Ref';
$sink = [];
new $r($sink, 's' . $argc);
var_dump($sink);
$h = new Holder;
$h->items['k'] = [];
new $r($h->items['k'], 'elem' . $argc);
var_dump($h->items);
$h->obj = [];
new $r($h->obj, 'prop' . $argc);
var_dump($h->obj);
new $r(Holder::$s, 'static' . $argc);
var_dump(Holder::$s);
$arr = [['z' => []]];
new $r($arr[0]['z'], 'nested' . $argc);
echo json_encode($arr), "\n";
$k = 'Keeps';
$x = [1];
$kk = new $k($x);
$kk->add(2);
$x[] = 3;
var_dump($x);
$local = ['k' => []];
$k2 = new $k($local['k']);
$k2->add('kept');
var_dump($local['k']);
// by-value constructor with a place argument keeps value semantics
$pl = 'Plain';
$vals = ['one' => 'q' . $argc];
$o = new $pl($vals['one'], $vals);
echo $o->a, count($o->b), count($vals), "\n";
$o = new $pl(@$vals['nokey'] ?? 'dflt', $vals);
echo $o->a, count($vals), "\n";
new $r(v: 'named' . $argc, sink: $h->items['k']);
var_dump(count($h->items['k']));
$rt = 'RefThrow';
try { new $rt($h->obj); } catch (Exception $ex) { echo $ex->getMessage(), count($h->obj), "\n"; }
$raw = 'Raw';
$w = [];
error_reporting(E_ALL & ~E_WARNING);
new $raw($w['nk']);
error_reporting(E_ALL);
var_dump(array_key_exists('nk', $w));
foreach (['Req', 'Priv', 'Prot', 'Abs', 'Suit', 'Nope', 'Thrower', 'E3', 'C1'] as $n) {
    try {
        $o = new $n('only' . $argc);
        echo get_class($o), "\n";
    } catch (Throwable $t) {
        $m = $t->getMessage(); $p = strpos($m, ' passed'); echo get_class($t), ": ", $p === false ? $m : substr($m, 0, $p), "\n";
    }
}
for ($i = 0; $i < 50; $i++) { try { new $c('loop' . $i, null, ['x' . $i]); new $r($h->obj, 'l' . $i); new $rt($h->items['k']); } catch (Throwable $t) {} try { new $n('t' . $i); } catch (Throwable $t) {} }
echo count($h->obj), "\n";
echo count($h->items['k']), "\n";
"#;

/// Builds the program: the cases followed by `count` filler classes, a third of them Throwables.
fn program(count: usize) -> String {
    let mut source = format!("<?php\n{CASES}");
    for i in 1..=count {
        if i % 3 == 0 {
            source.push_str(&format!(
                "class E{i} extends RuntimeException {{ public function __construct($m = 'e{i}', public $n = {i}, $z = null, $y = null) {{ parent::__construct($m, {i}); }} }}\n"
            ));
        } else {
            source.push_str(&format!(
                "class C{i} {{ public function __construct(public $a = 'd{i}', public $b = {i}, $z = null, $y = null) {{}} }}\n"
            ));
        }
    }
    source
}

/// Verifies PHP behaviour and a clean heap when every constructor goes through the shared table.
#[test]
fn test_dynamic_new_through_the_table_matches_php() {
    let out = compile_and_run_with_heap_debug(&program(300));
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, r#"top 7 p1 k1 28
MyErr abbb test.php 0 1 run
E3 abbb test.php 0 1 run
C1 abbb 1
InvalidArgumentException abbb test.php 0 1 run
named1 p1 0
unp1
sk1 1
x0
array(1) {
  [0]=>
  string(2) "s1"
}
array(1) {
  ["k"]=>
  array(1) {
    [0]=>
    string(5) "elem1"
  }
}
array(1) {
  [0]=>
  string(5) "prop1"
}
array(1) {
  [0]=>
  string(7) "static1"
}
[{"z":["nested1"]}]
array(3) {
  [0]=>
  int(1)
  [1]=>
  int(2)
  [2]=>
  int(3)
}
array(1) {
  [0]=>
  string(4) "kept"
}
q111
dflt1
int(2)
refthrow2
NULL
bool(false)
ArgumentCountError: Too few arguments to function Req::__construct(), 1
Error: Call to private Priv::__construct() from global scope
Error: Call to protected Prot::__construct() from global scope
Error: Cannot instantiate abstract class Abs
Error: Cannot instantiate enum Suit
Error: Class "Nope" not found
LogicException: thrown only1
E3
C1
52
52
"#);
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}
