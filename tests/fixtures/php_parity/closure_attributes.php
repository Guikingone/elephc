<?php
class S { public $a; function get() { return $this->mk(); } function mk() { return #[\Closure(name: 'svc', class: 'App\X')] fn () => ($this->a ??= 3); } }
function names(array $l) { foreach ((new \ReflectionFunction($l[0]))->getAttributes(\Closure::class) as $attribute) { if ($name = $attribute->getArguments()['name'] ?? false) return [$name, $attribute->getArguments()['class'] ?? $name]; } if ($l[0] instanceof Closure) return ['Closure', 'Closure']; return []; }
$s = new S; echo implode(',', names([$s->get(), 'x'])), "\n";
$f = #[\Closure(name: 'svc2')] function () { return 1; }; echo implode(',', names([$f, 'x'])), "\n";
$h = [0 => [#[\Closure(name: 'n3', class: 'C3')] fn () => 1, 'on']]; foreach ($h as $p) echo implode(',', names($p)), "\n";
class D { private $l = []; function add($e, $l, $p = 0) { $this->l[$e][$p][] = $l; } function all() { foreach ($this->l as $e => $ps) foreach ($ps as $p => $ls) foreach ($ls as $k => &$x) echo implode(',', names($x)), "\n"; } }
$d = new D; $d->add('e', [#[\Closure(name: 'n4', class: 'C4')] fn () => new S, 'on']); $d->all();
