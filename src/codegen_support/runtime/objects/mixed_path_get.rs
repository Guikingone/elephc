//! Purpose:
//! Emits `__rt_mixed_path_get`, the quiet walk of a `$a[k1][k2]...` chain over boxed Mixed
//! arrays that boxes only the final element.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via `crate::codegen_support::runtime::arrays`.
//!
//! Key details:
//! - Intermediate containers are borrowed: no box, refcount or clone is made for them.
//! - The walk has no side effect. Anything it cannot answer silently (a missing or null element,
//!   a string, an object, a marker cell, a string key on a list) returns a null pointer, and the
//!   caller runs the ordinary step-by-step reads, which own every warning and handler.
//! - The last step is `__rt_mixed_array_get` with warnings off over a stack cell, which the
//!   refcount helpers ignore because it lies outside the managed heap.
//! - Keys are `(key_lo, key_hi)` pairs normalized as for `__rt_hash_get`, in path order.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;
use crate::codegen_support::sentinels::emit_branch_if_null_container;

/// Emits `__rt_mixed_path_get`. AArch64 takes the receiver in `x0`, the key pairs in `x1` and
/// their count in `x2`; x86_64 takes `rdi`, `rsi` and `rdx`. Returns an owned non-null Mixed
/// cell, or a null pointer when the ordinary reads must run.
pub fn emit_mixed_path_get(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => aarch64(emitter),
        Arch::X86_64 => x86_64(emitter),
    }
}

