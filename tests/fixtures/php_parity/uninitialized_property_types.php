<?php
class A { public array $l; private array $m; public iterable $i; public int|string $u; public int|float|null $w; public mixed $x; public self $s;
 function push(int $x) { $this->m[] = $x; return count($this->m); } }
class B { private array $m = [1]; function __construct() { unset($this->m); } }
var_dump(new A, new B);
