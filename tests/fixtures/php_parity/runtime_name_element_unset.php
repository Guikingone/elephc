<?php
class D { public $l = ['a' => 1, 'b' => ['c' => 5]]; public array $t = ['a' => 1, 'b' => ['c' => 1, 'd' => 2]]; public $z; }
#[AllowDynamicProperties] class E { public $a; }
function d($o, $n) { unset($o->$n['a']); unset($o->$n['b']['c']); return $o; }
echo json_encode([d(new E, 'a'), d(new D, 'l'), d(new D, 't'), d(new D, 'z')]), "\n";
$s = new stdClass; $s->q = ['a' => 1, 'b' => 3]; $s->r = null; echo json_encode([d($s, 'r')]), "\n";
$s->q = ['a' => 1, 'b' => ['c' => 1]]; echo json_encode(d($s, 'q')), "\n";
function dq($o) { unset($o->a['a']); return $o; } echo json_encode(dq(new E)), "\n";
class M { public $l = ['a' => 1, 'b' => 2]; public array $t = ['a' => 1, 'b' => ['c' => 1, 'd' => 2]]; public $z;
 function own($n) { unset($this->$n['a']); return $this; } function own2($n) { unset($this->$n['b']['c']); return $this; } }
function m(M $o, string $n) { unset($o->$n['a']); return $o; }
echo json_encode([m(new M, 'l'), m(new M, 't'), m(new M, 'z')]), "\n";
echo json_encode([(new M)->own('l'), (new M)->own2('t'), (new M)->own2('z')]), "\n";
