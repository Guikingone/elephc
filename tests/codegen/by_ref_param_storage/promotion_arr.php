<?php
function f(bool &$x) { $x = !$x; }
class O { public $p; }
function t() { $s = true; f($s); var_dump($s); $s = false; f($s); var_dump($s); $a = [1, &$s]; f($s); var_dump($a[1]); } t();
