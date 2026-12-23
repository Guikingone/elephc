//! Purpose:
//! Emits the `__rt_strtotime` and `__rt_date_resolve` runtime entries. Both are thin, aligned
//! trampolines into the `elephc-tz` bridge, which owns php's whole date-string grammar (a Rust
//! port of timelib); no parsing happens in generated assembly any more.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via `crate::codegen_support::runtime::system`.
//!
//! Key details:
//! - `__rt_strtotime`: `x1=ptr, x2=len, x0=baseTimestamp, x3=has_base → x0=timestamp, x1=success flag`
//!   (x86_64: `rdi=ptr, rsi=len, rdx=base, rcx=has_base → rax, rdx=success flag`). The flag is `1`
//!   on success and `0` on a parse failure, which leaves the `i64::MIN` sentinel in the value; callers
//!   decide on the flag, never on the value (`i64::MIN` is itself a timestamp php returns).
//! - `__rt_date_resolve`: `x1=ptr, x2=len → x1/x2 = php's "Failed to parse time string (...)"
//!   message` (empty when the string parses); x86_64 `rdi/rsi → rax/rdx`.
//! - The bridge entries are late-bound through the `_elephc_strtotime_fn` /
//!   `_elephc_date_resolve_fn` slots that the call sites publish (see
//!   `crate::codegen_support::strtotime_bridge`), so a program that never parses a date never
//!   references the bridge symbols.
//! - `__rt_tz_init_utc` runs first so an unset default zone is UTC, exactly like php.

use crate::codegen_support::abi;
use crate::codegen_support::{emit::Emitter, platform::Arch};

/// Emits both trampolines for the active target.
pub(crate) fn emit_strtotime(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => {
            emit_strtotime_aarch64(emitter);
            emit_error_aarch64(emitter);
        }
        Arch::X86_64 => {
            emit_strtotime_x86_64(emitter);
            emit_error_x86_64(emitter);
        }
    }
}

/// AArch64 `__rt_strtotime`: parks the arguments, defaults the zone, calls the bridge with the
/// C signature `(ptr, len, base, has_base, *out) -> i32`.
fn emit_strtotime_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: strtotime (elephc-tz bridge trampoline) ---");
    emitter.label_global("__rt_strtotime");
    emitter.instruction("sub sp, sp, #64");                                     // allocate frame: 4 argument slots, the result slot and the saved pair
    emitter.instruction("stp x29, x30, [sp, #48]");                             // save frame pointer and return address
    emitter.instruction("add x29, sp, #48");                                    // new frame pointer
    emitter.instruction("stp x1, x2, [sp, #0]");                                // park the string pointer and length across the zone default
    emitter.instruction("stp x0, x3, [sp, #16]");                               // park the base timestamp and has-base flag
    emitter.instruction("bl __rt_tz_init_utc");                                 // default the timezone to UTC on first use (PHP-compatible) unless already set
    emitter.instruction("ldp x0, x1, [sp, #0]");                                // C arg 0/1: string pointer, string length
    emitter.instruction("ldp x2, x3, [sp, #16]");                               // C arg 2/3: base timestamp, has-base flag
    abi::emit_load_symbol_to_reg(emitter, "x9", "_php_tz_is_utc", 0);
    emitter.instruction("orr w3, w3, w9, lsl #1");                              // flag bit 1: the default zone is UTC
    emitter.instruction("add x4, sp, #32");                                     // C arg 4: where the bridge stores the timestamp
    abi::emit_load_symbol_to_reg(emitter, "x9", "_elephc_strtotime_fn", 0);
    emitter.instruction("blr x9");                                              // call elephc_strtotime through the published slot
    emitter.instruction("mov w1, w0");                                          // success flag (1 parsed / 0 false) in the second result register
    emitter.instruction("ldr x0, [sp, #32]");                                   // timestamp (i64::MIN sentinel on failure)
    emitter.instruction("ldp x29, x30, [sp, #48]");                             // restore frame pointer and return address
    emitter.instruction("add sp, sp, #64");                                     // release the frame
    emitter.instruction("ret");                                                 // x0 = timestamp, x1 = success flag
}

