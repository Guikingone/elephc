<?php
function f(bool &$x) { $x = !$x; }
class O { public $p; }
function t() { $s = true; for ($i = 0; $i < 4; $i++) { f($s); var_dump($s); if ($i == 1) { $c = function () use (&$s) { f($s); }; $c(); continue; } } var_dump($s); } t();
