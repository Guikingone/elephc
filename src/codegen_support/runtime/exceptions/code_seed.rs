//! Purpose:
//! Emits `__rt_throwable_seed_code`, which gives a freshly allocated native Throwable a boxed
//! `int(0)` in its `$code` slot when the program declares `$code` as boxed `mixed`, and
//! `__rt_throwable_set_int_code`, through which a runtime helper gives it a non-zero code.
//!
//! Called from:
//! - `crate::codegen_support::throwable_layout::emit_allocate()`, so every runtime helper and
//!   codegen site that builds a Throwable through the shared allocation gets it.
//!
//! Key details:
//! - The compiled program publishes `_rt_throwable_code_boxed` (one when `code_slot_is_boxed`) in
//!   its main prologue; the runtime object is shared between programs, so the routine reads the
//!   flag instead of knowing the layout. With the flag clear it returns at once.
//! - The Throwable pointer is preserved in the integer result register; a slot that is not the
//!   raw zero word (a subclass-seeded default) is left alone.

use crate::codegen_support::runtime::portable::{Asm, Cond};
use crate::codegen_support::throwable_layout::CODE_OFFSET;
use crate::codegen_support::{abi, emit::Emitter};

const OBJECT_SLOT: usize = 8;
const CODE_SLOT: usize = 16;
const FRAME: usize = 32;

/// Emits `__rt_throwable_seed_code(object)`, returning the same object in the result register.
pub(crate) fn emit_code_seed(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: throwable_seed_code ---");
    emitter.label_global("__rt_throwable_seed_code");
    abi::emit_frame_prologue(emitter, FRAME);
    let mut a = Asm::new(emitter, "__rt_throwable_seed_code");
    let [t0, t1, ..] = a.t;
    let object = a.ret;
    abi::emit_load_symbol_to_reg(a.e, t0, "_rt_throwable_code_boxed", 0);
    a.bri(Cond::Eq, t0, 0, "done");
    a.load_word(t1, object, CODE_OFFSET);
    a.bri(Cond::Ne, t1, 0, "done");
    a.store(object, OBJECT_SLOT);
    // The boxing helper takes the tag and the two words in its own registers, not the C ones.
    for register in a.boxed {
        a.li(register, 0);
    }
    a.call("__rt_mixed_from_value");
    let cell = a.ret;
    a.load(t0, OBJECT_SLOT);
    a.store_word(cell, t0, CODE_OFFSET);
    a.mov(object, t0);
    a.label("done");
    abi::emit_frame_restore(a.e, FRAME);
    abi::emit_return(a.e);
}

/// Emits `__rt_throwable_set_int_code(object, code)`, returning the same object in the result
/// register. The object comes in the result register and the integer in the second boxing
/// register (`x1` / `rdi`). With a raw-word slot the integer is stored as it is; with a boxed
/// slot it is boxed and the box the allocation seeded is released.
pub(crate) fn emit_code_set(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: throwable_set_int_code ---");
    emitter.label_global("__rt_throwable_set_int_code");
    abi::emit_frame_prologue(emitter, FRAME);
    let mut a = Asm::new(emitter, "__rt_throwable_set_int_code");
    let [t0, t1, ..] = a.t;
    let [tag, low, high] = a.boxed;
    let object = a.ret;
    a.store(object, OBJECT_SLOT);
    a.store(low, CODE_SLOT);
    abi::emit_load_symbol_to_reg(a.e, t0, "_rt_throwable_code_boxed", 0);
    a.bri(Cond::Ne, t0, 0, "boxed");
    a.load(t0, OBJECT_SLOT);
    a.load(t1, CODE_SLOT);
    a.store_word(t1, t0, CODE_OFFSET);
    a.jmp("done");
    a.label("boxed");
    a.load(low, CODE_SLOT);
    a.li(high, 0);
    a.li(tag, 0);
    a.call("__rt_mixed_from_value");
    let cell = a.ret;
    a.load(t0, OBJECT_SLOT);
    a.load_word(t1, t0, CODE_OFFSET);
    a.store_word(cell, t0, CODE_OFFSET);
    a.mov(object, t1);
    a.call("__rt_decref_any");
    a.label("done");
    a.load(object, OBJECT_SLOT);
    abi::emit_frame_restore(a.e, FRAME);
    abi::emit_return(a.e);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// Verifies the seed routine is emitted on every target and reads the program's flag.
    #[test]
    fn seed_routine_is_emitted_on_all_targets() {
        for name in ["macos-aarch64", "ios-arm64", "linux-aarch64", "linux-x86_64"] {
            let mut emitter = Emitter::new(Target::parse(name).expect("supported target"));
            emit_code_seed(&mut emitter);
            let asm = emitter.output();
            assert!(asm.contains("__rt_throwable_seed_code:"), "{name}");
            assert!(asm.contains("_rt_throwable_code_boxed"), "{name}");
            assert!(asm.contains("__rt_mixed_from_value"), "{name}");
        }
    }

    /// Verifies each target passes tag 0 (int) and the two zero words in the registers
    /// `__rt_mixed_from_value` reads, which on x86_64 are not the C argument registers.
    #[test]
    fn seed_routine_passes_the_int_zero_in_the_boxing_registers() {
        for (name, registers) in [
            ("macos-aarch64", ["x0", "x1", "x2"]),
            ("linux-x86_64", ["rax", "rdi", "rsi"]),
        ] {
            let target = Target::parse(name).expect("supported target");
            let mut emitter = Emitter::new(target);
            emit_code_seed(&mut emitter);
            let mut expected = Emitter::new(target);
            for register in registers {
                abi::emit_load_int_immediate(&mut expected, register, 0);
            }
            abi::emit_call_label(&mut expected, "__rt_mixed_from_value");
            let asm = emitter.output();
            assert!(asm.contains(&expected.output()), "{name}: {asm}");
        }
    }
}
