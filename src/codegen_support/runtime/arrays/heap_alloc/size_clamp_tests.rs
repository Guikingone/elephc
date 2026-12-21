//! Purpose:
//! Emitter-level regression for the allocator's minimum-size clamp on every supported target.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - A request with the sign bit set used to compare as "smaller than 8" under a signed branch and
//!   was rounded UP to an 8-byte block. The width test now precedes the clamp and the clamp is an
//!   unsigned compare, so a wrapped size reaches the size-overflow exit.

use super::*;
use crate::codegen_support::platform::Target;

/// Emits `__rt_heap_alloc` for `target` and returns its instructions with comments stripped.
fn alloc_instructions(target: &str) -> Vec<String> {
    let mut emitter = Emitter::new(Target::parse(target).unwrap());
    emit_heap_alloc(&mut emitter);
    emitter
        .output()
        .lines()
        .map(|line| line.split("//").next().unwrap().trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

/// The minimum-size clamp is unsigned and is preceded by the 32-bit width rejection.
#[test]
fn test_heap_alloc_clamp_is_unsigned_and_rejects_wrapped_sizes_on_every_target() {
    for target in ["macos-aarch64", "linux-aarch64", "ios-arm64", "ios-sim-arm64", "linux-x86_64"] {
        let asm = alloc_instructions(target);
        let (compare, branch, reject) = if target == "linux-x86_64" {
            ("cmp rax, 8", "jae __rt_heap_alloc_start", "jnz __rt_heap_alloc_size_overflow")
        } else {
            ("cmp x0, #8", "b.hs __rt_heap_alloc_start", "cbnz x9, __rt_heap_alloc_size_overflow")
        };
        let cmp = asm.iter().position(|l| l == compare).unwrap_or_else(|| panic!("{target}: no clamp compare"));
        assert_eq!(asm[cmp + 1], branch, "{target}: the clamp branch must be unsigned");
        assert_eq!(asm[cmp - 1], reject, "{target}: wrapped sizes must be rejected before the clamp");
        assert!(!asm.iter().any(|l| l == "b.ge __rt_heap_alloc_start" || l == "jge __rt_heap_alloc_start"),
            "{target}: signed clamp branch left behind");
    }
}
