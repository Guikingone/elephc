//! Purpose:
//! Skips the protected callback boundary for the three object-release hooks that do nothing
//! in almost every program: the eval child-release hook, the WeakMap key notification and the
//! `__destruct` dispatcher of a class that declares no destructor.
//!
//! Called from:
//! - `super::emit_cleanup_invoke()` at the start of the protected path, after the scalar and
//!   empty-array proofs rejected the entry.
//!
//! Key details:
//! - Every object free used to install a jump buffer (`setjmp`) three or four times for these
//!   hooks, each of which returns immediately when its published state is empty.
//! - The proofs read exactly the state the hooks read: the eval hook pointer, the weak-reference
//!   observer index of the key, and the eval destructor callback plus the static class table.
//! - A proof failure (hook installed, observed key, destructor declared) falls through to the
//!   ordinary protected path unchanged, so a destructor throw is still contained.
//! - The result is the caught flag zero; the caller's pending-owner slot and the active
//!   exception are untouched, as when the hook runs and returns normally.

use crate::codegen_support::{abi, emit::Emitter, platform::Arch};

/// Emits the idle-hook proofs; execution falls through to the protected body when none applies.
pub(super) fn emit(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => emit_aarch64(emitter),
        Arch::X86_64 => emit_x86(emitter),
    }
}

/// AAPCS64: x0 = entry, x1 = payload, x2 = pending-owner slot. Clobbers only x9-x12.
fn emit_aarch64(emitter: &mut Emitter) {
    // -- eval child release: a no-op while the interpreter published no hook --
    abi::emit_symbol_address(emitter, "x9", "__rt_eval_object_release_children");
    emitter.instruction("cmp x0, x9");                                          // is this the eval child-release hook?
    emitter.instruction("b.ne __rt_cleanup_invoke_idle_weak");                  // other entries are tested below
    abi::emit_load_symbol_to_reg(emitter, "x10", "_elephc_eval_object_release_fn", 0);
    emitter.instruction("cbz x10, __rt_cleanup_invoke_idle_done");              // no interpreter hook: the entry would return at once
    emitter.instruction("b __rt_cleanup_invoke_busy");                          // an installed hook may throw: keep the boundary
    // -- WeakMap notification: only keys with a weak reference have observers --
    emitter.label("__rt_cleanup_invoke_idle_weak");
    abi::emit_symbol_address(emitter, "x9", "__rt_weak_map_notify");
    emitter.instruction("cmp x0, x9");                                          // is this the WeakMap key notification?
    emitter.instruction("b.ne __rt_cleanup_invoke_idle_destruct");              // other entries are tested below
    abi::emit_symbol_address(emitter, "x9", "_heap_buf");
    emitter.instruction("sub x10, x1, x9");                                     // the key's heap-relative offset
    abi::emit_load_symbol_to_reg(emitter, "x11", "_heap_off", 0);
    emitter.instruction("cmp x10, x11");                                        // a key outside the live heap has no observer slot
    emitter.instruction("b.hs __rt_cleanup_invoke_busy");                       // leave foreign payloads to the protected path
    emitter.instruction("lsr x10, x10, #4");                                    // its weak observer granule
    abi::emit_symbol_address(emitter, "x9", "_obj_weak_reference_index");
    emitter.instruction("ldr x9, [x9, x10, lsl #3]");                           // the observer slot of this key
    emitter.instruction("cbz x9, __rt_cleanup_invoke_idle_done");               // unobserved keys have nothing to notify
    emitter.instruction("b __rt_cleanup_invoke_busy");                          // an observed key may run a PHP callback: keep the boundary
    // -- destructor dispatcher: nothing to run for a class without __destruct --
    emitter.label("__rt_cleanup_invoke_idle_destruct");
    abi::emit_symbol_address(emitter, "x9", "__rt_call_object_destructor");
    emitter.instruction("cmp x0, x9");                                          // is this the destructor dispatcher?
    emitter.instruction("b.ne __rt_cleanup_invoke_busy");                       // every other entry keeps its boundary
    abi::emit_symbol_address(emitter, "x9", "_heap_buf");
    emitter.instruction("sub x10, x1, x9");                                     // the receiver's heap-relative offset (a null receiver wraps huge)
    abi::emit_load_symbol_to_reg(emitter, "x11", "_heap_off", 0);
    emitter.instruction("cmp x10, x11");                                        // only a live heap object has a readable class id
    emitter.instruction("b.hs __rt_cleanup_invoke_busy");                       // foreign receivers keep the original handling
    abi::emit_load_symbol_to_reg(emitter, "x10", "_elephc_eval_dynamic_object_destruct_fn", 0);
    emitter.instruction("cbnz x10, __rt_cleanup_invoke_busy");                  // an eval destructor callback may claim any object
    emitter.instruction("ldr x11, [x1]");                                       // the receiver's class id
    abi::emit_load_symbol_to_reg(emitter, "x10", "_class_destruct_count", 0);
    emitter.instruction("cmp x11, x10");                                        // ids past the table have no destructor
    emitter.instruction("b.hs __rt_cleanup_invoke_idle_done");                  // nothing declared for this id
    abi::emit_symbol_address(emitter, "x10", "_class_destruct_ptrs");
    emitter.instruction("ldr x10, [x10, x11, lsl #3]");                         // the class's destructor entry, or 0
    emitter.instruction("cbnz x10, __rt_cleanup_invoke_busy");                  // a declared destructor can throw: keep the boundary
    emitter.label("__rt_cleanup_invoke_idle_done");
    emitter.instruction("mov x0, #0");                                          // the hook completed without catching anything
    emitter.instruction("ret");                                                 // skip the jump buffer entirely
    emitter.label("__rt_cleanup_invoke_busy");
}

