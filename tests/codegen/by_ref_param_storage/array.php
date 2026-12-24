<?php
class K { public function __construct(public int $n = 0) {} }
class O { public function set(array &$x): void { $x = ["k" => 3]; } }
function set_arr(array &$x): void { $x = ["k" => 3]; }
function wrap(callable $c, $s) { $c($s); var_dump($s); }
function c1(array &$v, int $a): void {
    if ($v) { $v = ["k" => 3]; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (array &$x) { var_dump($x); $x = ["k" => 3]; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_arr(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_arr"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = ["k" => 3]; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (array &$s) use ($argc) { c1($s, $argc); }, [1, 2]);
function c2(array &$v, int $a): void {
    if (!($v)) { echo 'n'; } else { $v = ["k" => 3]; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (array &$x) { var_dump($x); $x = ["k" => 3]; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_arr(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_arr"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = ["k" => 3]; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (array &$s) use ($argc) { c2($s, $argc); }, [1, 2]);
function c3(array &$v, int $a): void {
    if ($v === [1, 2]) { $v = ["k" => 3]; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (array &$x) { var_dump($x); $x = ["k" => 3]; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_arr(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_arr"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = ["k" => 3]; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (array &$s) use ($argc) { c3($s, $argc); }, [1, 2]);
function c4(array &$v, int $a): void {
    if (is_array($v)) { $v = ["k" => 3]; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (array &$x) { var_dump($x); $x = ["k" => 3]; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_arr(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_arr"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = ["k" => 3]; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (array &$s) use ($argc) { c4($s, $argc); }, [1, 2]);
function c5(array &$v, int $a): void {
    $v = match (true) { $v => ["k" => 3], default => $v };
    $n = $a > 50;
    $f = $n ? "strlen" : function (array &$x) { var_dump($x); $x = ["k" => 3]; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_arr(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_arr"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = ["k" => 3]; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (array &$s) use ($argc) { c5($s, $argc); }, [1, 2]);
function c6(array &$v, int $a): void {
    if ($v instanceof K) { $v = ["k" => 3]; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (array &$x) { var_dump($x); $x = ["k" => 3]; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_arr(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_arr"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = ["k" => 3]; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (array &$s) use ($argc) { c6($s, $argc); }, [1, 2]);
function c7(array &$v, int $a): void {
    if ($v) { $v = ["k" => 3]; var_dump($v); return; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (array &$x) { var_dump($x); $x = ["k" => 3]; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_arr(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_arr"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = ["k" => 3]; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (array &$s) use ($argc) { c7($s, $argc); }, [1, 2]);
function c8(array &$v, int $a): void {

    $n = $a > 50;
    $f = $n ? "strlen" : function (array &$x) { var_dump($x); $x = ["k" => 3]; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_arr(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_arr"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = ["k" => 3]; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (array &$s) use ($argc) { c8($s, $argc); }, [1, 2]);
if ($argc > 9) { debug_backtrace(); }