/// x86_64 `__rt_strtotime`: same shape; the integer argument registers already match the C ABI.
fn emit_strtotime_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: strtotime (elephc-tz bridge trampoline) ---");
    emitter.label_global("__rt_strtotime");
    emitter.instruction("push rbp");                                            // save caller frame pointer
    emitter.instruction("mov rbp, rsp");                                        // establish frame pointer (rsp is now 16-aligned)
    emitter.instruction("sub rsp, 48");                                         // 4 argument slots plus the result slot, keeping 16-byte alignment
    emitter.instruction("mov QWORD PTR [rbp - 8], rdi");                        // park the string pointer across the zone default
    emitter.instruction("mov QWORD PTR [rbp - 16], rsi");                       // park the string length
    emitter.instruction("mov QWORD PTR [rbp - 24], rdx");                       // park the base timestamp
    emitter.instruction("mov QWORD PTR [rbp - 32], rcx");                       // park the has-base flag
    emitter.instruction("call __rt_tz_init_utc");                               // default the timezone to UTC on first use (PHP-compatible) unless already set
    emitter.instruction("mov rdi, QWORD PTR [rbp - 8]");                        // C arg 0: string pointer
    emitter.instruction("mov rsi, QWORD PTR [rbp - 16]");                       // C arg 1: string length
    emitter.instruction("mov rdx, QWORD PTR [rbp - 24]");                       // C arg 2: base timestamp
    emitter.instruction("mov rcx, QWORD PTR [rbp - 32]");                       // C arg 3: has-base flag
    abi::emit_load_symbol_to_reg(emitter, "rax", "_php_tz_is_utc", 0);
    emitter.instruction("lea rcx, [rcx + rax * 2]");                            // flag bit 1: the default zone is UTC
    emitter.instruction("lea r8, [rbp - 40]");                                  // C arg 4: where the bridge stores the timestamp
    abi::emit_load_symbol_to_reg(emitter, "rax", "_elephc_strtotime_fn", 0);
    emitter.instruction("call rax");                                            // call elephc_strtotime through the published slot
    emitter.instruction("mov edx, eax");                                        // success flag (1 parsed / 0 false) in the second result register
    emitter.instruction("mov rax, QWORD PTR [rbp - 40]");                       // timestamp (i64::MIN sentinel on failure)
    emitter.instruction("mov rsp, rbp");                                        // release the frame
    emitter.instruction("pop rbp");                                             // restore caller frame pointer
    emitter.instruction("ret");                                                 // rax = timestamp, rdx = success flag
}

/// AArch64 `__rt_date_resolve`: request in, the bridge's C answer copied into an owned string.
fn emit_error_aarch64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: date_resolve (php's DateTime parse diagnostic) ---");
    emitter.label_global("__rt_date_resolve");
    emitter.instruction("sub sp, sp, #16");                                     // allocate the frame
    emitter.instruction("stp x29, x30, [sp]");                                  // save frame pointer and return address
    emitter.instruction("mov x29, sp");                                         // new frame pointer
    emitter.instruction("mov x0, x1");                                          // C arg 0: string pointer
    emitter.instruction("mov x1, x2");                                          // C arg 1: string length
    abi::emit_load_symbol_to_reg(emitter, "x9", "_elephc_date_resolve_fn", 0);
    emitter.instruction("blr x9");                                              // call elephc_date_resolve through the published slot
    emitter.instruction("bl __rt_cstr_to_str");                                 // copy the thread-local C answer into an owned elephc string
    emitter.instruction("ldp x29, x30, [sp]");                                  // restore frame pointer and return address
    emitter.instruction("add sp, sp, #16");                                     // release the frame
    emitter.instruction("ret");                                                 // x1 = answer pointer, x2 = answer length
}

/// x86_64 `__rt_date_resolve`.
fn emit_error_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: date_resolve (php's DateTime parse diagnostic) ---");
    emitter.label_global("__rt_date_resolve");
    emitter.instruction("push rbp");                                            // save caller frame pointer (also 16-aligns rsp for the calls)
    emitter.instruction("mov rbp, rsp");                                        // establish frame pointer
    abi::emit_load_symbol_to_reg(emitter, "rax", "_elephc_date_resolve_fn", 0);
    emitter.instruction("call rax");                                            // call elephc_date_resolve through the published slot (rdi/rsi already hold ptr/len)
    emitter.instruction("call __rt_cstr_to_str");                               // copy the thread-local C answer into an owned elephc string
    emitter.instruction("pop rbp");                                             // restore caller frame pointer
    emitter.instruction("ret");                                                 // rax = answer pointer, rdx = answer length
}
