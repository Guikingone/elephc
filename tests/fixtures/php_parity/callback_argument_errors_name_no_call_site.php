<?php
function t($f) { try { print_r($f()); } catch (TypeError $e) { echo preg_replace(["~{closure.*?}(?=\(\))~", "~, called in .* on~"], ["closure", ", called on"], $e->getMessage()), "\n"; } }
$s = [1, 2, 3]; $fx = ['a'];
t(fn() => array_map(fn(int $q, string $r) => $r, $s, $fx));
t(fn() => array_map(fn(int $q) => $q, ['x']));
t(fn() => array_map(fn(string $q) => $q, [[1]]));
t(fn() => array_map(fn(int $q) => $q, [null]));
t(fn() => array_filter(['x'], fn(int $q) => $q));
t(fn() => array_reduce([1, 'x'], fn(?int $c, int $q) => $q));
t(fn() => usort($s, fn(string $a, array $b) => 1));
t(function () { $a = ['k' => 'x']; array_walk($a, function (int $v, int $k) {}); });
t(fn() => call_user_func(fn(int $q) => $q, 'x'));
t(fn() => call_user_func_array(fn(int $q) => $q, ['x']));
t(fn() => preg_replace_callback('/a/', fn(int $q) => 'x', 'a'));
t(fn() => iterator_apply(new ArrayIterator([1]), fn(int $q) => true, ['x']));
function named(int $q, string $r) { return $r; }
t(fn() => array_map('named', $s, $fx));
class M { static function s(int $q, string $r) { return 1; } function i(int $q, string $r) { return 1; } }
t(fn() => array_map(['M', 's'], $s, $fx));
t(fn() => array_map([new M, 'i'], $s, $fx));
t(fn() => array_map((new M)->i(...), $s, $fx));
