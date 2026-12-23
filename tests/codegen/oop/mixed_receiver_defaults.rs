//! Purpose:
//! Regression tests for calls on a boxed receiver that leave defaulted arguments out.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - The method is picked at run time, so each class needs its own default staged or evaluated;
//!   a candidate whose default could not be filled used to fail as "Call to undefined method".

use super::*;

/// Array, constant, string, float, null and `new` defaults, named arguments, inheritance, an
/// override with other defaults and a `__call` class, all through a `mixed` receiver.
#[test]
fn test_mixed_receiver_fills_every_kind_of_omitted_default() {
    let out = compile_and_run(
        r#"<?php
class Box { public function __construct(public int $v = 7) {} }
class Base {
    const SCALE = 10;
    public function arr(int $a, array $x = [1, 2]): int { return $a + $x[0] + $x[1]; }
    public function assoc(array $x = ['k' => 'v', 'n' => [3]]): string { return $x['k'] . $x['n'][0]; }
    public function constant(int $a, int $x = self::SCALE * 2): int { return $a + $x; }
    public function str(string $s = self::SCALE . 'px'): string { return $s; }
    public function ratio(float $r = 1.5): float { return $r; }
    public function nul(int $a, ?array $x = null): int { return $a + ($x === null ? 100 : $x[0]); }
    public function obj(?Box $b = null): int { return $b === null ? -1 : $b->v; }
    public function fresh(Box $b = new Box(4)): int { return $b->v++; }
    public function named(int $a = 1, array $x = [5], int $z = 3): string { return "$a-{$x[0]}-$z"; }
}
class Child extends Base {}
class Other extends Base {
    const SCALE = 100;
    public function arr(int $a, array $x = [40, 2]): int { return $a * $x[0] + $x[1]; }
    public function constant(int $a, int $x = self::SCALE): int { return $a - $x; }
    public function fresh(Box $b = new Box(9)): int { return $b->v; }
}
class Magic {
    public function __call($name, $args) { return "$name:" . count($args); }
}
function run(mixed $o): void {
    echo $o->arr(1), ",", $o->assoc(), ",", $o->constant(1), ",", $o->str(), ",", $o->ratio(), ",";
    echo $o->nul(1), ",", $o->nul(1, [2]), ",", $o->obj(), ",", $o->obj(new Box()), ",";
    echo $o->fresh(), ",", $o->fresh(), ",", $o->named(), ",", $o->named(z: 8), "\n";
}
function call(mixed $o): void { echo $o->arr(2), "|", $o->fresh(), "\n"; }
foreach ([new Base, new Child, new Other] as $i => $o) { run($o); }
call(new Magic);
call(new Child);
$keep = [];
for ($i = 0; $i < 3; $i++) { $k = $i === 1 ? "Other" : "Child"; call(new $k); }
"#,
    );
    assert_eq!(
        out,
        "4,v3,21,10px,1.5,101,3,-1,7,4,4,1-5-3,1-5-8\n\
         4,v3,21,10px,1.5,101,3,-1,7,4,4,1-5-3,1-5-8\n\
         42,v3,-99,10px,1.5,101,3,-1,7,9,9,1-5-3,1-5-8\n\
         arr:1|fresh:0\n5|4\n5|4\n82|9\n5|4\n"
    );
}

/// The same omitted array default when many classes share one class-id table, with a static
/// method beside them and the receiver coming from a dynamic `new`.
#[test]
fn test_mixed_receiver_omitted_array_default_across_many_classes() {
    let mut source = String::from("<?php\n");
    for index in 0..40 {
        source.push_str(&format!(
            "class K{index} {{ public function run(int $a, array $x = [{index}]): int {{ return $a + $x[0]; }} }}\n"
        ));
    }
    source.push_str("function pick(mixed $o, int $a): int { return $o->run($a); }\n");
    source.push_str("foreach ([0, 17, 39] as $i) { $k = 'K' . $i; echo pick(new $k, $argc), ' '; }\n");
    assert_eq!(compile_and_run(&source), "1 18 40 ");
}

/// Defaults evaluated at call time (a constant expression, an array, a `new`) are released after
/// each call, including when a `__call` class makes the site dispatch through a shared helper.
#[test]
fn test_mixed_receiver_evaluated_defaults_are_released() {
    let out = compile_and_run_with_heap_debug(
        r#"<?php
class Box { public function __construct(public int $v = 7) {} }
class Base {
    const SCALE = 10;
    public function str(string $s = self::SCALE . 'px'): int { return strlen($s); }
    public function arr(array $x = [1, 2]): int { return count($x); }
    public function fresh(Box $b = new Box(4)): int { return $b->v; }
}
class Magic { public function __call($name, $args) { return 0; } }
function run(mixed $o): void { echo $o->str(), $o->arr(), $o->fresh(), ';'; }
for ($i = 0; $i < 3; $i++) { run(new Base); }
"#,
    );
    assert_eq!(out.stdout, "424;424;424;");
    assert!(out.stderr.contains("leak summary: clean"), "{}", out.stderr);
}
