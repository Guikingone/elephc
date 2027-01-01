//! Purpose:
//! Emits `__rt_invoker_own_boxed_payload`, which makes the box a reference marker leads to safe
//! to expose as a by-reference argument: a box no other PHP value shares.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters` (always emitted with the callable runtime).
//! - Descriptor invokers in `crate::codegen::runtime_callable_invoker`, before they hand a
//!   concrete by-reference parameter the address of the payload inside the caller's box.
//!
//! Key details:
//! - Input and output: a slot address in the integer result register (`x0`/`rax`). The input slot
//!   holds a box; the output slot holds the innermost one, past the wrappers (tag 7) a cell
//!   another PHP reference shares puts around it.
//! - Boxes are shared by assignment (`$object->p = $w`), so a callee writing into a shared one
//!   would change every holder. A box with another owner is replaced in its slot by a copy.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Emits `__rt_invoker_own_boxed_payload` for the current target.
pub fn emit_invoker_own_boxed_payload(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: invoker_own_boxed_payload ---");
    emitter.label_global("__rt_invoker_own_boxed_payload");
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("sub sp, sp, #32");                             // reserve the slot, the old box and the frame record
            emitter.instruction("stp x29, x30, [sp, #16]");                     // save frame pointer and return address
            emitter.instruction("add x29, sp, #16");                            // establish the helper frame
            emitter.label("__rt_invoker_own_boxed_payload_peel");
            emitter.instruction("ldr x9, [x0]");                                // the box this slot holds
            emitter.instruction("ldr x10, [x9]");                               // its runtime tag
            emitter.instruction("cmp x10, #7");                                 // a shared reference cell wraps the real box
            emitter.instruction("b.ne __rt_invoker_own_boxed_payload_found");   // a concrete value: this is the slot to expose
            emitter.instruction("add x0, x9, #8");                              // the wrapper's child is the next slot
            emitter.instruction("b __rt_invoker_own_boxed_payload_peel");       // peel any further wrapper
            emitter.label("__rt_invoker_own_boxed_payload_found");
            emitter.instruction("ldr w10, [x9, #-12]");                         // how many values share the box
            emitter.instruction("cmp w10, #1");                                 // one owner is this slot
            emitter.instruction("b.ls __rt_invoker_own_boxed_payload_done");    // the callee may write into it
            emitter.instruction("stp x0, x9, [sp]");                            // keep the slot and the shared box across the copy
            emitter.instruction("mov x0, x9");                                  // copy the shared box
            emitter.instruction("bl __rt_mixed_clone");                         // the copy is owned by this slot alone
            emitter.instruction("ldp x9, x10, [sp]");                           // reload the slot and the shared box
            emitter.instruction("str x0, [x9]");                                // the slot holds its own box from now on
            emitter.instruction("mov x0, x10");                                 // drop the slot's share of the old box
            emitter.instruction("bl __rt_decref_mixed");                        // its other holders keep it
            emitter.instruction("ldr x0, [sp]");                                // return the slot
            emitter.label("__rt_invoker_own_boxed_payload_done");
            emitter.instruction("ldp x29, x30, [sp, #16]");                     // restore frame pointer and return address
            emitter.instruction("add sp, sp, #32");                             // release the helper frame
            emitter.instruction("ret");                                         // return the slot of the exclusive box
        }
        Arch::X86_64 => {
            emitter.instruction("push rbp");                                    // save the caller frame pointer
            emitter.instruction("mov rbp, rsp");                                // establish the helper frame
            emitter.instruction("sub rsp, 16");                                 // reserve the slot and the old box
            emitter.label("__rt_invoker_own_boxed_payload_peel");
            emitter.instruction("mov r10, QWORD PTR [rax]");                    // the box this slot holds
            emitter.instruction("cmp QWORD PTR [r10], 7");                      // a shared reference cell wraps the real box
            emitter.instruction("jne __rt_invoker_own_boxed_payload_found");    // a concrete value: this is the slot to expose
            emitter.instruction("lea rax, [r10 + 8]");                          // the wrapper's child is the next slot
            emitter.instruction("jmp __rt_invoker_own_boxed_payload_peel");     // peel any further wrapper
            emitter.label("__rt_invoker_own_boxed_payload_found");
            emitter.instruction("cmp DWORD PTR [r10 - 12], 1");                 // does the slot own the box alone?
            emitter.instruction("jbe __rt_invoker_own_boxed_payload_done");     // the callee may write into it
            emitter.instruction("mov QWORD PTR [rbp - 8], rax");                // keep the slot across the copy
            emitter.instruction("mov QWORD PTR [rbp - 16], r10");               // keep the shared box across the copy
            emitter.instruction("mov rax, r10");                                // copy the shared box
            emitter.instruction("call __rt_mixed_clone");                       // the copy is owned by this slot alone
            emitter.instruction("mov r10, QWORD PTR [rbp - 8]");                // reload the slot
            emitter.instruction("mov QWORD PTR [r10], rax");                    // the slot holds its own box from now on
            emitter.instruction("mov rax, QWORD PTR [rbp - 16]");               // drop the slot's share of the old box
            emitter.instruction("call __rt_decref_mixed");                      // its other holders keep it
            emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                // return the slot
            emitter.label("__rt_invoker_own_boxed_payload_done");
            emitter.instruction("mov rsp, rbp");                                // release the helper frame
            emitter.instruction("pop rbp");                                     // restore the caller frame pointer
            emitter.instruction("ret");                                         // return the slot of the exclusive box
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// Every target peels the wrappers first, then replaces a shared box before releasing it.
    #[test]
    fn a_shared_box_is_replaced_in_its_slot_on_every_target() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let target = Target::parse(name).unwrap();
            let mut emitter = Emitter::new(target);
            emit_invoker_own_boxed_payload(&mut emitter);
            let asm = emitter.output();
            let (wrapper, count, store) = match target.arch {
                Arch::AArch64 => ("cmp x10, #7", "ldr w10, [x9, #-12]", "str x0, [x9]"),
                Arch::X86_64 => ("cmp QWORD PTR [r10], 7", "cmp DWORD PTR [r10 - 12], 1", "mov QWORD PTR [r10], rax"),
            };
            let order = [wrapper, count, "__rt_mixed_clone", store, "__rt_decref_mixed"]
                .map(|needle| asm.find(needle).unwrap_or_else(|| panic!("{name}: no `{needle}`\n{asm}")));
            assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{name}: {asm}");
        }
    }
}
