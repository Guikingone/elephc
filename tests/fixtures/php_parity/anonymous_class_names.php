<?php
interface I {} abstract class P {}
class T1 extends Exception {}
$o = new class implements I { public $a = 1; public function m(int $x) { return debug_backtrace(); } public function t() { throw new Exception('q'); } };
function show($l, $s) { echo $l, ': ', preg_replace('/\$[0-9a-f]+/', '$N', str_replace([__FILE__, basename(__FILE__), "\0"], ['FILE', 'FILE', '<0>'], $s)), "\n"; }
function cap($f) { ob_start(); $f(); return ob_get_clean(); }
function trap($f) { try { $f(); return 'none'; } catch (Throwable $e) { return $e->getMessage(); } }
show('get_class', get_class($o));
show('::class', $o::class);
show('debug_type', get_debug_type($o));
show('var_dump', cap(fn() => var_dump($o)));
show('print_r', print_r($o, true));
show('var_export', var_export($o, true));
show('refl', (new ReflectionClass($o))->getName());
show('refl short', (new ReflectionClass($o))->getShortName());
show('refl anon', var_export((new ReflectionClass($o))->isAnonymous(), true));
show('refl method', (new ReflectionMethod($o, 'm'))->class);
show('bt', $o->m(1)[0]['class']);
show('serialize', trap(fn() => serialize($o)));
show('undefm', trap(fn() => $o->nope()));
show('arg', trap(fn() => $o->m('z')));
show('tostring', trap(fn() => (string) $o));
show('strlen', trap(fn() => strlen($o)));
show('add', trap(fn() => $o + 1));
set_error_handler(function ($n, $m) { show('warn', $m); return true; });
$o->zz;
$o->zz = 1;
show('int', trap(fn() => (int) $o));
$p = new class extends P {};
show('parent', get_class($p)); show('parents', json_encode(array_values(class_parents($p))));
show('implements', json_encode(class_implements($o)));
show('new same', get_class(new ($o::class)));
show('exists', var_export(class_exists($o::class), true));
show('is_a', var_export(is_a($o, get_class($o)), true));
try { $o->t(); } catch (Exception $e) { show('trace', $e->getTraceAsString()); show('trace class', $e->getTrace()[0]['class']); }
$e = new class('boo') extends Exception {};
show('exc string', (string) $e);
show('closure', (new ReflectionFunction((new class { function f() { return function () {}; } })->f()))->getName());
show('__CLASS__', (new class { function f() { return __CLASS__ . '|' . __METHOD__ . '|' . static::class . '|' . self::class; } })->f());
show('callable', is_callable([$o, 'm'], false, $name) ? $name : '');
