<?php
set_error_handler(function ($no, $message, $file, $line) { echo "[$no] $message @$line\n"; return true; });
class A { private $p = 1; public $u = 2; public int $t; protected $d = [];
 function __get($n) { echo "get $n\n"; return $this->$n; }
 function __isset($n) { echo "isset $n\n"; return isset($this->$n); }
 function __unset($n) { echo "unset $n\n"; unset($this->$n); }
 function drop() { unset($this->u, $this->t); }
}
class B extends A { private $z = 3; function __get($n) { echo "B $n\n"; return parent::__get($n); } }
class S { function __get($n) { echo "S\n"; return $this->fixed; } function __isset($n) { echo "Si\n"; return isset($this->fixed); } function __unset($n) { echo "Su\n"; unset($this->fixed); } }
class O { function __get($n) { echo "O $n\n"; return outside($this, $n); } private $h = 4; }
function outside($o, $n) { try { return $o->$n; } catch (Error $e) { return $e->getMessage(); } }
class E { function __get($n) { echo "E\n"; throw new Exception("e$n"); } }
class T { function __get(string $n): int { echo "T\n"; $x = $this->$n; return $x ?? 5; } }
class M { function __get($n) { echo "M $n\n"; return $n === 'a' ? $this->b : $this->a; } }
class R { private $s = []; function &__get($n) { echo "R $n\n"; $this->s[$n] ??= $this->$n; return $this->s[$n]; } }
class K { function __get($n) { $n2 = $n; $n = 'changed'; return $this->$n2; } }
$k = $argc ? 'q' : 'r';
$a = new A;
var_dump($a->q); var_dump($a->$k); var_dump(isset($a->q), isset($a->$k), $a->q ?? 'dflt', empty($a->q));
unset($a->q, $a->$k); var_dump($a->p);
$a->drop(); var_dump($a->u); try { var_dump($a->t); } catch (Error $e) { echo $e->getMessage(), "\n"; }
$b = new B; var_dump($b->q); try { var_dump($b->z); } catch (Error $e) { echo $e->getMessage(), " ", $e->getLine(), "\n", str_replace(__FILE__, 'F', $e->getTraceAsString()), "\n"; }
$s = new S; var_dump($s->fixed, $s->other, isset($s->fixed), isset($s->x)); unset($s->fixed, $s->x);
$o = new O; var_dump($o->h); var_dump($o->nope);
$e = new E; for ($i = 0; $i < 2; $i++) { try { $e->q; } catch (Exception $x) { echo $x->getMessage(), "\n"; } }
$m = new M; var_dump($m->a); $r = new R; var_dump($r->list); var_dump((new K)->q);
echo "direct\n"; var_dump($a->__get('q')); var_dump($a->__isset('q')); $a->__unset('q');
