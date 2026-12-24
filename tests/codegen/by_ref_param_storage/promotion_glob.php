<?php
function f(bool &$x) { $x = !$x; }
class O { public $p; }
$s = true; f($s); $s = false; f($s); var_dump($s); function t() { global $s; f($s); } t(); var_dump($s);
