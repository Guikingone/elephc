<?php
class K { public function __construct(public int $n = 0) {} }
class O { public function set(float &$x): void { $x = 2.5; } }
function set_float(float &$x): void { $x = 2.5; }
function wrap(callable $c, $s) { $c($s); var_dump($s); }
function c1(float &$v, int $a): void {
    if ($v > 1) { $v = 2.5; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (float &$x) { var_dump($x); $x = 2.5; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 2.5; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (float &$s) use ($argc) { c1($s, $argc); }, 1.5);
function c2(float &$v, int $a): void {
    if (!($v > 1)) { echo 'n'; } else { $v = 2.5; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (float &$x) { var_dump($x); $x = 2.5; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 2.5; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (float &$s) use ($argc) { c2($s, $argc); }, 1.5);
function c3(float &$v, int $a): void {
    if ($v === 1.5) { $v = 2.5; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (float &$x) { var_dump($x); $x = 2.5; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 2.5; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (float &$s) use ($argc) { c3($s, $argc); }, 1.5);
function c4(float &$v, int $a): void {
    if (is_float($v)) { $v = 2.5; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (float &$x) { var_dump($x); $x = 2.5; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 2.5; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (float &$s) use ($argc) { c4($s, $argc); }, 1.5);
function c5(float &$v, int $a): void {
    $v = match (true) { $v > 1 => 2.5, default => $v };
    $n = $a > 50;
    $f = $n ? "strlen" : function (float &$x) { var_dump($x); $x = 2.5; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 2.5; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (float &$s) use ($argc) { c5($s, $argc); }, 1.5);
function c6(float &$v, int $a): void {
    if ($v instanceof K) { $v = 2.5; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (float &$x) { var_dump($x); $x = 2.5; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 2.5; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (float &$s) use ($argc) { c6($s, $argc); }, 1.5);
function c7(float &$v, int $a): void {
    if ($v > 1) { $v = 2.5; var_dump($v); return; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (float &$x) { var_dump($x); $x = 2.5; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 2.5; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (float &$s) use ($argc) { c7($s, $argc); }, 1.5);
function c8(float &$v, int $a): void {

    $n = $a > 50;
    $f = $n ? "strlen" : function (float &$x) { var_dump($x); $x = 2.5; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 2.5; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (float &$s) use ($argc) { c8($s, $argc); }, 1.5);
if ($argc > 9) { debug_backtrace(); }
