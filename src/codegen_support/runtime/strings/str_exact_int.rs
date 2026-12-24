//! Purpose:
//! Emits `__rt_str_exact_int`: the value of an integer-form numeric string that fits `int`,
//! without going through a double.
//!
//! Called from:
//! - `crate::codegen::lower_inst::objects` string-to-int coercive binding.
//!
//! Key details:
//! - PHP keeps an integer-form string as an exact int; `__rt_str_to_number` alone would round
//!   PHP_INT_MAX up to 2^63 and every integer above 2^53 to the nearest double.
//! - AArch64 input `x1`/`x2`, output `x0` flag and `x1` value; x86_64 input `rax`/`rdx`, output
//!   `rax` flag and `rdx` value. Leaf routine, no libc.

use crate::codegen_support::{emit::Emitter, platform::Arch};

/// Emits `__rt_str_exact_int` for the active target.
pub fn emit_str_exact_int(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: str_exact_int ---");
    emitter.label_global("__rt_str_exact_int");
    match emitter.target.arch {
        Arch::AArch64 => emit_aarch64(emitter),
        Arch::X86_64 => emit_x86_64(emitter),
    }
}

/// The AArch64 scan.
fn emit_aarch64(emitter: &mut Emitter) {
    emitter.instruction("mov x9, x1");                                          // byte cursor
    emitter.instruction("mov x10, x2");                                         // bytes left
    emitter.instruction("mov x13, #0");                                         // negative flag
    emitter.instruction("mov x14, #0");                                         // magnitude
    emitter.instruction("mov x15, #0");                                         // digit count
    emitter.label("__rt_sei_lead");
    emitter.instruction("cbz x10, __rt_sei_no");                                // only whitespace, or empty
    emitter.instruction("ldrb w11, [x9]");                                      // next byte
    emitter.instruction("cmp w11, #32");                                        // space
    emitter.instruction("b.eq __rt_sei_lead_next");                             // skip it
    emitter.instruction("sub w12, w11, #9");                                    // tab through carriage return
    emitter.instruction("cmp w12, #4");                                         // inside that range?
    emitter.instruction("b.hi __rt_sei_sign");                                  // first significant byte
    emitter.label("__rt_sei_lead_next");
    emitter.instruction("add x9, x9, #1");                                      // advance
    emitter.instruction("sub x10, x10, #1");                                    // one byte less
    emitter.instruction("b __rt_sei_lead");                                     // keep skipping
    emitter.label("__rt_sei_sign");
    emitter.instruction("cmp w11, #45");                                        // minus sign
    emitter.instruction("b.ne __rt_sei_plus");                                  // try plus
    emitter.instruction("mov x13, #1");                                         // remember the sign
    emitter.instruction("b __rt_sei_consume");                                  // eat it
    emitter.label("__rt_sei_plus");
    emitter.instruction("cmp w11, #43");                                        // plus sign
    emitter.instruction("b.ne __rt_sei_digits");                                // a digit must start here
    emitter.label("__rt_sei_consume");
    emitter.instruction("add x9, x9, #1");                                      // advance
    emitter.instruction("sub x10, x10, #1");                                    // one byte less
    emitter.label("__rt_sei_digits");
    emitter.instruction("cbz x10, __rt_sei_end");                               // string fully read
    emitter.instruction("ldrb w11, [x9]");                                      // next byte
    emitter.instruction("sub w12, w11, #48");                                   // digit value
    emitter.instruction("cmp w12, #9");                                         // a decimal digit?
    emitter.instruction("b.hi __rt_sei_trail");                                 // only whitespace may follow
    emitter.instruction("mov x11, #10");                                        // radix
    emitter.instruction("umulh x3, x14, x11");                                  // high half of magnitude * 10
    emitter.instruction("cbnz x3, __rt_sei_no");                                // overflows 64 bits
    emitter.instruction("mul x14, x14, x11");                                   // magnitude * 10
    emitter.instruction("adds x14, x14, x12");                                  // append the digit
    emitter.instruction("b.cs __rt_sei_no");                                    // overflows 64 bits
    emitter.instruction("add x15, x15, #1");                                    // count the digit
    emitter.instruction("add x9, x9, #1");                                      // advance
    emitter.instruction("sub x10, x10, #1");                                    // one byte less
    emitter.instruction("b __rt_sei_digits");                                   // next digit
    emitter.label("__rt_sei_trail");
    emitter.instruction("cbz x10, __rt_sei_end");                               // string fully read
    emitter.instruction("ldrb w11, [x9]");                                      // next byte
    emitter.instruction("cmp w11, #32");                                        // space
    emitter.instruction("b.eq __rt_sei_trail_next");                            // skip it
    emitter.instruction("sub w12, w11, #9");                                    // tab through carriage return
    emitter.instruction("cmp w12, #4");                                         // inside that range?
    emitter.instruction("b.hi __rt_sei_no");                                    // fraction, exponent or garbage
    emitter.label("__rt_sei_trail_next");
    emitter.instruction("add x9, x9, #1");                                      // advance
    emitter.instruction("sub x10, x10, #1");                                    // one byte less
    emitter.instruction("b __rt_sei_trail");                                    // rest of the string
    emitter.label("__rt_sei_end");
    emitter.instruction("cbz x15, __rt_sei_no");                                // no digit at all
    emitter.instruction("movz x11, #0x8000, lsl #48");                          // 2^63
    emitter.instruction("cmp x14, x11");                                        // compare the magnitude with 2^63
    emitter.instruction("b.hi __rt_sei_no");                                    // out of int range
    emitter.instruction("b.lo __rt_sei_ok");                                    // fits either sign
    emitter.instruction("cbz x13, __rt_sei_no");                                // +2^63 is out of range
    emitter.label("__rt_sei_ok");
    emitter.instruction("cmp x13, #0");                                         // negative?
    emitter.instruction("cneg x1, x14, ne");                                    // apply the sign
    emitter.instruction("mov x0, #1");                                          // exact integer
    emitter.instruction("ret");                                                 // return
    emitter.label("__rt_sei_no");
    emitter.instruction("mov x0, #0");                                          // not an in-range integer form
    emitter.instruction("ret");                                                 // return
}

