<?php
function f(bool &$x) { $x = !$x; }
class O { public $p; }
function t() { $s = true; $o = new O; for ($i = 0; $i < 4; $i++) { f($s); var_dump($s); if ($i == 1) { $o->p = &$s; continue; } } var_dump($o->p); } t();
