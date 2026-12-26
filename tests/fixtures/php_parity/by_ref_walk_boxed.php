<?php
class A { public int $id = 1; public $n = 2; private $z = 5; public string $s = "a"; protected $q = 3; public $sub; public $arr = [1, 2];
 function own($m) { foreach ($m as $k => &$v) { if (is_int($v)) $v++; echo $k, ' '; } unset($v); return $m; } }
class Ho { public object $o; public $m; public static $st; public array $l = []; }
function bump($m, $by) { foreach ($m as $k => &$v) { if (is_int($v)) { $v += $by; } elseif (is_string($v)) { $v .= '!'; } } unset($v); return $m; }
function lst($m) { $r = []; foreach ($m as $k => &$v) { $r[] = $k; if ($k === 'n') continue; if ($k === 's') break; } return count($r); }
function ret($m) { foreach ($m as $k => &$v) { if ($k === 'n' || $k === 1) return $k; } return null; }
foreach ([new A, [1, 'a', 2.5], (object) ['x' => 1, 'y' => 'b'], ['k' => 4]] as $m) { print_r(bump($m, 10)); echo lst($m), var_export(ret($m), true), "\n"; }
print_r((new A)->own(new A)); print_r((new A)->own([5]));
$h = new Ho; $h->o = new A; foreach ($h->o as &$v) { if (is_int($v)) $v = 9; } unset($v); print_r($h);
$h->m = new A; foreach ($h->m as $k => &$v) { if ($k === 'arr') { foreach ($v as &$w) { $w *= 2; } unset($w); } } unset($v); print_r($h->m);
$h->m = [1, 2]; foreach ($h->m as $k => &$v) { $v *= 3; } unset($v); print_r($h->m);
Ho::$st = new A; foreach (Ho::$st as $k => &$v) { if ($k === 'n') $v = 'st'; } unset($v); echo Ho::$st->n, "\n";
$h->l['a'] = new A; foreach ($h->l['a'] as $k => &$v) { if ($k === 'n') $v = 'el'; } unset($v); echo $h->l['a']->n, "\n";
function deep($m) { foreach ($m as &$x) { if (is_object($x) || is_array($x)) { foreach ($x as &$y) { if (is_int($y)) $y = -$y; } unset($y); } } unset($x); return $m; }
$p = new A; $p->sub = new A; print_r(deep($p)); print_r(deep([1, [2], new A]));
function keep($m) { $v = 'kept'; foreach ($m as &$v) { } return $v; }
var_dump(keep([]), keep(new stdClass), keep([3]), keep(new A));
function live($m) { foreach ($m as &$v) { } $v = 'last'; return $m; }
print_r(live(new A)); print_r(live([1, 2]));
function bad($m) { try { foreach ($m as &$v) { echo 'in'; } } catch (Throwable $e) { echo get_class($e), $e->getMessage(), "\n"; } }
bad((function () { yield 1; })()); @bad(5); @bad(null);
