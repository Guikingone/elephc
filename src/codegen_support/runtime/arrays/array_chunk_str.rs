//! Purpose:
//! Emits the `__rt_array_chunk_str` runtime helper assembly: `array_chunk()` over an indexed
//! string array, whose slots are 16-byte (pointer, length) pairs rather than one payload word.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via `crate::codegen_support::runtime::arrays`.
//!
//! Key details:
//! - Every element is appended to its chunk through `__rt_array_push_str`, which persists the
//!   string, so a chunk owns its bytes independently of the source array.
//! - The helper is shared with the scalar one in everything but the slot stride and the append
//!   routine; each chunk inherits the source `value_type` like `__rt_array_chunk` does.
//! - A chunk's capacity is the smaller of the requested size and the elements still unchunked,
//!   so a huge `$length` does not reserve a huge chunk for a short source.

use crate::codegen_support::arrays::emit_array_value_type_inherit;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// array_chunk_str: split an indexed string array into renumbered string chunks.
/// Input:  x0 = source array pointer, x1 = chunk size (must be >= 1)
/// Output: x0 = outer array whose elements are inner string-array pointers
pub fn emit_array_chunk_str(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_array_chunk_str_linux_x86_64(emitter);
        return;
    }

    emitter.blank();
    emitter.comment("--- runtime: array_chunk_str ---");
    emitter.label_global("__rt_array_chunk_str");

    // Stack layout: [0] source, [8] chunk size, [16] outer, [24] source index i,
    // [32] current inner chunk, [40] index inside the chunk, [48] x29, [56] x30
    emitter.instruction("sub sp, sp, #64");                                     // allocate the chunking stack frame
    emitter.instruction("stp x29, x30, [sp, #48]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #48");                                    // set up the new frame pointer
    emitter.instruction("str x0, [sp, #0]");                                    // save the source array pointer
    emitter.instruction("str x1, [sp, #8]");                                    // save the requested chunk size
    emitter.instruction("ldr x2, [x0]");                                        // load the source logical length
    emitter.instruction("sub x3, x1, #1");                                      // chunk_size - 1 biases the numerator
    emitter.instruction("add x2, x2, x3");                                      // length + chunk_size - 1
    emitter.instruction("udiv x2, x2, x1");                                     // number of chunks = ceil(length / chunk_size)
    emitter.instruction("mov x0, x2");                                          // outer capacity = number of chunks
    emitter.instruction("mov x1, #8");                                          // outer slots hold chunk pointers
    emitter.instruction("bl __rt_array_new");                                   // allocate the outer array
    emitter.instruction("str x0, [sp, #16]");                                   // save the outer array pointer
    emitter.instruction("str xzr, [sp, #24]");                                  // source index i = 0

    emitter.label("__rt_array_chunk_str_outer");
    emitter.instruction("ldr x0, [sp, #0]");                                    // reload the source array pointer
    emitter.instruction("ldr x3, [x0]");                                        // reload the source logical length
    emitter.instruction("ldr x4, [sp, #24]");                                   // reload the source index
    emitter.instruction("cmp x4, x3");                                          // every source element consumed?
    emitter.instruction("b.ge __rt_array_chunk_str_done");                      // finish once the source is exhausted
    emitter.instruction("sub x3, x3, x4");                                      // elements still unchunked
    emitter.instruction("ldr x0, [sp, #8]");                                    // requested chunk size
    emitter.instruction("cmp x0, x3");                                          // clamp the chunk capacity to what remains
    emitter.instruction("csel x0, x0, x3, ls");                                 // capacity = min(chunk size, remaining)
    emitter.instruction("mov x1, #16");                                         // chunk slots are 16-byte string pairs
    emitter.instruction("bl __rt_array_new");                                   // allocate the chunk
    emitter.instruction("str x0, [sp, #32]");                                   // save the chunk pointer
    emit_array_value_type_inherit(emitter, "x0", "[sp, #0]");                   // the chunk holds the same element shape as its source
    emitter.instruction("str xzr, [sp, #40]");                                  // index inside the chunk j = 0

    emitter.label("__rt_array_chunk_str_inner");
    emitter.instruction("ldr x5, [sp, #40]");                                   // reload j
    emitter.instruction("ldr x6, [sp, #8]");                                    // reload the chunk size
    emitter.instruction("cmp x5, x6");                                          // chunk full?
    emitter.instruction("b.ge __rt_array_chunk_str_push");                      // append the chunk to the outer array
    emitter.instruction("ldr x0, [sp, #0]");                                    // reload the source array pointer
    emitter.instruction("ldr x3, [x0]");                                        // reload the source logical length
    emitter.instruction("ldr x4, [sp, #24]");                                   // reload i
    emitter.instruction("cmp x4, x3");                                          // source exhausted?
    emitter.instruction("b.ge __rt_array_chunk_str_push");                      // append the partial chunk
    emitter.instruction("add x7, x0, #24");                                     // source data base
    emitter.instruction("lsl x8, x4, #4");                                      // byte offset of the 16-byte slot i
    emitter.instruction("add x7, x7, x8");                                      // address of source[i]
    emitter.instruction("ldp x1, x2, [x7]");                                    // x1 = string pointer, x2 = string length
    emitter.instruction("ldr x0, [sp, #32]");                                   // chunk pointer
    emitter.instruction("bl __rt_array_push_str");                              // append a persisted copy of the string
    emitter.instruction("str x0, [sp, #32]");                                   // keep the possibly reallocated chunk
    emitter.instruction("ldr x4, [sp, #24]");                                   // reload i
    emitter.instruction("add x4, x4, #1");                                      // i += 1
    emitter.instruction("str x4, [sp, #24]");                                   // save i
    emitter.instruction("ldr x5, [sp, #40]");                                   // reload j
    emitter.instruction("add x5, x5, #1");                                      // j += 1
    emitter.instruction("str x5, [sp, #40]");                                   // save j
    emitter.instruction("b __rt_array_chunk_str_inner");                        // keep filling this chunk

    emitter.label("__rt_array_chunk_str_push");
    emitter.instruction("ldr x0, [sp, #16]");                                   // outer array pointer
    emitter.instruction("ldr x1, [sp, #32]");                                   // finished chunk pointer
    emitter.instruction("bl __rt_array_push_int");                              // append the chunk pointer to the outer array
    emitter.instruction("str x0, [sp, #16]");                                   // keep the possibly reallocated outer array
    emitter.instruction("b __rt_array_chunk_str_outer");                        // start the next chunk

    emitter.label("__rt_array_chunk_str_done");
    emitter.instruction("ldr x0, [sp, #16]");                                   // return the outer array
    emitter.instruction("ldp x29, x30, [sp, #48]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #64");                                     // release the stack frame
    emitter.instruction("ret");                                                 // return x0 = outer array
}

