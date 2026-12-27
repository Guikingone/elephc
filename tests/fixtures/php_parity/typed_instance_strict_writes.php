<?php declare(strict_types=1);
// Strict instance stores of union/class/closure shapes, late-bound redeclarations, by-name writes.
class T { function __toString() { return 't'; } }
class P { public T|int|null $a = null; public T|string|null $b = null; public int|false $c = false; public ?Closure $d = null; public Closure|int $e = 1; public array|int $f = 1; public ?float $g = null; public iterable|int $h = 1; }
class Q { public static ?int $n = 1; static function set($v) { static::$n = $v; } static function setn($p, $v) { static::$$p = $v; } static function get() { return static::$n; } }
class R extends Q { public static ?int $n = 2; }
function v($i) { return [3, '7', 2.5, true, false, null, [1], new T, fn() => 7][$i]; }
function show($x) { return is_object($x) ? get_class($x) : json_encode($x); }
$o = new P;
for ($i = 0; $i < 9; $i++) {
  try { $o->a = v($i); echo "a$i ", show($o->a), "\n"; } catch (TypeError $e) { echo "a$i ", $e->getMessage(), "\n"; }
  try { $o->b = v($i); echo "b$i ", show($o->b), "\n"; } catch (TypeError $e) { echo "b$i ", $e->getMessage(), "\n"; }
  try { $o->c = v($i); echo "c$i ", show($o->c), "\n"; } catch (TypeError $e) { echo "c$i ", $e->getMessage(), "\n"; }
  try { $o->d = v($i); echo "d$i ", show($o->d), "\n"; } catch (TypeError $e) { echo "d$i ", $e->getMessage(), "\n"; }
  try { $o->e = v($i); echo "e$i ", show($o->e), "\n"; } catch (TypeError $e) { echo "e$i ", $e->getMessage(), "\n"; }
  try { $o->f = v($i); echo "f$i ", show($o->f), "\n"; } catch (TypeError $e) { echo "f$i ", $e->getMessage(), "\n"; }
  try { $o->g = v($i); echo "g$i ", show($o->g), "\n"; } catch (TypeError $e) { echo "g$i ", $e->getMessage(), "\n"; }
  try { $o->h = v($i); echo "h$i ", show($o->h), "\n"; } catch (TypeError $e) { echo "h$i ", $e->getMessage(), "\n"; }
  foreach (['Q', 'R'] as $c) {
    try { $c::set(v($i)); echo "$c$i ", show($c::get()), "\n"; } catch (TypeError $e) { echo "$c$i ", $e->getMessage(), "\n"; }
    try { $c::setn('n', v($i)); echo "$c n$i ", show($c::get()), "\n"; } catch (TypeError $e) { echo "$c n$i ", $e->getMessage(), "\n"; }
  }
  try { R::$n = v($i); echo "Rn$i ", show(R::$n), "\n"; } catch (TypeError $e) { echo "Rn$i ", $e->getMessage(), "\n"; }
}
echo show(Q::$n), show(R::$n), "\n";
