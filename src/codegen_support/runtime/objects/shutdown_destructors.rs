//! Purpose:
//! Emits the two runtime helpers behind php's shutdown destructor order.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` (definitions).
//! - `exit()`, the uncaught-exception report and the exception-handler dispatcher, through
//!   `__rt_shutdown_destruct`.
//! - `crate::codegen::frame::emit_main_epilogue`, which runs them before any global or local is
//!   released.
//!
//! Key details:
//! - php-src `shutdown_destructors` first walks the symbol table backwards and destroys every
//!   plain object variable whose refcount is one, then `zend_objects_store_call_destructors`
//!   runs the destructor of every object still alive in creation (handle) order, with every
//!   global still intact. Only afterwards are the globals freed.
//! - `__rt_shutdown_release_sole_object` is the first step for ONE variable: the slot holds an
//!   object, or a boxed Mixed that holds one, and nothing else owns it, so it is emptied and
//!   released (its destructor runs inside that release).
//! - `__rt_shutdown_call_destructors` is the second step. It visits the handles 1..`_obj_handle_next`
//!   in order, through `_obj_handle_ptr` (handle -> payload offset) validated against
//!   `_obj_handle_index` (granule -> handle), so a released or reused handle is skipped and the cost
//!   is the number of handles, not the size of the heap. A pass that ran any destructor repeats,
//!   because a destructor may create objects. A destructor that throws stops the walk and leaves
//!   `_exc_value` for the caller.
//! - The destructor entry leaves the "destruction in progress" bit on the refcount, which only
//!   the free path expects; the object stays alive here, so the bit is cleared again.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;


/// Emits both shutdown helpers for the active target.
pub(crate) fn emit_shutdown_destructors(emitter: &mut Emitter) {
    emit_shutdown_destruct(emitter);
    match emitter.target.arch {
        Arch::AArch64 => {
            emit_release_sole_object_aarch64(emitter);
            emit_call_destructors_aarch64(emitter);
        }
        Arch::X86_64 => {
            emit_release_sole_object_x86_64(emitter);
            emit_call_destructors_x86_64(emitter);
        }
    }
}

/// Emits `__rt_shutdown_destruct`, the whole sequence for a script that ends from another frame
/// than its own (`exit()`, an uncaught exception): the script's published routine once, which
/// ends with the second step, or that step alone when nothing was published. A destructor that
/// throws or exits ends php's destruction, so a second entry returns at once.
fn emit_shutdown_destruct(emitter: &mut Emitter) {
    let routine = abi::temp_int_reg(emitter.target);
    let frame = abi::int_arg_reg_name(emitter.target, 0);
    emitter.blank();
    emitter.comment("--- runtime: shutdown_destruct ---");
    emitter.label_global("__rt_shutdown_destruct");
    abi::emit_frame_prologue(emitter, 16);
    abi::emit_load_symbol_to_reg(emitter, frame, "_shutdown_destructing", 0);
    abi::emit_branch_if_zero_wide(emitter, frame, "__rt_shutdown_destruct_begin");
    abi::emit_jump(emitter, "__rt_shutdown_destruct_done");
    emitter.label("__rt_shutdown_destruct_begin");
    abi::emit_store_imm_to_symbol(emitter, "_shutdown_destructing", 0, 1);
    abi::emit_load_symbol_to_reg(emitter, frame, "_main_frame", 0);
    abi::emit_load_symbol_to_reg(emitter, routine, "_main_shutdown_order", 0);
    abi::emit_branch_if_zero_wide(emitter, routine, "__rt_shutdown_destruct_handles");
    abi::emit_call_reg(emitter, routine);
    abi::emit_jump(emitter, "__rt_shutdown_destruct_done");
    emitter.label("__rt_shutdown_destruct_handles");
    abi::emit_call_label(emitter, "__rt_shutdown_call_destructors");
    emitter.label("__rt_shutdown_destruct_done");
    abi::emit_frame_restore(emitter, 16);
    abi::emit_return(emitter);
}