/// Emits `__rt_array_chunk_str` for the x86_64 Linux target.
///
/// Input: `rdi` = source array pointer, `rsi` = chunk size. Output: `rax` = outer array.
/// Spill slots: `[rbp-8]` source, `[rbp-16]` chunk size, `[rbp-24]` outer, `[rbp-32]` source
/// index, `[rbp-40]` current chunk, `[rbp-48]` index inside the chunk.
fn emit_array_chunk_str_linux_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: array_chunk_str ---");
    emitter.label_global("__rt_array_chunk_str");

    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the frame base
    emitter.instruction("sub rsp, 48");                                         // six spill slots, a 16-byte multiple so every call stays SysV aligned
    emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                        // save the source array pointer
    emitter.instruction("mov QWORD PTR [rbp - 16], rsi");                       // save the requested chunk size
    emitter.instruction("mov rax, QWORD PTR [rdi]");                            // load the source logical length
    emitter.instruction("mov rcx, rsi");                                        // copy the chunk size
    emitter.instruction("sub rcx, 1");                                          // chunk_size - 1 biases the numerator
    emitter.instruction("add rax, rcx");                                        // length + chunk_size - 1
    emitter.instruction("xor edx, edx");                                        // clear the high dividend half
    emitter.instruction("div rsi");                                             // number of chunks = ceil(length / chunk_size)
    emitter.instruction("mov rdi, rax");                                        // outer capacity = number of chunks
    emitter.instruction("mov rsi, 8");                                          // outer slots hold chunk pointers
    emitter.instruction("call __rt_array_new");                                 // allocate the outer array
    emitter.instruction("mov QWORD PTR [rbp - 24], rax");                       // save the outer array pointer
    emitter.instruction("mov QWORD PTR [rbp - 32], 0");                         // source index i = 0
    emitter.label("__rt_array_chunk_str_outer_x86");
    emitter.instruction("mov rcx, QWORD PTR [rbp - 32]");                       // reload i
    emitter.instruction("mov r10, QWORD PTR [rbp - 8]");                        // reload the source array pointer
    emitter.instruction("mov rax, QWORD PTR [r10]");                            // reload the source logical length
    emitter.instruction("cmp rcx, rax");                                        // every source element consumed?
    emitter.instruction("jge __rt_array_chunk_str_done_x86");                   // finish once the source is exhausted
    emitter.instruction("sub rax, rcx");                                        // elements still unchunked
    emitter.instruction("mov rdi, QWORD PTR [rbp - 16]");                       // requested chunk size
    emitter.instruction("cmp rdi, rax");                                        // clamp the chunk capacity to what remains
    emitter.instruction("cmova rdi, rax");                                      // capacity = min(chunk size, remaining)
    emitter.instruction("mov rsi, 16");                                         // chunk slots are 16-byte string pairs
    emitter.instruction("call __rt_array_new");                                 // allocate the chunk
    emitter.instruction("mov QWORD PTR [rbp - 40], rax");                       // save the chunk pointer
    emit_array_value_type_inherit(emitter, "rax", "QWORD PTR [rbp - 8]");       // the chunk holds the same element shape as its source
    emitter.instruction("mov QWORD PTR [rbp - 48], 0");                         // index inside the chunk j = 0
    emitter.label("__rt_array_chunk_str_inner_x86");
    emitter.instruction("mov r9, QWORD PTR [rbp - 48]");                        // reload j
    emitter.instruction("cmp r9, QWORD PTR [rbp - 16]");                        // chunk full?
    emitter.instruction("jge __rt_array_chunk_str_push_x86");                   // append the chunk to the outer array
    emitter.instruction("mov r10, QWORD PTR [rbp - 8]");                        // reload the source array pointer
    emitter.instruction("mov rcx, QWORD PTR [rbp - 32]");                       // reload i
    emitter.instruction("cmp rcx, QWORD PTR [r10]");                            // source exhausted?
    emitter.instruction("jge __rt_array_chunk_str_push_x86");                   // append the partial chunk
    emitter.instruction("shl rcx, 4");                                          // byte offset of the 16-byte slot i
    emitter.instruction("lea r11, [r10 + 24]");                                 // source data base
    emitter.instruction("mov rsi, QWORD PTR [r11 + rcx]");                      // string pointer
    emitter.instruction("mov rdx, QWORD PTR [r11 + rcx + 8]");                  // string length
    emitter.instruction("mov rdi, QWORD PTR [rbp - 40]");                       // chunk pointer
    emitter.instruction("call __rt_array_push_str");                            // append a persisted copy of the string
    emitter.instruction("mov QWORD PTR [rbp - 40], rax");                       // keep the possibly reallocated chunk
    emitter.instruction("add QWORD PTR [rbp - 32], 1");                         // i += 1
    emitter.instruction("add QWORD PTR [rbp - 48], 1");                         // j += 1
    emitter.instruction("jmp __rt_array_chunk_str_inner_x86");                  // keep filling this chunk
    emitter.label("__rt_array_chunk_str_push_x86");
    emitter.instruction("mov rdi, QWORD PTR [rbp - 24]");                       // outer array pointer
    emitter.instruction("mov rsi, QWORD PTR [rbp - 40]");                       // finished chunk pointer
    emitter.instruction("call __rt_array_push_int");                            // append the chunk pointer to the outer array
    emitter.instruction("mov QWORD PTR [rbp - 24], rax");                       // keep the possibly reallocated outer array
    emitter.instruction("jmp __rt_array_chunk_str_outer_x86");                  // start the next chunk
    emitter.label("__rt_array_chunk_str_done_x86");
    emitter.instruction("mov rax, QWORD PTR [rbp - 24]");                       // return the outer array
    emitter.instruction("add rsp, 48");                                         // release the spill slots
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return rax = outer array
}
