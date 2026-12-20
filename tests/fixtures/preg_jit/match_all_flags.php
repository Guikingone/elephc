<?php
function count_flags(int $flags) { return preg_match_all('/(a)/', 'aaa', flags: $flags); }
function with_matches(int $flags) { $r = preg_match_all('/(a)/', 'aaa', $m, $flags); return $r . ':' . count($m); }
foreach ([0, 1, 2, 3, 4, 8, 255, 256, 257, 512, 772, 1024, 1025, 1026, 2048 + 2] as $f) {
    foreach (['count_flags', 'with_matches'] as $fn) {
        try { echo $f, ' ', $fn, ' ', $fn($f), "\n"; }
        catch (\Throwable $e) { echo $f, ' ', $fn, ' ', get_class($e), ': ', $e->getMessage(), "\n"; }
    }
}
