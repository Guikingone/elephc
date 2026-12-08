//! Purpose:
//! Counter-based complexity test for the array-representation fixed point of EIR lowering.
//!
//! Called from:
//! - The AST-to-EIR unit test module.
//!
//! Key details:
//! - Counts region lowerings (`repr_fixpoint::region_lowerings`) instead of timing them, so the
//!   assertion is deterministic.
//! - A closure body is lowered in a fresh context; inside a speculative discovery pass it must
//!   inherit the speculation, or each nesting level doubles the work of the level above.

use crate::ir_lower::stmt::repr_fixpoint::region_lowerings;

/// Builds a function whose body nests `depth` closures, each owning a widening array local.
fn nested_closure_source(depth: usize) -> String {
    fn level(n: usize, depth: usize) -> String {
        let a = format!("$a{n}");
        let inner = if n < depth { level(n + 1, depth) } else { "return 1;".to_string() };
        // The `if` is one region that converts `{a}` AND holds the next closure, so the closure
        // body is lowered inside the region's speculative pass and again in its real pass.
        format!(
            "{a} = [1, 2]; if ($argc > 0) {{ {a}[0] = \"s\"; $f{n} = function () use ($argc) {{ {inner} }}; $f{n}(); }} return count({a});"
        )
    }
    format!("<?php function outer($argc) {{ {} }} echo outer($argc);", level(0, depth))
}

/// Returns the region lowerings spent lowering a program that nests `depth` closures.
fn lowerings_for(depth: usize) -> usize {
    let before = region_lowerings();
    let _ = super::lower_source(&nested_closure_source(depth));
    region_lowerings() - before
}

/// Region lowerings grow linearly, not exponentially, with closure nesting depth.
#[test]
fn closure_nesting_does_not_multiply_region_lowerings() {
    let counts: Vec<usize> = (1..=6).map(lowerings_for).collect();
    eprintln!("region lowerings by depth: {counts:?}");
    // Each level is lowered once per enclosing fixed point (quadratic in the worst case), so the
    // per-level increment grows by a constant. Doubling work per level made it double instead.
    let deltas: Vec<usize> = counts.windows(2).map(|window| window[1] - window[0]).collect();
    for pair in deltas.windows(2) {
        assert!(
            pair[1] * 3 <= pair[0] * 4,
            "region lowerings grow exponentially with closure depth: {counts:?}"
        );
    }
}
