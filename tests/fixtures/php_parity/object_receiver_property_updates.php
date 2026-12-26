<?php
class A { public int $id = 1; public $n = 2; private $z = 5; public string $s = "a"; protected $q = 3;
 function push(int $x): int { return $x + 1; } }
class V { public $n; function push(int $x): void { echo "void\n"; } }
class M { private $d = []; function __set($n, $v) { echo "set $n\n"; $this->d[$n] = $v; } function __get($n) { return $this->d[$n]; } }
class It implements IteratorAggregate { public $k = [1, 2]; function getIterator(): Iterator { return new ArrayIterator($this->k); } }
function o(int $n): object { return match ($n) { 0 => new V, 1 => new A, 2 => new M, default => new stdClass }; }
function w(object $o) { foreach ($o as $k => &$v) { $v = 7; echo $k, "\n"; } unset($v); }
$p = o($argc); var_dump($p->push(4), o(0)->push(4));
unset($p->n); var_dump(isset($p->n)); unset($p->id);
try { echo $p->id; } catch (Error $e) { echo $e->getMessage(), "\n"; }
$p->id = 3; $p->s .= 'b'; $p->id += 2; echo $p->id, $p->s, "\n";
$m = o(2); $m->late = 4; echo $m->late, "\n"; $d = o(3); $d->x = [1]; $d->x[] = 2; var_dump($d);
$a = new A; w($a); var_dump($a); foreach ($a as $k => &$v) { if ($k === 'n') $v = 'x'; } unset($v); var_dump($a);
try { w(new It); } catch (Error $e) { echo $e->getMessage(), "\n"; }
