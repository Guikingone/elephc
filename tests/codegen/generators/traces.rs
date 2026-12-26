//! Purpose:
//! End-to-end tests for the frames an exception thrown inside a generator reports.
//!
//! Called from:
//! - `cargo test` through `tests/codegen/generators/mod.rs`.
//!
//! Key details:
//! - A generator runs on its own stack with its own call-frame chain, so the trace walk has to
//!   continue on the chain of whoever resumed it. Expected frames were checked against php.

use crate::support::*;

/// `foreach`, `yield from` and nested delegation keep every frame below the generator.
#[test]
fn test_exception_trace_continues_below_a_generator() {
    let out = compile_and_run(
        r#"<?php
class GtValue { function resolve(int $a): array { if ($a > 1) { throw new LogicException('nf'); } return [$a]; } }
class GtYieldFrom {
    function __construct(private object $inner) {}
    function resolve(int $a): iterable { try { yield from $this->inner->resolve($a); } finally { echo "f "; } }
}
class GtThrower { function resolve(int $a): iterable { if ($a > 5) { throw new LogicException('g'); } yield 1; } }
class GtResolver {
    function get(int $a, array $rs): array { $o = []; foreach ($rs as $r) { foreach ($r->resolve($a) as $x) { $o[] = $x; } } return $o; }
}
class GtOuter { function __construct(private GtResolver $r) {} function get(int $a, array $rs): array { return $this->r->get($a, $rs); } }
function gt_run(int $a, array $rs): string {
    try { return implode(',', (new GtOuter(new GtResolver))->get($a, $rs)); }
    catch (LogicException $e) { return implode(' < ', array_map(fn($f) => ($f['class'] ?? '') . ($f['type'] ?? '') . $f['function'], $e->getTrace())); }
}
echo gt_run($argc, [new GtYieldFrom(new GtValue)]), "\n";
echo gt_run($argc + 1, [new GtYieldFrom(new GtValue)]), "\n";
echo gt_run($argc + 9, [new GtThrower]), "\n";
echo gt_run($argc + 9, [new GtYieldFrom(new GtThrower)]), "\n";
echo gt_run($argc + 9, [new GtYieldFrom(new GtYieldFrom(new GtThrower))]), "\n";
"#,
    );
    assert_eq!(
        out,
        "f 1\n\
         f GtValue->resolve < GtYieldFrom->resolve < GtResolver->get < GtOuter->get < gt_run\n\
         GtThrower->resolve < GtResolver->get < GtOuter->get < gt_run\n\
         f GtThrower->resolve < GtYieldFrom->resolve < GtResolver->get < GtOuter->get < gt_run\n\
         f f GtThrower->resolve < GtYieldFrom->resolve < GtYieldFrom->resolve < GtResolver->get < GtOuter->get < gt_run\n"
    );
}
