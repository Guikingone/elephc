<?php
function f(bool &$x) { $x = !$x; }
class O { public $p; }
function t() { $s = true; f($s); $s = false; f($s); var_dump($s); $a = []; $a[] = &$s; f($s); var_dump($a[0]); } t();
