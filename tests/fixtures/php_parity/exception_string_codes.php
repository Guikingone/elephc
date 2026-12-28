<?php
class A extends Exception { public function __construct($c) { parent::__construct('m'); $this->code = $c; } }
class B extends Exception { protected $code = 'E_B'; }
class C extends RuntimeException { public $code = 3; }
foreach ([new A('HY000'), new A(4), new B('x'), new C('y')] as $e) { var_dump($e->getCode()); foreach ((array) $e as $k => $v) if (str_contains($k, 'code')) { echo str_replace("\0", '~', $k), ' '; var_dump($v); } }
try { throw new B('q'); } catch (Exception $e) { var_dump($e->getCode()); }
$r = new ReflectionProperty('Exception', 'code'); var_dump($r->getValue(new A('Z1'))); var_dump((string) $r->getType());
$x = new Exception('p'); $r->setValue($x, 'S'); var_dump($x->getCode());
