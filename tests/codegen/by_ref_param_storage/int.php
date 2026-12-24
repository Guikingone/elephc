<?php
class K { public function __construct(public int $n = 0) {} }
class O { public function set(int &$x): void { $x = 7; } }
function set_int(int &$x): void { $x = 7; }
function wrap(callable $c, $s) { $c($s); var_dump($s); }
function c1(int &$v, int $a): void {
    if ($v > 1) { $v = 7; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (int &$x) { var_dump($x); $x = 7; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 7; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (int &$s) use ($argc) { c1($s, $argc); }, 5);
function c2(int &$v, int $a): void {
    if (!($v > 1)) { echo 'n'; } else { $v = 7; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (int &$x) { var_dump($x); $x = 7; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 7; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (int &$s) use ($argc) { c2($s, $argc); }, 5);
function c3(int &$v, int $a): void {
    if ($v === 5) { $v = 7; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (int &$x) { var_dump($x); $x = 7; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 7; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (int &$s) use ($argc) { c3($s, $argc); }, 5);
function c4(int &$v, int $a): void {
    if (is_int($v)) { $v = 7; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (int &$x) { var_dump($x); $x = 7; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 7; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (int &$s) use ($argc) { c4($s, $argc); }, 5);
function c5(int &$v, int $a): void {
    $v = match (true) { $v > 1 => 7, default => $v };
    $n = $a > 50;
    $f = $n ? "strlen" : function (int &$x) { var_dump($x); $x = 7; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 7; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (int &$s) use ($argc) { c5($s, $argc); }, 5);
function c6(int &$v, int $a): void {
    if ($v instanceof K) { $v = 7; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (int &$x) { var_dump($x); $x = 7; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 7; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (int &$s) use ($argc) { c6($s, $argc); }, 5);
function c7(int &$v, int $a): void {
    if ($v > 1) { $v = 7; var_dump($v); return; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (int &$x) { var_dump($x); $x = 7; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 7; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (int &$s) use ($argc) { c7($s, $argc); }, 5);
function c8(int &$v, int $a): void {

    $n = $a > 50;
    $f = $n ? "strlen" : function (int &$x) { var_dump($x); $x = 7; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $u = function () use (&$v) { var_dump($v); $v = 7; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (int &$s) use ($argc) { c8($s, $argc); }, 5);
if ($argc > 9) { debug_backtrace(); }
