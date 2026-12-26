<?php
class A { public int $id = 1; public $n = 2; private $z = 5; public string $s = "a"; protected $q = 3; }
class It implements IteratorAggregate { public $k = [1, 2]; function getIterator(): Iterator { return new ArrayIterator($this->k); } }
class Ho { public object $o; }
function w(object $o) { foreach ($o as $k => &$v) { $v = 7; echo $k, "\n"; } unset($v); }
$a = new A; w($a); var_dump($a); foreach ($a as $k => &$v) { if ($k === 'n') $v = 'x'; } unset($v); var_dump($a);
$h = new Ho; $h->o = new A; foreach ($h->o as &$v) { $v = 9; } unset($v); var_dump($h);
try { w(new It); } catch (Error $e) { echo $e->getMessage(), "\n"; }
