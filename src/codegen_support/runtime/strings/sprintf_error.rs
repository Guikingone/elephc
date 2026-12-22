//! Purpose:
//! Emits the throw exits of `__rt_sprintf`: the `ValueError`s for an out-of-range width, a bad
//! argument number or an unknown conversion, and the `ArgumentCountError` (or `ValueError` for the
//! `v*printf()` family) raised after the whole format was scanned for missing arguments.
//!
//! Called from:
//! - `crate::codegen_support::runtime::strings::sprintf::emit_sprintf` (AArch64) and
//!   `crate::codegen_support::runtime::strings::sprintf_x86_64::emit_sprintf_linux_x86_64`.
//!
//! Key details:
//! - Each exit first releases a heap-backed result reservation (the scratch-backed one owns
//!   nothing: `_concat_off` only advances when the result is published), then builds the message
//!   in the conversion scratch, persists it and throws. The frame is abandoned, not unwound by
//!   hand: the exception unwinder resets the stack from the catching frame.
//! - Counts follow php-src `php_formatted_print()`: the scan continues past a missing argument
//!   and the error reports the largest missing argument number, `argc` and the number of
//!   leading non-format parameters (`1` for `sprintf`/`printf`, `2` for `fprintf`, none for the
//!   `v*printf()` family, which raises `ValueError` instead).

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::runtime::arrays::value_error;
use crate::codegen_support::runtime::data::{
    SPRINTF_ARGC_MID_MSG, SPRINTF_ARGNUM_MSG, SPRINTF_GIVEN_MSG, SPRINTF_PRECISION_MSG, SPRINTF_UNKNOWN_PRE_MSG,
    SPRINTF_VARR_MID_MSG, SPRINTF_VARR_PRE_MSG, SPRINTF_WIDTH_MSG,
};


