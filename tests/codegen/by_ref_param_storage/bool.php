<?php
class K { public function __construct(public int $n = 0) {} }
class O { public function set(bool &$x): void { $x = false; } }
function set_bool(bool &$x): void { $x = false; }
function wrap(callable $c, $s) { $c($s); var_dump($s); }
function c1(bool &$v, int $a): void {
    if ($v) { $v = false; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (bool &$x) { var_dump($x); $x = false; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_bool(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_bool"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = false; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (bool &$s) use ($argc) { c1($s, $argc); }, true);
function c2(bool &$v, int $a): void {
    if (!($v)) { echo 'n'; } else { $v = false; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (bool &$x) { var_dump($x); $x = false; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_bool(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_bool"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = false; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (bool &$s) use ($argc) { c2($s, $argc); }, true);
function c3(bool &$v, int $a): void {
    if ($v === true) { $v = false; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (bool &$x) { var_dump($x); $x = false; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_bool(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_bool"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = false; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (bool &$s) use ($argc) { c3($s, $argc); }, true);
function c4(bool &$v, int $a): void {
    if (is_bool($v)) { $v = false; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (bool &$x) { var_dump($x); $x = false; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_bool(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_bool"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = false; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (bool &$s) use ($argc) { c4($s, $argc); }, true);
function c5(bool &$v, int $a): void {
    $v = match (true) { $v => false, default => $v };
    $n = $a > 50;
    $f = $n ? "strlen" : function (bool &$x) { var_dump($x); $x = false; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_bool(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_bool"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = false; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (bool &$s) use ($argc) { c5($s, $argc); }, true);
function c6(bool &$v, int $a): void {
    if ($v instanceof K) { $v = false; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (bool &$x) { var_dump($x); $x = false; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_bool(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_bool"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = false; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (bool &$s) use ($argc) { c6($s, $argc); }, true);
function c7(bool &$v, int $a): void {
    if ($v) { $v = false; var_dump($v); return; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (bool &$x) { var_dump($x); $x = false; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_bool(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_bool"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = false; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (bool &$s) use ($argc) { c7($s, $argc); }, true);
function c8(bool &$v, int $a): void {

    $n = $a > 50;
    $f = $n ? "strlen" : function (bool &$x) { var_dump($x); $x = false; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_bool(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_bool"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = false; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (bool &$s) use ($argc) { c8($s, $argc); }, true);
if ($argc > 9) { debug_backtrace(); }
