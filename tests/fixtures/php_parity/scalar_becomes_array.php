<?php
set_error_handler(function ($n, $m) { echo "[$n:$m]"; return true; });
function a() { $a = null; $a[] = 1; return $a; }
function b() { $a = null; $a['k'] = 1; return count($a); }
function c(): array { $a = null; $a[] = 1; $a[] = 'x'; return $a; }
function d($n) { $a = $n > 5 ? 3 : null; try { $a[] = 1; } catch (Error $e) { echo $e->getMessage(), '|'; } return $a; }
function e() { $a = null; foreach ([1, 2, 3] as $x) $a[] = $x; return $a; }
function e2() { $a = false; foreach ([1, 2, 3] as $x) $a["k$x"] = $x; return $a; }
function f() { $a = null; $a['x']['y'] = 1; return $a; }
function g($s) { try { $s[] = 1; } catch (Error $e) { echo $e->getMessage(), '|'; } return $s; }
function h($s) { try { $s['k'] = [1, 2]; } catch (Error $e) { echo $e->getMessage(), '|'; } return $s; }
function i(bool $b) { try { $b[] = 1; } catch (Error $e) { echo $e->getMessage(), '|'; } return $b; }
function j() { $a = 5; try { $a['k'] = 1; } catch (Error $e) { echo $e->getMessage(), '|'; } return $a; }
function k() { $a = 1.5; try { $a[] = 'str' . rand(1, 1); } catch (Error $e) { echo $e->getMessage(), '|'; } return $a; }
function l() { $a = null; $b = $a; $b[] = 1; return [$a, $b]; }
function m() { static $s = null; $s[] = count($s ?? []); return $s; }
function n() { static $s = false; $s[] = 1; return $s; }
function o(&$r) { $r[] = 1; }
function p() { $x = null; o($x); $y = false; o($y); return [$x, $y]; }
function q() { $a = false; $f = function () use (&$a) { $a['z'] = 1; }; $f(); $f(); return $a; }
function r() { $a = null; $a['n'] ??= 4; $a['n'] += 2; $b = false; $b['m'] ??= 1; return [$a, $b]; }
function s(?int $v) { $v[] = 2; return $v; }
function t(int|bool $v) { try { $v['a'] = 2; } catch (Error $e) { echo $e->getLine(), "|"; } return $v; }
foreach ([a(), b(), c(), d(1), d(9), e(), e2(), f()] as $v) echo json_encode($v), "\n";
foreach ([false, null, true, 3, 2.5, 'abc', [7]] as $v) echo json_encode(g($v)), json_encode(h($v)), "\n";
echo json_encode([i(false), i(true), j(), k(), l(), m(), m(), n(), n(), p(), q(), r(), s(null), t(false), t(4)]), "\n";
$z = false; $z[] = 1; $z[] = 2; echo json_encode($z), "\n";
$w = $argc > 5 ? 3 : null; $w['k'] = 1; echo json_encode($w), "\n";
$t = true; try { $t[] = 1; } catch (Error $e) { echo $e->getMessage(), $e->getLine(); } var_dump($t);
set_error_handler(function ($n, $m) { throw new Exception($m); });
function u() { $a = false; try { $a['q'] = 1; } catch (Exception $e) { echo $e->getMessage(), '|'; } return $a; } echo json_encode(u()), "\n";
restore_error_handler(); restore_error_handler();
function nested($n) { $a = $n > 5; try { $a['x']['y'] = 1; } catch (Error $e) { echo $e->getMessage(), '|'; } return $a; }
function nestedLoop() { $a = false; foreach ([1, 2] as $i) { $a["k$i"]['v'] = $i; } return $a; }
function skipped() { $r = null; for ($i = 0; $i < 3; $i++) { if ($i == 1) { $r[] = $i; } } return $r === null ? 'null' : $r; }
class Slots { public $f = false; public $n; public $i = 5; public $t = true; public static $s = false; public static $m = 4; }
$o = new Slots;
@$o->f[] = 3; $o->n['a']['b'] = 1;
try { $o->i['k'] = 3; } catch (Error $e) { echo $e->getMessage(), '|'; }
try { $o->t[] = 3; } catch (Error $e) { echo $e->getMessage(), '|'; }
@Slots::$s['q'] = 3;
try { Slots::$m[] = 1; } catch (Error $e) { echo $e->getMessage(), '|'; }
echo json_encode([@nested(1), nested(9), @nestedLoop(), skipped(), $o, Slots::$s, Slots::$m]), "\n";