/// Emits the AArch64 throw exits and the two message-building helpers.
///
/// Frame contract (see `emit_sprintf`): `sp+144` holds `max_missing | mode << 32`, `x24` is the
/// result start, `x26` the argument count, `sp+192..` the conversion scratch used as the
/// message buffer and `sp+592..` the digit staging area.
pub(super) fn emit_error_exits_aarch64(emitter: &mut Emitter) {
    // -- ValueError: width outside 0..INT_MAX --
    emitter.label("__rt_sprintf_wfatal");
    // -- release a heap-backed result reservation; scratch-backed ones own nothing --
    abi::emit_symbol_address(emitter, "x9", "_concat_buf");
    emitter.instruction("sub x10, x24, x9");                                    // offset of the result start inside the scratch arena (wraps high for heap blocks)
    abi::emit_load_int_immediate(emitter, "x11", emitter.concat_capacity as i64); // scratch arena capacity in bytes
    emitter.instruction("cmp x10, x11");                                        // is the result still inside the scratch arena?
    emitter.instruction("b.lo __rt_sprintf_wfatal_kept");                       // yes → nothing to release
    emitter.instruction("mov x0, x24");                                         // heap-backed result block to release
    emitter.instruction("bl __rt_heap_free");                                   // free the abandoned result block
    emitter.label("__rt_sprintf_wfatal_kept");
    value_error::emit_throw_value_error_aarch64(emitter, "_sprintf_width_msg", SPRINTF_WIDTH_MSG.len());
    // -- ValueError: precision outside 0..INT_MAX --
    emitter.label("__rt_sprintf_pfatal");
    // -- release a heap-backed result reservation; scratch-backed ones own nothing --
    abi::emit_symbol_address(emitter, "x9", "_concat_buf");
    emitter.instruction("sub x10, x24, x9");                                    // offset of the result start inside the scratch arena (wraps high for heap blocks)
    abi::emit_load_int_immediate(emitter, "x11", emitter.concat_capacity as i64); // scratch arena capacity in bytes
    emitter.instruction("cmp x10, x11");                                        // is the result still inside the scratch arena?
    emitter.instruction("b.lo __rt_sprintf_pfatal_kept");                       // yes → nothing to release
    emitter.instruction("mov x0, x24");                                         // heap-backed result block to release
    emitter.instruction("bl __rt_heap_free");                                   // free the abandoned result block
    emitter.label("__rt_sprintf_pfatal_kept");
    value_error::emit_throw_value_error_aarch64(emitter, "_sprintf_precision_msg", SPRINTF_PRECISION_MSG.len());
    // -- ValueError: argument number 0 or >= INT_MAX --
    emitter.label("__rt_sprintf_nfatal");
    // -- release a heap-backed result reservation; scratch-backed ones own nothing --
    abi::emit_symbol_address(emitter, "x9", "_concat_buf");
    emitter.instruction("sub x10, x24, x9");                                    // offset of the result start inside the scratch arena (wraps high for heap blocks)
    abi::emit_load_int_immediate(emitter, "x11", emitter.concat_capacity as i64); // scratch arena capacity in bytes
    emitter.instruction("cmp x10, x11");                                        // is the result still inside the scratch arena?
    emitter.instruction("b.lo __rt_sprintf_nfatal_kept");                       // yes → nothing to release
    emitter.instruction("mov x0, x24");                                         // heap-backed result block to release
    emitter.instruction("bl __rt_heap_free");                                   // free the abandoned result block
    emitter.label("__rt_sprintf_nfatal_kept");
    value_error::emit_throw_value_error_aarch64(emitter, "_sprintf_argnum_msg", SPRINTF_ARGNUM_MSG.len());
    // -- ValueError: Unknown format specifier "c" --
    emitter.label("__rt_sprintf_sfatal");
    // -- release a heap-backed result reservation; scratch-backed ones own nothing --
    abi::emit_symbol_address(emitter, "x9", "_concat_buf");
    emitter.instruction("sub x10, x24, x9");                                    // offset of the result start inside the scratch arena (wraps high for heap blocks)
    abi::emit_load_int_immediate(emitter, "x11", emitter.concat_capacity as i64); // scratch arena capacity in bytes
    emitter.instruction("cmp x10, x11");                                        // is the result still inside the scratch arena?
    emitter.instruction("b.lo __rt_sprintf_sfatal_kept");                       // yes → nothing to release
    emitter.instruction("mov x0, x24");                                         // heap-backed result block to release
    emitter.instruction("bl __rt_heap_free");                                   // free the abandoned result block
    emitter.label("__rt_sprintf_sfatal_kept");
    emitter.instruction("add x23, sp, #192");                                   // message cursor at the start of the conversion scratch
    abi::emit_symbol_address(emitter, "x1", "_sprintf_unknown_pre_msg");
    emitter.instruction(&format!("mov x2, #{}", SPRINTF_UNKNOWN_PRE_MSG.len())); // length of the message prefix
    emitter.instruction("bl __rt_sprintf_msg_put");                             // append the prefix
    emitter.instruction("ldrb w9, [sp, #128]");                                 // reload the offending conversion character
    emitter.instruction("strb w9, [x23], #1");                                  // append the character
    emitter.instruction("mov w9, #34");                                         // closing double quote
    emitter.instruction("strb w9, [x23], #1");                                  // append the quote
    emitter.instruction("b __rt_sprintf_throw_value_error");                    // persist the message and throw it
    // -- arguments missing after the whole format was scanned --
    emitter.label("__rt_sprintf_missing");
    // -- release a heap-backed result reservation; scratch-backed ones own nothing --
    abi::emit_symbol_address(emitter, "x9", "_concat_buf");
    emitter.instruction("sub x10, x24, x9");                                    // offset of the result start inside the scratch arena (wraps high for heap blocks)
    abi::emit_load_int_immediate(emitter, "x11", emitter.concat_capacity as i64); // scratch arena capacity in bytes
    emitter.instruction("cmp x10, x11");                                        // is the result still inside the scratch arena?
    emitter.instruction("b.lo __rt_sprintf_missing_kept");                      // yes → nothing to release
    emitter.instruction("mov x0, x24");                                         // heap-backed result block to release
    emitter.instruction("bl __rt_heap_free");                                   // free the abandoned result block
    emitter.label("__rt_sprintf_missing_kept");
    emitter.instruction("ldr x10, [sp, #144]");                                 // load max_missing | mode << 32
    emitter.instruction("lsr x20, x10, #32");                                   // mode: 0 sprintf/printf, 1 v*printf, 2 fprintf
    emitter.instruction("mov w19, w10");                                        // largest missing argument number (1-based)
    emitter.instruction("add x23, sp, #192");                                   // message cursor at the start of the conversion scratch
    emitter.instruction("cmp x20, #1");                                         // is this the v*printf() family?
    emitter.instruction("b.eq __rt_sprintf_missing_varr");                      // yes → "The arguments array must contain N items"
    emitter.instruction("mov x21, #1");                                         // non-format parameters before the arguments: the format
    emitter.instruction("cmp x20, #2");                                         // is this fprintf()?
    emitter.instruction("cinc x21, x21, eq");                                   // fprintf() also has the stream parameter
    emitter.instruction("add x1, x19, x21");                                    // arguments required = missing number + leading parameters
    emitter.instruction("bl __rt_sprintf_msg_uint");                            // append the required count
    abi::emit_symbol_address(emitter, "x1", "_sprintf_argc_mid_msg");
    emitter.instruction(&format!("mov x2, #{}", SPRINTF_ARGC_MID_MSG.len())); // length of " arguments are required, "
    emitter.instruction("bl __rt_sprintf_msg_put");                             // append the middle text
    emitter.instruction("add x1, x26, x21");                                    // arguments given = supplied records + leading parameters
    emitter.instruction("bl __rt_sprintf_msg_uint");                            // append the given count
    abi::emit_symbol_address(emitter, "x1", "_sprintf_given_msg");
    emitter.instruction(&format!("mov x2, #{}", SPRINTF_GIVEN_MSG.len())); // length of " given"
    emitter.instruction("bl __rt_sprintf_msg_put");                             // append the tail
    emitter.instruction("b __rt_sprintf_throw_argument_count");                 // persist the message and throw ArgumentCountError
    emitter.label("__rt_sprintf_missing_varr");
    abi::emit_symbol_address(emitter, "x1", "_sprintf_varr_pre_msg");
    emitter.instruction(&format!("mov x2, #{}", SPRINTF_VARR_PRE_MSG.len())); // length of the v*printf prefix
    emitter.instruction("bl __rt_sprintf_msg_put");                             // append the prefix
    emitter.instruction("mov x1, x19");                                         // items required = the largest missing argument number
    emitter.instruction("bl __rt_sprintf_msg_uint");                            // append the required count
    abi::emit_symbol_address(emitter, "x1", "_sprintf_varr_mid_msg");
    emitter.instruction(&format!("mov x2, #{}", SPRINTF_VARR_MID_MSG.len())); // length of " items, "
    emitter.instruction("bl __rt_sprintf_msg_put");                             // append the middle text
    emitter.instruction("mov x1, x26");                                         // items given = the array length
    emitter.instruction("bl __rt_sprintf_msg_uint");                            // append the given count
    abi::emit_symbol_address(emitter, "x1", "_sprintf_given_msg");
    emitter.instruction(&format!("mov x2, #{}", SPRINTF_GIVEN_MSG.len())); // length of " given"
    emitter.instruction("bl __rt_sprintf_msg_put");                             // append the tail
    emitter.label("__rt_sprintf_throw_value_error");
    emitter.instruction("add x1, sp, #192");                                    // message start
    emitter.instruction("sub x2, x23, x1");                                     // message length
    emitter.instruction("bl __rt_str_persist");                                 // copy the message into a runtime-owned string
    value_error::emit_throw_owned_message_aarch64(emitter, "_spl_value_error_class_id");
    emitter.label("__rt_sprintf_throw_argument_count");
    emitter.instruction("add x1, sp, #192");                                    // message start
    emitter.instruction("sub x2, x23, x1");                                     // message length
    emitter.instruction("bl __rt_str_persist");                                 // copy the message into a runtime-owned string
    value_error::emit_throw_owned_message_aarch64(emitter, "_spl_argument_count_error_class_id");

    // -- __rt_sprintf_msg_put: x1 = source, x2 = length; appends at x23 --
    emitter.label("__rt_sprintf_msg_put");
    emitter.instruction("cbz x2, __rt_sprintf_msg_put_done");                   // nothing left to copy
    emitter.instruction("ldrb w9, [x1], #1");                                   // next source byte
    emitter.instruction("strb w9, [x23], #1");                                  // append it to the message
    emitter.instruction("sub x2, x2, #1");                                      // one byte fewer to copy
    emitter.instruction("b __rt_sprintf_msg_put");                              // copy the next byte
    emitter.label("__rt_sprintf_msg_put_done");
    emitter.instruction("ret");                                                 // return with the cursor advanced

    // -- __rt_sprintf_msg_uint: x1 = value; appends its decimal digits at x23 --
    emitter.label("__rt_sprintf_msg_uint");
    emitter.instruction("add x10, sp, #592");                                   // end of the digit staging area
    emitter.instruction("mov x11, x10");                                        // remember the end of the digits
    emitter.instruction("mov x9, #10");                                         // decimal radix
    emitter.label("__rt_sprintf_msg_uint_digit");
    emitter.instruction("udiv x12, x1, x9");                                    // quotient
    emitter.instruction("msub x13, x12, x9, x1");                               // remainder = digit
    emitter.instruction("add x13, x13, #48");                                   // ASCII digit
    emitter.instruction("strb w13, [x10, #-1]!");                               // stage the digit right-to-left
    emitter.instruction("mov x1, x12");                                         // continue with the quotient
    emitter.instruction("cbnz x1, __rt_sprintf_msg_uint_digit");                // more digits remain
    emitter.label("__rt_sprintf_msg_uint_copy");
    emitter.instruction("ldrb w13, [x10], #1");                                 // next staged digit, most significant first
    emitter.instruction("strb w13, [x23], #1");                                 // append it to the message
    emitter.instruction("cmp x10, x11");                                        // all digits copied?
    emitter.instruction("b.lo __rt_sprintf_msg_uint_copy");                     // no → copy the next digit
    emitter.instruction("ret");                                                 // return with the cursor advanced
}

