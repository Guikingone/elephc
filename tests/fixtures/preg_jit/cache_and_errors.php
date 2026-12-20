<?php
$host = '{^(?:(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}|localhost)(?::\d+)?$}i';
foreach (['example.com', 'sub.example.co.uk:8080', 'localhost', 'bad_host.com', '-x.com', "ex\nample.com"] as $h) {
    var_dump(preg_match($host, $h));
}
$route = '{^/blog/(?P<year>\d{4})/(?P<slug>[^/]++)(?:/page/(?P<page>\d+))?$}sD';
foreach (['/blog/2024/hello', '/blog/2024/hello/page/3', '/blog/24/hello', '/blog/2024/a/b'] as $u) {
    var_dump(preg_match($route, $u, $m)); echo json_encode($m), "\n";
}
echo preg_match_all('/\b(\w)(\w*)\b/u', 'héllo wörld über', $mm, PREG_SET_ORDER), json_encode($mm, JSON_UNESCAPED_UNICODE), "\n";
echo preg_replace('/(?<=a)b+/', 'X', 'abbb cabb b'), "\n";
echo preg_replace_callback('/\d+/', fn($m) => $m[0] * 2, 'a1 b22 c333'), "\n";
echo json_encode(preg_split('/[\s,]+/', "a, b  c,d")), "\n";
// errors
var_dump(preg_match('/(?:\D+|<\d+>)*[!?]/', 'foobar foobar foobar'));
var_dump(preg_last_error(), preg_last_error_msg());
var_dump(preg_match('/^(a+)+$/', str_repeat('a', 40) . 'b'));
var_dump(preg_last_error_msg());
var_dump(preg_match('/abc/u', "\xff"));
var_dump(preg_last_error_msg());
var_dump(@preg_match('/(unclosed/', 'x'));
var_dump(preg_last_error_msg());
var_dump(preg_match('/a/', 'a'));
var_dump(preg_last_error_msg());
// cache eviction: far more distinct patterns than the cache holds, then reuse the first ones
$sum = 0;
for ($i = 0; $i < 6000; $i++) { $sum += preg_match('/^p' . $i . 'x(\d)?$/', 'p' . $i . 'x7', $c) ? (int)$c[1] : 0; }
echo $sum, "\n";
var_dump(preg_match('/^p0x(\d)?$/', 'p0x7', $c), $c[1]);
var_dump(preg_match('/^p5999x(\d)?$/', 'p5999x7', $c), $c[1]);
// flags are part of the key
var_dump(preg_match('/abc/', 'ABC'), preg_match('/abc/i', 'ABC'), preg_match('/abc/', 'ABC'));
// a long subject, many global matches
echo preg_match_all('/\d/u', str_repeat("1é", 30000)), "\n";
