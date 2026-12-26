<?php
class G { public $a = 1; private $p = 2; private $d = ['k' => 'v'];
 function __get($n) { echo "get $n\n"; return $this->d[$n] ?? null; }
 function __set($n, $v) { echo "set $n\n"; $this->d[$n] = $v; }
 function __isset($n) { echo "isset $n\n"; return $n === 'k'; } }
$r = new ReflectionClass('G');
$proxy = fn() => $r->newLazyProxy(function () { echo "factory\n"; return new G; });
$ghost = fn() => $r->newLazyGhost(function ($o) { echo "initializer\n"; $o->a = 5; });
$g = $proxy(); echo $g->k, "\n"; $g = $proxy(); var_dump($g->p);
$g = $proxy(); $g->m = 4; var_dump($g->m); $g = $proxy(); var_dump(isset($g->zz), isset($g->k), empty($g->k));
$g = $proxy(); $n = 'k'; echo $g->$n, "\n"; $g->$n = 6; echo $g->$n, "\n"; echo $g->a, "\n";
$g = $ghost(); echo $g->k, "\n"; $g = $ghost(); var_dump($g->p); $g = $ghost(); var_dump(isset($g->zz)); echo $g->a, "\n";