/// Emits the Linux x86_64 throw exits and the two message-building helpers.
///
/// Frame contract (see `emit_sprintf_linux_x86_64`): `[rbp-728]` holds the largest missing
/// argument number, `[rbp-736]` the mode, `[rbp-48]` the result start, `[rbp-64]` the argument
/// count, `[rbp-672..]` the conversion scratch used as the message buffer and `[rbp-272..]`
/// the digit staging area.
pub(super) fn emit_error_exits_x86_64(emitter: &mut Emitter) {
    // -- ValueError: width outside 0..INT_MAX --
    emitter.label("__rt_sprintf_wfatal_x64");
    // -- release a heap-backed result reservation; scratch-backed ones own nothing --
    abi::emit_symbol_address(emitter, "rcx", "_concat_buf");
    emitter.instruction("mov rax, QWORD PTR [rbp - 48]");                       // result start pointer
    emitter.instruction("mov r8, rax");                                         // copy for the arena offset
    emitter.instruction("sub r8, rcx");                                         // offset of the result start inside the scratch arena (wraps high for heap blocks)
    abi::emit_load_int_immediate(emitter, "r9", emitter.concat_capacity as i64); // scratch arena capacity in bytes
    emitter.instruction("cmp r8, r9");                                          // is the result still inside the scratch arena?
    emitter.instruction("jb __rt_sprintf_wfatal_x64_kept");                     // yes → nothing to release
    emitter.instruction("call __rt_heap_free");                                 // free the abandoned result block
    emitter.label("__rt_sprintf_wfatal_x64_kept");
    emitter.instruction("sub rsp, 8");                                          // enter the throw sequence as a called helper would (rsp % 16 == 8)
    value_error::emit_throw_value_error_x86_64(emitter, "_sprintf_width_msg", SPRINTF_WIDTH_MSG.len());
    // -- ValueError: precision outside 0..INT_MAX --
    emitter.label("__rt_sprintf_pfatal_x64");
    // -- release a heap-backed result reservation; scratch-backed ones own nothing --
    abi::emit_symbol_address(emitter, "rcx", "_concat_buf");
    emitter.instruction("mov rax, QWORD PTR [rbp - 48]");                       // result start pointer
    emitter.instruction("mov r8, rax");                                         // copy for the arena offset
    emitter.instruction("sub r8, rcx");                                         // offset of the result start inside the scratch arena (wraps high for heap blocks)
    abi::emit_load_int_immediate(emitter, "r9", emitter.concat_capacity as i64); // scratch arena capacity in bytes
    emitter.instruction("cmp r8, r9");                                          // is the result still inside the scratch arena?
    emitter.instruction("jb __rt_sprintf_pfatal_x64_kept");                     // yes → nothing to release
    emitter.instruction("call __rt_heap_free");                                 // free the abandoned result block
    emitter.label("__rt_sprintf_pfatal_x64_kept");
    emitter.instruction("sub rsp, 8");                                          // enter the throw sequence as a called helper would (rsp % 16 == 8)
    value_error::emit_throw_value_error_x86_64(emitter, "_sprintf_precision_msg", SPRINTF_PRECISION_MSG.len());
    // -- ValueError: argument number 0 or >= INT_MAX --
    emitter.label("__rt_sprintf_nfatal_x64");
    // -- release a heap-backed result reservation; scratch-backed ones own nothing --
    abi::emit_symbol_address(emitter, "rcx", "_concat_buf");
    emitter.instruction("mov rax, QWORD PTR [rbp - 48]");                       // result start pointer
    emitter.instruction("mov r8, rax");                                         // copy for the arena offset
    emitter.instruction("sub r8, rcx");                                         // offset of the result start inside the scratch arena (wraps high for heap blocks)
    abi::emit_load_int_immediate(emitter, "r9", emitter.concat_capacity as i64); // scratch arena capacity in bytes
    emitter.instruction("cmp r8, r9");                                          // is the result still inside the scratch arena?
    emitter.instruction("jb __rt_sprintf_nfatal_x64_kept");                     // yes → nothing to release
    emitter.instruction("call __rt_heap_free");                                 // free the abandoned result block
    emitter.label("__rt_sprintf_nfatal_x64_kept");
    emitter.instruction("sub rsp, 8");                                          // enter the throw sequence as a called helper would (rsp % 16 == 8)
    value_error::emit_throw_value_error_x86_64(emitter, "_sprintf_argnum_msg", SPRINTF_ARGNUM_MSG.len());
    // -- ValueError: Unknown format specifier "c" --
    emitter.label("__rt_sprintf_sfatal_x64");
    // -- release a heap-backed result reservation; scratch-backed ones own nothing --
    abi::emit_symbol_address(emitter, "rcx", "_concat_buf");
    emitter.instruction("mov rax, QWORD PTR [rbp - 48]");                       // result start pointer
    emitter.instruction("mov r8, rax");                                         // copy for the arena offset
    emitter.instruction("sub r8, rcx");                                         // offset of the result start inside the scratch arena (wraps high for heap blocks)
    abi::emit_load_int_immediate(emitter, "r9", emitter.concat_capacity as i64); // scratch arena capacity in bytes
    emitter.instruction("cmp r8, r9");                                          // is the result still inside the scratch arena?
    emitter.instruction("jb __rt_sprintf_sfatal_kept_x64");                     // yes → nothing to release
    emitter.instruction("call __rt_heap_free");                                 // free the abandoned result block
    emitter.label("__rt_sprintf_sfatal_kept_x64");
    emitter.instruction("lea r12, [rbp - 672]");                                // message cursor at the start of the conversion scratch
    abi::emit_symbol_address(emitter, "rsi", "_sprintf_unknown_pre_msg");
    emitter.instruction(&format!("mov ecx, {}", SPRINTF_UNKNOWN_PRE_MSG.len())); // length of the message prefix
    emitter.instruction("call __rt_sprintf_msg_put_x64");                       // append the prefix
    emitter.instruction("mov rax, QWORD PTR [rbp - 104]");                      // reload the offending conversion character
    emitter.instruction("mov BYTE PTR [r12], al");                              // append the character
    emitter.instruction("mov BYTE PTR [r12 + 1], 34");                          // append the closing double quote
    emitter.instruction("add r12, 2");                                          // advance past both bytes
    emitter.instruction("jmp __rt_sprintf_throw_value_error_x64");              // persist the message and throw it
    // -- arguments missing after the whole format was scanned --
    emitter.label("__rt_sprintf_missing_x64");
    // -- release a heap-backed result reservation; scratch-backed ones own nothing --
    abi::emit_symbol_address(emitter, "rcx", "_concat_buf");
    emitter.instruction("mov rax, QWORD PTR [rbp - 48]");                       // result start pointer
    emitter.instruction("mov r8, rax");                                         // copy for the arena offset
    emitter.instruction("sub r8, rcx");                                         // offset of the result start inside the scratch arena (wraps high for heap blocks)
    abi::emit_load_int_immediate(emitter, "r9", emitter.concat_capacity as i64); // scratch arena capacity in bytes
    emitter.instruction("cmp r8, r9");                                          // is the result still inside the scratch arena?
    emitter.instruction("jb __rt_sprintf_missing_kept_x64");                    // yes → nothing to release
    emitter.instruction("call __rt_heap_free");                                 // free the abandoned result block
    emitter.label("__rt_sprintf_missing_kept_x64");
    emitter.instruction("mov r13, QWORD PTR [rbp - 728]");                      // largest missing argument number (1-based)
    emitter.instruction("mov r14, QWORD PTR [rbp - 736]");                      // mode: 0 sprintf/printf, 1 v*printf, 2 fprintf
    emitter.instruction("lea r12, [rbp - 672]");                                // message cursor at the start of the conversion scratch
    emitter.instruction("cmp r14, 1");                                          // is this the v*printf() family?
    emitter.instruction("je __rt_sprintf_missing_varr_x64");                    // yes → "The arguments array must contain N items"
    emitter.instruction("mov r15d, 1");                                         // non-format parameters before the arguments: the format
    emitter.instruction("cmp r14, 2");                                          // is this fprintf()?
    emitter.instruction("jne __rt_sprintf_missing_lead_x64");                   // no → one leading parameter
    emitter.instruction("mov r15d, 2");                                         // fprintf() also has the stream parameter
    emitter.label("__rt_sprintf_missing_lead_x64");
    emitter.instruction("lea rdi, [r13 + r15]");                                // arguments required = missing number + leading parameters
    emitter.instruction("call __rt_sprintf_msg_uint_x64");                      // append the required count
    abi::emit_symbol_address(emitter, "rsi", "_sprintf_argc_mid_msg");
    emitter.instruction(&format!("mov ecx, {}", SPRINTF_ARGC_MID_MSG.len())); // length of " arguments are required, "
    emitter.instruction("call __rt_sprintf_msg_put_x64");                       // append the middle text
    emitter.instruction("mov rdi, QWORD PTR [rbp - 64]");                       // supplied records
    emitter.instruction("add rdi, r15");                                        // arguments given = supplied records + leading parameters
    emitter.instruction("call __rt_sprintf_msg_uint_x64");                      // append the given count
    abi::emit_symbol_address(emitter, "rsi", "_sprintf_given_msg");
    emitter.instruction(&format!("mov ecx, {}", SPRINTF_GIVEN_MSG.len())); // length of " given"
    emitter.instruction("call __rt_sprintf_msg_put_x64");                       // append the tail
    emitter.instruction("jmp __rt_sprintf_throw_argument_count_x64");           // persist the message and throw ArgumentCountError
    emitter.label("__rt_sprintf_missing_varr_x64");
    abi::emit_symbol_address(emitter, "rsi", "_sprintf_varr_pre_msg");
    emitter.instruction(&format!("mov ecx, {}", SPRINTF_VARR_PRE_MSG.len())); // length of the v*printf prefix
    emitter.instruction("call __rt_sprintf_msg_put_x64");                       // append the prefix
    emitter.instruction("mov rdi, r13");                                        // items required = the largest missing argument number
    emitter.instruction("call __rt_sprintf_msg_uint_x64");                      // append the required count
    abi::emit_symbol_address(emitter, "rsi", "_sprintf_varr_mid_msg");
    emitter.instruction(&format!("mov ecx, {}", SPRINTF_VARR_MID_MSG.len())); // length of " items, "
    emitter.instruction("call __rt_sprintf_msg_put_x64");                       // append the middle text
    emitter.instruction("mov rdi, QWORD PTR [rbp - 64]");                       // items given = the array length
    emitter.instruction("call __rt_sprintf_msg_uint_x64");                      // append the given count
    abi::emit_symbol_address(emitter, "rsi", "_sprintf_given_msg");
    emitter.instruction(&format!("mov ecx, {}", SPRINTF_GIVEN_MSG.len())); // length of " given"
    emitter.instruction("call __rt_sprintf_msg_put_x64");                       // append the tail
    emitter.label("__rt_sprintf_throw_value_error_x64");
    emitter.instruction("lea rax, [rbp - 672]");                                // message start
    emitter.instruction("mov rdx, r12");                                        // message end
    emitter.instruction("sub rdx, rax");                                        // message length
    emitter.instruction("call __rt_str_persist");                               // copy the message into a runtime-owned string
    emitter.instruction("sub rsp, 8");                                          // enter the throw sequence as a called helper would (rsp % 16 == 8)
    value_error::emit_throw_owned_message_x86_64(emitter, "_spl_value_error_class_id");
    emitter.label("__rt_sprintf_throw_argument_count_x64");
    emitter.instruction("lea rax, [rbp - 672]");                                // message start
    emitter.instruction("mov rdx, r12");                                        // message end
    emitter.instruction("sub rdx, rax");                                        // message length
    emitter.instruction("call __rt_str_persist");                               // copy the message into a runtime-owned string
    emitter.instruction("sub rsp, 8");                                          // enter the throw sequence as a called helper would (rsp % 16 == 8)
    value_error::emit_throw_owned_message_x86_64(emitter, "_spl_argument_count_error_class_id");

    // -- __rt_sprintf_msg_put_x64: rsi = source, rcx = length; appends at r12 --
    emitter.label("__rt_sprintf_msg_put_x64");
    emitter.instruction("test rcx, rcx");                                       // anything left to copy?
    emitter.instruction("jz __rt_sprintf_msg_put_done_x64");                    // no → done
    emitter.instruction("mov al, BYTE PTR [rsi]");                              // next source byte
    emitter.instruction("mov BYTE PTR [r12], al");                              // append it to the message
    emitter.instruction("add rsi, 1");                                          // advance the source
    emitter.instruction("add r12, 1");                                          // advance the message cursor
    emitter.instruction("sub rcx, 1");                                          // one byte fewer to copy
    emitter.instruction("jmp __rt_sprintf_msg_put_x64");                        // copy the next byte
    emitter.label("__rt_sprintf_msg_put_done_x64");
    emitter.instruction("ret");                                                 // return with the cursor advanced

    // -- __rt_sprintf_msg_uint_x64: rdi = value; appends its decimal digits at r12 --
    emitter.label("__rt_sprintf_msg_uint_x64");
    emitter.instruction("lea r8, [rbp - 272]");                                 // end of the digit staging area
    emitter.instruction("mov r9, r8");                                          // remember the end of the digits
    emitter.instruction("mov rax, rdi");                                        // dividend
    emitter.instruction("mov r10d, 10");                                        // decimal radix
    emitter.label("__rt_sprintf_msg_uint_digit_x64");
    emitter.instruction("xor edx, edx");                                        // clear the high half of the dividend
    emitter.instruction("div r10");                                             // rax = quotient, rdx = digit
    emitter.instruction("add dl, 48");                                          // ASCII digit
    emitter.instruction("sub r8, 1");                                           // stage the digit right-to-left
    emitter.instruction("mov BYTE PTR [r8], dl");                               // store the digit
    emitter.instruction("test rax, rax");                                       // more digits remain?
    emitter.instruction("jnz __rt_sprintf_msg_uint_digit_x64");                 // yes → next digit
    emitter.label("__rt_sprintf_msg_uint_copy_x64");
    emitter.instruction("mov al, BYTE PTR [r8]");                               // next staged digit, most significant first
    emitter.instruction("mov BYTE PTR [r12], al");                              // append it to the message
    emitter.instruction("add r8, 1");                                           // advance the staging cursor
    emitter.instruction("add r12, 1");                                          // advance the message cursor
    emitter.instruction("cmp r8, r9");                                          // all digits copied?
    emitter.instruction("jb __rt_sprintf_msg_uint_copy_x64");                   // no → copy the next digit
    emitter.instruction("ret");                                                 // return with the cursor advanced
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::{Arch, Platform, Target};

    /// Both exits must build their message, persist it and throw instead of writing a fatal.
    #[test]
    fn exits_throw_typed_errors_on_every_architecture() {
        let mut arm = Emitter::new(Target::new(Platform::MacOS, Arch::AArch64));
        emit_error_exits_aarch64(&mut arm);
        let arm = arm.output();
        assert!(arm.contains("_spl_argument_count_error_class_id"), "{arm}");
        assert!(arm.contains("_spl_value_error_class_id"), "{arm}");
        assert!(arm.contains("__rt_str_persist"), "{arm}");
        assert!(!arm.contains("_exit"), "{arm}");

        let mut x64 = Emitter::new(Target::new(Platform::Linux, Arch::X86_64));
        emit_error_exits_x86_64(&mut x64);
        let x64 = x64.output();
        assert!(x64.contains("_spl_argument_count_error_class_id"), "{x64}");
        assert!(x64.contains("_spl_value_error_class_id"), "{x64}");
        assert!(x64.contains("call __rt_str_persist"), "{x64}");
        assert!(!x64.contains("syscall"), "{x64}");
    }
}

