<?php declare(strict_types=1);
interface I {} class B {} class A implements I { function __toString() { return 'a!'; } }
class S { public static ?A $oa = null; public static ?int $ni = 1; public static ?string $ns = null; public static ?array $na = null; public static int|string $is = 1; public static A $a; public static ?I $i = null;
 public static int $n = 1; public static string $st = ''; public static array $ar = []; public static ?Closure $c = null; public static Closure $d; public static iterable $it = []; public static ?object $o = null; public static int|false $f = false; public static float $fl = 1.0; public static bool $b = false; public static mixed $m = 1; public static $u = 1; }
function v($i) { return [3, '7', 'abc', 2.5, true, false, null, [1], new B, new A, fn() => 7][$i]; }
function show($x) { return is_object($x) ? get_class($x) : json_encode($x); }
for ($i = 0; $i < 11; $i++) {
  try { S::$oa = v($i); echo "oa$i ", show(S::$oa), "\n"; } catch (TypeError $e) { echo "oa$i ", $e->getMessage(), "\n"; }
  try { S::$ni = v($i); echo "ni$i ", show(S::$ni), "\n"; } catch (TypeError $e) { echo "ni$i ", $e->getMessage(), "\n"; }
  try { S::$ns = v($i); echo "ns$i ", show(S::$ns), "\n"; } catch (TypeError $e) { echo "ns$i ", $e->getMessage(), "\n"; }
  try { S::$na = v($i); echo "na$i ", show(S::$na), "\n"; } catch (TypeError $e) { echo "na$i ", $e->getMessage(), "\n"; }
  try { S::$is = v($i); echo "is$i ", show(S::$is), "\n"; } catch (TypeError $e) { echo "is$i ", $e->getMessage(), "\n"; }
  try { S::$a = v($i); echo "a$i ", show(S::$a), "\n"; } catch (TypeError $e) { echo "a$i ", $e->getMessage(), "\n"; }
  try { S::$i = v($i); echo "i$i ", show(S::$i), "\n"; } catch (TypeError $e) { echo "i$i ", $e->getMessage(), "\n"; }
  try { S::$c = v($i); echo "c$i ", show(S::$c), "\n"; } catch (TypeError $e) { echo "c$i ", $e->getMessage(), "\n"; }
  try { S::$d = v($i); echo "d$i ", show(S::$d), "\n"; } catch (TypeError $e) { echo "d$i ", $e->getMessage(), "\n"; }
  try { S::$it = v($i); echo "it$i ", show(S::$it), "\n"; } catch (TypeError $e) { echo "it$i ", $e->getMessage(), "\n"; }
  try { S::$o = v($i); echo "o$i ", show(S::$o), "\n"; } catch (TypeError $e) { echo "o$i ", $e->getMessage(), "\n"; }
  try { S::$f = v($i); echo "f$i ", show(S::$f), "\n"; } catch (TypeError $e) { echo "f$i ", $e->getMessage(), "\n"; }
}
foreach (['oa','ni','ns','na','is','a','i','n','st','ar','c','d','it','o','f','fl','b','m','u'] as $p) for ($i = 0; $i < 11; $i++)
  try { S::$$p = v($i); echo "dyn $p$i ", show(S::$$p), "\n"; } catch (TypeError $e) { echo "dyn $p$i ", $e->getMessage(), "\n"; }
S::$a = new A; S::$d = fn() => 1;
for ($i = 0; $i < 11; $i++) { $r = &S::$oa; try { $r = v($i); echo 'ref oa', $i, ' ', show(S::$oa), "\n"; } catch (TypeError $e) { echo 'ref oa', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$ni; try { $r = v($i); echo 'ref ni', $i, ' ', show(S::$ni), "\n"; } catch (TypeError $e) { echo 'ref ni', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$ns; try { $r = v($i); echo 'ref ns', $i, ' ', show(S::$ns), "\n"; } catch (TypeError $e) { echo 'ref ns', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$na; try { $r = v($i); echo 'ref na', $i, ' ', show(S::$na), "\n"; } catch (TypeError $e) { echo 'ref na', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$is; try { $r = v($i); echo 'ref is', $i, ' ', show(S::$is), "\n"; } catch (TypeError $e) { echo 'ref is', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$a; try { $r = v($i); echo 'ref a', $i, ' ', show(S::$a), "\n"; } catch (TypeError $e) { echo 'ref a', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$i; try { $r = v($i); echo 'ref i', $i, ' ', show(S::$i), "\n"; } catch (TypeError $e) { echo 'ref i', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$n; try { $r = v($i); echo 'ref n', $i, ' ', show(S::$n), "\n"; } catch (TypeError $e) { echo 'ref n', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$st; try { $r = v($i); echo 'ref st', $i, ' ', show(S::$st), "\n"; } catch (TypeError $e) { echo 'ref st', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$ar; try { $r = v($i); echo 'ref ar', $i, ' ', show(S::$ar), "\n"; } catch (TypeError $e) { echo 'ref ar', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$c; try { $r = v($i); echo 'ref c', $i, ' ', show(S::$c), "\n"; } catch (TypeError $e) { echo 'ref c', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$d; try { $r = v($i); echo 'ref d', $i, ' ', show(S::$d), "\n"; } catch (TypeError $e) { echo 'ref d', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$it; try { $r = v($i); echo 'ref it', $i, ' ', show(S::$it), "\n"; } catch (TypeError $e) { echo 'ref it', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$o; try { $r = v($i); echo 'ref o', $i, ' ', show(S::$o), "\n"; } catch (TypeError $e) { echo 'ref o', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$f; try { $r = v($i); echo 'ref f', $i, ' ', show(S::$f), "\n"; } catch (TypeError $e) { echo 'ref f', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$fl; try { $r = v($i); echo 'ref fl', $i, ' ', show(S::$fl), "\n"; } catch (TypeError $e) { echo 'ref fl', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$b; try { $r = v($i); echo 'ref b', $i, ' ', show(S::$b), "\n"; } catch (TypeError $e) { echo 'ref b', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$m; try { $r = v($i); echo 'ref m', $i, ' ', show(S::$m), "\n"; } catch (TypeError $e) { echo 'ref m', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
for ($i = 0; $i < 11; $i++) { $r = &S::$u; try { $r = v($i); echo 'ref u', $i, ' ', show(S::$u), "\n"; } catch (TypeError $e) { echo 'ref u', $i, ' ', $e->getMessage(), "\n"; } unset($r); }
