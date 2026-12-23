//! Purpose:
//! Emits the resource-aware `__rt_mixed_clone` helper used by ordinary PHP
//! reads of boxed Mixed values, and `__rt_mixed_take`, its move form.
//!
//! Called from:
//! - EIR `MixedClone` lowering and boxed array/hash read helpers.
//!
//! Key details:
//! - Ordinary values receive a detached Mixed cell through unbox/rebox.
//! - Resources retain and return the existing cell so all aliases share one
//!   resource lifetime and the destructor runs only after the final owner drops.
//! - `__rt_mixed_take` is clone-then-release: a uniquely owned heap box that is neither a
//!   wrapper (tag 7) nor a reference marker (12, 13) is returned as is; cells outside the
//!   managed heap are never moved or released.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Emits `__rt_mixed_clone`, returning one owned PHP value read from a borrowed
/// Mixed cell in `x0`/`rax`.
pub fn emit_mixed_clone(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_mixed_clone_linux_x86_64(emitter);
        emit_mixed_take_linux_x86_64(emitter);
        return;
    }

    emitter.blank();
    emitter.comment("--- runtime: mixed_clone ---");
    emitter.label_global("__rt_mixed_clone");
    emitter.instruction("sub sp, sp, #32");                                     // reserve the source cell and saved frame registers
    emitter.instruction("stp x29, x30, [sp, #16]");                             // preserve the caller frame and return address
    emitter.instruction("add x29, sp, #16");                                    // establish a stable helper frame
    emitter.instruction("bl __rt_mixed_deref");                                 // detach reference wrappers before selecting the resource owner
    emitter.instruction("str x0, [sp]");                                        // preserve the borrowed source cell across unboxing
    emitter.instruction("cbz x0, __rt_mixed_clone_unbox");                      // a null cell unboxes to null
    emitter.instruction("ldr x9, [x0]");                                        // the cell's tag
    emitter.instruction("sub x10, x9, #15");                                    // a buffer handle (15) or packed record reference (16) copies verbatim
    emitter.instruction("cmp x10, #1");                                         // unbox refuses both as PHP values
    emitter.instruction("b.hi __rt_mixed_clone_unbox");                         // every other tag unboxes normally
    emitter.instruction("ldr x1, [x0, #8]");                                    // the handle or record address
    emitter.instruction("ldr x2, [x0, #16]");                                   // its element shape or layout
    emitter.instruction("mov x0, x9");                                          // keep the tag
    emitter.instruction("b __rt_mixed_clone_value");                            // box an independent copy
    emitter.label("__rt_mixed_clone_unbox");
    emitter.instruction("bl __rt_mixed_unbox");                                 // expose the concrete tag and payload for value cloning
    emitter.instruction("cmp x0, #9");                                          // does the value carry PHP resource identity?
    emitter.instruction("b.ne __rt_mixed_clone_value");                         // non-resources receive an independent zval cell
    emitter.instruction("ldr x0, [sp]");                                        // reload the shared resource cell
    emitter.instruction("bl __rt_incref");                                      // give the caller its own reference to the resource cell
    emitter.instruction("ldr x0, [sp]");                                        // return the retained resource cell itself
    emitter.instruction("b __rt_mixed_clone_done");                             // skip detached value boxing for resources
    emitter.label("__rt_mixed_clone_value");
    emitter.instruction("bl __rt_mixed_from_value");                            // detach the ordinary value into a fresh owned cell
    emitter.label("__rt_mixed_clone_done");
    emitter.instruction("ldp x29, x30, [sp, #16]");                             // restore the caller frame and return address
    emitter.instruction("add sp, sp, #32");                                     // release the helper frame
    emitter.instruction("ret");                                                 // return the owned Mixed value
    emit_mixed_take_aarch64(emitter);
}

