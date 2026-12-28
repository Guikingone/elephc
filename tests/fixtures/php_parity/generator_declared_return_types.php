<?php
abstract class T { public function y(string $n, array $c = []): iterable { yield $n; } abstract function z(): iterable; }
class U extends T { function z(): iterable { yield 1; } function g(): \Generator { yield 1; } function t(): \Traversable { yield 1; } function i(): \Iterator { yield 2; } function n() { yield 1; } }
function f(): iterable { yield 3; }
$c = function (): iterable { yield 4; };
foreach (['y','z','g','t','i','n'] as $m) { $r = new ReflectionMethod('U', $m); echo $m, ' ', $r->getReturnType() ?? 'none', ' ', $r->isGenerator() ? 'g' : '-', "\n"; }
echo (new ReflectionFunction('f'))->getReturnType(), (new ReflectionFunction($c))->getReturnType(), "\n";
$name = $argc > 0 ? 'U' : 'T'; echo (new ReflectionMethod($name, 'y'))->getReturnType(), "\n"; $o = new U; $mm = 'y'; echo (new ReflectionMethod($o, $mm))->getReturnType(), "\n";
foreach ((new ReflectionClass($o))->getMethods() as $m) echo $m->name, ':', $m->getReturnType() ?? '', ' ';
