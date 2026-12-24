<?php
function r_int(int &$p): void { unset($p); $q = 7; $p = &$q; var_dump($p); $p = 8; var_dump($q); }
function g_int(int &$p): void { unset($p); global $g_int; $p = 'ab'; var_dump($p); }
function s_int(int &$p): void { unset($p); static $p = 'st'; var_dump($p); $p = 'ab'; var_dump($p); }
function f_int(int &$p): void { unset($p); $a = ['ab', 'w']; foreach ($a as &$p) { var_dump($p); } unset($p); var_dump($a); }
function c_int(int &$p): void { unset($p); try { throw new RuntimeException('m'); } catch (RuntimeException $p) { echo $p->getMessage(), "\n"; } }
function l_int(int &$p): void { unset($p); [$p] = ['list']; var_dump($p); [$p] = ['ab']; var_dump($p); }
function k_int(int &$p): void { $x = $p; unset($p); $p = 'after'; var_dump($x, $p); }
$g_int = 'G';
$v = 41;
r_int($v); var_dump($v); g_int($v); var_dump($v); s_int($v); var_dump($v); f_int($v); var_dump($v);
c_int($v); var_dump($v); l_int($v); var_dump($v); k_int($v); var_dump($v);
function r_bool(bool &$p): void { unset($p); $q = false; $p = &$q; var_dump($p); $p = true; var_dump($q); }
function g_bool(bool &$p): void { unset($p); global $g_bool; $p = 7; var_dump($p); }
function s_bool(bool &$p): void { unset($p); static $p = 'st'; var_dump($p); $p = 7; var_dump($p); }
function f_bool(bool &$p): void { unset($p); $a = [7, 'w']; foreach ($a as &$p) { var_dump($p); } unset($p); var_dump($a); }
function c_bool(bool &$p): void { unset($p); try { throw new RuntimeException('m'); } catch (RuntimeException $p) { echo $p->getMessage(), "\n"; } }
function l_bool(bool &$p): void { unset($p); [$p] = ['list']; var_dump($p); [$p] = [7]; var_dump($p); }
function k_bool(bool &$p): void { $x = $p; unset($p); $p = 'after'; var_dump($x, $p); }
$g_bool = 'G';
$v = true;
r_bool($v); var_dump($v); g_bool($v); var_dump($v); s_bool($v); var_dump($v); f_bool($v); var_dump($v);
c_bool($v); var_dump($v); l_bool($v); var_dump($v); k_bool($v); var_dump($v);
function r_float(float &$p): void { unset($p); $q = 2.5; $p = &$q; var_dump($p); $p = 3.5; var_dump($q); }
function g_float(float &$p): void { unset($p); global $g_float; $p = 'cd'; var_dump($p); }
function s_float(float &$p): void { unset($p); static $p = 'st'; var_dump($p); $p = 'cd'; var_dump($p); }
function f_float(float &$p): void { unset($p); $a = ['cd', 'w']; foreach ($a as &$p) { var_dump($p); } unset($p); var_dump($a); }
function c_float(float &$p): void { unset($p); try { throw new RuntimeException('m'); } catch (RuntimeException $p) { echo $p->getMessage(), "\n"; } }
function l_float(float &$p): void { unset($p); [$p] = ['list']; var_dump($p); [$p] = ['cd']; var_dump($p); }
function k_float(float &$p): void { $x = $p; unset($p); $p = 'after'; var_dump($x, $p); }
$g_float = 'G';
$v = 1.5;
r_float($v); var_dump($v); g_float($v); var_dump($v); s_float($v); var_dump($v); f_float($v); var_dump($v);
c_float($v); var_dump($v); l_float($v); var_dump($v); k_float($v); var_dump($v);
function r_str(string &$p): void { unset($p); $q = 'ab'; $p = &$q; var_dump($p); $p = 'z'; var_dump($q); }
function g_str(string &$p): void { unset($p); global $g_str; $p = 9; var_dump($p); }
function s_str(string &$p): void { unset($p); static $p = 'st'; var_dump($p); $p = 9; var_dump($p); }
function f_str(string &$p): void { unset($p); $a = [9, 'w']; foreach ($a as &$p) { var_dump($p); } unset($p); var_dump($a); }
function c_str(string &$p): void { unset($p); try { throw new RuntimeException('m'); } catch (RuntimeException $p) { echo $p->getMessage(), "\n"; } }
function l_str(string &$p): void { unset($p); [$p] = ['list']; var_dump($p); [$p] = [9]; var_dump($p); }
function k_str(string &$p): void { $x = $p; unset($p); $p = 'after'; var_dump($x, $p); }
$g_str = 'G';
$v = 's';
r_str($v); var_dump($v); g_str($v); var_dump($v); s_str($v); var_dump($v); f_str($v); var_dump($v);
c_str($v); var_dump($v); l_str($v); var_dump($v); k_str($v); var_dump($v);
function g_nint(?int &$p): void { unset($p); global $g_nint; $p = 'ef'; var_dump($p); }
function s_nint(?int &$p): void { unset($p); static $p = 'st'; var_dump($p); $p = 'ef'; var_dump($p); }
function l_nint(?int &$p): void { unset($p); [$p] = ['list']; var_dump($p); [$p] = ['ef']; var_dump($p); }
function k_nint(?int &$p): void { $x = $p; unset($p); $p = 'after'; var_dump($x, $p); }
$g_nint = 'G';
$v = 5;
g_nint($v); var_dump($v); s_nint($v); var_dump($v);
l_nint($v); var_dump($v); k_nint($v); var_dump($v);