/// `x0` = address of the variable slot, `x1` = 1 when the slot holds a boxed Mixed.
fn emit_release_sole_object_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: shutdown_release_sole_object ---");
    emitter.label_global("__rt_shutdown_release_sole_object");
    emitter.instruction("ldr x9, [x0]");                                        // load the variable's value
    emitter.instruction("cbz x9, __rt_shutdown_sole_ret");                      // an empty slot owns nothing
    emitter.instruction("mov x10, #-4");                                        // build the null sentinel 0x7ffffffffffffffe
    emitter.instruction("lsr x10, x10, #1");                                    // an unset or null variable holds it
    emitter.instruction("cmp x9, x10");                                         // compare the slot value
    emitter.instruction("b.eq __rt_shutdown_sole_ret");                         // a null variable owns nothing
    emitter.instruction("mov x12, x9");                                         // an unboxed slot holds the object itself
    emitter.instruction("cbz x1, __rt_shutdown_sole_object");                   // plain object slot
    emitter.instruction("ldr w10, [x9, #-12]");                                 // the box's owner count
    emitter.instruction("cmp w10, #1");                                         // a shared box is a php reference: left to the free
    emitter.instruction("b.ne __rt_shutdown_sole_ret");                         // not the only owner
    emitter.instruction("ldr x10, [x9]");                                       // the box's runtime tag
    emitter.instruction("cmp x10, #6");                                         // only an object payload qualifies
    emitter.instruction("b.ne __rt_shutdown_sole_ret");                         // scalars, strings and arrays are not destroyed here
    emitter.instruction("ldr x12, [x9, #8]");                                   // the boxed object
    emitter.label("__rt_shutdown_sole_object");
    emitter.instruction("cbz x12, __rt_shutdown_sole_ret");                     // a null payload has nothing to destroy
    emitter.instruction("mov x10, #-4");                                        // build the null sentinel 0x7ffffffffffffffe
    emitter.instruction("lsr x10, x10, #1");                                    // a null object payload holds it
    emitter.instruction("cmp x12, x10");                                        // compare the payload
    emitter.instruction("b.eq __rt_shutdown_sole_ret");                         // nothing to destroy
    emitter.instruction("ldr w10, [x12, #-12]");                                // the object's owner count
    emitter.instruction("cmp w10, #1");                                         // another owner keeps it alive past this variable
    emitter.instruction("b.ne __rt_shutdown_sole_ret");                         // shared or already being destroyed
    emitter.instruction("ldr x10, [x12, #-8]");                                 // the object's heap kind word
    emitter.instruction("and x10, x10, #0xff");                                 // keep the public kind byte
    emitter.instruction("cmp x10, #4");                                         // a heap object instance
    emitter.instruction("b.ne __rt_shutdown_sole_ret");                         // not an object block
    abi::emit_symbol_address(emitter, "x13", "_shutdown_released");
    emitter.instruction("ldr x14, [x13]");                                      // count this release so the epilogue repeats the walk
    emitter.instruction("add x14, x14, #1");                                    // one more variable released
    emitter.instruction("str x14, [x13]");                                      // keep the count
    emitter.instruction("mov x15, x9");                                         // the site publication borrows x9 and x10
    crate::codegen_support::runtime::exceptions::emit_publish_engine_site(emitter);
    emitter.instruction("mov x9, x15");                                         // the value the slot held
    emitter.instruction("str xzr, [x0]");                                       // empty the variable before its destructor can read it
    emitter.instruction("mov x0, x9");                                          // release the value the slot held
    emitter.instruction("cbz x1, __rt_shutdown_sole_decref_object");            // an object slot releases the object
    emitter.instruction("b __rt_decref_mixed");                                 // a box slot releases the box and, with it, the object
    emitter.label("__rt_shutdown_sole_decref_object");
    emitter.instruction("b __rt_decref_object");                                // run the destructor and free the object
    emitter.label("__rt_shutdown_sole_ret");
    emitter.instruction("ret");                                                 // nothing to release
}

