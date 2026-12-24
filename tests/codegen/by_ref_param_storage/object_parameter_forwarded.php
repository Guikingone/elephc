<?php
class K { public function __construct(public int $n = 0) {} }
function c1(K &$v): void { $f = $GLOBALS["argc"] > 5 ? "strlen" : function (K &$x) { echo $x->n; $x = new K(2); }; $f($v); echo $v->n, "\n"; }
$s = new K(1); c1($s); echo $s->n, "\n";
