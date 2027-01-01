<?php
function f1($l, $r) { return $l . $r; }
function f2($l, $r = 5) { return $l . '/' . $r; }
function f3($l) { var_dump($l); }
class K { function m($a, $b) { return "$a-$b"; } static function s($a) { var_dump($a); } function __construct(public $z = null) {} }
$m = json_decode('["A", 2.5, [1], null]');
echo (new ReflectionFunction('f1'))->invoke("A", "B"), "\n";
echo (new ReflectionFunction('f1'))->invoke($m[0], $m[1]), "\n";
echo (new ReflectionFunction('f2'))->invokeArgs(["A"]), "\n";
echo (new ReflectionFunction('f2'))->invoke($m[1], "x"), "\n";
(new ReflectionFunction('f3'))->invoke($m[2]);
(new ReflectionFunction('f3'))->invoke([1, 'a']);
(new ReflectionFunction('f3'))->invoke(null);
(new ReflectionFunction('f3'))->invoke(1.5);
echo (new ReflectionMethod('K', 'm'))->invoke(new K, "A", "B"), "\n";
echo (new ReflectionMethod('K', 'm'))->invoke(new K, $m[0], true), "\n";
(new ReflectionMethod('K', 's'))->invoke(null, "q");
var_dump((new ReflectionClass('K'))->newInstance("zz")->z, (new ReflectionClass('K'))->newInstance($m[1])->z);
function g1($l) { var_dump($l); }
function g2($l) { var_dump($l); }
g1("direct"); g2(3);
(new ReflectionFunction('g1'))->invoke($m[2]);
(new ReflectionFunction('g1'))->invoke([1, 'a']);
(new ReflectionFunction('g2'))->invoke("text");
(new ReflectionFunction('g2'))->invoke($m[0]);
(new ReflectionFunction('g2'))->invokeArgs([$m[1]]);
call_user_func('g2', "cuf");
$f = 'g2'; $f("dyn"); $f($m[0]);
