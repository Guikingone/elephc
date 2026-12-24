<?php
class K { public function __construct(public int $n = 0) {} }
class O { public function set(string &$x): void { $x = "cd"; } }
function set_string(string &$x): void { $x = "cd"; }
function wrap(callable $c, $s) { $c($s); var_dump($s); }
function c1(string &$v, int $a): void {
    if ($v !== "") { $v = "cd"; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (string &$x) { var_dump($x); $x = "cd"; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_string(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_string"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = "cd"; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (string &$s) use ($argc) { c1($s, $argc); }, "ab");
function c2(string &$v, int $a): void {
    if (!($v !== "")) { echo 'n'; } else { $v = "cd"; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (string &$x) { var_dump($x); $x = "cd"; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_string(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_string"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = "cd"; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (string &$s) use ($argc) { c2($s, $argc); }, "ab");
function c3(string &$v, int $a): void {
    if ($v === "ab") { $v = "cd"; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (string &$x) { var_dump($x); $x = "cd"; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_string(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_string"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = "cd"; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (string &$s) use ($argc) { c3($s, $argc); }, "ab");
function c4(string &$v, int $a): void {
    if (is_string($v)) { $v = "cd"; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (string &$x) { var_dump($x); $x = "cd"; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_string(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_string"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = "cd"; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (string &$s) use ($argc) { c4($s, $argc); }, "ab");
function c5(string &$v, int $a): void {
    $v = match (true) { $v !== "" => "cd", default => $v };
    $n = $a > 50;
    $f = $n ? "strlen" : function (string &$x) { var_dump($x); $x = "cd"; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_string(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_string"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = "cd"; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (string &$s) use ($argc) { c5($s, $argc); }, "ab");
function c6(string &$v, int $a): void {
    if ($v instanceof K) { $v = "cd"; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (string &$x) { var_dump($x); $x = "cd"; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_string(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_string"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = "cd"; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (string &$s) use ($argc) { c6($s, $argc); }, "ab");
function c7(string &$v, int $a): void {
    if ($v !== "") { $v = "cd"; var_dump($v); return; }
    $n = $a > 50;
    $f = $n ? "strlen" : function (string &$x) { var_dump($x); $x = "cd"; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_string(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_string"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = "cd"; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (string &$s) use ($argc) { c7($s, $argc); }, "ab");
function c8(string &$v, int $a): void {

    $n = $a > 50;
    $f = $n ? "strlen" : function (string &$x) { var_dump($x); $x = "cd"; }; $f($v); var_dump($v);
    $g = $n ? "strlen" : function ($x) { var_dump(func_get_args()); }; $g($v, 1);
    $h = $n ? "strlen" : set_string(...); $h($v);
    $m = $n ? "strlen" : [new O, "set"]; $m($v);
    $c = $n ? "strlen" : "set_string"; call_user_func_array($c, [&$v]);
    $u = function () use (&$v) { var_dump($v); $v = "cd"; }; $u();
    var_dump($v, func_get_args());
}
wrap(function (string &$s) use ($argc) { c8($s, $argc); }, "ab");
if ($argc > 9) { debug_backtrace(); }