/// Emits `__rt_mixed_take`: `__rt_mixed_clone` followed by the release of the source, for a
/// caller that owns one reference to it. A uniquely owned box that is not a reference wrapper is
/// returned as is, which is the same value without the allocation. A string box moves only when
/// its bytes are a uniquely owned string block: a view, concat scratch, a literal or an
/// unadopted temporary is copied, as the clone always did.
fn emit_mixed_take_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: mixed_take ---");
    emitter.label_global("__rt_mixed_take");
    emitter.instruction("cbz x0, __rt_mixed_take_plain");                       // a null pointer clones to boxed null and owes no release
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_buf");
    emitter.instruction("sub x10, x0, x9");                                     // unsigned offset; below-base values wrap above the extent
    crate::codegen_support::abi::emit_load_symbol_to_reg(emitter, "x9", "_heap_off", 0);
    emitter.instruction("cmp x10, x9");                                         // is the box outside the live heap window?
    emitter.instruction("b.hs __rt_mixed_take_plain");                          // static cells are never moved and never released
    emitter.instruction("ldr x9, [x0]");                                        // the cell's tag
    emitter.instruction("cmp x9, #7");                                          // a wrapper around another cell must be detached
    emitter.instruction("b.eq __rt_mixed_take_copy");                           // copy the wrapped value
    emitter.instruction("sub x9, x9, #12");                                     // global and local reference markers are tags 12 and 13
    emitter.instruction("cmp x9, #1");                                          // is the cell a reference marker?
    emitter.instruction("b.ls __rt_mixed_take_copy");                           // copy the referenced value
    emitter.instruction("ldr w9, [x0, #-12]");                                  // the box refcount
    emitter.instruction("cmp w9, #1");                                          // is the caller its only owner?
    emitter.instruction("b.ne __rt_mixed_take_copy");                           // another holder keeps the box: copy
    emitter.instruction("ldr x9, [x0]");                                        // the cell's tag
    emitter.instruction("cmp x9, #1");                                          // only a string payload is copied by a clone
    emitter.instruction("b.ne __rt_mixed_take_move");                           // every other payload is shared either way
    emitter.instruction("ldr x11, [x0, #8]");                                   // the string bytes
    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_heap_buf");
    emitter.instruction("sub x10, x11, x9");                                    // unsigned offset; below-base values wrap above the extent
    crate::codegen_support::abi::emit_load_symbol_to_reg(emitter, "x9", "_heap_off", 0);
    emitter.instruction("cmp x10, x9");                                         // literals and concat scratch live outside the heap
    emitter.instruction("b.hs __rt_mixed_take_copy");                           // copy bytes the box does not own
    emitter.instruction("ldr x9, [x11, #-8]");                                  // the block's kind word
    emitter.instruction("cmp x9, #1");                                          // only a persisted string, not a temporary or an interior view
    emitter.instruction("b.ne __rt_mixed_take_copy");                           // copy anything else
    emitter.instruction("ldr w9, [x11, #-12]");                                 // the string block's refcount
    emitter.instruction("cmp w9, #1");                                          // does this box alone hold it?
    emitter.instruction("b.ne __rt_mixed_take_copy");                           // a shared block is copied
    emitter.label("__rt_mixed_take_move");
    emitter.instruction("ret");                                                 // move the caller's reference to the destination
    emitter.label("__rt_mixed_take_copy");
    emitter.instruction("sub sp, sp, #32");                                     // reserve the source, the copy and the frame
    emitter.instruction("stp x29, x30, [sp, #16]");                             // preserve the caller frame and return address
    emitter.instruction("add x29, sp, #16");                                    // establish the helper frame
    emitter.instruction("str x0, [sp]");                                        // keep the source across the copy
    emitter.instruction("bl __rt_mixed_clone");                                 // detach an independent value
    emitter.instruction("str x0, [sp, #8]");                                    // keep the copy across the release
    emitter.instruction("ldr x0, [sp]");                                        // the source the caller owned
    emitter.instruction("bl __rt_decref_mixed");                                // drop the caller's reference
    emitter.instruction("ldr x0, [sp, #8]");                                    // return the copy
    emitter.instruction("ldp x29, x30, [sp, #16]");                             // restore the caller frame and return address
    emitter.instruction("add sp, sp, #32");                                     // release the helper frame
    emitter.instruction("ret");                                                 // return the owned Mixed value
    emitter.label("__rt_mixed_take_plain");
    emitter.instruction("b __rt_mixed_clone");                                  // conditional branches cannot reach another symbol on Mach-O
}

