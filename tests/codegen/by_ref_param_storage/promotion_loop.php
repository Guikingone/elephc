<?php
function f(bool &$x) { $x = !$x; }
class O { public $p; }
function t() { $s = true; $a = []; for ($i = 0; $i < 4; $i++) { f($s); var_dump($s); if ($i == 1) { $a = [&$s]; continue; } } var_dump($a[0]); } t();
