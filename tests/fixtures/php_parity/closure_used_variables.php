<?php
class P { public $v = 1;
  function m($a) { $b = [1, 'k' => 2]; return function () use ($a, $b) { return $this->v . $a; }; }
  static function s(string $a) { return static fn (int $z) => $a . $z; } }
function show($f) { $r = new ReflectionFunction($f); var_dump($r->getClosureUsedVariables()); var_dump($r->getStaticVariables()); }
function mk(int $i, float $d, ?int $n, bool $t, string $s, iterable $it, ?P $p, callable $c) { return function () use ($i, $d, $n, $t, $s, $it, $p, $c) { return $i; }; }
show((new P)->m('x'));
show(P::s('q'));
var_dump(count((new ReflectionFunction(mk(1, 2.5, null, true, 'str', [1, 2], new P, 'strlen')))->getClosureUsedVariables()));
foreach ((new ReflectionFunction(mk(1, 2.5, $argc > 5 ? 3 : null, true, 'str', [1, 2], new P, 'strlen')))->getClosureUsedVariables() as $k => $v) { echo $k, '=', gettype($v), ' '; if (is_scalar($v) || is_array($v)) echo json_encode($v); echo "\n"; }
$x = 5; $s = 'aa'; $list = [1];
$g = function () use (&$x, &$s, &$list) { $x++; $s .= 'b'; $list[] = 2; };
$g();
$u = (new ReflectionFunction($g))->getClosureUsedVariables();
var_dump($u);
$x = 10; echo $u['x'], "\n"; $u['x'] = 11; echo $x, "\n";
unset($u);
$g(); echo $x, $s, count($list), "\n";
function only() { $q = 7; return function () use (&$q) { return ++$q; }; }
$o = only(); $o();
$u2 = (new ReflectionFunction($o))->getStaticVariables(); var_dump($u2); $u2['q'] = 1; echo $o(), "\n";
var_dump((new ReflectionFunction('strlen'))->getClosureUsedVariables(), (new ReflectionFunction(function () {}))->getStaticVariables());
$a1 = function (int $p) use ($x) {}; $a2 = function (string $p, $q) use ($s) {}; foreach ([$a1, $a2] as $z) { $r = new ReflectionFunction($z); echo $r->getNumberOfParameters(), implode(',', array_keys($r->getClosureUsedVariables())), "\n"; }
$pair = [function (int $p) use ($x) {}, function (string $p, $q) use ($s) {}]; foreach ($pair as $z) { $r = new ReflectionFunction($z); echo $r->getNumberOfParameters(), implode(',', array_keys($r->getClosureUsedVariables())), $r->getParameters()[0]->getType(), "\n"; }
