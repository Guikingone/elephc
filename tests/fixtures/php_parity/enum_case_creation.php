<?php
enum N1: string { case W = 'w'; case X = 'x'; case Y = 'y'; }
enum N2: string { case W = 'w'; case X = 'x'; case Y = 'y'; }
enum N3: string { case W = 'w'; case X = 'x'; case Y = 'y'; }
enum N4: string { case W = 'w'; case X = 'x'; case Y = 'y'; }
enum N5: string { case W = 'w'; case X = 'x'; case Y = 'y'; }
enum N6: string { case W = 'w'; case X = 'x'; case Y = 'y'; }
class P { public N1 $p = N1::X; }
class C { const K = N2::X; const J = N5::X; const L = N6::X; }
function d(N3 $a = N3::X) { return 1; }
function n() { $a = new stdClass; return spl_object_id($a); }
echo "start ", n(), "\n";
$p = new P; echo "default property ", n(), "\n";
$q = new P; echo "again ", n(), "\n";
$k = C::K; echo "constant ", n(), "\n";
$k2 = N2::X; echo "then the case itself ", n(), "\n";
d(); echo "parameter default ", n(), "\n";
$f = 'd'; $f(); echo "by name ", n(), "\n";
$z = N4::X; echo "direct ", n(), "\n";
$l = C::L; echo "constant ", n(), "\n";
$l2 = N6::from('w'); echo "from ", n(), "\n";
$c = new C; echo "new C ", n(), "\n";
N5::cases(); echo "cases ", n(), "\n";
foreach ([N1::class, N2::class, N3::class, N4::class, N5::class, N6::class] as $e) { foreach ($e::cases() as $x) echo spl_object_id($x), ' '; echo "\n"; }
enum M2 { case A; case B; case C; }
enum N0: string { case X = 'x'; case Y = 'y'; }
interface HasIt { const I = M2::C; }
class T2 implements HasIt { const D = M2::A; const E = [N0::X, self::D]; public $q = 1; }
class V extends T2 { public M2 $m = M2::B; }
class S1 { const K = M2::A; public static $n = 5; }
function id2() { $a = new stdClass; $b = new stdClass; return spl_object_id($a) . ',' . spl_object_id($b); }
echo id2(), "\n";
echo S1::$n, " static ", id2(), "\n";
$c = $argc > 0 ? 'V' : 'T2';
$v = new $c; echo "new V ", spl_object_id($v), ' ', id2(), "\n";
$t = new T2; echo "new T2 ", spl_object_id($t), ' ', id2(), "\n";
foreach ([M2::A, M2::B, M2::C, N0::X, N0::Y] as $e) echo spl_object_id($e), ' ';
echo "\n";
