//! Purpose:
//! Emits `__rt_trace_first_record` and `__rt_trace_next_record`, the cursor every backtrace walker
//! uses over the activation records of the running stack and of the stacks that resumed it.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` via the exception runtime section.
//! - `debug_backtrace()` lowering, Throwable trace capture, the uncaught renderer and the eval
//!   backtrace bridge.
//!
//! Key details:
//! - A Generator or Fiber body runs on its own stack with its own `_exc_call_frame_top` chain,
//!   which ends at null. php links the resumed body to the frame that resumed it, so a walker
//!   continues with the chain its resumer parked when it switched away.
//! - The coroutine whose chain is being walked is kept in `_trace_walk_fiber`. Walks never nest:
//!   a frame reader materializes one frame and runs no PHP code.
//! - php runs its internal functions in C, so a trace names only the one user code called. A prelude
//!   body calling another prelude body has two records here: the cursor passes over an activation
//!   whose nearest enclosing PHP activation is compiler-supplied as well.
//! - A user function called by an internal one has no call site in php, which prints
//!   `[internal function]`: the cursor stores the line -1 in its record, and the readers' shared
//!   helpers leave the file and the line out. Only traces read that word of a user activation.
//! - Exception unwinding must not use this cursor: a stack's records are released on that stack.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;
use crate::codegen_support::runtime::fibers::{FIBER_CALLER_OFFSET, FIBER_OWN_CALL_FRAME_OFFSET};

/// The operand that marks the frame reader of a compiler-supplied PHP body.
const INTERNAL_READER_MARK: u32 = 0xE1EC;

/// Emits the instruction that opens the frame reader of a compiler-supplied PHP body: a load of a
/// scratch register no reader uses on entry, in a form elephc's own assembler encodes.
///
/// The marker is an instruction inside the reader, not a word before it: Mach-O dead stripping
/// moves every symbol on its own, so data placed ahead of the label belongs to another atom.
pub(crate) fn emit_internal_reader_mark(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => emitter.instruction(&format!("movz x17, #{INTERNAL_READER_MARK}")), // mark a compiler-supplied body's reader
        Arch::X86_64 => emitter.instruction(&format!("mov r11d, 0x5A00{INTERNAL_READER_MARK:04X}")), // mark a compiler-supplied body's reader
    }
}

/// Emits the test that compares the reader in `x9`/`r11` with the marker, clobbering
/// `x9`/`x11`, and branches to `unmarked` for the frame of a user function.
fn emit_branch_unless_internal(emitter: &mut Emitter, unmarked: &str) {
    match emitter.target.arch {
        Arch::AArch64 => {
            let word = 0xD280_0000_u32 | (INTERNAL_READER_MARK << 5) | 17;
            emitter.instruction("ldr w9, [x9]");                                // the reader's first instruction
            emitter.instruction(&format!("movz w11, #{}", word & 0xFFFF));      // low half of the marker's encoding
            emitter.instruction(&format!("movk w11, #{}, lsl #16", word >> 16)); // high half of the marker's encoding
            emitter.instruction("cmp w9, w11");                                 // is this a compiler-supplied body?
            emitter.instruction(&format!("b.ne {unmarked}"));                   // no: a user function
        }
        Arch::X86_64 => {
            emitter.instruction(&format!("cmp DWORD PTR [r11 + 2], 0x5A00{INTERNAL_READER_MARK:04X}")); // is this a compiler-supplied body?
            emitter.instruction(&format!("jne {unmarked}"));                    // no: a user function
        }
    }
}