/// The x86_64 scan.
fn emit_x86_64(emitter: &mut Emitter) {
    emitter.instruction("mov rsi, rax");                                        // byte cursor
    emitter.instruction("mov rcx, rdx");                                        // bytes left
    emitter.instruction("xor r8d, r8d");                                        // negative flag
    emitter.instruction("xor r9d, r9d");                                        // magnitude
    emitter.instruction("xor r10d, r10d");                                      // digit count
    emitter.label("__rt_sei_lead");
    emitter.instruction("test rcx, rcx");                                       // only whitespace, or empty
    emitter.instruction("jz __rt_sei_no");                                      // nothing numeric
    emitter.instruction("movzx eax, BYTE PTR [rsi]");                           // next byte
    emitter.instruction("cmp eax, 32");                                         // space
    emitter.instruction("je __rt_sei_lead_next");                               // skip it
    emitter.instruction("lea r11d, [rax - 9]");                                 // tab through carriage return
    emitter.instruction("cmp r11d, 4");                                         // inside that range?
    emitter.instruction("ja __rt_sei_sign");                                    // first significant byte
    emitter.label("__rt_sei_lead_next");
    emitter.instruction("inc rsi");                                             // advance
    emitter.instruction("dec rcx");                                             // one byte less
    emitter.instruction("jmp __rt_sei_lead");                                   // keep skipping
    emitter.label("__rt_sei_sign");
    emitter.instruction("cmp eax, 45");                                         // minus sign
    emitter.instruction("jne __rt_sei_plus");                                   // try plus
    emitter.instruction("mov r8d, 1");                                          // remember the sign
    emitter.instruction("jmp __rt_sei_consume");                                // eat it
    emitter.label("__rt_sei_plus");
    emitter.instruction("cmp eax, 43");                                         // plus sign
    emitter.instruction("jne __rt_sei_digits");                                 // a digit must start here
    emitter.label("__rt_sei_consume");
    emitter.instruction("inc rsi");                                             // advance
    emitter.instruction("dec rcx");                                             // one byte less
    emitter.label("__rt_sei_digits");
    emitter.instruction("test rcx, rcx");                                       // string fully read?
    emitter.instruction("jz __rt_sei_end");                                     // yes
    emitter.instruction("movzx eax, BYTE PTR [rsi]");                           // next byte
    emitter.instruction("lea r11d, [rax - 48]");                                // digit value
    emitter.instruction("cmp r11d, 9");                                         // a decimal digit?
    emitter.instruction("ja __rt_sei_trail");                                   // only whitespace may follow
    emitter.instruction("mov rax, r9");                                         // magnitude
    emitter.instruction("mov edi, 10");                                         // radix
    emitter.instruction("mul rdi");                                             // magnitude * 10, carry set on overflow
    emitter.instruction("jc __rt_sei_no");                                      // overflows 64 bits
    emitter.instruction("add rax, r11");                                        // append the digit
    emitter.instruction("jc __rt_sei_no");                                      // overflows 64 bits
    emitter.instruction("mov r9, rax");                                         // keep the magnitude
    emitter.instruction("inc r10");                                             // count the digit
    emitter.instruction("inc rsi");                                             // advance
    emitter.instruction("dec rcx");                                             // one byte less
    emitter.instruction("jmp __rt_sei_digits");                                 // next digit
    emitter.label("__rt_sei_trail");
    emitter.instruction("test rcx, rcx");                                       // string fully read?
    emitter.instruction("jz __rt_sei_end");                                     // yes
    emitter.instruction("movzx eax, BYTE PTR [rsi]");                           // next byte
    emitter.instruction("cmp eax, 32");                                         // space
    emitter.instruction("je __rt_sei_trail_next");                              // skip it
    emitter.instruction("lea r11d, [rax - 9]");                                 // tab through carriage return
    emitter.instruction("cmp r11d, 4");                                         // inside that range?
    emitter.instruction("ja __rt_sei_no");                                      // fraction, exponent or garbage
    emitter.label("__rt_sei_trail_next");
    emitter.instruction("inc rsi");                                             // advance
    emitter.instruction("dec rcx");                                             // one byte less
    emitter.instruction("jmp __rt_sei_trail");                                  // rest of the string
    emitter.label("__rt_sei_end");
    emitter.instruction("test r10, r10");                                       // any digit?
    emitter.instruction("jz __rt_sei_no");                                      // no digit at all
    emitter.instruction("mov rax, 0x8000000000000000");                         // 2^63
    emitter.instruction("cmp r9, rax");                                         // compare the magnitude with 2^63
    emitter.instruction("ja __rt_sei_no");                                      // out of int range
    emitter.instruction("jb __rt_sei_ok");                                      // fits either sign
    emitter.instruction("test r8d, r8d");                                       // +2^63 is out of range
    emitter.instruction("jz __rt_sei_no");                                      // refuse it
    emitter.label("__rt_sei_ok");
    emitter.instruction("mov rdx, r9");                                         // magnitude
    emitter.instruction("test r8d, r8d");                                       // negative?
    emitter.instruction("jz __rt_sei_done");                                    // keep it
    emitter.instruction("neg rdx");                                             // apply the sign
    emitter.label("__rt_sei_done");
    emitter.instruction("mov eax, 1");                                          // exact integer
    emitter.instruction("ret");                                                 // return
    emitter.label("__rt_sei_no");
    emitter.instruction("xor eax, eax");                                        // not an in-range integer form
    emitter.instruction("ret");                                                 // return
}
