//! Purpose:
//! Emits the `__rt_number_format`, `__rt_nf_count` runtime helper assembly for number format.
//! Keeps PHP byte-string pointer/length behavior and target-specific ABI variants in one focused emitter.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via `crate::codegen_support::runtime::strings`.
//!
//! Key details:
//! - String helpers use PHP pointer/length pairs and target ABI return registers; heap-backed results must remain refcount-compatible.
//! - `snprintf` renders at most `MAX_FORMAT_PRECISION` decimals into the fixed
//!   `RAW_BUFFER_BYTES` buffer: a double has at most 1074 non-zero fractional digits, so every
//!   decimal past that is a literal `0` that php prints too. The helper pre-scans the raw number
//!   for its integer digit count, reserves EXACTLY the final length (raw bytes, thousands
//!   separators, the zeros past the cap) through `__rt_concat_reserve`, and appends those zeros
//!   itself. That keeps a format that lands near the end of the 64 KiB concat scratch buffer from
//!   spilling past it into the adjacent BSS globals, and lets a huge `$decimals` reach the
//!   allocator's own "Allowed memory size" fatal exactly where php does.
//! - The number goes through `__rt_round_mode` (PHP_ROUND_HALF_UP) before `snprintf`, which on
//!   its own rounds an exact half to even. A zero or non-finite result loses its sign.
//! - `$decimals` is a PHP integer, not a digit. A negative value is not an error in PHP: the
//!   number is rounded to that power of ten and then formatted with no decimals, so
//!   `number_format(1234.5678, -1)` is `"1,230"`. The precision
//!   actually handed to `snprintf` is therefore always in `0..=MAX_FORMAT_PRECISION` and is
//!   written as four ASCII digits; the previous single-digit `'0' + N` shortcut turned `-1` into
//!   `"%./f"` and `10` into `"%.:f"`, which is where the `"/f"` garbage came from.
//! - `snprintf` returns the length it *would* have written, so that return value is clamped to
//!   the buffer capacity before the grouping pass copies from it. Without both the wider buffer
//!   and that clamp, a wide number read past the old 48-byte buffer into the adjacent frame
//!   slots and rendered the trailing digits from whatever was there.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Bytes of the fixed on-stack buffer `snprintf` renders the ungrouped number into.
///
/// A `double` needs at most 309 integer digits, so 1408 bytes holds a sign, the widest possible
/// integer part, the decimal point and `MAX_FORMAT_PRECISION` decimals (1386 bytes with the
/// terminator) without ever truncating.
const RAW_BUFFER_BYTES: i64 = 1408;

/// Highest `$decimals` value `snprintf` is asked for.
///
/// A `double` has at most 1074 fractional digits that are not zero, so a larger `$decimals` only
/// appends zeros, which the helper writes itself. Four ASCII precision digits spell `0..=1074`,
/// and the raw length is clamped again after `snprintf` returns as a belt-and-braces bound.
const MAX_FORMAT_PRECISION: i64 = 1074;

