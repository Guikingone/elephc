//! Purpose:
//! Emitter-level regression for the 32-bit refcount wrap in `__rt_incref`.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - A per-request incref leak on a kernel-lifetime object used to wrap its count to zero in a
//!   long-lived worker, and the next decref freed a live object. The increment now saturates at
//!   `0xFFFFFFFF` on every supported target.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Target;

use super::incref::emit_incref;

/// Emits `__rt_incref` for `target` and returns its instructions with comments stripped.
fn incref_instructions(target: &str) -> Vec<String> {
    let mut emitter = Emitter::new(Target::parse(target).unwrap());
    emit_incref(&mut emitter);
    emitter
        .output()
        .lines()
        .map(|line| line.split("//").next().unwrap().trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

/// Every AArch64 target increments with a carry-setting add and clamps the wrap with `csinv`.
#[test]
fn test_incref_saturates_the_refcount_on_every_aarch64_target() {
    for target in ["macos-aarch64", "linux-aarch64", "ios-arm64", "ios-sim-arm64"] {
        let asm = incref_instructions(target);
        let add = asm.iter().position(|l| l == "adds w9, w9, #1")
            .unwrap_or_else(|| panic!("{target}: no carry-setting increment"));
        assert_eq!(asm[add + 1], "csinv w9, w9, wzr, cc", "{target}: wrap must clamp to 0xFFFFFFFF");
        assert_eq!(asm[add + 2], "str w9, [x0, #-12]", "{target}: the clamped count is what is stored");
        assert!(!asm.iter().any(|l| l == "add w9, w9, #1"), "{target}: plain wrapping add left behind");
    }
}

/// linux-x86_64 steps the wrapped zero back to `0xFFFFFFFF` with `sbb` before storing.
#[test]
fn test_incref_saturates_the_refcount_on_x86_64() {
    let asm = incref_instructions("linux-x86_64");
    let add = asm.iter().position(|l| l == "add r10d, 1").expect("increment present");
    assert_eq!(asm[add + 1], "sbb r10d, 0", "a wrap to zero must step back to 0xFFFFFFFF");
    assert_eq!(asm[add + 2], "mov DWORD PTR [rax - 12], r10d");
}