/// `rdi` = address of the variable slot, `rsi` = 1 when the slot holds a boxed Mixed.
fn emit_release_sole_object_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: shutdown_release_sole_object ---");
    emitter.label_global("__rt_shutdown_release_sole_object");
    emitter.instruction("mov r9, QWORD PTR [rdi]");                             // load the variable's value
    emitter.instruction("test r9, r9");                                         // an empty slot owns nothing
    emitter.instruction("jz __rt_shutdown_sole_ret");                           // nothing to release
    emitter.instruction("mov r10, 0x7ffffffffffffffe");                         // the null sentinel of an unset variable
    emitter.instruction("cmp r9, r10");                                         // compare the slot value
    emitter.instruction("je __rt_shutdown_sole_ret");                           // a null variable owns nothing
    emitter.instruction("mov r8, r9");                                          // an unboxed slot holds the object itself
    emitter.instruction("test rsi, rsi");                                       // object slot?
    emitter.instruction("jz __rt_shutdown_sole_object");                        // plain object slot
    emitter.instruction("cmp DWORD PTR [r9 - 12], 1");                          // a shared box is a php reference: left to the free
    emitter.instruction("jne __rt_shutdown_sole_ret");                          // not the only owner
    emitter.instruction("cmp QWORD PTR [r9], 6");                               // only an object payload qualifies
    emitter.instruction("jne __rt_shutdown_sole_ret");                          // scalars, strings and arrays are not destroyed here
    emitter.instruction("mov r8, QWORD PTR [r9 + 8]");                          // the boxed object
    emitter.label("__rt_shutdown_sole_object");
    emitter.instruction("test r8, r8");                                         // a null payload has nothing to destroy
    emitter.instruction("jz __rt_shutdown_sole_ret");                           // nothing to release
    emitter.instruction("mov r10, 0x7ffffffffffffffe");                         // the null sentinel of a null object payload
    emitter.instruction("cmp r8, r10");                                         // compare the payload
    emitter.instruction("je __rt_shutdown_sole_ret");                           // nothing to destroy
    emitter.instruction("cmp DWORD PTR [r8 - 12], 1");                          // another owner keeps it alive past this variable
    emitter.instruction("jne __rt_shutdown_sole_ret");                          // shared or already being destroyed
    emitter.instruction("movzx r10d, BYTE PTR [r8 - 8]");                       // the public heap kind byte
    emitter.instruction("cmp r10d, 4");                                         // a heap object instance
    emitter.instruction("jne __rt_shutdown_sole_ret");                          // not an object block
    abi::emit_symbol_address(emitter, "r11", "_shutdown_released");
    emitter.instruction("add QWORD PTR [r11], 1");                              // count this release so the epilogue repeats the walk
    crate::codegen_support::runtime::exceptions::emit_publish_engine_site(emitter);
    emitter.instruction("mov QWORD PTR [rdi], 0");                              // empty the variable before its destructor can read it
    emitter.instruction("mov rax, r9");                                         // release the value the slot held
    emitter.instruction("test rsi, rsi");                                       // box or object?
    emitter.instruction("jz __rt_shutdown_sole_decref_object");                 // an object slot releases the object
    emitter.instruction("jmp __rt_decref_mixed");                               // a box slot releases the box and, with it, the object
    emitter.label("__rt_shutdown_sole_decref_object");
    emitter.instruction("jmp __rt_decref_object");                              // run the destructor and free the object
    emitter.label("__rt_shutdown_sole_ret");
    emitter.instruction("ret");                                                 // nothing to release
}

