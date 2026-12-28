<?php
function t(callable $f) { try { var_dump($f()); } catch (TypeError $e) { echo preg_replace(['~/[^ :]*/[^:]*:~', '~, called in .* on line~'], ['F:', ', called on line'], $e->getMessage()), "\n"; } }
function u1() { $s = ['3', '4']; usort($s, fn(int $a, int $b) => $b <=> $a); return $s; }
function u2() { $s = [1, 'z']; usort($s, fn(int $a, int $b) => $b <=> $a); return $s; }
function u3() { $s = [3, 1, 2]; usort($s, fn(float $a, float $b) => $a <=> $b); return $s; }
function u4() { $s = [3, 1, 2]; usort($s, fn(string $a, string $b) => strcmp($a, $b)); return $s; }
function u5() { $s = ['b' => 3, 'a' => 1]; uasort($s, fn(float $a, float $b) => $a <=> $b); return $s; }
function u6() { $s = [5 => 3, 2 => 1]; uksort($s, fn(string $a, string $b) => strcmp($a, $b)); return $s; }
function u7() { $s = ['3', '4']; usort($s, fn(?int $a, ?int $b) => $b <=> $a); return $s; }
function u8() { $s = ['3', 'x']; usort($s, fn(int $a, int $b) => $b <=> $a); return $s; }
function m1() { return array_map(fn(int $q) => $q, [1.0, 2.0]); }
function m2() { return array_map(fn(float $q) => $q * 2, [1.5, 2.0]); }
function m4() { return array_map(fn(string $q) => "<$q>", [1.5, 2.0]); }
function m5() { return array_map(fn($q) => $q > 1.6, [1.5, 2.0]); }
function m6() { return array_map(fn(float $q) => $q, [1, 2]); }
foreach (['u1','u2','u3','u4','u5','u6','u7','u8','m1','m2','m4','m5','m6'] as $f) { echo $f, "\n"; t($f); }
