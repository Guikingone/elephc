//! Purpose:
//! Emits the display_errors routing shared by every runtime fatal report: the one-shot
//! `__rt_fatal_route_enable` switch the report entry points call, and the raw-syscall
//! `__rt_fatal_raw_write` the frame-reader-less uncaught paths use.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` for the helper emission.
//! - `__rt_report_uncaught_exception` and `__rt_memory_fatal_report` call the switch once the
//!   output buffers are settled; `lower_inst/exceptions.rs` calls the raw writer.
//!
//! Key details:
//! - php sends a fatal through the same display_errors decision as a warning: `1` writes it to the
//!   output layer (stdout, or the `--web` response body), `stderr` writes it to fd 2, `0` prints
//!   nothing. `_rt_display_errors` already holds that mode (compile-time `--ini`, runtime `ini_set`).
//! - `_rt_fatal_route` is the per-report translation read by `__rt_stdout_write`: 0 normal output
//!   path, 1 discard, 2 raw stderr. The report writers keep calling `__rt_stdout_write`, so this
//!   file never changes how a report's text or location is produced.
//! - Both helpers are leaves that clobber only caller-saved scratch registers (`x9`/`x10`,
//!   `r10`/`r11`), so they can run before the reports have built any frame.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;
use crate::codegen_support::abi;

/// Emits `__rt_fatal_route_enable` and `__rt_fatal_raw_write` for the target architecture.
///
/// A `--web` handler's report also goes to the server's log (`_rt_fatal_log`): enabling its route
/// opens the log line with php's `PHP ` prefix.
///
/// `__rt_fatal_route_enable` translates `_rt_display_errors` into `_rt_fatal_route`
/// (0 -> discard, 2 -> stderr, anything else -> the normal output layer).
/// `__rt_fatal_raw_write` writes `x1`/`rsi` (pointer) and `x2`/`rdx` (length) to the stream
/// the same mode selects, or nothing when display_errors is off.
pub fn emit_fatal_route(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_x86_64(emitter);
        return;
    }
    emitter.blank();
    emitter.comment("--- runtime: fatal_route (display_errors routing for fatals) ---");
    emitter.label_global("__rt_fatal_route_enable");
    abi::emit_load_symbol_to_reg(emitter, "x10", "_rt_display_errors", 0);
    emitter.instruction("mov x9, #0");                                          // route 0 = ordinary output layer (display_errors=1)
    emitter.instruction("cmp x10, #2");                                         // does php send the fatal to stderr?
    emitter.instruction("b.ne 1f");                                             // other modes are decided below
    emitter.instruction("mov x9, #2");                                          // route 2 = raw stderr write
    emitter.instruction("b 2f");                                                // publish the stderr route
    emitter.label("1");
    emitter.instruction("cbnz x10, 2f");                                        // display_errors=1 keeps the ordinary route
    emitter.instruction("mov x9, #1");                                          // route 1 = discard: display_errors=0 prints nothing
    emitter.label("2");
    emitter.instruction("mov x11, x9");                                         // the symbol load below borrows x9
    abi::emit_load_symbol_to_reg(emitter, "x10", "_rt_fatal_log", 0);
    emitter.instruction("cbz x10, 5f");                                         // no server log: the display route stands
    emitter.instruction("cmp x11, #2");                                         // already written to stderr?
    emitter.instruction("b.eq 5f");                                             // one copy is enough
    emitter.instruction("mov x10, #3");                                         // displayed (0) becomes 3, both; hidden (1) becomes 2, the log alone
    emitter.instruction("sub x11, x10, x11");                                   // the route of a logged report
    emitter.instruction("mov x0, #2");                                          // fd = stderr
    abi::emit_symbol_address(emitter, "x1", "_fatal_log_prefix");
    emitter.instruction("mov x2, #4");                                          // length of the `PHP ` prefix
    emitter.syscall(4);
    emitter.label("5");
    abi::emit_store_reg_to_symbol(emitter, "x11", "_rt_fatal_route", 0);        // publish the route __rt_stdout_write consults
    emitter.instruction("ret");                                                 // return to the report entry

    emitter.label_global("__rt_fatal_raw_write");
    abi::emit_load_symbol_to_reg(emitter, "x10", "_rt_display_errors", 0);
    emitter.instruction("cbz x10, 3f");                                         // display_errors=0 prints nothing
    emitter.instruction("mov x0, #1");                                          // fd = stdout for display_errors=1
    emitter.instruction("cmp x10, #2");                                         // does php send the fatal to stderr?
    emitter.instruction("b.ne 4f");                                             // keep stdout for the other modes
    emitter.instruction("mov x0, #2");                                          // fd = stderr for display_errors=stderr
    emitter.label("4");
    emitter.syscall(4);
    emitter.label("3");
    emitter.instruction("ret");                                                 // return to the caller, which exits next
}

