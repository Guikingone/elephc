//! Purpose:
//! Emits the part of the uncaught-exception report that reads the trace a Throwable RECORDED when
//! it was created, instead of the frames still live when the report is written.
//!
//! Called from:
//! - `super::uncaught_report`: `__rt_uncaught_unwind_recorded` before the report is rendered, and
//!   `__rt_uncaught_write_recorded_trace` for the trace block of each exception of the chain.
//!
//! Key details:
//! - The frames of a generator or a fiber are gone once the exception reached the script, and a
//!   previous exception may come from a callee that returned: only the recorded trace names them.
//! - The text comes from `__elephc_throwable_trace_string` (`crate::throwable_string_prelude`),
//!   which the script's prologue publishes in `_throwable_trace_string_fn` for the modules whose
//!   Throwables record a trace. In the others the slot stays zero and the live frames are walked.
//! - An EMPTY recorded trace counts as none: it is also what a Throwable holds when the site that
//!   raised it recorded nothing.
//! - php destroys the abandoned locals before it writes the report, and an exception their
//!   destructors throw joins the chain. That order needs every trace of the chain to be recorded;
//!   otherwise the report is rendered first, while the frames are live.
//! - The Throwable is passed and answers come back in `x0` / `rax`.

use crate::codegen_support::throwable_layout::TRACE_OFFSET;
use crate::codegen_support::{abi, emit::Emitter, platform::Arch};

/// Emits the four helpers for the active target.
pub fn emit_recorded_trace(emitter: &mut Emitter) {
    emit_has_recorded_trace(emitter);
    emit_chain_is_recorded(emitter);
    emit_unwind_recorded(emitter);
    emit_write_recorded_trace(emitter);
}

/// `__rt_throwable_has_recorded_trace(throwable)`: 1 when its trace slot holds recorded frames
/// this program can render. A leaf that clobbers only scratch registers.
fn emit_has_recorded_trace(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: throwable_has_recorded_trace ---");
    emitter.label_global("__rt_throwable_has_recorded_trace");
    match emitter.target.arch {
        Arch::AArch64 => {
            abi::emit_load_symbol_to_reg(emitter, "x10", "_throwable_trace_string_fn", 0);
            emitter.instruction("cbz x10, __rt_throwable_trace_unrecorded");    // this program records no trace
            abi::emit_load_symbol_to_reg(emitter, "x10", "_uncaught_internal_frame_valid", 0);
            emitter.instruction("cbz x10, __rt_throwable_trace_slot");          // no builtin frame is pending
            abi::emit_load_symbol_to_reg(emitter, "x10", "_uncaught_internal_frame_owner", 0);
            emitter.instruction("cmp x10, x0");                                 // does it belong to this Throwable?
            emitter.instruction("b.eq __rt_throwable_trace_unrecorded");        // the live walk lists that builtin first
            emitter.label("__rt_throwable_trace_slot");
            emitter.instruction(&format!("ldr x10, [x0, #{TRACE_OFFSET}]"));    // the trace slot
            emitter.instruction("cbz x10, __rt_throwable_trace_unrecorded");    // never filled
            emitter.instruction("ldrb w11, [x10, #-8]");                        // the heap kind of what it holds
            emitter.instruction("cmp w11, #5");                                 // recorded frames are published in a Mixed box
            emitter.instruction("b.ne __rt_throwable_trace_unrecorded");        // anything else is no recorded trace
            emitter.instruction("ldr x11, [x10]");                              // the box's tag
            emitter.instruction("cmp x11, #4");                                 // an indexed array of frames
            emitter.instruction("b.ne __rt_throwable_trace_unrecorded");        // no frame list
            emitter.instruction("ldr x11, [x10, #8]");                          // the frame list
            emitter.instruction("cbz x11, __rt_throwable_trace_unrecorded");    // absent
            emitter.instruction("ldr x11, [x11]");                              // how many frames it lists
            emitter.instruction("cmp x11, #0");                                 // any at all?
            emitter.instruction("cset x0, ne");                                 // an empty list says nothing
            emitter.instruction("ret");                                         // answer
            emitter.label("__rt_throwable_trace_unrecorded");
            emitter.instruction("mov x0, #0");                                  // the live frames are all there is
            emitter.instruction("ret");                                         // answer
        }
        Arch::X86_64 => {
            abi::emit_load_symbol_to_reg(emitter, "r10", "_throwable_trace_string_fn", 0);
            emitter.instruction("test r10, r10");                               // does this program record traces?
            emitter.instruction("jz __rt_throwable_trace_unrecorded");          // no
            abi::emit_load_symbol_to_reg(emitter, "r10", "_uncaught_internal_frame_valid", 0);
            emitter.instruction("test r10, r10");                               // is a builtin frame pending?
            emitter.instruction("jz __rt_throwable_trace_slot");                // none
            abi::emit_load_symbol_to_reg(emitter, "r10", "_uncaught_internal_frame_owner", 0);
            emitter.instruction("cmp r10, rax");                                // does it belong to this Throwable?
            emitter.instruction("je __rt_throwable_trace_unrecorded");          // the live walk lists that builtin first
            emitter.label("__rt_throwable_trace_slot");
            emitter.instruction(&format!("mov r10, QWORD PTR [rax + {TRACE_OFFSET}]")); // the trace slot
            emitter.instruction("test r10, r10");                               // was it ever filled?
            emitter.instruction("jz __rt_throwable_trace_unrecorded");          // no
            emitter.instruction("cmp BYTE PTR [r10 - 8], 5");                   // recorded frames are published in a Mixed box
            emitter.instruction("jne __rt_throwable_trace_unrecorded");         // anything else is no recorded trace
            emitter.instruction("cmp QWORD PTR [r10], 4");                      // an indexed array of frames
            emitter.instruction("jne __rt_throwable_trace_unrecorded");         // no frame list
            emitter.instruction("mov r10, QWORD PTR [r10 + 8]");                // the frame list
            emitter.instruction("test r10, r10");                               // is there one?
            emitter.instruction("jz __rt_throwable_trace_unrecorded");          // absent
            emitter.instruction("xor eax, eax");                                // build the answer
            emitter.instruction("cmp QWORD PTR [r10], 0");                      // does it list any frame?
            emitter.instruction("setne al");                                    // an empty list says nothing
            emitter.instruction("ret");                                         // answer
            emitter.label("__rt_throwable_trace_unrecorded");
            emitter.instruction("xor eax, eax");                                // the live frames are all there is
            emitter.instruction("ret");                                         // answer
        }
    }
}

