//! Purpose:
//! Regressions for lazy magic getters that cache a real dynamic property.
//!
//! Called from:
//! - The OOP codegen integration test binary.
//!
//! Key details:
//! - Hash presence, runtime subclass layouts and independent result owners match PHP.
//! - A leaf class read that only `__get` can answer is lowered as the call, so its result is owned.

use crate::support::*;

/// Cached dynamic values bypass the getter, including null, on known and boxed receivers.
#[test]
fn test_magic_cached_dynamic_properties() {
    let out = compile_and_run_with_heap_debug(r#"<?php
#[AllowDynamicProperties]
class LazyCache {
    public int $reads = 0;
    public mixed $seed;
    public function __construct(mixed $seed) { $this->seed = $seed; }
    public function __get(string $name): mixed {
        if ($name !== 'cached') { return null; }
        if (++$this->reads > 3) { throw new LogicException('recursive getter'); }
        $this->cached = $this->seed;
        return $this->cached;
    }
}
class ChildCache extends LazyCache { public string $padding = 'extra'; }
function known(LazyCache $value): mixed { return $value->cached; }
function literal(LazyCache $value): mixed { return $value->{'cached'}; }
function boxed(mixed $value): mixed { return $value->cached; }
function run(): void {
    foreach ([null, false, ['x' => null, 'flag' => false]] as $seed) {
        $value = new ChildCache($seed);
        $first = known($value);
        $value->seed = 'changed';
        $second = literal($value);
        $third = boxed($value);
        echo json_encode([$first, $second, $third, $value->reads]), "\n";
        unset($first, $second, $third, $value);
    }
}
run();
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "[null,null,null,1]\n[false,false,false,1]\n[{\"x\":null,\"flag\":false},{\"x\":null,\"flag\":false},{\"x\":null,\"flag\":false},1]\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// The same cache and owner semantics hold without EIR optimization.
#[test]
fn test_magic_cached_dynamic_properties_no_ir_opt() {
    without_ir_opt(test_magic_cached_dynamic_properties);
}

/// Literal dynamic probes preserve get-only coalesce and retire scalar result boxes.
#[test]
fn test_magic_literal_probe_order_and_owners() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class LiteralGetOnly {
    public function __get(string $name): int { echo 'get:', $name, "\n"; return 1; }
}
class LiteralWithIsset {
    public function __get(string $name): int { echo 'get:', $name, "\n"; return 0; }
    public function __isset(string $name): bool { echo 'isset:', $name, "\n"; return true; }
}
function probe(): void {
    $get = new LiteralGetOnly();
    var_dump(isset($get->{'missing'}));
    var_dump($get->{'missing'} ?? 'default');
    var_dump(empty($get->{'missing'}));
    $with = new LiteralWithIsset();
    var_dump(isset($with->{'missing'}));
    var_dump($with->{'missing'} ?? 'default');
    var_dump(empty($with->{'missing'}));
    unset($get, $with);
}
probe();
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "bool(false)\nget:missing\nint(1)\nbool(true)\nisset:missing\nbool(true)\nisset:missing\nget:missing\nint(0)\nisset:missing\nget:missing\nbool(true)\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// Literal probe ordering and temporary retirement are independent of EIR optimization.
#[test]
fn test_magic_literal_probe_order_and_owners_no_ir_opt() {
    without_ir_opt(test_magic_literal_probe_order_and_owners);
}

/// Literal and named `??` reads keep php's accessor order on known receivers: a stored hash entry
/// (even null) answers first, `__isset` runs only when declared and can veto `__get`, and a
/// get-only class still reads its getter. Every intermediate box is retired.
#[test]
fn test_magic_coalesce_accessor_order_on_known_receivers() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class CoalesceGetOnly {
    public function __get(string $name): int { echo 'get:', $name, "\n"; return 7; }
}
class CoalesceWithIsset {
    public bool $answer = true;
    public function __get(string $name): string { echo 'get:', $name, "\n"; return "v-$name"; }
    public function __isset(string $name): bool { echo 'isset:', $name, "\n"; return $this->answer; }
}
#[AllowDynamicProperties]
class CoalesceCached {
    public function __get(string $name): mixed { echo 'get:', $name, "\n"; return 'from-get'; }
    public function __isset(string $name): bool { echo 'isset:', $name, "\n"; return true; }
}
function run(): void {
    $g = new CoalesceGetOnly();
    var_dump($g->{'a'} ?? 'd1');
    var_dump($g->b ?? 'd2');
    var_dump(isset($g->c), empty($g->d));
    $w = new CoalesceWithIsset();
    var_dump($w->{'e'} ?? 'd3');
    var_dump($w->f ?? 'd4');
    $w->answer = false;
    var_dump($w->{'g'} ?? 'd5');
    var_dump($w->h ?? 'd6');
    $c = new CoalesceCached();
    var_dump($c->{'k'} ?? 'd7');
    $c->k = null;
    var_dump($c->{'k'} ?? 'd8');
    $c->k = 'stored';
    var_dump($c->{'k'} ?? 'd9', $c->k ?? 'd10');
    $n = $g->{'z'} ?? 0;
    echo $n + 1, "\n";
    unset($g, $w, $c);
}
run();
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, concat!(
        "get:a\nint(7)\nget:b\nint(7)\nbool(false)\nbool(true)\n",
        "isset:e\nget:e\nstring(3) \"v-e\"\nisset:f\nget:f\nstring(3) \"v-f\"\n",
        "isset:g\nstring(2) \"d5\"\nisset:h\nstring(2) \"d6\"\n",
        "isset:k\nget:k\nstring(8) \"from-get\"\nstring(2) \"d8\"\nstring(6) \"stored\"\nstring(6) \"stored\"\n",
        "get:z\n8\n",
    ));
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// The coalesce accessor order and box retirement are independent of EIR optimization.
#[test]
fn test_magic_coalesce_accessor_order_on_known_receivers_no_ir_opt() {
    without_ir_opt(test_magic_coalesce_accessor_order_on_known_receivers);
}

/// An `__isset` without a declared return type keeps php's truthiness on literal `??` probes,
/// with and without a dynamic-property hash and on boxed receivers: a truthy int reads `__get`,
/// a falsy one answers the default without calling it, and a stored entry still wins.
#[test]
fn test_magic_coalesce_untyped_isset_truthiness() {
    let out = compile_and_run_with_heap_debug(r#"<?php
#[AllowDynamicProperties]
class UntypedHashOne {
    public function __isset($name) { echo "isset:$name\n"; return 1; }
    public function __get($name): string { echo "get:$name\n"; return "from-get"; }
}
#[AllowDynamicProperties]
class UntypedHashZero {
    public function __isset($name) { echo "isset:$name\n"; return 0; }
    public function __get($name): string { echo "get:$name\n"; return "from-get"; }
}
class UntypedPlainOne {
    public function __isset($name) { echo "isset:$name\n"; return 1; }
    public function __get($name): string { echo "get:$name\n"; return "from-get"; }
}
class UntypedPlainZero {
    public function __isset($name) { echo "isset:$name\n"; return 0; }
    public function __get($name): string { echo "get:$name\n"; return "from-get"; }
}
function run(): void {
    echo (new UntypedHashOne)->{'missing'} ?? "default", "\n";
    echo (new UntypedHashZero)->{'missing'} ?? "default", "\n";
    echo (new UntypedPlainOne)->{'missing'} ?? "default", "\n";
    echo (new UntypedPlainZero)->{'missing'} ?? "default", "\n";
    $h = new UntypedHashZero(); $h->missing = 'stored';
    echo $h->{'missing'} ?? "default", "\n";
    var_dump(isset((new UntypedPlainOne)->{'x'}), empty((new UntypedPlainZero)->{'y'}));
    $boxed = [new UntypedPlainOne, new UntypedPlainZero];
    foreach ($boxed as $object) { echo $object->{'boxed'} ?? "default", "\n"; }
    unset($h, $boxed, $object);
}
run();
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, concat!(
        "isset:missing\nget:missing\nfrom-get\nisset:missing\ndefault\n",
        "isset:missing\nget:missing\nfrom-get\nisset:missing\ndefault\nstored\n",
        "isset:x\nisset:y\nbool(true)\nbool(true)\n",
        "isset:boxed\nget:boxed\nfrom-get\nisset:boxed\ndefault\n",
    ));
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// Untyped `__isset` truthiness on probes is independent of EIR optimization.
#[test]
fn test_magic_coalesce_untyped_isset_truthiness_no_ir_opt() {
    without_ir_opt(test_magic_coalesce_untyped_isset_truthiness);
}

/// An untyped `__isset` that returns null or nothing is inferred `void`; its null answer is falsy,
/// so a literal `??` probe answers the default without calling `__get`, with and without a
/// dynamic-property hash and on boxed receivers.
#[test]
fn test_magic_coalesce_void_isset_answers_default() {
    let out = compile_and_run_with_heap_debug(r#"<?php
#[AllowDynamicProperties]
class UntypedHashNull {
    public function __isset($name) { echo "isset:$name\n"; return null; }
    public function __get($name): string { echo "get:$name\n"; return "from-get"; }
}
class UntypedPlainEmpty {
    public function __isset($name) { echo "isset:$name\n"; }
    public function __get($name): string { echo "get:$name\n"; return "from-get"; }
}
#[AllowDynamicProperties]
class UntypedHashEmpty {
    public function __isset($name) { echo "isset:$name\n"; }
    public function __get($name): string { echo "get:$name\n"; return "from-get"; }
}
class UntypedPlainNull {
    public function __isset($name) { echo "isset:$name\n"; return null; }
    public function __get($name): string { echo "get:$name\n"; return "from-get"; }
}
function run_void(): void {
    echo (new UntypedHashNull)->{'missing'} ?? "default", "\n";
    echo (new UntypedPlainEmpty)->{'missing'} ?? "default", "\n";
    echo (new UntypedHashEmpty)->{'missing'} ?? "default", "\n";
    echo (new UntypedPlainNull)->{'missing'} ?? "default", "\n";
    $boxed = [new UntypedPlainNull, new UntypedHashEmpty];
    foreach ($boxed as $object) { echo $object->{'boxed'} ?? "default", "\n"; }
    unset($boxed, $object);
}
run_void();
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "isset:missing\ndefault\n".repeat(4) + &"isset:boxed\ndefault\n".repeat(2));
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// The void `__isset` answer is independent of EIR optimization.
#[test]
fn test_magic_coalesce_void_isset_answers_default_no_ir_opt() {
    without_ir_opt(test_magic_coalesce_void_isset_answers_default);
}

/// Reads answered by `__get` on classes no subclass can shadow release each returned value.
#[test]
fn test_magic_get_results_on_leaf_classes_are_released() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class Bag {
    private $secret = "hidden";
    public $real = "r";
    public function __get($name) { return strtoupper($name) . ":" . strlen($name); }
}
final class Ext { public function __get($name) { return [$name, 2]; } }
#[AllowDynamicProperties]
class Dyn { private $p = 1; public function __get($name) { return "dyn-" . $name; } }
function run(): void {
    $b = new Bag();
    echo $b->missing, " ", $b->secret, " ", $b->real, "\n";
    $s = "";
    for ($i = 0; $i < 3; $i++) { $s .= $b->k; }
    echo $s, "\n";
    $e = new Ext();
    echo implode(",", $e->items), "\n";
    $d = new Dyn();
    $d->extra = "x";
    echo $d->p, " ", $d->extra, " ", $d->gone, "\n";
}
run();
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "MISSING:7 SECRET:6 r\nK:1K:1K:1\nitems,2\ndyn-p x dyn-gone\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// The released `__get` results are independent of EIR optimization.
#[test]
fn test_magic_get_results_on_leaf_classes_are_released_no_ir_opt() {
    without_ir_opt(test_magic_get_results_on_leaf_classes_are_released);
}

/// `__get` answers of every value kind keep their value and are released, and a null receiver
/// typed as the class keeps PHP's warning and null result instead of calling the accessor.
#[test]
fn test_magic_get_leaf_reads_keep_values_and_null_receivers() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class T {
    private $p = 0;
    public function __get($n) {
        return match ($n) { "i" => 42, "f" => 1.5, "a" => [1, "x"], "o" => new ArrayObject([1]), "n" => null, "b" => true, default => "s-" . $n };
    }
}
final class U { public function __get(string $n): string { return str_repeat($n, 2); } }
class M { public function __get(string $name): mixed { echo "bad"; return $name; } }
function run(T $t, U $u): void {
    var_dump($t->i, $t->f, $t->a, get_class($t->o), $t->n, $t->b, $t->zz, $t->p);
    echo $u->ab, strlen($u->q), "\n";
    for ($k = 0; $k < 1000; $k++) { $s = $u->k . $t->zz; }
    echo $s, "\n";
}
run(new T, new U);
$a = [new M()];
var_dump(@$a[7]->value);
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "int(42)\nfloat(1.5)\narray(2) {\n  [0]=>\n  int(1)\n  [1]=>\n  string(1) \"x\"\n}\n\
string(11) \"ArrayObject\"\nNULL\nbool(true)\nstring(4) \"s-zz\"\nstring(3) \"s-p\"\nabab2\nkks-zz\nNULL\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// The value kinds and null receivers keep PHP's results with IR optimization disabled too.
#[test]
fn test_magic_get_leaf_reads_keep_values_and_null_receivers_no_ir_opt() {
    without_ir_opt(test_magic_get_leaf_reads_keep_values_and_null_receivers);
}

/// A property only `__get` answers, passed to a by-reference parameter, binds a temporary
/// holding the accessor's result: the callee's writes stay off the object, and the temporary is
/// released when the callee throws.
#[test]
fn test_magic_get_by_ref_argument_binds_a_released_temporary() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class M { private array $d = ["n" => 1]; public function __get($k) { echo "get $k\n"; return $this->d[$k]; } }
function ti(int &$r, int $i): void { $r += $i; echo $r, "\n"; if ($i == 2) throw new Exception("x$i"); }
function t() {
  $m = new M;
  for ($i = 0; $i < 4; $i++) {
    try { ti($m->n, $i); } catch (Throwable $e) { echo $e->getMessage(), "\n"; }
  }
  echo $m->n, "\n";
}
t();
"#);
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "get n\n1\nget n\n2\nget n\n3\nx2\nget n\n4\nget n\n1\n");
    assert!(out.stderr.contains("HEAP DEBUG: leak summary: clean"), "{}", out.stderr);
}

/// The `__get` by-reference temporary is released with IR optimization disabled too.
#[test]
fn test_magic_get_by_ref_argument_binds_a_released_temporary_no_ir_opt() {
    without_ir_opt(test_magic_get_by_ref_argument_binds_a_released_temporary);
}