/// The x86_64 form of [`emit_mixed_take_aarch64`], with the value in `rax`.
fn emit_mixed_take_linux_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: mixed_take ---");
    emitter.label_global("__rt_mixed_take");
    emitter.instruction("test rax, rax");                                       // a null pointer owes no release
    emitter.instruction("je __rt_mixed_clone");                                 // clone it to boxed null
    crate::codegen_support::abi::emit_symbol_address(emitter, "r10", "_heap_buf");
    emitter.instruction("mov r11, rax");                                        // keep the box while computing its offset
    emitter.instruction("sub r11, r10");                                        // unsigned offset; below-base values wrap huge
    emitter.instruction("cmp r11, 16");                                         // below the first managed payload?
    emitter.instruction("jb __rt_mixed_clone");                                 // static cells are never moved
    crate::codegen_support::abi::emit_symbol_address(emitter, "r10", "_heap_off");
    emitter.instruction("cmp r11, QWORD PTR [r10]");                            // beyond the live heap extent?
    emitter.instruction("jae __rt_mixed_clone");                                // foreign cells are never released
    emitter.instruction("mov r10, QWORD PTR [rax]");                            // the cell's tag
    emitter.instruction("cmp r10, 7");                                          // a wrapper around another cell must be detached
    emitter.instruction("je __rt_mixed_take_copy");                             // copy the wrapped value
    emitter.instruction("sub r10, 12");                                         // reference markers are tags 12 and 13
    emitter.instruction("cmp r10, 1");                                          // is the cell a reference marker?
    emitter.instruction("jbe __rt_mixed_take_copy");                            // copy the referenced value
    emitter.instruction("cmp DWORD PTR [rax - 12], 1");                         // is the caller the only owner?
    emitter.instruction("jne __rt_mixed_take_copy");                            // another holder keeps the box: copy
    emitter.instruction("cmp QWORD PTR [rax], 1");                              // only a string payload is copied by a clone
    emitter.instruction("jne __rt_mixed_take_move");                            // every other payload is shared either way
    emitter.instruction("mov r11, QWORD PTR [rax + 8]");                        // the string bytes
    crate::codegen_support::abi::emit_symbol_address(emitter, "r10", "_heap_buf");
    emitter.instruction("sub r11, r10");                                        // unsigned offset; below-base values wrap huge
    crate::codegen_support::abi::emit_symbol_address(emitter, "r10", "_heap_off");
    emitter.instruction("cmp r11, QWORD PTR [r10]");                            // literals and concat scratch live outside the heap
    emitter.instruction("jae __rt_mixed_take_copy");                            // copy bytes the box does not own
    emitter.instruction("mov r11, QWORD PTR [rax + 8]");                        // the string bytes again
    emitter.instruction(&format!("mov r10, 0x{:x}", crate::codegen_support::sentinels::x86_64_heap_kind_word(1))); // the persisted-string kind word
    emitter.instruction("cmp QWORD PTR [r11 - 8], r10");                        // only a persisted string, not a temporary or an interior view
    emitter.instruction("jne __rt_mixed_take_copy");                            // copy anything else
    emitter.instruction("cmp DWORD PTR [r11 - 12], 1");                         // does this box alone hold it?
    emitter.instruction("jne __rt_mixed_take_copy");                            // a shared block is copied
    emitter.label("__rt_mixed_take_move");
    emitter.instruction("ret");                                                 // move the caller's reference to the destination
    emitter.label("__rt_mixed_take_copy");
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction("sub rsp, 16");                                         // reserve the source and copy slots
    emitter.instruction("mov QWORD PTR [rbp - 8], rax");                        // keep the source across the copy
    emitter.instruction("call __rt_mixed_clone");                               // detach an independent value
    emitter.instruction("mov QWORD PTR [rbp - 16], rax");                       // keep the copy across the release
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // the source the caller owned
    emitter.instruction("call __rt_decref_mixed");                              // drop the caller's reference
    emitter.instruction("mov rax, QWORD PTR [rbp - 16]");                       // return the copy
    emitter.instruction("mov rsp, rbp");                                        // release the slots
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return the owned Mixed value
}

/// Emits the Linux x86_64 implementation of `__rt_mixed_clone` using the
/// runtime's custom Mixed register convention.
fn emit_mixed_clone_linux_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: mixed_clone ---");
    emitter.label_global("__rt_mixed_clone");
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish a stable helper frame
    emitter.instruction("sub rsp, 16");                                         // reserve one aligned source-cell spill slot
    emitter.instruction("call __rt_mixed_deref");                               // preserve the concrete resource cell independently from any reference wrapper
    emitter.instruction("mov QWORD PTR [rbp - 8], rax");                        // preserve the borrowed source cell across unboxing
    emitter.instruction("test rax, rax");                                       // a null cell unboxes to null
    emitter.instruction("je __rt_mixed_clone_unbox");
    emitter.instruction("mov r10, QWORD PTR [rax]");                            // the cell's tag
    emitter.instruction("lea r11, [r10 - 15]");                                 // a buffer handle (15) or packed record reference (16) copies verbatim
    emitter.instruction("cmp r11, 1");                                          // unbox refuses both as PHP values
    emitter.instruction("ja __rt_mixed_clone_unbox");                           // every other tag unboxes normally
    emitter.instruction("mov rdi, QWORD PTR [rax + 8]");                        // the handle or record address
    emitter.instruction("mov rdx, QWORD PTR [rax + 16]");                       // its element shape or layout
    emitter.instruction("mov rax, r10");                                        // keep the tag
    emitter.instruction("jmp __rt_mixed_clone_value");                          // box an independent copy
    emitter.label("__rt_mixed_clone_unbox");
    emitter.instruction("call __rt_mixed_unbox");                               // expose the concrete tag and payload for value cloning
    emitter.instruction("cmp rax, 9");                                          // does the value carry PHP resource identity?
    emitter.instruction("jne __rt_mixed_clone_value");                          // non-resources receive an independent zval cell
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // reload the shared resource cell
    emitter.instruction("call __rt_incref");                                    // give the caller its own reference to the resource cell
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // return the retained resource cell itself
    emitter.instruction("jmp __rt_mixed_clone_done");                           // skip detached value boxing for resources
    emitter.label("__rt_mixed_clone_value");
    emitter.instruction("mov rsi, rdx");                                        // adapt the unboxed high word to mixed_from_value's ABI
    emitter.instruction("call __rt_mixed_from_value");                          // detach the ordinary value into a fresh owned cell
    emitter.label("__rt_mixed_clone_done");
    emitter.instruction("mov rsp, rbp");                                        // release the source-cell spill slot
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return the owned Mixed value
}