/// Emits both cursor helpers.
///
/// `__rt_trace_first_record` takes nothing; `__rt_trace_next_record` takes a record in `x0`/`rax`.
/// Both return the record, or zero after the outermost one, in `x0`/`rax` and clobber only the
/// scratch registers `x9`/`x10` or `r10`/`r11`.
pub fn emit_trace_cursor(emitter: &mut Emitter) {
    let arm = emitter.target.arch == Arch::AArch64;
    let (record, fiber) = if arm { ("x0", "x10") } else { ("rax", "r10") };
    emitter.blank();
    emitter.comment("--- runtime: trace_cursor ---");
    emitter.label_global("__rt_trace_first_record");
    // -- start with the innermost record of the running stack --
    abi::emit_load_symbol_to_reg(emitter, fiber, "_fiber_current", 0);
    abi::emit_store_reg_to_symbol(emitter, fiber, "_trace_walk_fiber", 0);
    abi::emit_load_symbol_to_reg(emitter, record, "_exc_call_frame_top", 0);
    abi::emit_jump(emitter, "__rt_trace_record_check");
    emitter.label_global("__rt_trace_next_record");
    abi::emit_load_from_address(emitter, record, record, 0);
    emitter.label_shared("__rt_trace_record_check");
    if arm {
        emitter.instruction("cbnz x0, __rt_trace_record_done");                 // a record of this stack
    } else {
        emitter.instruction("test rax, rax");                                   // a record of this stack?
        emitter.instruction("jnz __rt_trace_record_done");                      // return it
    }
    // -- this stack is exhausted: continue on the one that resumed it --
    abi::emit_load_symbol_to_reg(emitter, fiber, "_trace_walk_fiber", 0);
    if arm {
        emitter.instruction("cbz x10, __rt_trace_record_done");                 // the main stack has no resumer: the walk ends
    } else {
        emitter.instruction("test r10, r10");                                   // is this the main stack?
        emitter.instruction("jz __rt_trace_record_done");                       // it has no resumer: the walk ends
    }
    abi::emit_load_from_address(emitter, fiber, fiber, FIBER_CALLER_OFFSET as usize);
    abi::emit_store_reg_to_symbol(emitter, fiber, "_trace_walk_fiber", 0);
    if arm {
        emitter.instruction("cbz x10, __rt_trace_record_main");                 // the main stack resumed it
    } else {
        emitter.instruction("test r10, r10");                                   // did another coroutine resume it?
        emitter.instruction("jz __rt_trace_record_main");                       // no: the main stack did
    }
    abi::emit_load_from_address(emitter, record, fiber, FIBER_OWN_CALL_FRAME_OFFSET as usize);
    abi::emit_jump(emitter, "__rt_trace_record_check");
    emitter.label("__rt_trace_record_main");
    abi::emit_load_symbol_to_reg(emitter, record, "_fiber_main_saved_call_frame", 0);
    abi::emit_jump(emitter, "__rt_trace_record_check");
    emitter.label("__rt_trace_record_done");
    emit_skip_nested_internal(emitter);
    emitter.instruction("ret");                                                 // the record, or zero at the end of the walk
}

