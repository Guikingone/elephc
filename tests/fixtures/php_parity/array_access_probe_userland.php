<?php
class AA implements ArrayAccess { function offsetExists(mixed $o): bool { echo "[E]"; return $o === 'a'; } function offsetGet(mixed $o): mixed { echo "[G]"; return 1; } function offsetSet(mixed $o, mixed $v): void {} function offsetUnset(mixed $o): void {} }
class P { public function __construct(private mixed $c) {}
  function a($n) { return isset($this->c[$n]) ? 'y' : 'n'; } function b(mixed $c, $n) { return isset($c[$n]) ? 'y' : 'n'; } function c(mixed $c, $n) { return empty($c[$n]) ? 'y' : 'n'; } function d(mixed $c, $n) { return $c[$n] ?? 'dflt'; } }
foreach ([new AA, new ArrayObject(['a' => 1])] as $o) { $p = new P($o); foreach (['a', 'z'] as $n) echo $p->a($n), $p->b($o, $n), $p->c($o, $n), $p->d($o, $n), "\n"; }
