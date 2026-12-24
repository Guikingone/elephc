<?php
function f(bool &$x) { $x = !$x; }
class O { public $p; }
function t() { $s = true; for ($i = 0; $i < 4; $i++) { f($s); var_dump($s); if ($i == 1) { $r = &$s; continue; } } var_dump($s); } t();
