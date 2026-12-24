<?php
function f(bool &$x) { $x = !$x; }
class O { public $p; }
function t() { $s = true; f($s); $s = false; f($s); var_dump($s); $o = new O; $o->p = &$s; f($s); var_dump($o->p); } t();
