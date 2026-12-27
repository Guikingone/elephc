<?php
// Each argument a variadic collects is bound to its declared type, by position or by name.

namespace Case1 {
    // A deprecation would print this file's own path.
    error_reporting(E_ALL & ~E_DEPRECATED);
    function q($a = 1, ...$v) { return [$a, $v]; } $h = json_decode('{"b":1,"c":"2"}', true);
    echo json_encode([q(...$h), q(...['x' => 1]), q(...[4, 5, 6]), q(...$h, ...['d' => 3])]);
    $m = json_decode('{"0":9,"1":8,"z":7}', true);
    echo json_encode([q(...$m), q(...['a' => 3, 'k' => 4]), q(1, ...$h, ...[4])]);
}

namespace Case2 {
    function q(int $a = 1, int $b = 2, int ...$v) { return [$a, $b, $v]; } $h = json_decode('{"b":5,"c":"2"}', true);
    echo json_encode([q(...$h), q(7, ...['c' => 1]), q(...[1, 2, 3, "4"])]);
    try { q(1, 2, 3, ...["x"]); } catch (\TypeError $e) { echo \strtok($e->getMessage(), ","), "\n"; } try { q(1, 2, 3, ...['r' => 'x']); } catch (\TypeError $e) { echo \strtok($e->getMessage(), ","), "\n"; }
}

namespace Case3 {
    function q($a = 1, ...$v) { return [$a, $v]; } $h = json_decode('{"b":1}', true);
    var_dump(q(...$h, ...['d' => 3]));
}

namespace Case4 {
    function q($a = 1, ...$v) { return [$a, $v]; } $h = json_decode('{"b":1}', true);
    var_dump(q(...$h, d: 3));
    var_dump(q(...[7], a2: 3));
    $l = $argc ? [5, 6] : [];
    var_dump(q(...$l, z: 1));
}

namespace Case5 {
    function q(...$v) { return $v; } $h = json_decode('{"b":1}', true);
    var_dump(q(...$h, d: 3));
    var_dump(q(5, ...$h, d: 3));
    try { q(...$h, b: 4); } catch (\Error $e) { echo \strtok($e->getMessage(), ","), "\n"; }
}

namespace Case6 {
    function q(int $a = 1, int ...$v) { return [$a, $v]; } $h = json_decode('{"b":"2"}', true);
    var_dump(q(...$h, a: 3));
    try { q(...$h, z: "x"); } catch (\Error $e) { echo \strtok($e->getMessage(), ","), "\n"; } try { q(...[1], a: 3); } catch (\Error $e) { echo \strtok($e->getMessage(), ","), "\n"; } $l = $argc ? [5] : [];
    try { q(...$l, a: 3); } catch (\Error $e) { echo \strtok($e->getMessage(), ","), "\n"; }
}

namespace Case7 {
    class C { function q(int ...$v) { return $v; } static function s($a, string ...$v) { return $v; } } try { var_dump((new C)->q(...['b' => 'x'])); } catch (\Error $e) { echo \strtok($e->getMessage(), ","), "\n"; } try { var_dump((new C)->q(b: 'x')); } catch (\Error $e) { echo \strtok($e->getMessage(), ","), "\n"; } try { var_dump((new C)->q('x')); } catch (\Error $e) { echo \strtok($e->getMessage(), ","), "\n"; } $h = json_decode('{"b":"2"}', true);
    var_dump((new C)->q(...$h, k: 5), C::s(1, ...$h, k: 5));
}

namespace Case8 {
    $f = function (int ...$v) { return $v; };
    var_dump($f("9"), $f(...["9"]), $f(k: "4"));
    $g = fn (int $a, ?int ...$v) => $v;
    var_dump($g(1, "9", null));
    class K { function __invoke(string ...$v) { return $v; } } var_dump((new K)(4, 5.5));
    $k = new K;
    var_dump($k(true));
}

namespace Case9 {
    function t(int ...$v) { return $v; } echo json_encode(t("3", 1.0, true));
    try { t("x"); } catch (\TypeError $e) { echo \strtok($e->getMessage(), ","), "\n"; }
}

namespace Case10 {
    function t(int ...$v) { return $v; } echo json_encode(t(a: "3"));
}

namespace Case11 {
    function t(int ...$v) { return $v; } try { t(1, a: "x"); } catch (\TypeError $e) { echo \strtok($e->getMessage(), ","), "\n"; }
}

namespace Case12 {
    function t(int ...$v) { return $v; } $s = $argc ? "7" : "x";
    echo json_encode(t(a: $s, b: 2.0, c: 2.5));
}

namespace Case13 {
    function t(?int ...$v) { return $v; } $s = $argc ? "7" : "x";
    echo json_encode(t($s, "4", null, 2.0));
}

namespace Case14 {
    function t(?int ...$v) { return $v; } $s = $argc ? "7" : "x";
    echo json_encode(t(a: $s, b: null, c: true));
    try { t(1, $argc ? "u" : "2"); } catch (\TypeError $e) { echo \strtok($e->getMessage(), ","), "\n"; }
}

namespace Case15 {
    function t(?float ...$v) { return $v; } $s = $argc ? "7.5" : "x";
    var_dump(t(a: $s, b: null, c: 3));
    class C { static function s(float ...$v) { return $v; } function m(?int ...$v) { return $v; } function __construct(int ...$v) { var_dump($v); } } var_dump(C::s("1.5", 2));
    $c = new C("4", a: "5");
    var_dump($c->m("6", null, z: "8"));
    $f = function (int ...$v) { return $v; };
    var_dump($f("9"));
}
