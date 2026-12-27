<?php
error_reporting(E_ALL & ~E_DEPRECATED);
interface Shape {} class Sq implements Shape { public $n = 1; }
class V { function s(string ...$q) { return implode(',', $q); } function i(int $a, int ...$q) { return [$a, $q]; } function o(Shape ...$q) { return count($q); } function a(array ...$q) { return count($q); } function c(callable ...$q) { return count($q); } function u(int|string ...$q) { return $q; } }
function via(callable $c, ...$v) { return $c(...$v); }
function w(callable $f) { try { echo json_encode($f()), "\n"; } catch (TypeError $e) { echo str_replace(__FILE__, 'F', $e->getMessage()), ' ', $e->getLine(), "\n"; } }
$o = new V; $fc = ['s' => $o->s(...), 'i' => $o->i(...), 'o' => $o->o(...), 'a' => $o->a(...), 'c' => $o->c(...), 'u' => $o->u(...)]; $bad = $argc > 9 ? 1 : 'zz'; $sq = new Sq;
foreach (['s','i','o','a','c','u'] as $m) foreach ([[1, 'x' => 2], [1, 'y' => $bad], [$sq, 'k' => $sq], [$sq, 'k' => 3], [[], 'q' => []], ['strlen', 'z' => 'nope'], [1, 2, '5', 4.0], [1, 'j' => '7'], [1, 'j' => 2.5], [1, 'j' => null]] as $n => $a) {
 echo $m, $n, ' '; w(fn() => via($fc[$m], ...$a)); echo $m, $n, 'c '; w(fn() => call_user_func_array($fc[$m], $a));
}
$b = memory_get_usage(); for ($i = 0; $i < 3000; $i++) { via($fc['i'], 1, ...['p' => '12', 'q' => 5]); try { via($fc['i'], 1, ...['p' => 'aa' . $i]); } catch (TypeError $e) {} } unset($e); echo intdiv(memory_get_usage() - $b, 100000), "\n";
