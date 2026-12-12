//! Purpose:
//! Emits the C-ABI routines through which Rust bridge crates charge allocations that live
//! outside the PHP heap against the program's `memory_limit`.
//!
//! Called from:
//! - `runtime::emitters::managed` while emitting the common managed heap runtime.
//!
//! Key details:
//! - `elephc_memory_charge(bytes)` compares `_gc_live + _bridge_live + bytes` with
//!   `_heap_limit`. Over the limit it leaves through `__rt_heap_allocation_failed`, the exit
//!   of a heap allocation, so the process dies with PHP's "Allowed memory size" fatal.
//! - Inside an active cdylib boundary the routine returns 0 instead: unwinding would skip the
//!   Rust frames of the calling bridge, so the bridge reports its own refusal.
//! - `_bridge_live` is separate from `_gc_live`, so allocator hot paths, heap-debug output and
//!   GC statistics never see foreign bytes. The routines use only caller-saved registers.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// C symbol of the charge routine, shared with `crates/elephc-memory-contract`.
pub const CHARGE_SYMBOL: &str = "elephc_memory_charge";
/// C symbol of the release routine, shared with `crates/elephc-memory-contract`.
pub const RELEASE_SYMBOL: &str = "elephc_memory_release";

/// Emits `elephc_memory_charge` and `elephc_memory_release` for the emitter's target.
pub fn emit_bridge_memory(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => emit_aarch64(emitter),
        Arch::X86_64 => emit_x86_64(emitter),
    }
}

/// Emits the AArch64 charge and release routines (argument and result in `x0`).
fn emit_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: bridge memory charge / release ---");
    let charge = emitter.target.extern_symbol(CHARGE_SYMBOL);
    emitter.label_global(&charge);
    // -- would the program stay within memory_limit after this foreign allocation? --
    emitter.instruction("mov x10, x0");                                         // keep the requested byte count across the loads
    abi::emit_load_symbol_to_reg(emitter, "x11", "_gc_live", 0);
    abi::emit_load_symbol_to_reg(emitter, "x12", "_bridge_live", 0);
    abi::emit_load_symbol_to_reg(emitter, "x13", "_heap_limit", 0);
    emitter.instruction("adds x11, x11, x12");                                  // heap bytes plus bytes already charged by bridges
    emitter.instruction("b.cs __rt_bridge_charge_refuse");                      // an overflowing sum is over any limit
    emitter.instruction("adds x11, x11, x10");                                  // add the requested bytes
    emitter.instruction("b.cs __rt_bridge_charge_refuse");                      // an overflowing request is over any limit
    emitter.instruction("cmp x11, x13");                                        // compare the projected total with the live ceiling
    emitter.instruction("b.hi __rt_bridge_charge_refuse");                      // above the ceiling takes the heap-exhausted exit
    emitter.instruction("add x12, x12, x10");                                   // the projected total fit, so this sum cannot wrap
    abi::emit_store_reg_to_symbol(emitter, "x12", "_bridge_live", 0);
    emitter.instruction("mov x0, #1");                                          // report the charge as accepted
    emitter.instruction("ret");                                                 // return to the bridge
    emitter.label("__rt_bridge_charge_refuse");
    if emitter.cdylib_boundary {
        abi::emit_load_symbol_to_reg(emitter, "x9", crate::codegen_support::cdylib::BOUNDARY_ACTIVE, 0);
        emitter.instruction("cbnz x9, __rt_bridge_charge_refused");             // inside a native boundary the bridge reports the refusal itself
    }
    emitter.instruction("mov x0, x10");                                         // the heap-exhausted exit reports the request as its tried size
    emitter.instruction("b __rt_heap_allocation_failed");                       // die exactly like a failed heap allocation
    if emitter.cdylib_boundary {
        emitter.label("__rt_bridge_charge_refused");
        emitter.instruction("mov x0, #0");                                      // report the charge as refused
        emitter.instruction("ret");                                             // return to the bridge
    }

    let release = emitter.target.extern_symbol(RELEASE_SYMBOL);
    emitter.label_global(&release);
    // -- give back previously charged bytes, never going below zero --
    abi::emit_load_symbol_to_reg(emitter, "x11", "_bridge_live", 0);
    emitter.instruction("subs x11, x11, x0");                                   // subtract the released bytes and keep the borrow flag
    emitter.instruction("csel x11, xzr, x11, lo");                              // a borrow means more was released than charged, so clamp to zero
    abi::emit_store_reg_to_symbol(emitter, "x11", "_bridge_live", 0);
    emitter.instruction("ret");                                                 // return void to the bridge
}

