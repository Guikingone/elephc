<?php
function f(bool &$x) { $x = !$x; }
class O { public $p; }
function t() { $s = true; f($s); $s = false; f($s); var_dump($s); $c = function () use (&$s) { f($s); }; $c(); var_dump($s); } t();