/// Emits the step from a compiler-supplied activation to the enclosing one it was called by.
///
/// Records without a reader (ownership guards, cleanup-only activations) are returned unchanged,
/// as the walkers skip them, and are passed over while looking for the enclosing activation. The
/// search stays on the record's own stack: a coroutine body is entered by its resumer, not called.
fn emit_skip_nested_internal(emitter: &mut Emitter) {
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("cbz x0, __rt_trace_record_visible");           // the walk ended
            emitter.instruction("ldr x9, [x0, #16]");                           // an ownership guard stores its own address here
            emitter.instruction("cmp x9, x0");                                  // is this record a guard?
            emitter.instruction("b.eq __rt_trace_record_visible");              // the walker skips it
            emitter.instruction("ldr x9, [x0, #24]");                           // the activation's frame reader
            emitter.instruction("cbz x9, __rt_trace_record_visible");           // the walker skips a frameless activation
            emitter.instruction("str x11, [sp, #-16]!");                        // the marker comparison needs a third register
            emitter.instruction("mov x10, x0");                                 // look for the activation that called this one
            emit_branch_unless_internal(emitter, "__rt_trace_record_user");
            emitter.label("__rt_trace_record_enclosing");
            emitter.instruction("ldr x10, [x10]");                              // the next record outwards
            emitter.instruction("cbz x10, __rt_trace_record_shown");            // called from the top level
            emitter.instruction("ldr x9, [x10, #16]");                          // an ownership guard stores its own address here
            emitter.instruction("cmp x9, x10");                                 // is this record a guard?
            emitter.instruction("b.eq __rt_trace_record_enclosing");            // it is not a caller
            emitter.instruction("ldr x9, [x10, #24]");                          // the activation's frame reader
            emitter.instruction("cbz x9, __rt_trace_record_enclosing");         // a frameless activation is not a caller
            emit_branch_unless_internal(emitter, "__rt_trace_record_shown");
            emitter.instruction("mov x0, x10");                                 // php has one frame here: the enclosing one
            emitter.instruction("b __rt_trace_record_enclosing");               // which may be nested itself
            // -- a user function: php gives it no call site when an internal one called it --
            emitter.label("__rt_trace_record_user");
            emitter.instruction("ldr x10, [x10]");                              // the next record outwards
            emitter.instruction("cbz x10, __rt_trace_record_shown");            // called from the top level
            emitter.instruction("ldr x9, [x10, #16]");                          // an ownership guard stores its own address here
            emitter.instruction("cmp x9, x10");                                 // is this record a guard?
            emitter.instruction("b.eq __rt_trace_record_user");                 // it is not a caller
            emitter.instruction("ldr x9, [x10, #24]");                          // the activation's frame reader
            emitter.instruction("cbz x9, __rt_trace_record_user");              // a frameless activation is not a caller
            emit_branch_unless_internal(emitter, "__rt_trace_record_shown");
            emitter.instruction("mov x9, #-1");                                 // no call site
            emitter.instruction("str x9, [x0, #32]");                           // the reader leaves out the file and the line
            emitter.label("__rt_trace_record_shown");
            emitter.instruction("ldr x11, [sp], #16");                          // restore the borrowed register
        }
        Arch::X86_64 => {
            emitter.instruction("test rax, rax");                               // did the walk end?
            emitter.instruction("jz __rt_trace_record_visible");                // nothing to inspect
            emitter.instruction("cmp QWORD PTR [rax + 16], rax");               // an ownership guard stores its own address here
            emitter.instruction("je __rt_trace_record_visible");                // the walker skips it
            emitter.instruction("mov r11, QWORD PTR [rax + 24]");               // the activation's frame reader
            emitter.instruction("test r11, r11");                               // does it have a frame?
            emitter.instruction("jz __rt_trace_record_visible");                // the walker skips a frameless activation
            emitter.instruction("mov r10, rax");                                // look for the activation that called this one
            emit_branch_unless_internal(emitter, "__rt_trace_record_user");
            emitter.label("__rt_trace_record_enclosing");
            emitter.instruction("mov r10, QWORD PTR [r10]");                    // the next record outwards
            emitter.instruction("test r10, r10");                               // is there one on this stack?
            emitter.instruction("jz __rt_trace_record_visible");                // called from the top level
            emitter.instruction("cmp QWORD PTR [r10 + 16], r10");               // an ownership guard stores its own address here
            emitter.instruction("je __rt_trace_record_enclosing");              // it is not a caller
            emitter.instruction("mov r11, QWORD PTR [r10 + 24]");               // the activation's frame reader
            emitter.instruction("test r11, r11");                               // does it have a frame?
            emitter.instruction("jz __rt_trace_record_enclosing");              // a frameless activation is not a caller
            emit_branch_unless_internal(emitter, "__rt_trace_record_visible");
            emitter.instruction("mov rax, r10");                                // php has one frame here: the enclosing one
            emitter.instruction("jmp __rt_trace_record_enclosing");             // which may be nested itself
            // -- a user function: php gives it no call site when an internal one called it --
            emitter.label("__rt_trace_record_user");
            emitter.instruction("mov r10, QWORD PTR [r10]");                    // the next record outwards
            emitter.instruction("test r10, r10");                               // is there one on this stack?
            emitter.instruction("jz __rt_trace_record_visible");                // called from the top level
            emitter.instruction("cmp QWORD PTR [r10 + 16], r10");               // an ownership guard stores its own address here
            emitter.instruction("je __rt_trace_record_user");                   // it is not a caller
            emitter.instruction("mov r11, QWORD PTR [r10 + 24]");               // the activation's frame reader
            emitter.instruction("test r11, r11");                               // does it have a frame?
            emitter.instruction("jz __rt_trace_record_user");                   // a frameless activation is not a caller
            emit_branch_unless_internal(emitter, "__rt_trace_record_visible");
            emitter.instruction("mov QWORD PTR [rax + 32], -1");                // the reader leaves out the file and the line
        }
    }
    emitter.label("__rt_trace_record_visible");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::{Platform, Target};

    /// Verifies the marker a compiler-supplied reader opens with is the one the walk compares:
    /// the operand on x86_64, the whole encoded instruction on AArch64.
    #[test]
    fn internal_reader_mark_and_its_test_agree_on_both_architectures() {
        for (target, mark, test) in [
            (Target::new(Platform::MacOS, Arch::AArch64), "movz x17, #57836", vec!["movz w11, #15761", "movk w11, #53916, lsl #16"]),
            (Target::new(Platform::Linux, Arch::X86_64), "mov r11d, 0x5A00E1EC", vec!["cmp DWORD PTR [r11 + 2], 0x5A00E1EC"]),
        ] {
            let mut emitter = Emitter::new(target);
            emit_internal_reader_mark(&mut emitter);
            emit_branch_unless_internal(&mut emitter, "unmarked");
            let asm = emitter.output();
            assert!(asm.contains(mark), "{asm}");
            for line in test {
                assert!(asm.contains(line), "{line} in {asm}");
            }
        }
    }
}