/// Emits the x86_64 variants of the fatal routing helpers.
fn emit_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: fatal_route (display_errors routing for fatals) ---");
    emitter.label_global("__rt_fatal_route_enable");
    abi::emit_load_symbol_to_reg(emitter, "r10", "_rt_display_errors", 0);
    emitter.instruction("xor r11d, r11d");                                      // route 0 = ordinary output layer (display_errors=1)
    emitter.instruction("cmp r10, 2");                                          // does php send the fatal to stderr?
    emitter.instruction("jne 1f");                                              // other modes are decided below
    emitter.instruction("mov r11d, 2");                                         // route 2 = raw stderr write
    emitter.instruction("jmp 2f");                                              // publish the stderr route
    emitter.label("1");
    emitter.instruction("test r10, r10");                                       // display_errors=0 prints nothing
    emitter.instruction("jnz 2f");                                              // display_errors=1 keeps the ordinary route
    emitter.instruction("mov r11d, 1");                                         // route 1 = discard
    emitter.label("2");
    abi::emit_load_symbol_to_reg(emitter, "r10", "_rt_fatal_log", 0);
    emitter.instruction("test r10, r10");                                       // does the server log its fatals?
    emitter.instruction("jz 5f");                                               // no server log: the display route stands
    emitter.instruction("cmp r11, 2");                                          // already written to stderr?
    emitter.instruction("je 5f");                                               // one copy is enough
    emitter.instruction("neg r11");                                             // displayed (0) becomes 3, both; hidden (1) becomes 2, the log alone
    emitter.instruction("add r11, 3");                                          // the route of a logged report
    abi::emit_store_reg_to_symbol(emitter, "r11", "_rt_fatal_route", 0);
    emitter.instruction("mov edi, 2");                                          // fd = stderr
    abi::emit_symbol_address(emitter, "rsi", "_fatal_log_prefix");
    emitter.instruction("mov edx, 4");                                          // length of the `PHP ` prefix
    emitter.instruction("mov eax, 1");                                          // Linux x86_64 syscall 1 = write
    emitter.instruction("syscall");                                             // open the log line; it clobbers r11, already published
    emitter.instruction("ret");                                                 // return to the report entry
    emitter.label("5");
    abi::emit_store_reg_to_symbol(emitter, "r11", "_rt_fatal_route", 0);        // publish the route __rt_stdout_write consults
    emitter.instruction("ret");                                                 // return to the report entry

    emitter.label_global("__rt_fatal_raw_write");
    abi::emit_load_symbol_to_reg(emitter, "r10", "_rt_display_errors", 0);
    emitter.instruction("test r10, r10");                                       // display_errors=0 prints nothing
    emitter.instruction("jz 3f");                                               // skip the write
    emitter.instruction("mov edi, 1");                                          // fd = stdout for display_errors=1
    emitter.instruction("cmp r10, 2");                                          // does php send the fatal to stderr?
    emitter.instruction("jne 4f");                                              // keep stdout for the other modes
    emitter.instruction("mov edi, 2");                                          // fd = stderr for display_errors=stderr
    emitter.label("4");
    emitter.instruction("mov eax, 1");                                          // Linux x86_64 syscall 1 = write
    emitter.instruction("syscall");                                             // write rsi/rdx to the selected stream
    emitter.label("3");
    emitter.instruction("ret");                                                 // return to the caller, which exits next
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::{Platform, Target};

    /// Verifies both helpers are exported on every supported target and the switch reads the live mode.
    #[test]
    fn exports_both_helpers_on_every_target() {
        for (platform, arch) in [
            (Platform::MacOS, Arch::AArch64),
            (Platform::Linux, Arch::AArch64),
            (Platform::Linux, Arch::X86_64),
        ] {
            let mut emitter = Emitter::new(Target::new(platform, arch));
            emit_fatal_route(&mut emitter);
            let asm = emitter.output();
            assert!(asm.contains("__rt_fatal_route_enable:"), "{platform:?}/{arch:?}");
            assert!(asm.contains("__rt_fatal_raw_write:"), "{platform:?}/{arch:?}");
            assert!(asm.contains("_rt_display_errors"), "{platform:?}/{arch:?}");
            assert!(asm.contains("_rt_fatal_route"), "{platform:?}/{arch:?}");
        }
    }
}