/// Frame: `[sp]` best, `+8` best/max handle, `+16` cursor, `+24` end, `+32` pending count, `+40`
/// next block, `+48` candidate, `+56` mode (0 select, 1 measure, 2 fill), `+64` handle table,
/// `+72` table bytes, `+80` table index, `+96` saved frame pointer and return address.
fn emit_call_destructors_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: shutdown_call_destructors ---");
    emitter.label_global("__rt_shutdown_call_destructors");
    emitter.instruction("sub sp, sp, #48");                                     // reserve the walker frame
    emitter.instruction("stp x29, x30, [sp, #32]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #32");                                    // establish the walker frame pointer
    emitter.label("__rt_shutdown_destructors_pass");
    emitter.instruction("str xzr, [sp, #8]");                                   // no destructor called in this pass yet
    emitter.instruction("mov x9, #1");                                          // php handles start at 1
    emitter.instruction("str x9, [sp, #0]");                                    // keep the current handle across destructor calls
    emitter.label("__rt_shutdown_destructors_step");
    emitter.instruction("ldr x9, [sp, #0]");                                    // the current handle
    abi::emit_symbol_address(emitter, "x10", "_obj_handle_next");
    emitter.instruction("ldr x10, [x10]");                                      // the cursor can grow while destructors run
    emitter.instruction("cmp x9, x10");                                         // every handle visited?
    emitter.instruction("b.hs __rt_shutdown_destructors_pass_end");             // yes: decide whether another pass is needed
    abi::emit_symbol_address(emitter, "x10", "_obj_handle_ptr");
    emitter.instruction("ldr w11, [x10, x9, lsl #2]");                          // payload offset (8-byte units) recorded for this handle
    emitter.instruction("cbz w11, __rt_shutdown_destructors_step_next");        // no object ever took this handle
    abi::emit_symbol_address(emitter, "x10", "_obj_handle_index");
    emitter.instruction("lsr x12, x11, #1");                                    // the 16-byte granule of that payload
    emitter.instruction("ldr w12, [x10, x12, lsl #2]");                         // the handle currently bound to that granule
    emitter.instruction("cmp w12, w9");                                         // still this handle's object?
    emitter.instruction("b.ne __rt_shutdown_destructors_step_next");            // released or reused: skip it
    abi::emit_symbol_address(emitter, "x10", "_heap_buf");
    emitter.instruction("add x0, x10, x11, lsl #3");                            // x0 = the block's payload pointer
    emitter.instruction("str x0, [sp, #16]");                                   // keep the object across the helper calls
    emitter.instruction("ldr w9, [x0, #-12]");                                  // its owner count word
    emitter.instruction("cbz w9, __rt_shutdown_destructors_step_next");         // freed
    emitter.instruction("tbnz w9, #31, __rt_shutdown_destructors_step_next");   // being destroyed
    emitter.instruction("ldr x10, [x0, #-8]");                                  // the kind word
    emitter.instruction("and x11, x10, #0xff");                                 // the public kind byte
    emitter.instruction("cmp x11, #4");                                         // still an object instance
    emitter.instruction("b.ne __rt_shutdown_destructors_step_next");            // reused as something else
    emitter.instruction("tbnz x10, #14, __rt_shutdown_destructors_step_next");  // its destructor already ran
    emitter.instruction("bl __rt_shutdown_has_destructor");                     // does its class declare __destruct?
    emitter.instruction("cbz x0, __rt_shutdown_destructors_step_next");         // nothing to run
    emitter.instruction("mov x9, #1");                                          // a destructor runs in this pass
    emitter.instruction("str x9, [sp, #8]");                                    // objects it creates may still be pending: repeat the pass
    crate::codegen_support::runtime::exceptions::emit_publish_engine_site(emitter);
    emitter.instruction("ldr x0, [sp, #16]");                                   // the object
    emitter.instruction("bl __rt_call_object_destructor");                      // run __destruct and mark it called
    emitter.instruction("ldr x0, [sp, #16]");                                   // the object, still alive
    emitter.instruction("ldr w9, [x0, #-12]");                                  // its owner count word
    emitter.instruction("and w9, w9, #0x7fffffff");                             // clear the free-path guard the entry set
    emitter.instruction("str w9, [x0, #-12]");                                  // the object keeps its real owner count
    abi::emit_load_symbol_to_reg(emitter, "x9", "_exc_value", 0);
    emitter.instruction("cbnz x9, __rt_shutdown_destructors_done");             // a destructor threw: the caller propagates it
    emitter.label("__rt_shutdown_destructors_step_next");
    emitter.instruction("ldr x9, [sp, #0]");                                    // the current handle
    emitter.instruction("add x9, x9, #1");                                      // next handle
    emitter.instruction("str x9, [sp, #0]");                                    // keep it
    emitter.instruction("b __rt_shutdown_destructors_step");                    // visit it
    emitter.label("__rt_shutdown_destructors_pass_end");
    emitter.instruction("ldr x9, [sp, #8]");                                    // did this pass run a destructor?
    emitter.instruction("cbnz x9, __rt_shutdown_destructors_pass");             // yes: objects created meanwhile may be pending
    emitter.label("__rt_shutdown_destructors_done");
    emitter.instruction("ldp x29, x30, [sp, #32]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #48");                                     // release the walker frame
    emitter.instruction("ret");                                                 // return to the epilogue

    emitter.blank();
    emitter.comment("--- runtime: shutdown_has_destructor ---");
    emitter.label_global("__rt_shutdown_has_destructor");
    emitter.instruction("ldr x11, [x0]");                                       // the runtime class id of the object payload
    abi::emit_load_symbol_to_reg(emitter, "x10", "_class_destruct_count", 0);
    emitter.instruction("cmp x11, x10");                                        // inside the destructor table?
    emitter.instruction("b.hs __rt_shutdown_no_destructor");                    // dynamic or unknown class
    abi::emit_symbol_address(emitter, "x10", "_class_destruct_ptrs");
    emitter.instruction("ldr x0, [x10, x11, lsl #3]");                          // the class destructor, or 0
    emitter.instruction("ret");                                                 // non-zero when a destructor exists
    emitter.label("__rt_shutdown_no_destructor");
    emitter.instruction("mov x0, #0");                                          // no destructor
    emitter.instruction("ret");                                                 // return
}

