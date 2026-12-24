<?php
function f(bool &$x) { $x = !$x; }
class O { public $p; }
function t() { static $s = true; f($s); var_dump($s); $a = [&$s]; f($s); var_dump($a[0]); } t(); t();
