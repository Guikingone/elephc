//! Purpose:
//! Emitter-level regression for the sticky 31-bit refcount saturation of the retain and release
//! helpers on every supported target.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - A per-request incref leak on a kernel-lifetime object used to wrap its count to zero in a
//!   long-lived worker, and the next decref freed a live object. A count with bit 30 set is
//!   saturated: the increment stops at `0x40000000`, so it can never reach bit 31 (the
//!   destruction-in-progress flag), and both the increment and the decrement leave it untouched.
//!   One `tbnz`/`test` is the whole cost, and the retain path costs no extra instruction.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Target;

use super::incref::emit_incref;

/// Targets that share the AArch64 instruction sequences.
const AARCH64: [&str; 4] = ["macos-aarch64", "linux-aarch64", "ios-arm64", "ios-sim-arm64"];

/// Emits `emit` for `target` and returns its instructions with comments stripped.
fn instructions_of(target: &str, emit: fn(&mut Emitter)) -> Vec<String> {
    let mut emitter = Emitter::new(Target::parse(target).unwrap());
    emit(&mut emitter);
    emitter
        .output()
        .lines()
        .map(|line| line.split("//").next().unwrap().trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

/// Index of the first instruction equal to `needle`, panicking with the helper and target.
fn find(asm: &[String], needle: &str, what: &str) -> usize {
    asm.iter().position(|l| l == needle).unwrap_or_else(|| panic!("{what}: missing `{needle}`"))
}

/// Every AArch64 retain skips a saturated count (bit 30 set) before it increments and stores.
#[test]
fn test_incref_saturates_the_refcount_on_every_aarch64_target() {
    for target in AARCH64 {
        let asm = instructions_of(target, emit_incref);
        let probe = find(&asm, "tbnz w9, #30, __rt_incref_skip", target);
        assert_eq!(asm[probe + 1], "add w9, w9, #1", "{target}: the unsaturated count is incremented");
        assert_eq!(asm[probe + 2], "str w9, [x0, #-12]", "{target}: the incremented count is stored");
        assert!(!asm.iter().any(|l| l.starts_with("csinv")), "{target}: 0xFFFFFFFF clamp left behind");
    }
}

/// linux-x86_64 skips a saturated count (bit 30 set) before it increments and stores.
#[test]
fn test_incref_saturates_the_refcount_on_x86_64() {
    let asm = instructions_of("linux-x86_64", emit_incref);
    let probe = find(&asm, "test r10d, 0x40000000", "x86_64");
    assert_eq!(asm[probe + 1], "jnz __rt_incref_skip");
    assert_eq!(asm[probe + 2], "add r10d, 1");
    assert_eq!(asm[probe + 3], "mov DWORD PTR [rax - 12], r10d");
    assert!(!asm.iter().any(|l| l.starts_with("sbb")), "0xFFFFFFFF clamp left behind");
}

/// The global-reference-cell and hash-pin retains saturate like `__rt_incref` on every target.
#[test]
fn test_cell_and_pin_retains_saturate_the_refcount_on_every_target() {
    let emitters: [(&str, fn(&mut Emitter)); 2] = [
        ("global_ref_cell", super::global_ref_cell::emit_global_ref_cell),
        ("hash_pin", super::hash_pin::emit_hash_pin),
    ];
    for (name, emit) in emitters {
        for target in AARCH64 {
            let asm = instructions_of(target, emit);
            let add = find(&asm, "add w9, w9, #1", &format!("{name}/{target}"));
            assert!(asm[add - 1].starts_with("tbnz w9, #30, "), "{name}/{target}: saturated count must skip");
            assert!(!asm.iter().any(|l| l.starts_with("csinv")), "{name}/{target}: old clamp left");
        }
        let asm = instructions_of("linux-x86_64", emit);
        let add = find(&asm, "add r10d, 1", &format!("{name}/x86_64"));
        assert_eq!(asm[add - 2], "test r10d, 0x40000000", "{name}/x86_64");
        assert!(asm[add - 1].starts_with("jnz "), "{name}/x86_64: saturated count must skip");
        assert!(!asm.iter().any(|l| l.starts_with("sbb")), "{name}/x86_64: old clamp left");
    }
}

/// Every decref helper leaves a saturated count untouched and decrements an ordinary one by one.
#[test]
fn test_decref_helpers_keep_a_saturated_refcount_on_every_target() {
    let emitters: [(&str, fn(&mut Emitter)); 5] = [
        ("decref_array", super::decref_array::emit_decref_array),
        ("decref_hash", super::decref_hash::emit_decref_hash),
        ("decref_object", super::decref_object::emit_decref_object),
        ("decref_mixed", super::decref_mixed::emit_decref_mixed),
        ("decref_any", super::decref_any::emit_decref_any),
    ];
    for (name, emit) in emitters {
        for target in AARCH64 {
            let asm = instructions_of(target, emit);
            let reg = if name == "decref_any" { "w11" } else { "w9" };
            let probe = asm.iter().position(|l| l.starts_with(&format!("tbnz {reg}, #30, ")))
                .unwrap_or_else(|| panic!("{name}/{target}: no saturation probe"));
            assert_eq!(asm[probe + 1], format!("subs {reg}, {reg}, #1"), "{name}/{target}");
        }
        let asm = instructions_of("linux-x86_64", emit);
        let probe = find(&asm, "test r10d, 0x40000000", &format!("{name}/x86_64"));
        assert!(asm[probe + 1].starts_with("jnz "), "{name}/x86_64: saturated count must skip");
        assert_eq!(asm[probe + 2], "sub r10d, 1", "{name}/x86_64");
    }
}

/// Every refcount decrement of the out-of-line release helpers (callable descriptors, hash key
/// strings, reference cells, global cells) is guarded by the same bit-30 probe on every target.
#[test]
fn test_out_of_line_releases_keep_a_saturated_refcount_on_every_target() {
    let emitters: [(&str, fn(&mut Emitter), usize, usize); 8] = [
        ("descriptor_release", crate::codegen_support::runtime::callables::emit_callable_descriptor_release, 1, 1),
        ("hash_free_deep", super::hash_free_deep::emit_hash_free_deep, 1, 2),
        ("hash_unset", super::hash_unset::emit_hash_unset, 1, 1),
        ("indexed_shift", super::mixed_pop_shift::emit_indexed_shift, 0, 0),
        ("hash_shift", super::mixed_pop_shift::emit_hash_shift, 1, 1),
        ("local_ref_cell_release", crate::codegen_support::runtime::exceptions::emit_local_ref_cell_release, 1, 1),
        ("global_ref_cell", super::global_ref_cell::emit_global_ref_cell, 2, 2),
        ("hash_pop", super::mixed_pop_shift::emit_hash_pop, 0, 0),
    ];
    for (name, emit, arm_min, x86_min) in emitters {
        for target in AARCH64 {
            let asm = instructions_of(target, emit);
            let decrements: Vec<usize> = asm.iter().enumerate()
                .filter(|(_, l)| (l.starts_with("subs w") || l.starts_with("sub w")) && l.ends_with(", #1"))
                .map(|(i, _)| i).collect();
            assert!(decrements.len() >= arm_min, "{name}/{target}: expected {arm_min} decrements, saw {decrements:?}");
            for at in decrements {
                assert!(asm[at - 1].starts_with("tbnz w") && asm[at - 1].contains(", #30, "),
                    "{name}/{target}: decrement `{}` has no saturation probe", asm[at]);
            }
        }
        let asm = instructions_of("linux-x86_64", emit);
        let decrements: Vec<usize> = asm.iter().enumerate()
            .filter(|(_, l)| l.ends_with(", 1") && (l.starts_with("sub r9d, ") || l.starts_with("sub r10d, ")
                || l.starts_with("sub DWORD PTR [rax - 12], ")))
            .map(|(i, _)| i).collect();
        assert!(decrements.len() >= x86_min, "{name}/x86_64: expected {x86_min} decrements, saw {decrements:?}");
        for at in decrements {
            assert!(asm[at - 2].starts_with("test ") && asm[at - 2].ends_with(", 0x40000000"),
                "{name}/x86_64: decrement `{}` has no saturation probe", asm[at]);
            assert!(asm[at - 1].starts_with("jnz "), "{name}/x86_64: probe must skip the decrement");
        }
    }
}