/// `__rt_uncaught_chain_is_recorded(throwable)`: 1 when every distinct link has a recorded trace.
fn emit_chain_is_recorded(emitter: &mut Emitter) {
    let result = abi::int_result_reg(emitter);
    let done = "__rt_uncaught_chain_recorded_done";
    emitter.blank();
    emitter.comment("--- runtime: uncaught_chain_is_recorded ---");
    emitter.label_global("__rt_uncaught_chain_is_recorded");
    abi::emit_frame_prologue(emitter, 48);
    abi::store_at_offset(emitter, result, 8);
    abi::emit_call_label(emitter, "__rt_uncaught_chain_length");
    abi::store_at_offset(emitter, result, 16);
    emitter.label("__rt_uncaught_chain_recorded_link");
    abi::load_at_offset(emitter, result, 8);
    abi::emit_call_label(emitter, "__rt_throwable_has_recorded_trace");
    abi::emit_branch_if_zero_wide(emitter, result, done);
    abi::load_at_offset(emitter, result, 8);
    abi::emit_call_label(emitter, "__rt_throwable_previous");
    abi::store_at_offset(emitter, result, 8);
    abi::load_at_offset(emitter, result, 16);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("subs x0, x0, #1");                             // links left to inspect
            emitter.instruction("str x0, [x29, #-16]");                         // keep the count
            emitter.instruction("b.gt __rt_uncaught_chain_recorded_link");      // inspect the previous exception
            emitter.instruction("mov x0, #1");                                  // every link names its frames
        }
        Arch::X86_64 => {
            emitter.instruction("sub rax, 1");                                  // links left to inspect
            emitter.instruction("mov QWORD PTR [rbp - 16], rax");               // keep the count
            emitter.instruction("jg __rt_uncaught_chain_recorded_link");        // inspect the previous exception
            emitter.instruction("mov eax, 1");                                  // every link names its frames
        }
    }
    emitter.label(done);
    abi::emit_frame_restore(emitter, 48);
    abi::emit_return(emitter);
}

