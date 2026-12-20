//! Purpose:
//! Heap-debug regression coverage for an object parameter boxed by ref-cell promotion and then
//! used as a property-store receiver.
//!
//! Called from:
//! - `cargo test --test codegen_tests_runtime runtime_gc::boxed_param_property_receiver`.
//!
//! Key details:
//! - Passing a parameter variable to an unknown callable promotes the slot to boxed `Mixed`
//!   storage, so its prologue boxes the incoming object with one owning reference.
//! - Reading that boxed parameter as the receiver of `$node->attr += ...` must unbox it as a
//!   borrow. Treating the receiver as a consumed operand acquired a second object reference no
//!   EIR release owned; every call leaked the parameter object and its property graph.

use crate::support::compile_and_run_with_heap_debug;

/// Verifies a boxed object parameter used as a `PropSet` receiver releases its own boxed owner.
#[test]
fn test_boxed_object_parameter_property_receiver_does_not_leak() {
    let out = compile_and_run_with_heap_debug(r#"<?php
class BoxedParamNode {
    public mixed $value = null;
    public string $name = '';
    public array $attr = [];
}
class BoxedParamHost {
    /** @var list<callable> */
    private array $callbacks = [];
    private function consume(BoxedParamNode $node, int $i): int {
        $value = $node->value;
        $name = $node->name;
        $node->attr += ['line' => $i];
        $cursor = 0;
        while ($cursor--) {
            foreach ($this->callbacks as $callback) {
                $callback($value, $node, $cursor);
            }
        }
        return count($node->attr) + ($name === '' ? 0 : 1);
    }
    public function run(int $i): int {
        $node = new BoxedParamNode();
        $node->name = 'n' . $i;
        return $this->consume($node, $i);
    }
}
$host = new BoxedParamHost();
for ($i = 0; $i < 40; $i++) {
    $result = $host->run($i);
}
echo "done\n";
"#);
    assert!(out.success, "stdout={} stderr={}", out.stdout, out.stderr);
    assert_eq!(out.stdout, "done\n", "{}", out.stderr);
    assert!(
        out.stderr.contains("HEAP DEBUG: leak summary: clean"),
        "{}",
        out.stderr
    );
}
