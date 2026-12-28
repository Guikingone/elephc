<?php
function i(int $n) { return $n; }
function d(float $n) { return $n; }
function s(string $n) { return $n; }
function b(bool $n) { return $n; }
function ni(?int $n) { return $n; }
function ar(array $n) { return $n; }
function u(int|string $n) { return $n; }
function o(DateTimeInterface $n) { return get_class($n); }
class Q { static function i(int $n) { return $n; } function d(float $n) { return $n; } function a(array $n) { return count($n); } }
class T { function __toString() { return 't'; } }
function t(callable $c) { try { var_dump($c()); } catch (TypeError $e) { echo str_replace(__FILE__, 'F', $e->getMessage()), "\n"; } }
echo "reflection\n";
t(fn() => (new ReflectionFunction('i'))->invoke('abc')); t(fn() => (new ReflectionFunction('i'))->invoke('12'));
t(fn() => (new ReflectionFunction('i'))->invoke([1])); t(fn() => (new ReflectionFunction('i'))->invoke(null));
t(fn() => (new ReflectionFunction('i'))->invoke(new T)); t(fn() => (new ReflectionFunction('i'))->invoke(true));
t(fn() => (new ReflectionFunction('d'))->invoke('abc')); t(fn() => (new ReflectionFunction('d'))->invoke('1.5'));
t(fn() => (new ReflectionFunction('d'))->invoke([1])); t(fn() => (new ReflectionFunction('d'))->invoke(new T));
t(fn() => (new ReflectionFunction('s'))->invoke([1])); t(fn() => (new ReflectionFunction('s'))->invoke(new T));
t(fn() => (new ReflectionFunction('s'))->invoke(5)); t(fn() => (new ReflectionFunction('s'))->invoke(null));
t(fn() => (new ReflectionFunction('b'))->invoke([1])); t(fn() => (new ReflectionFunction('b'))->invoke('x'));
t(fn() => (new ReflectionFunction('ni'))->invoke('abc')); t(fn() => (new ReflectionFunction('ni'))->invoke('7'));
t(fn() => (new ReflectionFunction('ar'))->invoke('abc')); t(fn() => (new ReflectionFunction('ar'))->invoke(3));
t(fn() => (new ReflectionFunction('u'))->invoke([1])); t(fn() => (new ReflectionFunction('u'))->invoke(1.0));
t(fn() => (new ReflectionFunction('o'))->invoke('abc')); t(fn() => (new ReflectionFunction('o'))->invoke(new T));
t(fn() => (new ReflectionMethod('Q', 'i'))->invoke(null, 'abc')); t(fn() => (new ReflectionMethod('Q', 'd'))->invoke(new Q, 'abc'));
t(fn() => (new ReflectionMethod('Q', 'a'))->invoke(new Q, 'abc')); t(fn() => (new ReflectionMethod('Q', 'i'))->invokeArgs(null, ['abc']));
t(fn() => (new ReflectionFunction('i'))->invokeArgs(['abc']));
