<?php
set_error_handler(function ($no, $message, $file, $line) { echo "[$no] $message @$line\n"; return true; });
class P1 { private $x = 1; function __get($n) { return debug_backtrace()[0]['function']; } }
class T2 { public ?T2 $next = null; public $v; function __get($n) { return $this->next->$n; } }
$a = new T2; $b = new T2; $a->next = $b; $b->next = null; unset($a->v, $b->v);
try { var_dump($a->v); } catch (Error $e) { echo $e->getMessage(), "\n"; }
class F { function __get($n) { $f = new Fiber(function () use ($n) { return $this->$n; }); $f->start(); return $f->getReturn(); } }
var_dump((new F)->q);
class Ov { function __get($n) { return $n; } }
$o = new Ov; echo $o->a, $o->a, $o->{'b c'}, (new P1)->x, "\n";
trait Mg { private $data = ['k' => 1]; function __get($n) { return $this->data[$n] ?? $this->$n; } function __isset($n) { return isset($this->data[$n]) || isset($this->$n); } }
class Ut { use Mg; } $u = new Ut; var_dump($u->k, isset($u->k), isset($u->zz), $u->zz);
$anon = new class { function __get($n) { return $this->$n; } }; var_dump($anon->foo);
$g = (function () { $o = new class { function __get($n) { yield $n; } }; foreach ($o->it as $v) echo $v, "\n"; }); $g();
class Q { private $h = 4; }
function readit($o, $n) { return $o->$n; }
function mid($o, $n) { return readit($o, $n); }
class W { function go($n) { return mid(new Q, $n); } }
try { (new W)->go('h'); } catch (Error $e) { echo $e->getLine(), $e->getMessage(), "\n", str_replace(__FILE__, 'F', $e->getTraceAsString()), "\n"; }
class Om { function __get($n) { return outside($this, $n); } private $h = 4; }
function outside($o, $n) { return $o->$n; }
try { (new Om)->h; } catch (Error $e) { echo $e->getLine(), $e->getMessage(), "\n", str_replace(__FILE__, 'F', $e->getTraceAsString()), "\n"; }
