<?php
// A Closure is an object: its handle (spl_object_id) goes back to the pool when it is freed, last freed first.
function P($t) { echo $t, ' ', spl_object_id(new stdClass), "\n"; }
function f1() { $a = static function () { return 1; }; P('f1 in'); }
function f2() { $a = function () { return 1; }; return $a; }
function f3($z) { $a = function () use ($z) { return $z; }; return $a(); }
function f4() { return \Closure::bind(static function () { return 1; }, null, null); }
class C { function m() { return function () { return 1; }; } function s() { return static fn() => 2; } function t() { return $this->m(...); } }
P('s'); f1(); P('f1'); f2(); P('f2'); f3(5); P('f3'); f4(); P('f4');
$c = new C; P('c'); $c->m(); P('c->m'); $c->s(); P('c->s'); $c->t(); P('c->t');
$x = f2(); P('x'); $y = $x; $x = null; P('y'); $y = null; P('none');
$q = strlen(...); P('fcc'); unset($q); P('fcc freed');
array_map(function ($v) { return $v; }, [1]); P('am'); array_map(fn($v) => $v * $argc, [1]); P('am2');
$arr = [function () {}, function () {}]; P('arr'); $arr = null; P('arrfree');
for ($i = 0; $i < 3; $i++) { $g = function () use ($i) { return $i; }; $g(); } P('loop'); unset($g); P('loopfree');
class L { private $m = [1]; public static function init(L $l) { return \Closure::bind(function () use ($l) { $l->m = [1,2,3]; }, null, L::class); } function n() { return count($this->m); } }
$l = new L; call_user_func(L::init($l)); echo $l->n(), "\n";
$inc = \Closure::bind(static function ($f) { return strlen($f); }, null, null);
foreach (['a','bb'] as $f) echo $inc($f), "\n";
$req = \Closure::bind(static function ($id, $file) { if (empty($GLOBALS['zz'][$id])) { $GLOBALS['zz'][$id] = true; echo $file, "\n"; } }, null, null);
foreach (['x' => 'fx', 'y' => 'fy'] as $id => $file) { $req($id, $file); }
echo spl_object_id(new stdClass), "\n";
$w = WeakReference::create($inc); var_dump($w->get() === $inc); $inc = null; var_dump($w->get());
$m = new WeakMap; $k = function () {}; $m[$k] = 1; echo count($m); $k = null; echo count($m), "\n";
$s = new SplObjectStorage; for ($i = 0; $i < 4; $i++) { $s[function () use ($i) { return $i; }] = $i; } echo count($s), "\n";
foreach ($s as $c) echo $c(); echo "\n";
