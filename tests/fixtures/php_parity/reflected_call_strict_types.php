<?php
declare(strict_types=1);
function i(int $n) { return $n; }
function s(string $n) { return $n; }
function v(int ...$n) { return $n; }
function r(int &$n) { $n++; return $n; }
class Q { static function i(int $n) { return $n; } private function p(int $n) { return $n; } function __construct(public int $z = 0) {} }
function t(callable $c) { try { echo json_encode($c()), "\n"; } catch (TypeError $e) { echo str_replace(__FILE__, 'F', $e->getMessage()), "\n"; } }
t(fn() => (new ReflectionFunction('i'))->invoke('12')); t(fn() => (new ReflectionFunction('i'))->invoke('x')); t(fn() => (new ReflectionFunction('s'))->invoke(12));
t(fn() => (new ReflectionFunction('v'))->invoke('1', '2')); t(fn() => (new ReflectionFunction('v'))->invoke(1, 'x')); t(fn() => (new ReflectionFunction('i'))->invoke(n: '5'));
t(fn() => (new ReflectionMethod('Q', 'i'))->invoke(null, '7')); t(fn() => (new ReflectionMethod('Q', 'p'))->invoke(new Q, '7')); t(fn() => (new ReflectionMethod('Q', 'p'))->invoke(new Q, []));
t(fn() => array_map('i', ['12'])); t(fn() => array_map('s', [12])); t(fn() => array_map('strtoupper', [5])); t(fn() => array_map('abs', [-3])); t(fn() => array_map('intval', ['7']));
t(fn() => array_map('v', ['1'])); t(fn() => array_map('i', [i('5')]));
t(fn() => (new ReflectionFunction('i'))->invoke(i('5')));
