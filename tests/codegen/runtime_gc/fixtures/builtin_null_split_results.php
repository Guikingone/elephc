<?php
function show(mixed $v): void { echo json_encode($v), ';'; }
function r_substr_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return substr($s, 1, 2); }
function t_substr_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = substr($s, 1, 2); show($k); echo json_encode(substr($s, 1, 2)), ';'; $a = []; $a[] = substr($s, 1, 2); show($a); substr($s, 1, 2); }
function c_substr_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo substr($s, 1, 2), '|', 'p' . substr($s, 1, 2) . 'q'; }
function r_substr_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return substr($s, 1, $i); }
function t_substr_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = substr($s, 1, $i); show($k); echo json_encode(substr($s, 1, $i)), ';'; $a = []; $a[] = substr($s, 1, $i); show($a); substr($s, 1, $i); }
function c_substr_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo substr($s, 1, $i), '|', 'p' . substr($s, 1, $i) . 'q'; }
function r_substr_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return substr($s, 1, $z); }
function t_substr_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = substr($s, 1, $z); show($k); echo json_encode(substr($s, 1, $z)), ';'; $a = []; $a[] = substr($s, 1, $z); show($a); substr($s, 1, $z); }
function c_substr_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo substr($s, 1, $z), '|', 'p' . substr($s, 1, $z) . 'q'; }
function r_substr_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return substr($s, 1, $o); }
function t_substr_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = substr($s, 1, $o); show($k); echo json_encode(substr($s, 1, $o)), ';'; $a = []; $a[] = substr($s, 1, $o); show($a); substr($s, 1, $o); }
function c_substr_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo substr($s, 1, $o), '|', 'p' . substr($s, 1, $o) . 'q'; }
function r_mb_substr_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return mb_substr($s, 1, 2); }
function t_mb_substr_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = mb_substr($s, 1, 2); show($k); echo json_encode(mb_substr($s, 1, 2)), ';'; $a = []; $a[] = mb_substr($s, 1, 2); show($a); mb_substr($s, 1, 2); }
function c_mb_substr_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo mb_substr($s, 1, 2), '|', 'p' . mb_substr($s, 1, 2) . 'q'; }
function r_mb_substr_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return mb_substr($s, 1, $i); }
function t_mb_substr_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = mb_substr($s, 1, $i); show($k); echo json_encode(mb_substr($s, 1, $i)), ';'; $a = []; $a[] = mb_substr($s, 1, $i); show($a); mb_substr($s, 1, $i); }
function c_mb_substr_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo mb_substr($s, 1, $i), '|', 'p' . mb_substr($s, 1, $i) . 'q'; }
function r_mb_substr_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return mb_substr($s, 1, $z); }
function t_mb_substr_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = mb_substr($s, 1, $z); show($k); echo json_encode(mb_substr($s, 1, $z)), ';'; $a = []; $a[] = mb_substr($s, 1, $z); show($a); mb_substr($s, 1, $z); }
function c_mb_substr_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo mb_substr($s, 1, $z), '|', 'p' . mb_substr($s, 1, $z) . 'q'; }
function r_mb_substr_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return mb_substr($s, 1, $o); }
function t_mb_substr_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = mb_substr($s, 1, $o); show($k); echo json_encode(mb_substr($s, 1, $o)), ';'; $a = []; $a[] = mb_substr($s, 1, $o); show($a); mb_substr($s, 1, $o); }
function c_mb_substr_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo mb_substr($s, 1, $o), '|', 'p' . mb_substr($s, 1, $o) . 'q'; }
function r_mb_strcut_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return mb_strcut($s, 1, 2); }
function t_mb_strcut_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = mb_strcut($s, 1, 2); show($k); echo json_encode(mb_strcut($s, 1, 2)), ';'; $a = []; $a[] = mb_strcut($s, 1, 2); show($a); mb_strcut($s, 1, 2); }
function c_mb_strcut_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo mb_strcut($s, 1, 2), '|', 'p' . mb_strcut($s, 1, 2) . 'q'; }
function r_mb_strcut_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return mb_strcut($s, 1, $i); }
function t_mb_strcut_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = mb_strcut($s, 1, $i); show($k); echo json_encode(mb_strcut($s, 1, $i)), ';'; $a = []; $a[] = mb_strcut($s, 1, $i); show($a); mb_strcut($s, 1, $i); }
function c_mb_strcut_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo mb_strcut($s, 1, $i), '|', 'p' . mb_strcut($s, 1, $i) . 'q'; }
function r_mb_strcut_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return mb_strcut($s, 1, $z); }
function t_mb_strcut_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = mb_strcut($s, 1, $z); show($k); echo json_encode(mb_strcut($s, 1, $z)), ';'; $a = []; $a[] = mb_strcut($s, 1, $z); show($a); mb_strcut($s, 1, $z); }
function c_mb_strcut_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo mb_strcut($s, 1, $z), '|', 'p' . mb_strcut($s, 1, $z) . 'q'; }
function r_mb_strcut_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return mb_strcut($s, 1, $o); }
function t_mb_strcut_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = mb_strcut($s, 1, $o); show($k); echo json_encode(mb_strcut($s, 1, $o)), ';'; $a = []; $a[] = mb_strcut($s, 1, $o); show($a); mb_strcut($s, 1, $o); }
function c_mb_strcut_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo mb_strcut($s, 1, $o), '|', 'p' . mb_strcut($s, 1, $o) . 'q'; }
function r_iconv_substr_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return iconv_substr($s, 1, 2); }
function t_iconv_substr_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = iconv_substr($s, 1, 2); show($k); echo json_encode(iconv_substr($s, 1, 2)), ';'; $a = []; $a[] = iconv_substr($s, 1, 2); show($a); iconv_substr($s, 1, 2); }
function c_iconv_substr_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo iconv_substr($s, 1, 2), '|', 'p' . iconv_substr($s, 1, 2) . 'q'; }
function r_iconv_substr_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return iconv_substr($s, 1, $i); }
function t_iconv_substr_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = iconv_substr($s, 1, $i); show($k); echo json_encode(iconv_substr($s, 1, $i)), ';'; $a = []; $a[] = iconv_substr($s, 1, $i); show($a); iconv_substr($s, 1, $i); }
function c_iconv_substr_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo iconv_substr($s, 1, $i), '|', 'p' . iconv_substr($s, 1, $i) . 'q'; }
function r_iconv_substr_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return iconv_substr($s, 1, $z); }
function t_iconv_substr_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = iconv_substr($s, 1, $z); show($k); echo json_encode(iconv_substr($s, 1, $z)), ';'; $a = []; $a[] = iconv_substr($s, 1, $z); show($a); iconv_substr($s, 1, $z); }
function c_iconv_substr_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo iconv_substr($s, 1, $z), '|', 'p' . iconv_substr($s, 1, $z) . 'q'; }
function r_iconv_substr_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return iconv_substr($s, 1, $o); }
function t_iconv_substr_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = iconv_substr($s, 1, $o); show($k); echo json_encode(iconv_substr($s, 1, $o)), ';'; $a = []; $a[] = iconv_substr($s, 1, $o); show($a); iconv_substr($s, 1, $o); }
function c_iconv_substr_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo iconv_substr($s, 1, $o), '|', 'p' . iconv_substr($s, 1, $o) . 'q'; }
function r_substr_replace_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return substr_replace($s, 'x', 1, 2); }
function t_substr_replace_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = substr_replace($s, 'x', 1, 2); show($k); echo json_encode(substr_replace($s, 'x', 1, 2)), ';'; $a = []; $a[] = substr_replace($s, 'x', 1, 2); show($a); substr_replace($s, 'x', 1, 2); }
function c_substr_replace_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo substr_replace($s, 'x', 1, 2), '|', 'p' . substr_replace($s, 'x', 1, 2) . 'q'; }
function r_substr_replace_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return substr_replace($s, 'x', 1, $i); }
function t_substr_replace_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = substr_replace($s, 'x', 1, $i); show($k); echo json_encode(substr_replace($s, 'x', 1, $i)), ';'; $a = []; $a[] = substr_replace($s, 'x', 1, $i); show($a); substr_replace($s, 'x', 1, $i); }
function c_substr_replace_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo substr_replace($s, 'x', 1, $i), '|', 'p' . substr_replace($s, 'x', 1, $i) . 'q'; }
function r_substr_replace_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return substr_replace($s, 'x', 1, $z); }
function t_substr_replace_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = substr_replace($s, 'x', 1, $z); show($k); echo json_encode(substr_replace($s, 'x', 1, $z)), ';'; $a = []; $a[] = substr_replace($s, 'x', 1, $z); show($a); substr_replace($s, 'x', 1, $z); }
function c_substr_replace_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo substr_replace($s, 'x', 1, $z), '|', 'p' . substr_replace($s, 'x', 1, $z) . 'q'; }
function r_substr_replace_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return substr_replace($s, 'x', 1, $o); }
function t_substr_replace_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = substr_replace($s, 'x', 1, $o); show($k); echo json_encode(substr_replace($s, 'x', 1, $o)), ';'; $a = []; $a[] = substr_replace($s, 'x', 1, $o); show($a); substr_replace($s, 'x', 1, $o); }
function c_substr_replace_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo substr_replace($s, 'x', 1, $o), '|', 'p' . substr_replace($s, 'x', 1, $o) . 'q'; }
function r_array_slice_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return array_slice($l, 1, 2); }
function t_array_slice_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = array_slice($l, 1, 2); show($k); echo json_encode(array_slice($l, 1, 2)), ';'; $a = []; $a[] = array_slice($l, 1, 2); show($a); array_slice($l, 1, 2); }
function r_array_slice_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return array_slice($l, 1, $i); }
function t_array_slice_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = array_slice($l, 1, $i); show($k); echo json_encode(array_slice($l, 1, $i)), ';'; $a = []; $a[] = array_slice($l, 1, $i); show($a); array_slice($l, 1, $i); }
function r_array_slice_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return array_slice($l, 1, $z); }
function t_array_slice_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = array_slice($l, 1, $z); show($k); echo json_encode(array_slice($l, 1, $z)), ';'; $a = []; $a[] = array_slice($l, 1, $z); show($a); array_slice($l, 1, $z); }
function r_array_slice_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return array_slice($l, 1, $o); }
function t_array_slice_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = array_slice($l, 1, $o); show($k); echo json_encode(array_slice($l, 1, $o)), ';'; $a = []; $a[] = array_slice($l, 1, $o); show($a); array_slice($l, 1, $o); }
function r_array_splice_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return array_splice($c, 1, 2); }
function t_array_splice_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = array_splice($c, 1, 2); show($k); echo json_encode(array_splice($c, 1, 2)), ';'; $a = []; $a[] = array_splice($c, 1, 2); show($a); array_splice($c, 1, 2); }
function r_array_splice_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return array_splice($c, 1, $i); }
function t_array_splice_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = array_splice($c, 1, $i); show($k); echo json_encode(array_splice($c, 1, $i)), ';'; $a = []; $a[] = array_splice($c, 1, $i); show($a); array_splice($c, 1, $i); }
function r_array_splice_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return array_splice($c, 1, $z); }
function t_array_splice_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = array_splice($c, 1, $z); show($k); echo json_encode(array_splice($c, 1, $z)), ';'; $a = []; $a[] = array_splice($c, 1, $z); show($a); array_splice($c, 1, $z); }
function r_array_splice_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return array_splice($c, 1, $o); }
function t_array_splice_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = array_splice($c, 1, $o); show($k); echo json_encode(array_splice($c, 1, $o)), ';'; $a = []; $a[] = array_splice($c, 1, $o); show($a); array_splice($c, 1, $o); }
function r_explode_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return explode(',', $s, 2 ?? PHP_INT_MAX); }
function t_explode_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = explode(',', $s, 2 ?? PHP_INT_MAX); show($k); echo json_encode(explode(',', $s, 2 ?? PHP_INT_MAX)), ';'; $a = []; $a[] = explode(',', $s, 2 ?? PHP_INT_MAX); show($a); explode(',', $s, 2 ?? PHP_INT_MAX); }
function r_explode_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return explode(',', $s, $i ?? PHP_INT_MAX); }
function t_explode_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = explode(',', $s, $i ?? PHP_INT_MAX); show($k); echo json_encode(explode(',', $s, $i ?? PHP_INT_MAX)), ';'; $a = []; $a[] = explode(',', $s, $i ?? PHP_INT_MAX); show($a); explode(',', $s, $i ?? PHP_INT_MAX); }
function r_explode_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return explode(',', $s, $z ?? PHP_INT_MAX); }
function t_explode_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = explode(',', $s, $z ?? PHP_INT_MAX); show($k); echo json_encode(explode(',', $s, $z ?? PHP_INT_MAX)), ';'; $a = []; $a[] = explode(',', $s, $z ?? PHP_INT_MAX); show($a); explode(',', $s, $z ?? PHP_INT_MAX); }
function r_explode_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return explode(',', $s, $o ?? PHP_INT_MAX); }
function t_explode_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = explode(',', $s, $o ?? PHP_INT_MAX); show($k); echo json_encode(explode(',', $s, $o ?? PHP_INT_MAX)), ';'; $a = []; $a[] = explode(',', $s, $o ?? PHP_INT_MAX); show($a); explode(',', $s, $o ?? PHP_INT_MAX); }
function r_trim_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return trim($s, 'a'); }
function t_trim_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = trim($s, 'a'); show($k); echo json_encode(trim($s, 'a')), ';'; $a = []; $a[] = trim($s, 'a'); show($a); trim($s, 'a'); }
function c_trim_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo trim($s, 'a'), '|', 'p' . trim($s, 'a') . 'q'; }
function r_number_format_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return number_format(1234.25, 2 ?? 0); }
function t_number_format_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = number_format(1234.25, 2 ?? 0); show($k); echo json_encode(number_format(1234.25, 2 ?? 0)), ';'; $a = []; $a[] = number_format(1234.25, 2 ?? 0); show($a); number_format(1234.25, 2 ?? 0); }
function c_number_format_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo number_format(1234.25, 2 ?? 0), '|', 'p' . number_format(1234.25, 2 ?? 0) . 'q'; }
function r_number_format_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return number_format(1234.25, $i ?? 0); }
function t_number_format_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = number_format(1234.25, $i ?? 0); show($k); echo json_encode(number_format(1234.25, $i ?? 0)), ';'; $a = []; $a[] = number_format(1234.25, $i ?? 0); show($a); number_format(1234.25, $i ?? 0); }
function c_number_format_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo number_format(1234.25, $i ?? 0), '|', 'p' . number_format(1234.25, $i ?? 0) . 'q'; }
function r_number_format_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return number_format(1234.25, $z ?? 0); }
function t_number_format_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = number_format(1234.25, $z ?? 0); show($k); echo json_encode(number_format(1234.25, $z ?? 0)), ';'; $a = []; $a[] = number_format(1234.25, $z ?? 0); show($a); number_format(1234.25, $z ?? 0); }
function c_number_format_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo number_format(1234.25, $z ?? 0), '|', 'p' . number_format(1234.25, $z ?? 0) . 'q'; }
function r_number_format_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return number_format(1234.25, $o ?? 0); }
function t_number_format_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = number_format(1234.25, $o ?? 0); show($k); echo json_encode(number_format(1234.25, $o ?? 0)), ';'; $a = []; $a[] = number_format(1234.25, $o ?? 0); show($a); number_format(1234.25, $o ?? 0); }
function c_number_format_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo number_format(1234.25, $o ?? 0), '|', 'p' . number_format(1234.25, $o ?? 0) . 'q'; }
function r_date_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return date('T', 2); }
function t_date_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = date('T', 2); show($k); echo json_encode(date('T', 2)), ';'; $a = []; $a[] = date('T', 2); show($a); date('T', 2); }
function c_date_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo date('T', 2), '|', 'p' . date('T', 2) . 'q'; }
function r_date_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return date('T', $i); }
function t_date_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = date('T', $i); show($k); echo json_encode(date('T', $i)), ';'; $a = []; $a[] = date('T', $i); show($a); date('T', $i); }
function c_date_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo date('T', $i), '|', 'p' . date('T', $i) . 'q'; }
function r_date_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return date('T', $z); }
function t_date_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = date('T', $z); show($k); echo json_encode(date('T', $z)), ';'; $a = []; $a[] = date('T', $z); show($a); date('T', $z); }
function c_date_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo date('T', $z), '|', 'p' . date('T', $z) . 'q'; }
function r_date_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return date('T', $o); }
function t_date_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = date('T', $o); show($k); echo json_encode(date('T', $o)), ';'; $a = []; $a[] = date('T', $o); show($a); date('T', $o); }
function c_date_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo date('T', $o), '|', 'p' . date('T', $o) . 'q'; }
function r_json_encode_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return json_encode($l, 0, 2 ?? 512); }
function t_json_encode_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = json_encode($l, 0, 2 ?? 512); show($k); echo json_encode(json_encode($l, 0, 2 ?? 512)), ';'; $a = []; $a[] = json_encode($l, 0, 2 ?? 512); show($a); json_encode($l, 0, 2 ?? 512); }
function c_json_encode_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo json_encode($l, 0, 2 ?? 512), '|', 'p' . json_encode($l, 0, 2 ?? 512) . 'q'; }
function r_json_encode_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return json_encode($l, 0, $i ?? 512); }
function t_json_encode_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = json_encode($l, 0, $i ?? 512); show($k); echo json_encode(json_encode($l, 0, $i ?? 512)), ';'; $a = []; $a[] = json_encode($l, 0, $i ?? 512); show($a); json_encode($l, 0, $i ?? 512); }
function c_json_encode_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo json_encode($l, 0, $i ?? 512), '|', 'p' . json_encode($l, 0, $i ?? 512) . 'q'; }
function r_json_encode_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return json_encode($l, 0, $z ?? 512); }
function t_json_encode_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = json_encode($l, 0, $z ?? 512); show($k); echo json_encode(json_encode($l, 0, $z ?? 512)), ';'; $a = []; $a[] = json_encode($l, 0, $z ?? 512); show($a); json_encode($l, 0, $z ?? 512); }
function c_json_encode_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo json_encode($l, 0, $z ?? 512), '|', 'p' . json_encode($l, 0, $z ?? 512) . 'q'; }
function r_json_encode_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return json_encode($l, 0, $o ?? 512); }
function t_json_encode_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = json_encode($l, 0, $o ?? 512); show($k); echo json_encode(json_encode($l, 0, $o ?? 512)), ';'; $a = []; $a[] = json_encode($l, 0, $o ?? 512); show($a); json_encode($l, 0, $o ?? 512); }
function c_json_encode_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo json_encode($l, 0, $o ?? 512), '|', 'p' . json_encode($l, 0, $o ?? 512) . 'q'; }
function r_mb_strimwidth_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return mb_strimwidth($s, 0, 2 ?? 4); }
function t_mb_strimwidth_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = mb_strimwidth($s, 0, 2 ?? 4); show($k); echo json_encode(mb_strimwidth($s, 0, 2 ?? 4)), ';'; $a = []; $a[] = mb_strimwidth($s, 0, 2 ?? 4); show($a); mb_strimwidth($s, 0, 2 ?? 4); }
function c_mb_strimwidth_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo mb_strimwidth($s, 0, 2 ?? 4), '|', 'p' . mb_strimwidth($s, 0, 2 ?? 4) . 'q'; }
function r_mb_strimwidth_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return mb_strimwidth($s, 0, $i ?? 4); }
function t_mb_strimwidth_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = mb_strimwidth($s, 0, $i ?? 4); show($k); echo json_encode(mb_strimwidth($s, 0, $i ?? 4)), ';'; $a = []; $a[] = mb_strimwidth($s, 0, $i ?? 4); show($a); mb_strimwidth($s, 0, $i ?? 4); }
function c_mb_strimwidth_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo mb_strimwidth($s, 0, $i ?? 4), '|', 'p' . mb_strimwidth($s, 0, $i ?? 4) . 'q'; }
function r_mb_strimwidth_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return mb_strimwidth($s, 0, $z ?? 4); }
function t_mb_strimwidth_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = mb_strimwidth($s, 0, $z ?? 4); show($k); echo json_encode(mb_strimwidth($s, 0, $z ?? 4)), ';'; $a = []; $a[] = mb_strimwidth($s, 0, $z ?? 4); show($a); mb_strimwidth($s, 0, $z ?? 4); }
function c_mb_strimwidth_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo mb_strimwidth($s, 0, $z ?? 4), '|', 'p' . mb_strimwidth($s, 0, $z ?? 4) . 'q'; }
function r_mb_strimwidth_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return mb_strimwidth($s, 0, $o ?? 4); }
function t_mb_strimwidth_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = mb_strimwidth($s, 0, $o ?? 4); show($k); echo json_encode(mb_strimwidth($s, 0, $o ?? 4)), ';'; $a = []; $a[] = mb_strimwidth($s, 0, $o ?? 4); show($a); mb_strimwidth($s, 0, $o ?? 4); }
function c_mb_strimwidth_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo mb_strimwidth($s, 0, $o ?? 4), '|', 'p' . mb_strimwidth($s, 0, $o ?? 4) . 'q'; }
function r_gmdate_lit(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return gmdate('T', 2); }
function t_gmdate_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = gmdate('T', 2); show($k); echo json_encode(gmdate('T', 2)), ';'; $a = []; $a[] = gmdate('T', 2); show($a); gmdate('T', 2); }
function c_gmdate_lit(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo gmdate('T', 2), '|', 'p' . gmdate('T', 2) . 'q'; }
function r_gmdate_int(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return gmdate('T', $i); }
function t_gmdate_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = gmdate('T', $i); show($k); echo json_encode(gmdate('T', $i)), ';'; $a = []; $a[] = gmdate('T', $i); show($a); gmdate('T', $i); }
function c_gmdate_int(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo gmdate('T', $i), '|', 'p' . gmdate('T', $i) . 'q'; }
function r_gmdate_null(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return gmdate('T', $z); }
function t_gmdate_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = gmdate('T', $z); show($k); echo json_encode(gmdate('T', $z)), ';'; $a = []; $a[] = gmdate('T', $z); show($a); gmdate('T', $z); }
function c_gmdate_null(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo gmdate('T', $z), '|', 'p' . gmdate('T', $z) . 'q'; }
function r_gmdate_opt(string $s, array $l, int $i, mixed $z, ?int $o) { $c = $l; return gmdate('T', $o); }
function t_gmdate_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; $k = gmdate('T', $o); show($k); echo json_encode(gmdate('T', $o)), ';'; $a = []; $a[] = gmdate('T', $o); show($a); gmdate('T', $o); }
function c_gmdate_opt(string $s, array $l, int $i, mixed $z, ?int $o): void { $c = $l; echo gmdate('T', $o), '|', 'p' . gmdate('T', $o) . 'q'; }
function run(string $s, array $l, int $i, mixed $z, ?int $o): void {
    c_substr_lit($s, $l, $i, $z, $o);
    show(r_substr_lit($s, $l, $i, $z, $o)); t_substr_lit($s, $l, $i, $z, $o); echo "\n";
    c_substr_int($s, $l, $i, $z, $o);
    show(r_substr_int($s, $l, $i, $z, $o)); t_substr_int($s, $l, $i, $z, $o); echo "\n";
    c_substr_null($s, $l, $i, $z, $o);
    show(r_substr_null($s, $l, $i, $z, $o)); t_substr_null($s, $l, $i, $z, $o); echo "\n";
    c_substr_opt($s, $l, $i, $z, $o);
    show(r_substr_opt($s, $l, $i, $z, $o)); t_substr_opt($s, $l, $i, $z, $o); echo "\n";
    c_mb_substr_lit($s, $l, $i, $z, $o);
    show(r_mb_substr_lit($s, $l, $i, $z, $o)); t_mb_substr_lit($s, $l, $i, $z, $o); echo "\n";
    c_mb_substr_int($s, $l, $i, $z, $o);
    show(r_mb_substr_int($s, $l, $i, $z, $o)); t_mb_substr_int($s, $l, $i, $z, $o); echo "\n";
    c_mb_substr_null($s, $l, $i, $z, $o);
    show(r_mb_substr_null($s, $l, $i, $z, $o)); t_mb_substr_null($s, $l, $i, $z, $o); echo "\n";
    c_mb_substr_opt($s, $l, $i, $z, $o);
    show(r_mb_substr_opt($s, $l, $i, $z, $o)); t_mb_substr_opt($s, $l, $i, $z, $o); echo "\n";
    c_mb_strcut_lit($s, $l, $i, $z, $o);
    show(r_mb_strcut_lit($s, $l, $i, $z, $o)); t_mb_strcut_lit($s, $l, $i, $z, $o); echo "\n";
    c_mb_strcut_int($s, $l, $i, $z, $o);
    show(r_mb_strcut_int($s, $l, $i, $z, $o)); t_mb_strcut_int($s, $l, $i, $z, $o); echo "\n";
    c_mb_strcut_null($s, $l, $i, $z, $o);
    show(r_mb_strcut_null($s, $l, $i, $z, $o)); t_mb_strcut_null($s, $l, $i, $z, $o); echo "\n";
    c_mb_strcut_opt($s, $l, $i, $z, $o);
    show(r_mb_strcut_opt($s, $l, $i, $z, $o)); t_mb_strcut_opt($s, $l, $i, $z, $o); echo "\n";
    c_iconv_substr_lit($s, $l, $i, $z, $o);
    show(r_iconv_substr_lit($s, $l, $i, $z, $o)); t_iconv_substr_lit($s, $l, $i, $z, $o); echo "\n";
    c_iconv_substr_int($s, $l, $i, $z, $o);
    show(r_iconv_substr_int($s, $l, $i, $z, $o)); t_iconv_substr_int($s, $l, $i, $z, $o); echo "\n";
    c_iconv_substr_null($s, $l, $i, $z, $o);
    show(r_iconv_substr_null($s, $l, $i, $z, $o)); t_iconv_substr_null($s, $l, $i, $z, $o); echo "\n";
    c_iconv_substr_opt($s, $l, $i, $z, $o);
    show(r_iconv_substr_opt($s, $l, $i, $z, $o)); t_iconv_substr_opt($s, $l, $i, $z, $o); echo "\n";
    c_substr_replace_lit($s, $l, $i, $z, $o);
    show(r_substr_replace_lit($s, $l, $i, $z, $o)); t_substr_replace_lit($s, $l, $i, $z, $o); echo "\n";
    c_substr_replace_int($s, $l, $i, $z, $o);
    show(r_substr_replace_int($s, $l, $i, $z, $o)); t_substr_replace_int($s, $l, $i, $z, $o); echo "\n";
    c_substr_replace_null($s, $l, $i, $z, $o);
    show(r_substr_replace_null($s, $l, $i, $z, $o)); t_substr_replace_null($s, $l, $i, $z, $o); echo "\n";
    c_substr_replace_opt($s, $l, $i, $z, $o);
    show(r_substr_replace_opt($s, $l, $i, $z, $o)); t_substr_replace_opt($s, $l, $i, $z, $o); echo "\n";
    show(r_array_slice_lit($s, $l, $i, $z, $o)); t_array_slice_lit($s, $l, $i, $z, $o); echo "\n";
    show(r_array_slice_int($s, $l, $i, $z, $o)); t_array_slice_int($s, $l, $i, $z, $o); echo "\n";
    show(r_array_slice_null($s, $l, $i, $z, $o)); t_array_slice_null($s, $l, $i, $z, $o); echo "\n";
    show(r_array_slice_opt($s, $l, $i, $z, $o)); t_array_slice_opt($s, $l, $i, $z, $o); echo "\n";
    show(r_array_splice_lit($s, $l, $i, $z, $o)); t_array_splice_lit($s, $l, $i, $z, $o); echo "\n";
    show(r_array_splice_int($s, $l, $i, $z, $o)); t_array_splice_int($s, $l, $i, $z, $o); echo "\n";
    show(r_array_splice_null($s, $l, $i, $z, $o)); t_array_splice_null($s, $l, $i, $z, $o); echo "\n";
    show(r_array_splice_opt($s, $l, $i, $z, $o)); t_array_splice_opt($s, $l, $i, $z, $o); echo "\n";
    show(r_explode_lit($s, $l, $i, $z, $o)); t_explode_lit($s, $l, $i, $z, $o); echo "\n";
    show(r_explode_int($s, $l, $i, $z, $o)); t_explode_int($s, $l, $i, $z, $o); echo "\n";
    show(r_explode_null($s, $l, $i, $z, $o)); t_explode_null($s, $l, $i, $z, $o); echo "\n";
    show(r_explode_opt($s, $l, $i, $z, $o)); t_explode_opt($s, $l, $i, $z, $o); echo "\n";
    c_trim_lit($s, $l, $i, $z, $o);
    show(r_trim_lit($s, $l, $i, $z, $o)); t_trim_lit($s, $l, $i, $z, $o); echo "\n";
    c_number_format_lit($s, $l, $i, $z, $o);
    show(r_number_format_lit($s, $l, $i, $z, $o)); t_number_format_lit($s, $l, $i, $z, $o); echo "\n";
    c_number_format_int($s, $l, $i, $z, $o);
    show(r_number_format_int($s, $l, $i, $z, $o)); t_number_format_int($s, $l, $i, $z, $o); echo "\n";
    c_number_format_null($s, $l, $i, $z, $o);
    show(r_number_format_null($s, $l, $i, $z, $o)); t_number_format_null($s, $l, $i, $z, $o); echo "\n";
    c_number_format_opt($s, $l, $i, $z, $o);
    show(r_number_format_opt($s, $l, $i, $z, $o)); t_number_format_opt($s, $l, $i, $z, $o); echo "\n";
    c_date_lit($s, $l, $i, $z, $o);
    show(r_date_lit($s, $l, $i, $z, $o)); t_date_lit($s, $l, $i, $z, $o); echo "\n";
    c_date_int($s, $l, $i, $z, $o);
    show(r_date_int($s, $l, $i, $z, $o)); t_date_int($s, $l, $i, $z, $o); echo "\n";
    c_date_null($s, $l, $i, $z, $o);
    show(r_date_null($s, $l, $i, $z, $o)); t_date_null($s, $l, $i, $z, $o); echo "\n";
    c_date_opt($s, $l, $i, $z, $o);
    show(r_date_opt($s, $l, $i, $z, $o)); t_date_opt($s, $l, $i, $z, $o); echo "\n";
    c_json_encode_lit($s, $l, $i, $z, $o);
    show(r_json_encode_lit($s, $l, $i, $z, $o)); t_json_encode_lit($s, $l, $i, $z, $o); echo "\n";
    c_json_encode_int($s, $l, $i, $z, $o);
    show(r_json_encode_int($s, $l, $i, $z, $o)); t_json_encode_int($s, $l, $i, $z, $o); echo "\n";
    c_json_encode_null($s, $l, $i, $z, $o);
    show(r_json_encode_null($s, $l, $i, $z, $o)); t_json_encode_null($s, $l, $i, $z, $o); echo "\n";
    c_json_encode_opt($s, $l, $i, $z, $o);
    show(r_json_encode_opt($s, $l, $i, $z, $o)); t_json_encode_opt($s, $l, $i, $z, $o); echo "\n";
    c_mb_strimwidth_lit($s, $l, $i, $z, $o);
    show(r_mb_strimwidth_lit($s, $l, $i, $z, $o)); t_mb_strimwidth_lit($s, $l, $i, $z, $o); echo "\n";
    c_mb_strimwidth_int($s, $l, $i, $z, $o);
    show(r_mb_strimwidth_int($s, $l, $i, $z, $o)); t_mb_strimwidth_int($s, $l, $i, $z, $o); echo "\n";
    c_mb_strimwidth_null($s, $l, $i, $z, $o);
    show(r_mb_strimwidth_null($s, $l, $i, $z, $o)); t_mb_strimwidth_null($s, $l, $i, $z, $o); echo "\n";
    c_mb_strimwidth_opt($s, $l, $i, $z, $o);
    show(r_mb_strimwidth_opt($s, $l, $i, $z, $o)); t_mb_strimwidth_opt($s, $l, $i, $z, $o); echo "\n";
    c_gmdate_lit($s, $l, $i, $z, $o);
    show(r_gmdate_lit($s, $l, $i, $z, $o)); t_gmdate_lit($s, $l, $i, $z, $o); echo "\n";
    c_gmdate_int($s, $l, $i, $z, $o);
    show(r_gmdate_int($s, $l, $i, $z, $o)); t_gmdate_int($s, $l, $i, $z, $o); echo "\n";
    c_gmdate_null($s, $l, $i, $z, $o);
    show(r_gmdate_null($s, $l, $i, $z, $o)); t_gmdate_null($s, $l, $i, $z, $o); echo "\n";
    c_gmdate_opt($s, $l, $i, $z, $o);
    show(r_gmdate_opt($s, $l, $i, $z, $o)); t_gmdate_opt($s, $l, $i, $z, $o); echo "\n";
}
$s = $argc > 0 ? 'aa,bb,cc,dd' : 'x'; $l = [$s, 'b' . $argc, 'c' . $argc, 'd'];
$i = $argc + 1; $z = $argc > 9 ? 1 : null; $o = $argc > 9 ? null : $argc + 1;
for ($n = 0; $n < 3; $n++) { run($s, $l, $i, $z, $o); $o = $n === 1 ? null : $o; }
