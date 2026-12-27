<?php
class A { public $v; public function __construct(?int $q = null) { $this->v = $q; } }
class B { public $v; public function __construct(int $q) { $this->v = $q; } }
class C { public $v; public function __construct(string $s, int $q = 3) { $this->v = [$s, $q]; } }
class D { public $v; public function __construct(int|string $s, ?array $q = null) { $this->v = [$s, $q]; } }
class E { public $v; public function __construct(DateTime $s) { $this->v = 1; } }
class F { public $v; public function __construct(array $s) { $this->v = $s; } }
function mk(string $c, mixed ...$a) { try { $o = new $c(...$a); echo $c, ' ', json_encode($o), "\n"; } catch (Throwable $e) { echo $c, ' ', get_class($e), ' ', str_replace(__FILE__, 'F', $e->getMessage()), ' ', $e->getLine(), "\n"; } }
function one(string $c, mixed $a) { try { $o = new $c($a); echo $c, ' ', json_encode($o), "\n"; } catch (Throwable $e) { echo $c, ' ', get_class($e), ' ', str_replace(__FILE__, 'F', $e->getMessage()), ' ', $e->getLine(), "\n"; } }
foreach (['A','B','C','D','E','F'] as $c) foreach ([null, 'zz', '12', 4.0, [1], true, new stdClass] as $v) { one($c, $v); mk($c, $v); }
$c = $argc > 5 ? 'B' : 'A'; try { var_dump(new $c('zz')); } catch (TypeError $e) { echo "ok\n"; }
