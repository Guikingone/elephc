<?php
namespace Shared1 {
class A { public $p = 'a'; private int $n = 1;
 function f() { $all[] = &$this->p; $all[0] = 'e'; return $this->p; }
 function g() { $v = 1; $all[] = &$v; $all[0] = 'e'; return $v; }
 function h() { $all['k'] = &$this->n; $all['k'] = '5'; return $this->n; } 
 function i() { $r = &$this->n; $r = 4; $all[] = &$this->p; $all[0] = 'z'; return $this->p; } }
$a = new A; var_dump($a->f(), $a->g(), $a->h(), $a->i());
}
namespace Shared2 {
function g() { $v = 1; $all[] = &$v; $all[0] = 'e'; return $v; }
function g2() { $v = 1; $all = []; $all[] = &$v; $all[0] = 'e'; return $v; }
function g3() { $v = 1; $all = [&$v]; $all[0] = 'e'; return $v; }
function g4() { $v = 1; $all = []; $all['k'] = &$v; $all['k'] = 'e'; return $v; }
function g5() { $v = 1; $all[] = &$v; $all[0] = 7; return $v; }
var_dump(g(), g2(), g3(), g4(), g5());
}
namespace Shared3 {
function put(array $a, $v) { $a[0] = $v; }
function a() { $v = 1; $r = &$v; $l = []; $l[] = &$r; put($l, 'txt'); return $v; }
function b() { $v = [1]; $l = [&$v]; put($l, null); return $v; }
function c() { $v = 1; $l['k'] = 0; $l['k'] = &$v; $v = 'new'; return $l['k']; }
function d() { $v = 1.5; $l = ['a' => &$v]; foreach ($l as &$e) $e = "s$e"; unset($e); return $v . '|' . strlen($v); }
function e() { $out = []; for ($i = 0; $i < 3; $i++) { $n = $i * 2; $out[] = &$n; $out[$i] = "v$n"; echo $n, ' '; unset($n); } return $out; }
function f() { $sum = 0; $refs = [&$sum]; foreach ([1, 2, 3] as $x) { $sum += $x; $refs[0]++; } return $sum; }
function g() { $tree = []; $stack = [&$tree]; foreach (['a', 'b'] as $k) { $stack[count($stack) - 1][$k] = []; $stack[] = &$stack[count($stack) - 1][$k]; } return $tree; }
function h() { $a = 1; $b = 'x'; $l = [&$a, &$b]; [$l[0], $l[1]] = [$l[1], $l[0]]; return [$a, $b]; }
function i(int $p) { $l = [&$p]; $l[0] = 'str'; return $p; }
var_dump(a(), b(), c(), d(), e(), f(), g(), h(), i(3));
}