/// Frame: `[rbp-8]` best, `-16` best/max handle, `-24` cursor, `-32` end, `-40` next block,
/// `-48` pending count, `-56` candidate, `-64` mode (0 select, 1 measure, 2 fill), `-72` handle
/// table, `-80` table bytes, `-88` table index.
fn emit_call_destructors_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: shutdown_call_destructors ---");
    emitter.label_global("__rt_shutdown_call_destructors");
    emitter.instruction("push rbp");                                            // save the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the walker frame
    emitter.instruction("sub rsp, 32");                                         // reserve the walker slots, keeping 16-byte alignment
    emitter.label("__rt_shutdown_destructors_pass");
    emitter.instruction("mov QWORD PTR [rbp - 16], 0");                         // no destructor called in this pass yet
    emitter.instruction("mov QWORD PTR [rbp - 8], 1");                          // php handles start at 1
    emitter.label("__rt_shutdown_destructors_step");
    emitter.instruction("mov r8, QWORD PTR [rbp - 8]");                         // the current handle
    abi::emit_symbol_address(emitter, "r10", "_obj_handle_next");
    emitter.instruction("mov r9, QWORD PTR [r10]");                             // the cursor can grow while destructors run
    emitter.instruction("cmp r8, r9");                                          // every handle visited?
    emitter.instruction("jae __rt_shutdown_destructors_pass_end");              // yes: decide whether another pass is needed
    abi::emit_symbol_address(emitter, "r10", "_obj_handle_ptr");
    emitter.instruction("mov r11d, DWORD PTR [r10 + r8 * 4]");                  // payload offset (8-byte units) recorded for this handle
    emitter.instruction("test r11d, r11d");                                     // did an object ever take this handle?
    emitter.instruction("jz __rt_shutdown_destructors_step_next");              // no
    abi::emit_symbol_address(emitter, "r10", "_obj_handle_index");
    emitter.instruction("mov r9, r11");                                         // copy the offset to derive its granule
    emitter.instruction("shr r9, 1");                                           // the 16-byte granule of that payload
    emitter.instruction("mov r9d, DWORD PTR [r10 + r9 * 4]");                   // the handle currently bound to that granule
    emitter.instruction("cmp r9d, r8d");                                        // still this handle's object?
    emitter.instruction("jne __rt_shutdown_destructors_step_next");             // released or reused: skip it
    abi::emit_symbol_address(emitter, "r10", "_heap_buf");
    emitter.instruction("shl r11, 3");                                          // 8-byte units to a byte offset
    emitter.instruction("add r11, r10");                                        // r11 = the block's payload pointer
    emitter.instruction("mov QWORD PTR [rbp - 24], r11");                       // keep the object across the helper calls
    emitter.instruction("mov eax, DWORD PTR [r11 - 12]");                       // its owner count word
    emitter.instruction("test eax, eax");                                       // freed?
    emitter.instruction("jz __rt_shutdown_destructors_step_next");              // skip it
    emitter.instruction("test eax, 0x80000000");                                // being destroyed?
    emitter.instruction("jnz __rt_shutdown_destructors_step_next");             // skip it
    emitter.instruction("mov rax, QWORD PTR [r11 - 8]");                        // the kind word
    emitter.instruction("movzx edx, al");                                       // the public kind byte
    emitter.instruction("cmp edx, 4");                                          // still an object instance
    emitter.instruction("jne __rt_shutdown_destructors_step_next");             // reused as something else
    emitter.instruction("test rax, 0x4000");                                    // its destructor already ran?
    emitter.instruction("jnz __rt_shutdown_destructors_step_next");             // skip it
    emitter.instruction("mov rdi, r11");                                        // the object payload
    emitter.instruction("call __rt_shutdown_has_destructor");                   // does its class declare __destruct?
    emitter.instruction("test rax, rax");                                       // a destructor exists?
    emitter.instruction("jz __rt_shutdown_destructors_step_next");              // nothing to run
    emitter.instruction("mov QWORD PTR [rbp - 16], 1");                         // objects the destructor creates may still be pending: repeat the pass
    crate::codegen_support::runtime::exceptions::emit_publish_engine_site(emitter);
    emitter.instruction("mov rdi, QWORD PTR [rbp - 24]");                       // the object
    emitter.instruction("call __rt_call_object_destructor");                    // run __destruct and mark it called
    emitter.instruction("mov rdi, QWORD PTR [rbp - 24]");                       // the object, still alive
    emitter.instruction("and DWORD PTR [rdi - 12], 0x7fffffff");                // clear the free-path guard the entry set
    abi::emit_load_symbol_to_reg(emitter, "rax", "_exc_value", 0);
    emitter.instruction("test rax, rax");                                       // did a destructor throw?
    emitter.instruction("jnz __rt_shutdown_destructors_done");                  // the caller propagates it
    emitter.label("__rt_shutdown_destructors_step_next");
    emitter.instruction("add QWORD PTR [rbp - 8], 1");                          // next handle
    emitter.instruction("jmp __rt_shutdown_destructors_step");                  // visit it
    emitter.label("__rt_shutdown_destructors_pass_end");
    emitter.instruction("cmp QWORD PTR [rbp - 16], 0");                         // did this pass run a destructor?
    emitter.instruction("jne __rt_shutdown_destructors_pass");                  // yes: objects created meanwhile may be pending
    emitter.label("__rt_shutdown_destructors_done");
    emitter.instruction("leave");                                               // release the walker frame
    emitter.instruction("ret");                                                 // return to the epilogue

    emitter.blank();
    emitter.comment("--- runtime: shutdown_has_destructor ---");
    emitter.label_global("__rt_shutdown_has_destructor");
    emitter.instruction("mov rax, QWORD PTR [rdi]");                            // the runtime class id of the object payload (rdi), result in rax
    abi::emit_cmp_reg_to_symbol(emitter, "rax", "_class_destruct_count");
    emitter.instruction("jae __rt_shutdown_no_destructor");                     // dynamic or unknown class
    abi::emit_symbol_address(emitter, "r10", "_class_destruct_ptrs");
    emitter.instruction("mov rax, QWORD PTR [r10 + rax * 8]");                  // the class destructor, or 0
    emitter.instruction("ret");                                                 // non-zero when a destructor exists
    emitter.label("__rt_shutdown_no_destructor");
    emitter.instruction("xor eax, eax");                                        // no destructor
    emitter.instruction("ret");                                                 // return
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// Every target tests and sets the once flag before it picks the script's routine or the walk
    /// by handle, so a destructor that exits cannot start the destruction again.
    #[test]
    fn shutdown_destruct_starts_once_on_every_target() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let mut emitter = Emitter::new(Target::parse(name).unwrap());
            emit_shutdown_destruct(&mut emitter);
            let asm = emitter.output();
            let flag = asm.find("_shutdown_destructing").expect("reads the once flag");
            let begin = asm.find("__rt_shutdown_destruct_begin:").expect("first entry");
            let routine = asm.find("_main_shutdown_order").expect("reads the script's routine");
            assert!(flag < begin && begin < routine, "{name}\n{asm}");
            assert!(asm[begin..routine].contains("_shutdown_destructing"), "{name}: sets the flag");
            assert!(asm.contains("__rt_shutdown_call_destructors"), "{name}: walks the handles");
        }
    }
}
