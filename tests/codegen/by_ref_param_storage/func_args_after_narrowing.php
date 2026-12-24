<?php
function uses_bt() { return debug_backtrace(); }
if ($argc > 5) { uses_bt(); }
function wrap(callable $c) { $s = true; return $c($s); }
function compute(callable $cb, bool &$save) { if ($save === null) { $save = false; } return $cb("z", $save); }
$cb = $argc > 5 ? "strlen" : function ($i) { return func_get_args(); };
var_dump(wrap(function (bool &$save) use ($cb) { return compute($cb, $save); }));
