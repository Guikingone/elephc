<?php
function f(bool &$x) { $x = !$x; }
class O { public $p; }
function t() { $s = true; f($s); $s = false; f($s); var_dump($s); $x = [true, false]; foreach ($x as &$s) { f($s); } var_dump($x); } t();
