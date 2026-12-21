<?php
$subjects = ['one  two   three', 'x', "a\0b  c\0\0d", '', 'tail  ', "  lead", str_repeat('ab ', 40)];
foreach ($subjects as $i => $s) {
    echo $i, ' replace ', bin2hex(preg_replace('/\s+/', '_', $s)), "\n";
    echo $i, ' replace-none ', bin2hex(preg_replace('/q+/', '_', $s)), "\n";
    echo $i, ' replace-limit ', bin2hex(preg_replace('/\s+/', '$0|', $s, 1, $n)), ' ', $n, "\n";
    echo $i, ' split ', bin2hex(implode('#', preg_split('/\s+/', $s))), ' ', count(preg_split('/\s+/', $s, -1, PREG_SPLIT_NO_EMPTY)), "\n";
    echo $i, ' all ', preg_match_all('/[a-z]+/', $s), ' ', preg_match_all('/\0|\s/', $s, $m), ' ', count($m[0]), "\n";
    echo $i, ' match ', preg_match('/(?<w>[a-z]+)\s*(?<z>[a-z]*)/', $s, $m), ' ', json_encode($m), "\n";
    echo $i, ' cb ', bin2hex(preg_replace_callback('/[a-z]+/', fn($m) => strtoupper($m[0]), $s)), "\n";
}
echo bin2hex(preg_replace('/b/', 'X', "a\0b\0")), "\n";
