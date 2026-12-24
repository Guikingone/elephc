<?php
function f(bool &$x) { $x = !$x; }
class O { public $p; }
function t($c) { $s = true; f($s); $s = false; f($s); var_dump($s); $c($s); var_dump($s); } t($argc > 5 ? "strlen" : function (&$x) { $x = "z"; });