/// Emits the `__rt_number_format` runtime helper.
///
/// Formats a floating-point number with configurable decimal places and separators,
/// writing the result into storage reserved through `__rt_concat_reserve` and publishing the
/// written length through `__rt_concat_publish`. Dispatches to target-specific implementations.
///
/// Input registers (ARM64): `d0` = number, `x1` = decimals, `x2`/`x3` = decimal separator pointer and
/// length, `x4`/`x5` = thousands separator pointer and length (either may be empty)
/// Output registers (ARM64): `x1` = string pointer, `x2` = string length
/// Input registers (x86_64 SysV): `xmm0` = number, `rdi` = decimals, `rsi`/`rdx` = decimal separator
/// pointer and length, `rcx`/`r8` = thousands separator pointer and length
/// Output registers (x86_64 SysV): `rax` = string pointer, `rdx` = string length
///
/// Stack frame layout (ARM64, 1536 bytes):
///   `[sp+16..47]` separator pointers and lengths
///   `[sp+64..71]` format string `"%.NNNNf\0"`
///   `[sp+72]`     result start ptr
///   `[sp+80]`     raw snprintf length
///   `[sp+88]`     number (double)
///   `[sp+96]`     decimals
///   `[sp+112]`    saved x29, x30
///   `[sp+128..1535]` snprintf buffer (`RAW_BUFFER_BYTES`)
pub fn emit_number_format(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_number_format_linux_x86_64(emitter);
        return;
    }

    // Stack frame layout (1536 bytes):
    //   [sp+16..47] separator pointers and lengths
    //   [sp+64..71] format string "%.NNNNf\0"
    //   [sp+72]     result start ptr
    //   [sp+80]     raw_len
    //   [sp+88]     number (d0)
    //   [sp+96]     decimals
    //   [sp+112]    saved x29, x30
    //   [sp+128..1535] snprintf buffer (RAW_BUFFER_BYTES)
    emitter.blank();
    emitter.comment("--- runtime: number_format ---");
    emitter.label_global("__rt_number_format");

    // -- set up stack frame (1536 bytes) --
    emitter.instruction("sub sp, sp, #1536");                                   // allocate the number_format() frame: metadata low, raw snprintf buffer high
    emitter.instruction("stp x29, x30, [sp, #112]");                            // save frame pointer and return address
    emitter.instruction("add x29, sp, #112");                                   // establish new frame pointer

    // -- save input arguments --
    emitter.instruction("str x1, [sp, #96]");                                   // save decimals count
    emitter.instruction("str d0, [sp, #88]");                                   // save the floating-point number
    emitter.instruction("str x2, [sp, #16]");                                   // save the decimal separator pointer
    emitter.instruction("str x3, [sp, #24]");                                   // save the decimal separator length
    emitter.instruction("str x4, [sp, #32]");                                   // save the thousands separator pointer
    emitter.instruction("str x5, [sp, #40]");                                   // save the thousands separator length

    // -- round with PHP_ROUND_HALF_UP exactly like round(), negative $decimals included --
    emitter.instruction("ldr d0, [sp, #88]");                                   // the number to round
    emitter.instruction("ldr x0, [sp, #96]");                                   // precision is the requested decimals count
    emitter.instruction("tbnz x0, #63, __rt_nf_round");                         // a negative precision always rounds
    emitter.instruction("fabs d1, d0");                                         // magnitude of the number
    emitter.instruction("movz x9, #0x4330, lsl #48");                           // bit pattern of 2^52
    emitter.instruction("fmov d2, x9");                                         // from 2^52 every double is an integer
    emitter.instruction("fcmp d1, d2");                                         // is there a fraction left to round?
    emitter.instruction("b.ge __rt_nf_rounded");                                // no: php prints such a number as it is
    emitter.label("__rt_nf_round");
    emitter.instruction("mov x1, #1");                                          // PHP_ROUND_HALF_UP
    emitter.instruction("bl __rt_round_mode");                                  // d0 = round($num, $decimals)
    emitter.label("__rt_nf_rounded");

    // -- php prints no sign on a zero or a non-finite result --
    emitter.instruction("str d0, [sp, #88]");                                   // publish the rounded number for snprintf
    emitter.instruction("fabs d1, d0");                                         // magnitude of the rounded number
    emitter.instruction("movz x9, #0x7ff0, lsl #48");                           // bit pattern of +INF
    emitter.instruction("fmov d2, x9");                                         // d2 = +INF
    emitter.instruction("fcmp d1, d2");                                         // is the result infinite or NAN (unordered)?
    emitter.instruction("b.hs __rt_nf_drop_sign");                              // php prints inf/nan without a sign
    emitter.instruction("fcmp d0, #0.0");                                       // is the result a zero of either sign?
    emitter.instruction("b.ne __rt_nf_sign_ready");                             // a finite non-zero number keeps its sign
    emitter.label("__rt_nf_drop_sign");
    emitter.instruction("str d1, [sp, #88]");                                   // keep the magnitude only, so -0 prints as 0
    emitter.label("__rt_nf_sign_ready");
    emitter.instruction("ldr x9, [sp, #96]");                                   // load the requested decimals count
    emitter.instruction("cmp x9, #0");                                          // did rounding consume a negative precision?
    emitter.instruction("b.ge __rt_nf_precision_ready");                        // a non-negative precision goes straight to snprintf
    emitter.instruction("str xzr, [sp, #96]");                                  // a value rounded left of the point prints no decimals
    emitter.label("__rt_nf_precision_ready");

    // -- build format string "%.NNNNf" at [sp+64] --
    emitter.instruction("mov w9, #37");                                         // ASCII '%'
    emitter.instruction("strb w9, [sp, #64]");                                  // write '%' to format string
    emitter.instruction("mov w9, #46");                                         // ASCII '.'
    emitter.instruction("strb w9, [sp, #65]");                                  // write '.' to format string
    emitter.instruction("ldr x9, [sp, #96]");                                   // load the now non-negative decimals count
    emitter.instruction(&format!("cmp x9, #{}", MAX_FORMAT_PRECISION));         // cap the precision at what the raw buffer can hold
    emitter.instruction("b.le __rt_nf_precision_capped");                       // keep the requested precision when it already fits
    emitter.instruction(&format!("mov x9, #{}", MAX_FORMAT_PRECISION));         // clamp an over-wide precision to the buffer limit
    emitter.label("__rt_nf_precision_capped");
    emitter.instruction("mov x10, #1000");                                      // split the precision into four ASCII digits
    emitter.instruction("udiv x11, x9, x10");                                   // x11 = thousands digit of the precision
    emitter.instruction("msub x9, x11, x10, x9");                               // x9 = precision below one thousand
    emitter.instruction("mov x10, #100");                                       // next digit position
    emitter.instruction("udiv x12, x9, x10");                                   // x12 = hundreds digit of the precision
    emitter.instruction("msub x9, x12, x10, x9");                               // x9 = precision below one hundred
    emitter.instruction("mov x10, #10");                                        // last digit position
    emitter.instruction("udiv x13, x9, x10");                                   // x13 = tens digit of the precision
    emitter.instruction("msub x14, x13, x10, x9");                              // x14 = units digit of the precision
    emitter.instruction("add w11, w11, #48");                                   // convert the thousands digit to ASCII
    emitter.instruction("strb w11, [sp, #66]");                                 // write the thousands precision digit
    emitter.instruction("add w12, w12, #48");                                   // convert the hundreds digit to ASCII
    emitter.instruction("strb w12, [sp, #67]");                                 // write the hundreds precision digit
    emitter.instruction("add w13, w13, #48");                                   // convert the tens digit to ASCII
    emitter.instruction("strb w13, [sp, #68]");                                 // write the tens precision digit
    emitter.instruction("add w14, w14, #48");                                   // convert the units digit to ASCII
    emitter.instruction("strb w14, [sp, #69]");                                 // write the units precision digit
    emitter.instruction("mov w9, #102");                                        // ASCII 'f'
    emitter.instruction("strb w9, [sp, #70]");                                  // write 'f' format specifier
    emitter.instruction("strb wzr, [sp, #71]");                                 // null-terminate the format string

    // -- call snprintf(buf, RAW_BUFFER_BYTES, fmt, d0) --
    emitter.instruction("add x0, sp, #128");                                    // x0 = the raw snprintf buffer above the frame metadata
    emitter.instruction(&format!("mov x1, #{}", RAW_BUFFER_BYTES));             // bound the raw snprintf buffer
    emitter.instruction("add x2, sp, #64");                                     // x2 = format string pointer
    emitter.instruction("ldr d0, [sp, #88]");                                   // reload the float value
    emitter.instruction("str d0, [sp, #-16]!");                                 // push double for variadic ABI, adjust sp
    emitter.bl_c("snprintf");                                        // call snprintf; returns char count in x0
    emitter.instruction("add sp, sp, #16");                                     // pop the variadic argument from stack
    emitter.instruction(&format!("cmp x0, #{}", RAW_BUFFER_BYTES - 1));         // snprintf reports the untruncated length, which may exceed the buffer
    emitter.instruction("b.le __rt_nf_raw_len_ok");                             // keep the reported length when it actually fits
    emitter.instruction(&format!("mov x0, #{}", RAW_BUFFER_BYTES - 1));         // never scan past the raw buffer for a truncated result
    emitter.label("__rt_nf_raw_len_ok");
    emitter.instruction("str x0, [sp, #80]");                                   // save raw string length

    // -- reserve EXACTLY the final length: raw bytes + thousands separators + zeros past the cap --
    emitter.instruction("add x11, sp, #128");                                   // x11 = start of the raw snprintf output
    emitter.instruction("ldrb w14, [x11]");                                     // first raw byte
    emitter.instruction("cmp w14, #45");                                        // is it a leading minus sign?
    emitter.instruction("b.ne __rt_nf_presize_scan");                           // no sign to skip
    emitter.instruction("add x11, x11, #1");                                    // skip the sign for the integer digit count
    emitter.label("__rt_nf_presize_scan");
    emitter.instruction("mov x13, #0");                                         // integer digit counter
    emitter.label("__rt_nf_presize_loop");
    emitter.instruction("ldrb w14, [x11, x13]");                                // next raw byte
    emitter.instruction("cmp w14, #46");                                        // decimal point ends the integer digits?
    emitter.instruction("b.eq __rt_nf_presize_done");                           // yes → the integer digit count is known
    emitter.instruction("cbz w14, __rt_nf_presize_done");                       // the terminator ends a number without decimals
    emitter.instruction("add x13, x13, #1");                                    // count one more integer digit
    emitter.instruction("b __rt_nf_presize_loop");                              // scan the next byte
    emitter.label("__rt_nf_presize_done");
    emitter.instruction("ldr x0, [sp, #80]");                                   // start from the raw length
    emitter.instruction("cmp w14, #46");                                        // did the integer digits end at a decimal point?
    emitter.instruction("b.ne __rt_nf_presize_nodot");                          // no decimals: there is no point to replace
    emitter.instruction("ldr x15, [sp, #24]");                                  // decimal separator length
    emitter.instruction("add x0, x0, x15");                                     // the separator takes the place of the point
    emitter.instruction("sub x0, x0, #1");                                      // drop the point snprintf wrote
    emitter.label("__rt_nf_presize_nodot");
    emitter.instruction("ldr x15, [sp, #40]");                                  // thousands separator length
    emitter.instruction("cbz x13, __rt_nf_presize_nosep");                      // no integer digits, nothing to group
    emitter.instruction("sub x14, x13, #1");                                    // one separator between each pair of three-digit groups
    emitter.instruction("mov x10, #3");                                         // group size
    emitter.instruction("udiv x14, x14, x10");                                  // separator count = (digits - 1) / 3
    emitter.instruction("madd x0, x14, x15, x0");                               // add the bytes of every separator
    emitter.label("__rt_nf_presize_nosep");
    emitter.instruction("ldr x9, [sp, #96]");                                   // requested decimals
    emitter.instruction(&format!("subs x9, x9, #{}", MAX_FORMAT_PRECISION));    // zeros past the cap = decimals - cap
    emitter.instruction("b.le __rt_nf_presize_noextra");                        // no zeros past the snprintf cap
    emitter.instruction("add x0, x0, x9");                                      // add the zeros the helper appends itself
    emitter.label("__rt_nf_presize_noextra");
    abi::emit_symbol_address(emitter, "x9", "_heap_max");
    emitter.instruction("ldr x9, [x9]");                                        // load the configured heap capacity
    emitter.instruction("cmp x0, x9");                                          // can the allocator ever hold the formatted result?
    emitter.instruction("b.ls __rt_nf_reserve_fits");                           // yes: take the ordinary reservation
    emitter.instruction("bl __rt_heap_alloc");                                  // no: the allocator raises php's "Allowed memory size" fatal and does not return
    emitter.label("__rt_nf_reserve_fits");
    emitter.instruction("bl __rt_concat_reserve");                              // reserve scratch or heap storage for the grouped number
    emitter.instruction("mov x10, x0");                                         // compute destination pointer
    emitter.instruction("str x10, [sp, #72]");                                  // save result start pointer

    // -- scan raw string to find integer part length --
    emitter.instruction("add x11, sp, #128");                                   // x11 = source ptr (snprintf output)
    emitter.instruction("ldr x12, [sp, #80]");                                  // x12 = raw string length
    emitter.instruction("mov x13, #0");                                         // x13 = integer part digit count

    // -- handle leading minus sign --
    emitter.instruction("ldrb w14, [x11]");                                     // load first character
    emitter.instruction("cmp w14, #45");                                        // check if it's '-' (minus sign)
    emitter.instruction("b.ne __rt_nf_count");                                  // skip if not negative
    emitter.instruction("strb w14, [x10], #1");                                 // copy '-' to output, advance dest
    emitter.instruction("add x11, x11, #1");                                    // advance source past '-'
    emitter.instruction("sub x12, x12, #1");                                    // decrement remaining length

    // -- count integer digits (before decimal point) --
    emitter.label("__rt_nf_count");
    emitter.instruction("mov x15, x11");                                        // save start of integer digits
    emitter.instruction("mov x13, #0");                                         // reset digit counter
    emitter.label("__rt_nf_count_loop");
    emitter.instruction("cbz x12, __rt_nf_count_done");                         // if no chars remain, done counting
    emitter.instruction("ldrb w14, [x11, x13]");                                // load char at current offset
    emitter.instruction("cmp w14, #46");                                        // check if it's '.' (decimal point)
    emitter.instruction("b.eq __rt_nf_count_done");                             // stop counting at decimal point
    emitter.instruction("add x13, x13, #1");                                    // increment integer digit count
    emitter.instruction("sub x12, x12, #1");                                    // decrement remaining chars
    emitter.instruction("b __rt_nf_count_loop");                                // continue scanning

    emitter.label("__rt_nf_count_done");
    // x13=int digit count, x15=start of digits, x12=remaining (decimal part)

    // -- copy integer digits with thousands separator --
    emitter.instruction("mov x16, #0");                                         // source index into integer digits
    emitter.instruction("mov x17, #3");                                         // group size for thousands
    // The quotient lands straight in x14 and `msub` reads it back as a source, so this needs
    // no scratch register at all — x18 is reserved for the OS on Apple AArch64, and every
    // register free here is already carrying loop state.
    emitter.instruction("udiv x14, x13, x17");                                  // number of complete 3-digit groups
    emitter.instruction("msub x14, x14, x17, x13");                             // first group size = digit_count % 3
    emitter.instruction("cbnz x14, __rt_nf_copy_int");                          // if first group non-empty, start copying
    emitter.instruction("mov x14, #3");                                         // first group is full 3 digits

    emitter.label("__rt_nf_copy_int");
    emitter.instruction("cmp x16, x13");                                        // check if all integer digits copied
    emitter.instruction("b.ge __rt_nf_decimal");                                // if done, move to decimal part

    // -- insert thousands separator between groups --
    emitter.instruction("cbz x16, __rt_nf_no_sep");                             // skip separator before first digit
    emitter.instruction("cmp x14, #0");                                         // check if current group is exhausted
    emitter.instruction("b.ne __rt_nf_no_sep");                                 // group not done, no separator yet
    emitter.instruction("ldr x9, [sp, #32]");                                   // thousands separator pointer
    emitter.instruction("ldr x1, [sp, #40]");                                   // thousands separator length
    emitter.label("__rt_nf_sep_copy");
    emitter.instruction("cbz x1, __rt_nf_no_sep_reset");                        // every separator byte is written
    emitter.instruction("ldrb w2, [x9], #1");                                   // load one separator byte
    emitter.instruction("strb w2, [x10], #1");                                  // append it to the output
    emitter.instruction("sub x1, x1, #1");                                      // one byte fewer
    emitter.instruction("b __rt_nf_sep_copy");                                  // copy the next byte
    emitter.label("__rt_nf_no_sep_reset");
    emitter.instruction("mov x14, #3");                                         // reset group counter for next 3 digits

    emitter.label("__rt_nf_no_sep");
    emitter.instruction("ldrb w9, [x15, x16]");                                 // load next integer digit from source
    emitter.instruction("strb w9, [x10], #1");                                  // write digit to output, advance dest
    emitter.instruction("add x16, x16, #1");                                    // advance source index
    emitter.instruction("sub x14, x14, #1");                                    // decrement group counter
    emitter.instruction("b __rt_nf_copy_int");                                  // continue copying integer digits

    // -- copy decimal part, replacing '.' with custom separator --
    emitter.label("__rt_nf_decimal");
    emitter.instruction("add x15, x15, x13");                                   // advance source past integer digits
    emitter.label("__rt_nf_copy_dec");
    emitter.instruction("cbz x12, __rt_nf_done");                               // if no decimal chars remain, done
    emitter.instruction("ldrb w9, [x15], #1");                                  // load next decimal char, advance source
    emitter.instruction("cmp w9, #46");                                         // check if it's '.' (snprintf decimal point)
    emitter.instruction("b.ne __rt_nf_dec_store");                              // if not the point, store as-is
    emitter.instruction("ldr x1, [sp, #16]");                                   // decimal separator pointer
    emitter.instruction("ldr x2, [sp, #24]");                                   // decimal separator length
    emitter.label("__rt_nf_point_copy");
    emitter.instruction("cbz x2, __rt_nf_dec_next");                            // every separator byte is written
    emitter.instruction("ldrb w9, [x1], #1");                                   // load one separator byte
    emitter.instruction("strb w9, [x10], #1");                                  // append it to the output
    emitter.instruction("sub x2, x2, #1");                                      // one byte fewer
    emitter.instruction("b __rt_nf_point_copy");                                // copy the next byte
    emitter.label("__rt_nf_dec_store");
    emitter.instruction("strb w9, [x10], #1");                                  // write char to output, advance dest
    emitter.label("__rt_nf_dec_next");
    emitter.instruction("sub x12, x12, #1");                                    // decrement remaining chars
    emitter.instruction("b __rt_nf_copy_dec");                                  // continue copying decimal part

    // -- finalize: compute length and publish the written bytes --
    emitter.label("__rt_nf_done");
    emitter.instruction("ldr x9, [sp, #96]");                                   // requested decimals
    emitter.instruction(&format!("subs x9, x9, #{}", MAX_FORMAT_PRECISION));    // zeros past the snprintf cap = decimals - cap
    emitter.instruction("b.le __rt_nf_zero_done");                              // nothing to append
    emitter.instruction("mov w11, #48");                                        // ASCII '0'
    emitter.label("__rt_nf_zero_loop");
    emitter.instruction("strb w11, [x10], #1");                                 // append one trailing zero decimal
    emitter.instruction("subs x9, x9, #1");                                     // one fewer zero to append
    emitter.instruction("b.ne __rt_nf_zero_loop");                              // append the rest
    emitter.label("__rt_nf_zero_done");
    emitter.instruction("ldr x1, [sp, #72]");                                   // load result start pointer
    emitter.instruction("sub x2, x10, x1");                                     // result length = dest_end - dest_start
    emitter.instruction("bl __rt_concat_publish");                              // advance the concat scratch offset only for scratch-backed results

    // -- restore frame and return --
    emitter.instruction("ldp x29, x30, [sp, #112]");                            // restore frame pointer and return address
    emitter.instruction("add sp, sp, #1536");                                   // deallocate stack frame
    emitter.instruction("ret");                                                 // return to caller
}

