//! Purpose:
//! Heap-debug regression coverage for declared properties widened to boxed `Mixed` storage
//! by a dynamic-reference write on an unknown receiver.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime runtime_gc::boxed_declared_property_stores`.
//!
//! Key details:
//! - `$object->$name = &$value` on an unknown receiver makes the checker widen every matching
//!   declared property to a boxed slot while keeping its declared type in
//!   `boxed_property_declared_types`.
//! - The constructor/store path materializes the declared value and must transfer that
//!   ownership into the Mixed cell instead of boxing it as borrowed and leaking a persisted copy.
//! - The fixture exercises string, scalar, nullable, array, object, union and untyped slots in
//!   one class so a fix that only covers strings would still fail on the heap summary.

use crate::support::compile_and_run_with_heap_debug;

/// Verifies boxed declared-property stores release every materialized payload on destruction.
#[test]
fn test_boxed_declared_property_stores_leave_a_clean_heap() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class BoxedStorePayload {
    public function __construct(public string $tag) {}
}
class BoxedStoreWide {
    public string $s;
    public int $i;
    public float $f;
    public bool $b;
    public array $a;
    public ?string $ns;
    public ?int $ni;
    public BoxedStorePayload $o;
    public $u;
    public mixed $m;
    public string|int $u2;
    public function __construct(
        string $s,
        int $i,
        float $f,
        bool $b,
        array $a,
        ?string $ns,
        ?int $ni,
        BoxedStorePayload $o,
        mixed $u,
        mixed $m,
        string|int $u2
    ) {
        $this->s = $s;
        $this->i = $i;
        $this->f = $f;
        $this->b = $b;
        $this->a = $a;
        $this->ns = $ns;
        $this->ni = $ni;
        $this->o = $o;
        $this->u = $u;
        $this->m = $m;
        $this->u2 = $u2;
    }
}
function forceBoxedPropertyStorage(object $object, string $name, mixed &$value): void {
    $object->$name = &$value;
}
$scratchObject = new stdClass();
$scratchValue = 1;
forceBoxedPropertyStorage($scratchObject, 'unused', $scratchValue);
$base = str_repeat('Lorem ipsum ', 3);
for ($k = 0; $k < 25; $k++) {
    $payload = new BoxedStorePayload($base . $k);
    $array = ['k' => $base . $k, 'n' => $k];
    $wide = new BoxedStoreWide(
        $base . 's' . $k,
        7 + $k,
        1.5 + $k,
        ($k % 2) === 0,
        $array,
        ($k % 3) === 0 ? null : $base . 'ns',
        ($k % 2) ? null : $k,
        $payload,
        $base . 'u' . $k,
        $array,
        $k % 2 ? $base . 'x' : $k
    );
    if ($k === 0
        && $wide->s === $base . 's0'
        && $wide->i === 7
        && $wide->b === true
        && count($wide->a) === 2
        && $wide->ns === null
        && $wide->ni === 0
        && $wide->o->tag === $base . '0'
        && $wide->u2 === 0) {
        echo 'ok|';
    }
    $wide->s = $base . 'r' . $k;
    $wide->i = 100 + $k;
    $wide->a = ['z' => $base . $k];
    unset($wide, $payload, $array);
}
echo "done\n";
"#);
    assert!(out.success, "stdout={} stderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, "ok|done\n", "{}", out.stderr);
    assert!(
        out.stderr.contains("HEAP DEBUG: leak summary: clean"),
        "{}",
        out.stderr
    );
}