/// System V: rdi = entry, rsi = payload, rdx = pending-owner slot. Clobbers only r8-r11.
fn emit_x86(emitter: &mut Emitter) {
    // -- eval child release: a no-op while the interpreter published no hook --
    abi::emit_symbol_address(emitter, "r9", "__rt_eval_object_release_children");
    emitter.instruction("cmp rdi, r9");                                         // is this the eval child-release hook?
    emitter.instruction("jne __rt_cleanup_invoke_idle_weak");                   // other entries are tested below
    abi::emit_load_symbol_to_reg(emitter, "r10", "_elephc_eval_object_release_fn", 0);
    emitter.instruction("test r10, r10");                                       // did the interpreter publish a hook?
    emitter.instruction("jz __rt_cleanup_invoke_idle_done");                    // no hook: the entry would return at once
    emitter.instruction("jmp __rt_cleanup_invoke_busy");                        // an installed hook may throw: keep the boundary
    // -- WeakMap notification: only keys with a weak reference have observers --
    emitter.label("__rt_cleanup_invoke_idle_weak");
    abi::emit_symbol_address(emitter, "r9", "__rt_weak_map_notify");
    emitter.instruction("cmp rdi, r9");                                         // is this the WeakMap key notification?
    emitter.instruction("jne __rt_cleanup_invoke_idle_destruct");               // other entries are tested below
    abi::emit_symbol_address(emitter, "r9", "_heap_buf");
    emitter.instruction("mov r10, rsi");                                        // copy the key before deriving its granule
    emitter.instruction("sub r10, r9");                                         // the key's heap-relative offset
    abi::emit_load_symbol_to_reg(emitter, "r11", "_heap_off", 0);
    emitter.instruction("cmp r10, r11");                                        // a key outside the live heap has no observer slot
    emitter.instruction("jae __rt_cleanup_invoke_busy");                        // leave foreign payloads to the protected path
    emitter.instruction("shr r10, 4");                                          // its weak observer granule
    abi::emit_symbol_address(emitter, "r9", "_obj_weak_reference_index");
    emitter.instruction("cmp QWORD PTR [r9 + r10 * 8], 0");                     // the observer slot of this key
    emitter.instruction("je __rt_cleanup_invoke_idle_done");                    // unobserved keys have nothing to notify
    emitter.instruction("jmp __rt_cleanup_invoke_busy");                        // an observed key may run a PHP callback: keep the boundary
    // -- destructor dispatcher: nothing to run for a class without __destruct --
    emitter.label("__rt_cleanup_invoke_idle_destruct");
    abi::emit_symbol_address(emitter, "r9", "__rt_call_object_destructor");
    emitter.instruction("cmp rdi, r9");                                         // is this the destructor dispatcher?
    emitter.instruction("jne __rt_cleanup_invoke_busy");                        // every other entry keeps its boundary
    abi::emit_symbol_address(emitter, "r9", "_heap_buf");
    emitter.instruction("mov r10, rsi");                                        // copy the receiver before deriving its heap offset
    emitter.instruction("sub r10, r9");                                         // the receiver's heap-relative offset (a null receiver wraps huge)
    abi::emit_load_symbol_to_reg(emitter, "r11", "_heap_off", 0);
    emitter.instruction("cmp r10, r11");                                        // only a live heap object has a readable class id
    emitter.instruction("jae __rt_cleanup_invoke_busy");                        // foreign receivers keep the original handling
    abi::emit_load_symbol_to_reg(emitter, "r10", "_elephc_eval_dynamic_object_destruct_fn", 0);
    emitter.instruction("test r10, r10");                                       // does an eval callback claim dynamic objects?
    emitter.instruction("jnz __rt_cleanup_invoke_busy");                        // an eval destructor callback may claim any object
    emitter.instruction("mov r11, QWORD PTR [rsi]");                            // the receiver's class id
    abi::emit_load_symbol_to_reg(emitter, "r10", "_class_destruct_count", 0);
    emitter.instruction("cmp r11, r10");                                        // ids past the table have no destructor
    emitter.instruction("jae __rt_cleanup_invoke_idle_done");                   // nothing declared for this id
    abi::emit_symbol_address(emitter, "r10", "_class_destruct_ptrs");
    emitter.instruction("cmp QWORD PTR [r10 + r11 * 8], 0");                    // the class's destructor entry, or 0
    emitter.instruction("jne __rt_cleanup_invoke_busy");                        // a declared destructor can throw: keep the boundary
    emitter.label("__rt_cleanup_invoke_idle_done");
    emitter.instruction("xor eax, eax");                                        // the hook completed without catching anything
    emitter.instruction("ret");                                                 // skip the jump buffer entirely
    emitter.label("__rt_cleanup_invoke_busy");
}