/// The AArch64 walk. Frame: `[0]` key cursor, `[8]` keys left, `[16]` container tag and
/// `[24]` container pointer (together the stack cell handed to the last read, with `[32]` as its
/// high word), `[40]` result, `[48]` saved `x29`/`x30`.
fn aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: mixed_path_get ---");
    emitter.label_global("__rt_mixed_path_get");
    emitter.instruction("sub sp, sp, #64");                                     // reserve the walk state, the stack cell and the frame
    emitter.instruction("stp x29, x30, [sp, #48]");                             // preserve the caller frame and return address
    emitter.instruction("add x29, sp, #48");                                    // establish the helper frame
    emitter.instruction("str x1, [sp, #0]");                                    // the key pair cursor
    emitter.instruction("str x2, [sp, #8]");                                    // the number of keys left
    emitter.instruction("str xzr, [sp, #32]");                                  // containers carry no high payload word
    // -- resolve a boxed cell into the walk's current tag and container --
    emitter.label("__rt_mixed_path_get_box");
    emitter.instruction("bl __rt_mixed_deref");                                 // read through reference wrappers
    emitter.instruction("cbz x0, __rt_mixed_path_get_fail");                    // a null cell is not a container
    emitter.instruction("ldr x9, [x0]");                                        // the box's tag
    emitter.instruction("sub x10, x9, #4");                                     // only indexed arrays (4) and hashes (5) are walked
    emitter.instruction("cmp x10, #1");                                         // is it one of the two?
    emitter.instruction("b.hi __rt_mixed_path_get_fail");                       // anything else takes the ordinary reads
    emitter.instruction("ldr x10, [x0, #8]");                                   // the container pointer
    emit_branch_if_null_container(emitter, "x10", "x11", "__rt_mixed_path_get_fail");
    emitter.instruction("stp x9, x10, [sp, #16]");                              // publish the current container
    // -- take the last key through the ordinary getter, any other one here --
    emitter.label("__rt_mixed_path_get_step");
    emitter.instruction("ldr x9, [sp, #8]");                                    // keys left
    emitter.instruction("cmp x9, #1");                                          // is this the last step?
    emitter.instruction("b.eq __rt_mixed_path_get_last");                       // yes: read and box it
    emitter.instruction("sub x9, x9, #1");                                      // consume one key
    emitter.instruction("str x9, [sp, #8]");                                    // publish the remaining count
    emitter.instruction("ldr x11, [sp, #0]");                                   // the key pair cursor
    emitter.instruction("ldp x1, x2, [x11], #16");                              // load this key and advance
    emitter.instruction("str x11, [sp, #0]");                                   // publish the cursor
    emitter.instruction("ldp x9, x10, [sp, #16]");                              // the current container
    emitter.instruction("cmp x9, #5");                                          // is it a hash?
    emitter.instruction("b.eq __rt_mixed_path_get_hash");                       // probe it
    emitter.instruction("cmn x2, #1");                                          // a list takes integer keys only
    emitter.instruction("b.ne __rt_mixed_path_get_fail");                       // string keys take the ordinary reads
    emitter.instruction("ldr x9, [x10]");                                       // the list length
    emitter.instruction("cmp x1, x9");                                          // unsigned: negative and past-the-end keys miss
    emitter.instruction("b.hs __rt_mixed_path_get_fail");                       // misses are diagnosed by the ordinary reads
    emitter.instruction("ldr x13, [x10, #-8]");                                 // packed indexed-array metadata
    emitter.instruction("ubfx x13, x13, #8, #7");                               // the element value type
    emitter.instruction("add x10, x10, #24");                                   // the contiguous payload
    emitter.instruction("sub x14, x13, #4");                                    // typed container slots (4 and 5) and boxed slots (7)
    emitter.instruction("cmp x14, #3");                                         // is the element type one of 4..7?
    emitter.instruction("b.hi __rt_mixed_path_get_fail");                       // scalar and string lists hold no containers
    emitter.instruction("cmp x13, #6");                                         // objects are not walked
    emitter.instruction("b.eq __rt_mixed_path_get_fail");                       // their reads may run user code
    emitter.instruction("ldr x0, [x10, x1, lsl #3]");                           // the element word
    emitter.instruction("cmp x13, #7");                                         // a boxed element?
    emitter.instruction("b.eq __rt_mixed_path_get_box");                        // resolve its box
    emitter.instruction("b __rt_mixed_path_get_container");                     // a typed container element
    emitter.label("__rt_mixed_path_get_hash");
    emitter.instruction("mov x0, x10");                                         // the hash table
    emitter.instruction("bl __rt_hash_get");                                    // x0=found, x1=value, x3=value tag
    emitter.instruction("cbz x0, __rt_mixed_path_get_fail");                    // misses are diagnosed by the ordinary reads
    emitter.instruction("mov x0, x1");                                          // the element word
    emitter.instruction("cmp x3, #7");                                          // a boxed element (or a dereferenced reference entry)?
    emitter.instruction("b.eq __rt_mixed_path_get_box");                        // resolve its box
    emitter.instruction("sub x9, x3, #4");                                      // otherwise only array payloads are walked
    emitter.instruction("cmp x9, #1");                                          // is it a list or a hash?
    emitter.instruction("b.hi __rt_mixed_path_get_fail");                       // anything else takes the ordinary reads
    // -- a typed container element: its tag follows its heap kind, as boxing it would --
    emitter.label("__rt_mixed_path_get_container");
    emit_branch_if_null_container(emitter, "x0", "x9", "__rt_mixed_path_get_fail");
    emitter.instruction("str x0, [sp, #24]");                                   // publish the container pointer
    emitter.instruction("bl __rt_heap_kind");                                   // 2 for a list, 3 for a hash
    emitter.instruction("sub x9, x0, #2");                                      // only the two array kinds are walked
    emitter.instruction("cmp x9, #1");                                          // is it one of them?
    emitter.instruction("b.hi __rt_mixed_path_get_fail");                       // unknown storage takes the ordinary reads
    emitter.instruction("add x9, x0, #2");                                      // heap kind 2/3 maps to value tag 4/5
    emitter.instruction("str x9, [sp, #16]");                                   // publish the container tag
    emitter.instruction("b __rt_mixed_path_get_step");                          // take the next key
    // -- the last step boxes its element exactly as an ordinary read does --
    emitter.label("__rt_mixed_path_get_last");
    emitter.instruction("ldr x11, [sp, #0]");                                   // the key pair cursor
    emitter.instruction("ldp x1, x2, [x11]");                                   // the last key
    emitter.instruction("add x0, sp, #16");                                     // the current container as a stack cell
    emitter.instruction("mov x3, #0");                                          // a miss stays silent
    emitter.instruction("bl __rt_mixed_array_get");                             // read and box the element
    emitter.instruction("ldr x9, [x0]");                                        // the result's tag
    emitter.instruction("cmp x9, #8");                                          // null: a miss or a null element
    emitter.instruction("b.ne __rt_mixed_path_get_done");                       // a value is the answer
    emitter.instruction("bl __rt_decref_mixed");                                // drop the null and let the ordinary reads decide
    emitter.label("__rt_mixed_path_get_fail");
    emitter.instruction("mov x0, #0");                                          // no silent answer
    emitter.label("__rt_mixed_path_get_done");
    emitter.instruction("ldp x29, x30, [sp, #48]");                             // restore the caller frame and return address
    emitter.instruction("add sp, sp, #64");                                     // release the helper frame
    emitter.instruction("ret");                                                 // return the owned value or null
}