/// ARM64 implementation of the `__rt_number_format` runtime helper.
fn emit_number_format_linux_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: number_format ---");
    emitter.label_global("__rt_number_format");

    emitter.instruction("push rbp");                                            // preserve the caller frame pointer before reserving local number_format() scratch space
    emitter.instruction("mov rbp, rsp");                                        // establish a stable frame base for the raw snprintf buffer, mini format string, and concat-buffer state
    emitter.instruction("push rbx");                                            // preserve the concat-buffer destination cursor across the local formatting and copy loops
    emitter.instruction("push r12");                                            // preserve the concat-buffer start pointer for the final x86_64 string return pair
    emitter.instruction("push r13");                                            // preserve one more callee-saved register so the frame stays 16-byte aligned for the SysV snprintf call
    emitter.instruction("sub rsp, 1512");                                       // reserve local storage; the four 8-byte saves above plus this sub leave rsp 0-mod-16 (1536) before the SysV snprintf call
    emitter.instruction("mov QWORD PTR [rbp - 56], rdi");                       // preserve the requested decimal count across the intermediate formatting and copy loops
    emitter.instruction("mov QWORD PTR [rbp - 48], rsi");                       // preserve the decimal separator pointer
    emitter.instruction("mov QWORD PTR [rbp - 32], rdx");                       // preserve the decimal separator length
    emitter.instruction("mov QWORD PTR [rbp - 40], rcx");                       // preserve the thousands separator pointer
    emitter.instruction("mov QWORD PTR [rbp - 96], r8");                        // preserve the thousands separator length
    emitter.instruction("movsd QWORD PTR [rbp - 128], xmm0");                   // park the caller's number so the pre-round libm calls cannot lose it

    // -- round with PHP_ROUND_HALF_UP exactly like round(), negative $decimals included --
    emitter.instruction("cmp QWORD PTR [rbp - 56], 0");                         // a negative precision always rounds
    emitter.instruction("jl __rt_nf_round_linux_x86_64");                       // round left of the point
    emitter.instruction("movq rax, xmm0");                                      // inspect the double bits
    emitter.instruction("shl rax, 1");                                          // drop the sign
    emitter.instruction("mov rcx, 0x8660000000000000");                         // 2^52 with its sign shifted out
    emitter.instruction("cmp rax, rcx");                                        // is there a fraction left to round?
    emitter.instruction("jae __rt_nf_rounded_linux_x86_64");                    // no: php prints such a number as it is
    emitter.label("__rt_nf_round_linux_x86_64");
    emitter.instruction("mov rdi, QWORD PTR [rbp - 56]");                       // precision is the requested decimals count
    emitter.instruction("mov esi, 1");                                          // PHP_ROUND_HALF_UP
    emitter.instruction("call __rt_round_mode");                                // xmm0 = round($num, $decimals); the number is still in xmm0
    emitter.label("__rt_nf_rounded_linux_x86_64");

    // -- php prints no sign on a zero or a non-finite result --
    emitter.instruction("movsd QWORD PTR [rbp - 128], xmm0");                   // publish the rounded number for snprintf
    emitter.instruction("movq rax, xmm0");                                      // inspect the rounded double's bits
    emitter.instruction("shl rax, 1");                                          // shift the sign out: zero is left with all bits clear
    emitter.instruction("jz __rt_nf_drop_sign_linux_x86_64");                   // a zero of either sign prints as 0
    emitter.instruction("mov rcx, 0xffe0000000000000");                         // +INF with its sign shifted out
    emitter.instruction("cmp rax, rcx");                                        // is the result infinite or NAN?
    emitter.instruction("jb __rt_nf_sign_ready_linux_x86_64");                  // a finite non-zero number keeps its sign
    emitter.label("__rt_nf_drop_sign_linux_x86_64");
    emitter.instruction("shr rax, 1");                                          // shift back with the sign bit clear
    emitter.instruction("mov QWORD PTR [rbp - 128], rax");                      // keep the magnitude only, so -0 prints as 0
    emitter.label("__rt_nf_sign_ready_linux_x86_64");
    emitter.instruction("cmp QWORD PTR [rbp - 56], 0");                         // did rounding consume a negative precision?
    emitter.instruction("jge __rt_nf_precision_ready_linux_x86_64");            // a non-negative precision goes straight to snprintf
    emitter.instruction("mov QWORD PTR [rbp - 56], 0");                         // a value rounded left of the point prints no decimals
    emitter.label("__rt_nf_precision_ready_linux_x86_64");

    emitter.instruction("mov BYTE PTR [rbp - 72], 37");                         // seed the mini format string with the leading '%' introducer
    emitter.instruction("mov BYTE PTR [rbp - 71], 46");                         // append the '.' precision introducer to the mini format string
    emitter.instruction("mov r8, QWORD PTR [rbp - 56]");                        // reload the now non-negative decimal count before converting it to ASCII
    emitter.instruction(&format!("cmp r8, {}", MAX_FORMAT_PRECISION));          // cap the precision at what the raw buffer can hold
    emitter.instruction("jle __rt_nf_precision_capped_linux_x86_64");           // keep the requested precision when it already fits
    emitter.instruction(&format!("mov r8, {}", MAX_FORMAT_PRECISION));          // clamp an over-wide precision to the buffer limit
    emitter.label("__rt_nf_precision_capped_linux_x86_64");
    emitter.instruction("mov rax, r8");                                         // split the precision into four ASCII digits
    emitter.instruction("xor rdx, rdx");                                        // clear the high dividend half before the digit split
    emitter.instruction("mov r9, 1000");                                        // the first digit-split divisor
    emitter.instruction("div r9");                                              // rax = thousands digit, rdx = precision below one thousand
    emitter.instruction("add al, 48");                                          // convert the thousands digit to ASCII
    emitter.instruction("mov BYTE PTR [rbp - 70], al");                         // append the thousands precision digit to the mini format string
    emitter.instruction("mov rax, rdx");                                        // carry the remainder into the next division
    emitter.instruction("xor rdx, rdx");                                        // clear the high dividend half before the next digit split
    emitter.instruction("mov r9, 100");                                         // the second digit-split divisor
    emitter.instruction("div r9");                                              // rax = hundreds digit, rdx = precision below one hundred
    emitter.instruction("add al, 48");                                          // convert the hundreds digit to ASCII
    emitter.instruction("mov BYTE PTR [rbp - 69], al");                         // append the hundreds precision digit to the mini format string
    emitter.instruction("mov rax, rdx");                                        // carry the remainder into the last division
    emitter.instruction("xor rdx, rdx");                                        // clear the high dividend half before the last digit split
    emitter.instruction("mov r9, 10");                                          // the last digit-split divisor
    emitter.instruction("div r9");                                              // rax = tens digit, rdx = units digit
    emitter.instruction("add al, 48");                                          // convert the tens digit to ASCII
    emitter.instruction("mov BYTE PTR [rbp - 68], al");                         // append the tens precision digit to the mini format string
    emitter.instruction("add dl, 48");                                          // convert the units digit to ASCII
    emitter.instruction("mov BYTE PTR [rbp - 67], dl");                         // append the units precision digit to the mini format string
    emitter.instruction("mov BYTE PTR [rbp - 66], 102");                        // append the trailing 'f' format type so snprintf renders a fixed-point decimal string
    emitter.instruction("mov BYTE PTR [rbp - 65], 0");                          // null-terminate the mini format string before handing it to snprintf
    emitter.instruction("lea rdi, [rbp - 1536]");                               // point snprintf at the fixed local raw-decimal buffer that will be post-processed for thousands separators
    emitter.instruction(&format!("mov esi, {}", RAW_BUFFER_BYTES));             // bound the raw-decimal buffer before the variadic snprintf call
    emitter.instruction("lea rdx, [rbp - 72]");                                 // pass the mini format string to snprintf as the fixed-point format pointer
    emitter.instruction("movsd xmm0, QWORD PTR [rbp - 128]");                   // reload the number, which the pre-round path may have replaced
    emitter.instruction("mov eax, 1");                                          // advertise one live SIMD variadic register because the formatted number is passed in xmm0 on SysV x86_64
    emitter.bl_c("snprintf");                                                   // render the raw fixed-point decimal string into the local snprintf buffer
    emitter.instruction(&format!("cmp rax, {}", RAW_BUFFER_BYTES - 1));         // snprintf reports the untruncated length, which may exceed the buffer
    emitter.instruction("jle __rt_nf_raw_len_ok_linux_x86_64");                 // keep the reported length when it actually fits
    emitter.instruction(&format!("mov rax, {}", RAW_BUFFER_BYTES - 1));         // never scan past the raw buffer for a truncated result
    emitter.label("__rt_nf_raw_len_ok_linux_x86_64");
    emitter.instruction("mov QWORD PTR [rbp - 64], rax");                       // preserve the raw snprintf byte count before the thousands-separator pass consumes caller-saved registers
    emitter.instruction("lea r10, [rbp - 1536]");                               // point at the raw snprintf output to count its integer digits
    emitter.instruction("cmp BYTE PTR [r10], 45");                              // does the raw number start with a minus sign?
    emitter.instruction("jne __rt_nf_presize_scan_linux_x86_64");               // no sign to skip
    emitter.instruction("add r10, 1");                                          // skip the sign for the integer digit count
    emitter.label("__rt_nf_presize_scan_linux_x86_64");
    emitter.instruction("xor esi, esi");                                        // integer digit counter
    emitter.label("__rt_nf_presize_loop_linux_x86_64");
    emitter.instruction("movzx eax, BYTE PTR [r10 + rsi]");                     // next raw byte
    emitter.instruction("cmp al, 46");                                          // decimal point ends the integer digits?
    emitter.instruction("je __rt_nf_presize_done_linux_x86_64");                // yes → the integer digit count is known
    emitter.instruction("test al, al");                                         // the terminator ends a number without decimals
    emitter.instruction("jz __rt_nf_presize_done_linux_x86_64");                // stop at the terminator
    emitter.instruction("add rsi, 1");                                          // count one more integer digit
    emitter.instruction("jmp __rt_nf_presize_loop_linux_x86_64");               // scan the next byte
    emitter.label("__rt_nf_presize_done_linux_x86_64");
    emitter.instruction("mov r8, QWORD PTR [rbp - 64]");                        // start from the raw length
    emitter.instruction("cmp al, 46");                                          // did the integer digits end at a decimal point?
    emitter.instruction("jne __rt_nf_presize_nodot_linux_x86_64");              // no decimals: there is no point to replace
    emitter.instruction("add r8, QWORD PTR [rbp - 32]");                        // the separator takes the place of the point
    emitter.instruction("sub r8, 1");                                           // drop the point snprintf wrote
    emitter.label("__rt_nf_presize_nodot_linux_x86_64");
    emitter.instruction("test rsi, rsi");                                       // are there integer digits to group?
    emitter.instruction("jz __rt_nf_presize_nosep_linux_x86_64");               // nothing to group
    emitter.instruction("lea rax, [rsi - 1]");                                  // one separator between each pair of three-digit groups
    emitter.instruction("xor edx, edx");                                        // clear the high dividend half
    emitter.instruction("mov r9d, 3");                                          // group size
    emitter.instruction("div r9");                                              // rax = separator count = (digits - 1) / 3
    emitter.instruction("imul rax, QWORD PTR [rbp - 96]");                      // bytes taken by every separator
    emitter.instruction("add r8, rax");                                         // add the separators to the reservation
    emitter.label("__rt_nf_presize_nosep_linux_x86_64");
    emitter.instruction("mov rcx, QWORD PTR [rbp - 56]");                       // requested decimals
    emitter.instruction(&format!("sub rcx, {}", MAX_FORMAT_PRECISION));         // zeros past the cap = decimals - cap
    emitter.instruction("jle __rt_nf_presize_noextra_linux_x86_64");            // no zeros past the snprintf cap
    emitter.instruction("add r8, rcx");                                         // add the zeros the helper appends itself
    emitter.label("__rt_nf_presize_noextra_linux_x86_64");
    emitter.instruction("mov rax, r8");                                         // reserve EXACTLY the final length
    abi::emit_symbol_address(emitter, "r9", "_heap_max");
    emitter.instruction("cmp rax, QWORD PTR [r9]");                             // can the allocator ever hold the formatted result?
    emitter.instruction("jbe __rt_nf_reserve_fits_linux_x86_64");               // yes: take the ordinary reservation
    emitter.instruction("call __rt_heap_alloc");                                // no: the allocator raises php's "Allowed memory size" fatal and does not return
    emitter.label("__rt_nf_reserve_fits_linux_x86_64");
    emitter.instruction("call __rt_concat_reserve");                            // reserve scratch or heap storage for the grouped number
    emitter.instruction("mov rbx, rax");                                        // compute the destination cursor where the formatted output will begin
    emitter.instruction("mov r12, rbx");                                        // preserve the reserved start pointer for the final x86_64 string return pair
    emitter.instruction("lea r10, [rbp - 1536]");                               // point at the raw snprintf output buffer before scanning for a leading minus sign and decimal point
    emitter.instruction("mov rcx, QWORD PTR [rbp - 64]");                       // reload the raw snprintf byte count before splitting the integer and decimal parts
    emitter.instruction("movzx eax, BYTE PTR [r10]");                           // peek at the first raw formatted byte to detect a leading minus sign
    emitter.instruction("cmp al, 45");                                          // is the first raw formatted byte the leading '-' sign?
    emitter.instruction("jne __rt_nf_count_linux_x86_64");                      // skip the sign-copy fast path when the formatted number is non-negative
    emitter.instruction("mov BYTE PTR [rbx], al");                              // copy the leading minus sign into the concat buffer before processing the remaining digits
    emitter.instruction("add rbx, 1");                                          // advance the concat-buffer destination cursor after copying the leading minus sign
    emitter.instruction("add r10, 1");                                          // advance the raw formatted cursor past the copied leading minus sign
    emitter.instruction("sub rcx, 1");                                          // decrement the remaining raw formatted byte count after removing the leading minus sign

    emitter.label("__rt_nf_count_linux_x86_64");
    emitter.instruction("mov r11, r10");                                        // preserve the start of the integer digit run before scanning forward to the decimal point
    emitter.instruction("xor esi, esi");                                        // start counting integer digits from zero before the decimal-point scan
    emitter.label("__rt_nf_count_loop_linux_x86_64");
    emitter.instruction("test rcx, rcx");                                       // have all remaining raw formatted bytes already been scanned for the decimal point?
    emitter.instruction("jz __rt_nf_count_done_linux_x86_64");                  // stop scanning once the raw formatted string has been fully consumed
    emitter.instruction("movzx eax, BYTE PTR [r10 + rsi]");                     // load the next raw formatted byte from the candidate integer-digit run
    emitter.instruction("cmp al, 46");                                          // is the current raw formatted byte the '.' decimal-point separator from snprintf?
    emitter.instruction("je __rt_nf_count_done_linux_x86_64");                  // stop counting integer digits once the decimal-point separator is reached
    emitter.instruction("add rsi, 1");                                          // count one more integer digit before continuing the decimal-point scan
    emitter.instruction("sub rcx, 1");                                          // decrement the remaining raw formatted byte count after consuming one integer digit
    emitter.instruction("jmp __rt_nf_count_loop_linux_x86_64");                 // continue scanning the integer digit run until the decimal point or end of string is reached

    emitter.label("__rt_nf_count_done_linux_x86_64");
    emitter.instruction("xor edi, edi");                                        // start copying integer digits from logical index zero before inserting thousands separators
    emitter.instruction("mov rax, rsi");                                        // copy the integer-digit count into the dividend register before computing the leading group width
    emitter.instruction("xor edx, edx");                                        // clear the high dividend half before dividing the integer-digit count by the fixed group size
    emitter.instruction("mov r9d, 3");                                          // load the fixed thousands-group width into a scratch divisor register without clobbering the remaining-byte counter
    emitter.instruction("div r9");                                              // divide the integer-digit count by three so the remainder becomes the leading-group width
    emitter.instruction("mov r8, rdx");                                         // preserve the leading-group width remainder before the integer-copy loop mutates general-purpose registers
    emitter.instruction("test r8, r8");                                         // did the integer-digit count divide evenly into 3-digit groups?
    emitter.instruction("jnz __rt_nf_copy_int_linux_x86_64");                   // keep the remainder-derived leading-group width when the first group is shorter than three digits
    emitter.instruction("mov r8, 3");                                           // default the leading-group width to three digits when the integer-digit count is an exact multiple of three

    emitter.label("__rt_nf_copy_int_linux_x86_64");
    emitter.instruction("cmp rdi, rsi");                                        // have all integer digits already been copied into the concat buffer?
    emitter.instruction("jge __rt_nf_decimal_linux_x86_64");                    // move on to the decimal-part copy once the integer digit run has been fully emitted
    emitter.instruction("test rdi, rdi");                                       // is the current integer digit still part of the leading group?
    emitter.instruction("jz __rt_nf_no_sep_linux_x86_64");                      // skip separator insertion before the first emitted integer digit
    emitter.instruction("test r8, r8");                                         // has the current thousands group been exhausted exactly at this copy position?
    emitter.instruction("jnz __rt_nf_no_sep_linux_x86_64");                     // skip separator insertion until the current thousands group has been exhausted
    emitter.instruction("mov r9, QWORD PTR [rbp - 40]");                        // thousands separator pointer
    emitter.instruction("mov rax, QWORD PTR [rbp - 96]");                       // thousands separator length
    emitter.label("__rt_nf_sep_copy_linux_x86_64");
    emitter.instruction("test rax, rax");                                       // is every separator byte written?
    emitter.instruction("jz __rt_nf_no_sep_reset_linux_x86_64");                // the group boundary is done
    emitter.instruction("movzx edx, BYTE PTR [r9]");                            // load one separator byte
    emitter.instruction("mov BYTE PTR [rbx], dl");                              // append it to the output
    emitter.instruction("add r9, 1");                                           // advance the separator cursor
    emitter.instruction("add rbx, 1");                                          // advance the destination cursor
    emitter.instruction("sub rax, 1");                                          // one byte fewer
    emitter.instruction("jmp __rt_nf_sep_copy_linux_x86_64");                   // copy the next byte
    emitter.label("__rt_nf_no_sep_reset_linux_x86_64");
    emitter.instruction("mov r8, 3");                                           // reset the remaining width of the next thousands group after crossing a group boundary

    emitter.label("__rt_nf_no_sep_linux_x86_64");
    emitter.instruction("movzx eax, BYTE PTR [r11 + rdi]");                     // load the next integer digit from the raw snprintf buffer
    emitter.instruction("mov BYTE PTR [rbx], al");                              // append the next integer digit to the concat buffer
    emitter.instruction("add rbx, 1");                                          // advance the concat-buffer destination cursor after copying one integer digit
    emitter.instruction("add rdi, 1");                                          // advance the logical integer-digit index after copying one integer digit
    emitter.instruction("sub r8, 1");                                           // consume one slot from the current thousands-group width after copying one integer digit
    emitter.instruction("jmp __rt_nf_copy_int_linux_x86_64");                   // continue copying integer digits until the full integer run has been emitted

    emitter.label("__rt_nf_decimal_linux_x86_64");
    emitter.instruction("add r11, rsi");                                        // advance the raw formatted cursor to the first decimal-part byte after the integer run
    emitter.label("__rt_nf_copy_dec_linux_x86_64");
    emitter.instruction("test rcx, rcx");                                       // have all remaining decimal-part bytes already been copied into the concat buffer?
    emitter.instruction("jz __rt_nf_done_linux_x86_64");                        // finish once the full decimal part has been copied or omitted
    emitter.instruction("movzx eax, BYTE PTR [r11]");                           // load the next raw decimal-part byte before checking whether it is the snprintf decimal point
    emitter.instruction("add r11, 1");                                          // advance the raw formatted cursor after loading one decimal-part byte
    emitter.instruction("cmp al, 46");                                          // is the current decimal-part byte the '.' decimal-point separator emitted by snprintf?
    emitter.instruction("jne __rt_nf_store_dec_linux_x86_64");                  // copy bytes other than the point as they are
    emitter.instruction("mov r9, QWORD PTR [rbp - 48]");                        // decimal separator pointer
    emitter.instruction("mov rdx, QWORD PTR [rbp - 32]");                       // decimal separator length
    emitter.label("__rt_nf_point_copy_linux_x86_64");
    emitter.instruction("test rdx, rdx");                                       // is every separator byte written?
    emitter.instruction("jz __rt_nf_dec_next_linux_x86_64");                    // the point is replaced
    emitter.instruction("movzx eax, BYTE PTR [r9]");                            // load one separator byte
    emitter.instruction("mov BYTE PTR [rbx], al");                              // append it to the output
    emitter.instruction("add r9, 1");                                           // advance the separator cursor
    emitter.instruction("add rbx, 1");                                          // advance the destination cursor
    emitter.instruction("sub rdx, 1");                                          // one byte fewer
    emitter.instruction("jmp __rt_nf_point_copy_linux_x86_64");                 // copy the next byte
    emitter.label("__rt_nf_store_dec_linux_x86_64");
    emitter.instruction("mov BYTE PTR [rbx], al");                              // append the current decimal-part byte to the concat buffer after any separator translation
    emitter.instruction("add rbx, 1");                                          // advance the concat-buffer destination cursor after copying one decimal-part byte
    emitter.label("__rt_nf_dec_next_linux_x86_64");
    emitter.instruction("sub rcx, 1");                                          // decrement the remaining raw decimal-part byte count after copying one byte
    emitter.instruction("jmp __rt_nf_copy_dec_linux_x86_64");                   // continue copying the decimal part until every remaining raw byte has been emitted

    emitter.label("__rt_nf_done_linux_x86_64");
    emitter.instruction("mov r8, QWORD PTR [rbp - 56]");                        // requested decimals
    emitter.instruction(&format!("sub r8, {}", MAX_FORMAT_PRECISION));          // zeros past the snprintf cap = decimals - cap
    emitter.instruction("jle __rt_nf_zero_done_linux_x86_64");                  // nothing to append
    emitter.label("__rt_nf_zero_loop_linux_x86_64");
    emitter.instruction("mov BYTE PTR [rbx], 48");                              // append one trailing zero decimal
    emitter.instruction("add rbx, 1");                                          // advance the destination cursor
    emitter.instruction("sub r8, 1");                                           // one fewer zero to append
    emitter.instruction("jnz __rt_nf_zero_loop_linux_x86_64");                  // append the rest
    emitter.label("__rt_nf_zero_done_linux_x86_64");
    emitter.instruction("mov rax, r12");                                        // return the reserved start pointer of the formatted number in the primary x86_64 string result register
    emitter.instruction("mov rdx, rbx");                                        // copy the destination end cursor so the final formatted-string length can be derived
    emitter.instruction("sub rdx, rax");                                        // derive the formatted-string length from the destination start and end cursors
    emitter.instruction("call __rt_concat_publish");                            // advance the concat scratch offset only for scratch-backed results
    emitter.instruction("add rsp, 1512");                                       // release the local raw-buffer and mini-format scratch space before restoring callee-saved registers
    emitter.instruction("pop r13");                                             // restore the callee-saved register kept only to preserve the frame's 16-byte alignment
    emitter.instruction("pop r12");                                             // restore the saved concat-buffer start register after the x86_64 number_format() helper finishes
    emitter.instruction("pop rbx");                                             // restore the saved concat-buffer destination cursor register after the x86_64 number_format() helper finishes
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer before returning the x86_64 formatted string pair
    emitter.instruction("ret");                                                 // return the formatted string pointer and length in the standard x86_64 string result registers
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::{Platform, Target};

    /// Both arches round once, format once and run the same stages: an edit that drops a
    /// stage of one arch leaves it assembling, so only the emitted text can tell.
    #[test]
    fn number_format_helper_has_every_stage_on_both_arches() {
        for target in [
            Target::new(Platform::MacOS, Arch::AArch64),
            Target::new(Platform::Linux, Arch::X86_64),
        ] {
            let mut emitter = Emitter::new(target);
            emit_number_format(&mut emitter);
            let asm = emitter.output();
            let count = |needle: &str| asm.lines().filter(|line| line.contains(needle)).count();
            assert_eq!(count("snprintf"), 1, "{target:?}");
            assert_eq!(count("__rt_round_mode"), 1, "{target:?}");
            assert_eq!(count("__rt_concat_reserve"), 1, "{target:?}");
            assert_eq!(count("__rt_concat_publish"), 1, "{target:?}");
            // The four precision digits and the '%', '.', 'f', NUL around them.
            let format_bytes = count("mov BYTE PTR [rbp - 6") + count("mov BYTE PTR [rbp - 7")
                + count("strb w9, [sp, #6") + count("strb w9, [sp, #70]")
                + count("strb wzr, [sp, #71]") + count("strb w11, [sp, #6")
                + count("strb w12, [sp, #6") + count("strb w13, [sp, #6")
                + count("strb w14, [sp, #6");
            assert_eq!(format_bytes, 8, "{target:?}");
        }
    }
}
