//! Purpose:
//! Emits `__rt_constants_fill`, the runtime loop that inserts a static table of scalar constants
//! into a string-keyed Mixed hash, so `get_defined_constants()` carries one data row per
//! constant instead of ~14 instructions per constant (3 630 constants, ~50 000 assembly lines).
//!
//! Called from:
//! - `crate::codegen::lower_inst::core_builtins::constants::emit_constant_hash`.
//!
//! Key details:
//! - Input: x0/rdi = hash pointer, x1/rsi = first row, x2/rdx = row count.
//! - A row is five 64-bit words: name pointer, name length, runtime value tag, payload low word,
//!   payload high word (the string length, otherwise zero). Each row is boxed with
//!   `__rt_mixed_from_value` (which persists a string payload) and inserted with
//!   `__rt_hash_set` as an owned Mixed cell (tag 7), exactly the sequence the unrolled
//!   per-constant code emitted.
//! - Output: x0/rax = the (possibly regrown) hash. Every value that must survive a nested call
//!   is kept in a frame slot.

use crate::codegen::{emit::Emitter, platform::Arch};

/// Emits the target-specific `__rt_constants_fill` helper.
pub fn emit_rt_constants_fill(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => emit_aarch64(emitter),
        Arch::X86_64 => emit_x86_64(emitter),
    }
}

/// Emits the AArch64 implementation. Frame slots (sp-relative): #16 hash, #24 cursor, #32 remaining.
fn emit_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: constants_fill ---");
    emitter.label_global("__rt_constants_fill");
    emitter.instruction("stp x29, x30, [sp, #-48]!");                           // save frame pointer/return address, reserve three spill slots
    emitter.instruction("mov x29, sp");                                         // establish the new frame pointer
    emitter.instruction("str x0, [sp, #16]");                                   // hash = the destination hash
    emitter.instruction("str x1, [sp, #24]");                                   // cursor = the first row
    emitter.instruction("str x2, [sp, #32]");                                   // remaining = the row count
    emitter.instruction("b __rt_constants_fill_check");                         // enter the loop at the remaining-count test

    emitter.label("__rt_constants_fill_top");
    emitter.instruction("ldr x9, [sp, #24]");                                   // reload the cursor
    emitter.instruction("ldr x0, [x9, #16]");                                   // runtime value tag of this row
    emitter.instruction("ldr x1, [x9, #24]");                                   // payload low word
    emitter.instruction("ldr x2, [x9, #32]");                                   // payload high word
    emitter.instruction("bl __rt_mixed_from_value");                            // x0 = owned Mixed cell for the constant
    emitter.instruction("mov x3, x0");                                          // value_lo = the boxed cell
    emitter.instruction("mov x4, xzr");                                         // boxed Mixed cells have no high payload word
    emitter.instruction("mov x5, #7");                                          // value_tag = Mixed
    emitter.instruction("ldr x9, [sp, #24]");                                   // reload the cursor
    emitter.instruction("ldr x1, [x9]");                                        // constant name pointer
    emitter.instruction("ldr x2, [x9, #8]");                                    // constant name length
    emitter.instruction("ldr x0, [sp, #16]");                                   // the current hash
    emitter.instruction("bl __rt_hash_set");                                    // x0 = the (possibly regrown) hash
    emitter.instruction("str x0, [sp, #16]");                                   // save the updated hash
    emitter.instruction("ldr x9, [sp, #24]");                                   // reload the cursor
    emitter.instruction("add x9, x9, #40");                                     // advance to the next five-word row
    emitter.instruction("str x9, [sp, #24]");                                   // save the advanced cursor
    emitter.instruction("ldr x2, [sp, #32]");                                   // reload remaining
    emitter.instruction("sub x2, x2, #1");                                      // one row fewer to insert
    emitter.instruction("str x2, [sp, #32]");                                   // save remaining

    emitter.label("__rt_constants_fill_check");
    emitter.instruction("ldr x2, [sp, #32]");                                   // reload remaining
    emitter.instruction("cbnz x2, __rt_constants_fill_top");                    // insert the next row while rows remain
    emitter.instruction("ldr x0, [sp, #16]");                                   // the filled hash is the return value
    emitter.instruction("ldp x29, x30, [sp], #48");                             // restore frame pointer and return address
    emitter.instruction("ret");                                                 // return the hash in x0
}

/// Emits the x86_64 implementation. Frame slots (rbp-relative): -8 hash, -16 cursor, -24 remaining.
fn emit_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: constants_fill ---");
    emitter.label_global("__rt_constants_fill");
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish the new frame pointer
    emitter.instruction("sub rsp, 32");                                         // reserve three spill slots (16-byte aligned)
    emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                        // hash = the destination hash
    emitter.instruction("mov QWORD PTR [rbp - 16], rsi");                       // cursor = the first row
    emitter.instruction("mov QWORD PTR [rbp - 24], rdx");                       // remaining = the row count
    emitter.instruction("jmp __rt_constants_fill_check");                       // enter the loop at the remaining-count test

    emitter.label("__rt_constants_fill_top");
    emitter.instruction("mov r10, QWORD PTR [rbp - 16]");                       // reload the cursor
    emitter.instruction("mov rax, QWORD PTR [r10 + 16]");                       // runtime value tag of this row
    emitter.instruction("mov rdi, QWORD PTR [r10 + 24]");                       // payload low word
    emitter.instruction("mov rsi, QWORD PTR [r10 + 32]");                       // payload high word
    emitter.instruction("call __rt_mixed_from_value");                          // rax = owned Mixed cell for the constant
    emitter.instruction("mov rcx, rax");                                        // value_lo = the boxed cell
    emitter.instruction("xor r8, r8");                                          // boxed Mixed cells have no high payload word
    emitter.instruction("mov r9, 7");                                           // value_tag = Mixed
    emitter.instruction("mov r10, QWORD PTR [rbp - 16]");                       // reload the cursor
    emitter.instruction("mov rsi, QWORD PTR [r10]");                            // constant name pointer
    emitter.instruction("mov rdx, QWORD PTR [r10 + 8]");                        // constant name length
    emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                        // the current hash
    emitter.instruction("call __rt_hash_set");                                  // rax = the (possibly regrown) hash
    emitter.instruction("mov QWORD PTR [rbp - 8], rax");                        // save the updated hash
    emitter.instruction("add QWORD PTR [rbp - 16], 40");                        // advance to the next five-word row
    emitter.instruction("dec QWORD PTR [rbp - 24]");                            // one row fewer to insert

    emitter.label("__rt_constants_fill_check");
    emitter.instruction("cmp QWORD PTR [rbp - 24], 0");                         // any rows left to insert?
    emitter.instruction("jne __rt_constants_fill_top");                         // insert the next row while rows remain
    emitter.instruction("mov rax, QWORD PTR [rbp - 8]");                        // the filled hash is the return value
    emitter.instruction("add rsp, 32");                                         // drop the spill slots
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.instruction("ret");                                                 // return the hash in rax
}