/// Emits the x86_64 charge and release routines (argument in `rdi`, result in `rax`).
fn emit_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: bridge memory charge / release ---");
    let charge = emitter.target.extern_symbol(CHARGE_SYMBOL);
    emitter.label_global(&charge);
    // -- would the program stay within memory_limit after this foreign allocation? --
    emitter.instruction("mov rsi, rdi");                                        // keep the requested byte count across the loads
    abi::emit_load_symbol_to_reg(emitter, "rax", "_gc_live", 0);
    abi::emit_load_symbol_to_reg(emitter, "rdx", "_bridge_live", 0);
    abi::emit_load_symbol_to_reg(emitter, "rcx", "_heap_limit", 0);
    emitter.instruction("add rax, rdx");                                        // heap bytes plus bytes already charged by bridges
    emitter.instruction("jc __rt_bridge_charge_refuse");                        // an overflowing sum is over any limit
    emitter.instruction("add rax, rsi");                                        // add the requested bytes
    emitter.instruction("jc __rt_bridge_charge_refuse");                        // an overflowing request is over any limit
    emitter.instruction("cmp rax, rcx");                                        // compare the projected total with the live ceiling
    emitter.instruction("ja __rt_bridge_charge_refuse");                        // above the ceiling takes the heap-exhausted exit
    emitter.instruction("add rdx, rsi");                                        // the projected total fit, so this sum cannot wrap
    abi::emit_store_reg_to_symbol(emitter, "rdx", "_bridge_live", 0);
    emitter.instruction("mov eax, 1");                                          // report the charge as accepted
    emitter.instruction("ret");                                                 // return to the bridge
    emitter.label("__rt_bridge_charge_refuse");
    if emitter.cdylib_boundary {
        abi::emit_load_symbol_to_reg(emitter, "rax", crate::codegen_support::cdylib::BOUNDARY_ACTIVE, 0);
        emitter.instruction("test rax, rax");                                   // is a native recovery boundary active?
        emitter.instruction("jnz __rt_bridge_charge_refused");                  // inside a native boundary the bridge reports the refusal itself
    }
    emitter.instruction("mov rax, rsi");                                        // the heap-exhausted exit reports the request as its tried size
    emitter.instruction("jmp __rt_heap_allocation_failed");                     // die exactly like a failed heap allocation
    if emitter.cdylib_boundary {
        emitter.label("__rt_bridge_charge_refused");
        emitter.instruction("xor eax, eax");                                    // report the charge as refused
        emitter.instruction("ret");                                             // return to the bridge
    }

    let release = emitter.target.extern_symbol(RELEASE_SYMBOL);
    emitter.label_global(&release);
    // -- give back previously charged bytes, never going below zero --
    abi::emit_load_symbol_to_reg(emitter, "rax", "_bridge_live", 0);
    emitter.instruction("xor ecx, ecx");                                        // zero is the clamp value
    emitter.instruction("sub rax, rdi");                                        // subtract the released bytes and keep the borrow flag
    emitter.instruction("cmovb rax, rcx");                                      // a borrow means more was released than charged, so clamp to zero
    abi::emit_store_reg_to_symbol(emitter, "rax", "_bridge_live", 0);
    emitter.instruction("ret");                                                 // return void to the bridge
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    const TARGETS: [&str; 5] = ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"];

    /// Every supported target exports both routines under its C symbol mangling and checks
    /// the sum of heap and bridge bytes against `_heap_limit`.
    #[test]
    fn bridge_memory_routines_cover_all_targets() {
        for name in TARGETS {
            let target = Target::parse(name).unwrap();
            let mut emitter = Emitter::new(target);
            emit_bridge_memory(&mut emitter);
            let asm = emitter.output();
            for symbol in [CHARGE_SYMBOL, RELEASE_SYMBOL] {
                assert!(asm.contains(&format!("{}:\n", target.extern_symbol(symbol))), "{name}: {symbol}");
            }
            for symbol in ["_gc_live", "_bridge_live", "_heap_limit", "__rt_heap_allocation_failed"] {
                assert!(asm.contains(symbol), "{name}: missing {symbol}");
            }
        }
    }

    /// The refusal path jumps to the allocator's shared exhausted exit with the request as
    /// the tried size, and the release path clamps at zero.
    #[test]
    fn bridge_charge_refusal_uses_heap_exhausted_exit() {
        for (name, tried, clamp) in [
            ("linux-aarch64", "mov x0, x10\n", "csel x11, xzr, x11, lo"),
            ("macos-aarch64", "mov x0, x10\n", "csel x11, xzr, x11, lo"),
            ("linux-x86_64", "mov rax, rsi\n", "cmovb rax, rcx"),
        ] {
            let mut emitter = Emitter::new(Target::parse(name).unwrap());
            emit_bridge_memory(&mut emitter);
            let asm = emitter.output();
            let refuse = asm.find("__rt_bridge_charge_refuse:").unwrap();
            let exit = asm[refuse..].find("__rt_heap_allocation_failed").unwrap();
            assert!(asm[refuse..refuse + exit].contains(tried), "{name}: tried size");
            assert!(asm.contains(clamp), "{name}: saturating release");
        }
    }

    /// A cdylib build returns 0 inside an active native boundary instead of unwinding.
    #[test]
    fn bridge_charge_returns_zero_inside_a_cdylib_boundary() {
        for name in TARGETS {
            let mut emitter = Emitter::new_cdylib(Target::parse(name).unwrap());
            emit_bridge_memory(&mut emitter);
            let asm = emitter.output();
            assert!(asm.contains(crate::codegen_support::cdylib::BOUNDARY_ACTIVE), "{name}");
            assert!(asm.contains("__rt_bridge_charge_refused:"), "{name}");
            assert!(!asm.contains("__rt_throw_current"), "{name}: never unwinds through the bridge");
        }
    }
}
