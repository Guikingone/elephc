<?php class P { static function s(string $n, int $k = 1): string { return "p$n$k"; } static function t(string $n) { return static::s($n); } static function w($o) { return $o; } }
class U extends P { static function s($n, $k = 2): string { return gettype($n) . json_encode($n) . gettype($k); } }
class V extends U { }
class X extends P { static function s(mixed $n, mixed $k = 3): string { return gettype($n) . json_encode($n) . gettype($k) . 'X'; } }
echo U::s(5), "\n", U::s([1]), "\n", U::s("a", null), "\n", V::t("q"), "\n", X::t("q"), "\n", X::s(4.5), "\n";
function f(P $p) { echo $p->s("abc"), $p::s("de"), $p->t("r"), "\n"; } f(new P); f(new U); f(new V); f(new X);
function g(string $c) { echo $c::s("abc"), "\n"; } g('U'); g('X'); g('P');
echo call_user_func([new V, 's'], 7), call_user_func('X::s', 8), "\n";
echo implode(',', array_map([U::class, 's'], ["a", "b"])), "\n";
