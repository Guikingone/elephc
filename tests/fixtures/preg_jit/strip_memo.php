<?php
$patterns = ['/a+b/i', '#a/b#', '{a{2}}', ' ~a b~x', '/a+b/', '/a+b/m', "/a\n+b/s", '(a(b))', '/^$/D'];
$subjects = ['AAB', 'a/b', 'aa', 'ab', 'aab', "a\n\nb", 'ab', ''];
for ($round = 0; $round < 3; $round++) {
    foreach ($patterns as $p) {
        $row = [];
        foreach ($subjects as $s) { $row[] = preg_match($p, $s); }
        echo $p, ' ', implode('', $row), "\n";
    }
}
// rejected patterns keep failing, and warning, on every call
foreach ([1, 2, 3] as $_) {
    var_dump(@preg_match('/abc/Q', 'abc'), preg_last_error_msg());
    var_dump(@preg_match('abc', 'abc'));
    var_dump(@preg_match('/abc', 'abc'));
}
// the same buffer content changing between calls is never served from the memo
$base = 'x';
$out = '';
for ($i = 0; $i < 20; $i++) {
    $pat = '/' . str_repeat('a', $i % 5 + 1) . $base . '/' . ($i % 2 ? 'i' : '');
    $out .= preg_match($pat, 'AAx') . preg_match($pat, 'aax');
}
echo $out, "\n";
// error text of a rejected pattern after the same pattern was seen valid with another modifier
var_dump(preg_match('/abc/i', 'ABC'));
var_dump(@preg_match('/abc/ie', 'ABC'));
var_dump(preg_match('/abc/i', 'ABC'));