/// `__rt_uncaught_unwind_recorded()`: destroys the abandoned locals before the report is rendered,
/// when the report does not need their frames. An exception escaping `__debugInfo()` never does.
fn emit_unwind_recorded(emitter: &mut Emitter) {
    let result = abi::int_result_reg(emitter);
    let done = "__rt_uncaught_unwind_recorded_done";
    emitter.blank();
    emitter.comment("--- runtime: uncaught_unwind_recorded ---");
    emitter.label_global("__rt_uncaught_unwind_recorded");
    abi::emit_frame_prologue(emitter, 16);
    abi::emit_load_symbol_to_reg(emitter, result, "_uncaught_report_mode", 0);
    abi::emit_branch_if_int_result_nonzero(emitter, done);
    abi::emit_load_symbol_to_reg(emitter, result, "_exc_value", 0);
    abi::emit_branch_if_zero_wide(emitter, result, done);
    abi::emit_call_label(emitter, "__rt_uncaught_chain_is_recorded");
    abi::emit_branch_if_zero_wide(emitter, result, done);
    super::emit_unwind_to_main(emitter);
    abi::emit_store_zero_to_symbol(emitter, "_concat_off", 0);
    emitter.label(done);
    abi::emit_frame_restore(emitter, 16);
    abi::emit_return(emitter);
}

/// `__rt_uncaught_write_recorded_trace(throwable)`: writes its recorded frames and the closing
/// `{main}` line, and answers 1; answers 0 and writes nothing when it has none. The text is not
/// released: the script ends with this report.
fn emit_write_recorded_trace(emitter: &mut Emitter) {
    let result = abi::int_result_reg(emitter);
    let done = "__rt_uncaught_recorded_trace_done";
    emitter.blank();
    emitter.comment("--- runtime: uncaught_write_recorded_trace ---");
    emitter.label_global("__rt_uncaught_write_recorded_trace");
    abi::emit_frame_prologue(emitter, 32);
    abi::store_at_offset(emitter, result, 8);
    abi::emit_call_label(emitter, "__rt_throwable_has_recorded_trace");
    abi::emit_branch_if_zero_wide(emitter, result, done);
    let routine = abi::temp_int_reg(emitter.target);
    let argument = abi::int_arg_reg_name(emitter.target, 0);
    abi::emit_load_symbol_to_reg(emitter, routine, "_throwable_trace_string_fn", 0);
    abi::load_at_offset(emitter, argument, 8);
    abi::emit_call_reg(emitter, routine);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("mov x0, x1");                                  // the write funnel takes the text in x0
            emitter.instruction("mov x1, x2");                                  // and its length in x1
        }
        Arch::X86_64 => {
            emitter.instruction("mov rdi, rax");                                // the write funnel takes the text in rdi
            emitter.instruction("mov rsi, rdx");                                // and its length in rsi
        }
    }
    abi::emit_call_label(emitter, "__rt_stdout_write");
    abi::emit_load_int_immediate(emitter, result, 1);
    emitter.label(done);
    abi::emit_frame_restore(emitter, 32);
    abi::emit_return(emitter);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// On every target the report is rendered from recorded traces only when the program renders
    /// them, and the abandoned locals are destroyed first only when the whole chain has one.
    #[test]
    fn recorded_traces_gate_the_early_unwinding_on_every_target() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let mut emitter = Emitter::new(Target::parse(name).unwrap());
            emit_recorded_trace(&mut emitter);
            let asm = emitter.output();
            let body = |from: &str, to: &str| {
                let start = asm.find(&format!("{from}:")).unwrap_or_else(|| panic!("{name}: {from}"));
                &asm[start..asm[start..].find(to).map_or(asm.len(), |end| start + end)]
            };
            let gate = body("__rt_throwable_has_recorded_trace", "uncaught_chain_is_recorded ---");
            assert!(gate.contains("_throwable_trace_string_fn"), "{name}\n{gate}");
            let unwind = body("__rt_uncaught_unwind_recorded", "uncaught_write_recorded_trace ---");
            let decided = unwind.find("__rt_uncaught_chain_is_recorded").expect("asks the chain");
            let cleaned = unwind.find("__rt_unwind_to_main").expect("unwinds");
            assert!(decided < cleaned, "{name}\n{unwind}");
        }
    }
}