/// The x86_64 walk. Slots below `rbp`: `-8` key cursor, `-16` keys left, the stack cell at
/// `-40` (tag), `-32` (pointer), `-24` (high word).
fn x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: mixed_path_get ---");
    emitter.label_global("__rt_mixed_path_get");
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the helper frame
    emitter.instruction("sub rsp, 48");                                         // reserve the walk state and the stack cell, keeping calls aligned
    emitter.instruction("mov QWORD PTR [rbp - 8], rsi");                        // the key pair cursor
    emitter.instruction("mov QWORD PTR [rbp - 16], rdx");                       // the number of keys left
    emitter.instruction("mov QWORD PTR [rbp - 24], 0");                         // containers carry no high payload word
    emitter.instruction("mov rax, rdi");                                        // mixed_deref takes its cell in rax
    // -- resolve a boxed cell into the walk's current tag and container --
    emitter.label("__rt_mixed_path_get_box");
    emitter.instruction("call __rt_mixed_deref");                               // read through reference wrappers
    emitter.instruction("test rax, rax");                                       // a null cell is not a container
    emitter.instruction("je __rt_mixed_path_get_fail");                         // take the ordinary reads
    emitter.instruction("mov r10, QWORD PTR [rax]");                            // the box's tag
    emitter.instruction("lea r11, [r10 - 4]");                                  // only indexed arrays (4) and hashes (5) are walked
    emitter.instruction("cmp r11, 1");                                          // is it one of the two?
    emitter.instruction("ja __rt_mixed_path_get_fail");                         // anything else takes the ordinary reads
    emitter.instruction("mov rax, QWORD PTR [rax + 8]");                        // the container pointer
    emit_branch_if_null_container(emitter, "rax", "r11", "__rt_mixed_path_get_fail");
    emitter.instruction("mov QWORD PTR [rbp - 40], r10");                       // publish the current tag
    emitter.instruction("mov QWORD PTR [rbp - 32], rax");                       // publish the current container
    // -- take the last key through the ordinary getter, any other one here --
    emitter.label("__rt_mixed_path_get_step");
    emitter.instruction("cmp QWORD PTR [rbp - 16], 1");                         // is this the last step?
    emitter.instruction("je __rt_mixed_path_get_last");                         // yes: read and box it
    emitter.instruction("sub QWORD PTR [rbp - 16], 1");                         // consume one key
    emitter.instruction("mov r11, QWORD PTR [rbp - 8]");                        // the key pair cursor
    emitter.instruction("mov rsi, QWORD PTR [r11]");                            // this key's low word
    emitter.instruction("mov rdx, QWORD PTR [r11 + 8]");                        // this key's high word
    emitter.instruction("add QWORD PTR [rbp - 8], 16");                         // advance the cursor
    emitter.instruction("mov r10, QWORD PTR [rbp - 32]");                       // the current container
    emitter.instruction("cmp QWORD PTR [rbp - 40], 5");                         // is it a hash?
    emitter.instruction("je __rt_mixed_path_get_hash");                         // probe it
    emitter.instruction("cmp rdx, -1");                                         // a list takes integer keys only
    emitter.instruction("jne __rt_mixed_path_get_fail");                        // string keys take the ordinary reads
    emitter.instruction("cmp rsi, QWORD PTR [r10]");                            // unsigned: negative and past-the-end keys miss
    emitter.instruction("jae __rt_mixed_path_get_fail");                        // misses are diagnosed by the ordinary reads
    emitter.instruction("mov r11, QWORD PTR [r10 - 8]");                        // packed indexed-array metadata
    emitter.instruction("shr r11, 8");                                          // move the element value type down
    emitter.instruction("and r11, 0x7f");                                       // isolate it
    emitter.instruction("lea rax, [r11 - 4]");                                  // typed container slots (4 and 5) and boxed slots (7)
    emitter.instruction("cmp rax, 3");                                          // is the element type one of 4..7?
    emitter.instruction("ja __rt_mixed_path_get_fail");                         // scalar and string lists hold no containers
    emitter.instruction("cmp r11, 6");                                          // objects are not walked
    emitter.instruction("je __rt_mixed_path_get_fail");                         // their reads may run user code
    emitter.instruction("mov rax, QWORD PTR [r10 + 24 + rsi * 8]");             // the element word
    emitter.instruction("cmp r11, 7");                                          // a boxed element?
    emitter.instruction("je __rt_mixed_path_get_box");                          // resolve its box
    emitter.instruction("jmp __rt_mixed_path_get_container");                   // a typed container element
    emitter.label("__rt_mixed_path_get_hash");
    emitter.instruction("mov rdi, r10");                                        // the hash table
    emitter.instruction("call __rt_hash_get");                                  // rax=found, rdi=value, rcx=value tag
    emitter.instruction("test rax, rax");                                       // misses are diagnosed by the ordinary reads
    emitter.instruction("je __rt_mixed_path_get_fail");                         // take them
    emitter.instruction("mov rax, rdi");                                        // the element word
    emitter.instruction("cmp rcx, 7");                                          // a boxed element (or a dereferenced reference entry)?
    emitter.instruction("je __rt_mixed_path_get_box");                          // resolve its box
    emitter.instruction("sub rcx, 4");                                          // otherwise only array payloads are walked
    emitter.instruction("cmp rcx, 1");                                          // is it a list or a hash?
    emitter.instruction("ja __rt_mixed_path_get_fail");                         // anything else takes the ordinary reads
    // -- a typed container element: its tag follows its heap kind, as boxing it would --
    emitter.label("__rt_mixed_path_get_container");
    emit_branch_if_null_container(emitter, "rax", "r11", "__rt_mixed_path_get_fail");
    emitter.instruction("mov QWORD PTR [rbp - 32], rax");                       // publish the container pointer
    emitter.instruction("call __rt_heap_kind");                                 // 2 for a list, 3 for a hash
    emitter.instruction("lea r11, [rax - 2]");                                  // only the two array kinds are walked
    emitter.instruction("cmp r11, 1");                                          // is it one of them?
    emitter.instruction("ja __rt_mixed_path_get_fail");                         // unknown storage takes the ordinary reads
    emitter.instruction("add rax, 2");                                          // heap kind 2/3 maps to value tag 4/5
    emitter.instruction("mov QWORD PTR [rbp - 40], rax");                       // publish the container tag
    emitter.instruction("jmp __rt_mixed_path_get_step");                        // take the next key
    // -- the last step boxes its element exactly as an ordinary read does --
    emitter.label("__rt_mixed_path_get_last");
    emitter.instruction("mov r11, QWORD PTR [rbp - 8]");                        // the key pair cursor
    emitter.instruction("mov rsi, QWORD PTR [r11]");                            // the last key's low word
    emitter.instruction("mov rdx, QWORD PTR [r11 + 8]");                        // the last key's high word
    emitter.instruction("lea rdi, [rbp - 40]");                                 // the current container as a stack cell
    emitter.instruction("xor ecx, ecx");                                        // a miss stays silent
    emitter.instruction("call __rt_mixed_array_get");                           // read and box the element
    emitter.instruction("cmp QWORD PTR [rax], 8");                              // null: a miss or a null element
    emitter.instruction("jne __rt_mixed_path_get_done");                        // a value is the answer
    emitter.instruction("call __rt_decref_mixed");                              // drop the null and let the ordinary reads decide
    emitter.label("__rt_mixed_path_get_fail");
    emitter.instruction("xor eax, eax");                                        // no silent answer
    emitter.label("__rt_mixed_path_get_done");
    emitter.instruction("mov rsp, rbp");                                        // release the frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return the owned value or null
}
