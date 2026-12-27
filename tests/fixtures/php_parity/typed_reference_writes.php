<?php
// References to typed properties taken through by-reference parameters, elements, foreach and closures.
class A { public int $i = 1; public ?string $s = null; public array $l = [1]; public ?Closure $c = null; public static ?int $n = 1; public float $f = 1.5; }
function set(&$r, $v) { try { $r = $v; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }
function show($x) { echo is_object($x) ? get_class($x) : json_encode($x), "\n"; }
$a = new A;
set($a->i, 'x'); set($a->i, '12'); show($a->i);
set($a->s, [1]); set($a->s, 5); show($a->s);
set($a->l, 'x'); set($a->l, [2]); show($a->l);
set($a->c, 1); set($a->c, fn() => 1); show($a->c);
set(A::$n, 'x'); set(A::$n, null); show(A::$n);
set($a->f, 'x'); set($a->f, 3); var_dump($a->f);
$box = []; $box['k'] = &$a->i; try { $box['k'] = 'no'; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } $box['k'] = '44'; show($a->i);
$copy = $box; try { $copy['k'] = []; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } show($a->i);
$f = function ($v) use (&$box) { try { $box['k'] = $v; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } }; $f('zz'); $f(5); show($a->i);
$r = &$a->i; $r += 2; show($a->i); try { $r .= 'x'; } catch (TypeError $e) { echo $e->getMessage(), "\n"; } show($a->i);
$b = new A; $two = &$b->f; $b->i = 3; $two = 4; var_dump($b->f);
