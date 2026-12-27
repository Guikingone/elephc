<?php
class T { function __toString() { return 't'; } function __invoke() { return 5; } }
class A { public ?Closure $c = null; public Closure $d; public Closure|int $e = 1; public static ?Closure $s = null; }
function v($i) { return [3, 'strlen', null, [1], new T, fn() => 7, strlen(...), true][$i]; }
$a = new A;
for ($i = 0; $i < 8; $i++) foreach (['c', 'd', 'e'] as $p) {
  try { $a->$p = v($i); echo "$p$i ok ", get_debug_type($a->$p), "\n"; } catch (TypeError $e) { echo "$p$i ", $e->getMessage(), "\n"; }
}
for ($i = 0; $i < 8; $i++) {
  try { $a->c = v($i); echo "c$i ok ", get_debug_type($a->c), "\n"; } catch (TypeError $e) { echo "c$i ", $e->getMessage(), "\n"; }
  try { A::$s = v($i); echo "s$i ok ", get_debug_type(A::$s), "\n"; } catch (TypeError $e) { echo "s$i ", $e->getMessage(), "\n"; }
}
for ($i = 0; $i < 8; $i++) {
  $r = &$a->c;
  try { $r = v($i); echo "rc$i ok ", get_debug_type($a->c), "\n"; } catch (TypeError $e) { echo "rc$i ", $e->getMessage(), "\n"; }
  unset($r);
  $r = &A::$s;
  try { $r = v($i); echo "rs$i ok ", get_debug_type(A::$s), "\n"; } catch (TypeError $e) { echo "rs$i ", $e->getMessage(), "\n"; }
  unset($r);
}
