//! Purpose:
//! Emits `__rt_main_activation`, which finds the activation record a finished script keeps: the
//! one of `{main}`, below every PHP frame that will never resume.
//!
//! Called from:
//! - `__rt_dispatch_uncaught_exception` and `exit()` (through `__rt_unwind_for_exit`), which unwind
//!   to it with `__rt_exception_cleanup_frames`, and `__rt_shutdown_run`, which only leaves the dead frames.
//!
//! Key details:
//! - php unwinds the whole stack before it calls the exception handler or a shutdown function:
//!   the locals of the abandoned frames are destroyed first, and a backtrace taken by the
//!   callback starts at `{main}`.
//! - Main's record is the oldest one, is no ownership guard (a guard stores its own address at
//!   `[16]`) and has no frame reader at `[24]`. Without one, the answer is zero: nothing survives.
//! - A running coroutine keeps its own chain, so `__rt_main_activation` answers the current top
//!   there. `__rt_unwind_to_main` leaves every coroutine first.
//! - AArch64 answers in x0 and clobbers x9 and x10; x86_64 answers in rax and clobbers r10, r11.

use crate::codegen_support::{abi, emit::Emitter, platform::Arch};

/// Emits `__rt_main_activation` and `__rt_unwind_to_main`.
pub fn emit_main_activation(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: main_activation ---");
    emitter.label_global("__rt_main_activation");
    match emitter.target.arch {
        Arch::AArch64 => {
            abi::emit_load_symbol_to_reg(emitter, "x0", "_exc_call_frame_top", 0);
            abi::emit_load_symbol_to_reg(emitter, "x10", "_fiber_current", 0);
            emitter.instruction("cbnz x10, __rt_main_activation_done");         // a coroutine runs: keep its chain
            emitter.instruction("cbz x0, __rt_main_activation_done");           // no PHP frame at all
            emitter.label("__rt_main_activation_older");
            emitter.instruction("ldr x10, [x0]");                               // the next older record
            emitter.instruction("cbz x10, __rt_main_activation_oldest");        // none: this is the oldest one
            emitter.instruction("mov x0, x10");                                 // keep walking outwards
            emitter.instruction("b __rt_main_activation_older");                // look at its own predecessor
            emitter.label("__rt_main_activation_oldest");
            emitter.instruction("ldr x10, [x0, #16]");                          // an ownership guard stores its own address here
            emitter.instruction("cmp x10, x0");                                 // is this record a guard?
            emitter.instruction("b.eq __rt_main_activation_none");              // main published no record
            emitter.instruction("ldr x10, [x0, #24]");                          // the frame reader of a PHP function
            emitter.instruction("cbz x10, __rt_main_activation_done");          // main has none: its record survives
            emitter.label("__rt_main_activation_none");
            emitter.instruction("mov x0, #0");                                  // every record belongs to an abandoned frame
        }
        Arch::X86_64 => {
            abi::emit_load_symbol_to_reg(emitter, "rax", "_exc_call_frame_top", 0);
            abi::emit_load_symbol_to_reg(emitter, "r10", "_fiber_current", 0);
            emitter.instruction("test r10, r10");                               // does a coroutine run?
            emitter.instruction("jnz __rt_main_activation_done");               // keep its chain
            emitter.instruction("test rax, rax");                               // is there any PHP frame?
            emitter.instruction("jz __rt_main_activation_done");                // none at all
            emitter.label("__rt_main_activation_older");
            emitter.instruction("mov r10, QWORD PTR [rax]");                    // the next older record
            emitter.instruction("test r10, r10");                               // is there one?
            emitter.instruction("jz __rt_main_activation_oldest");              // no: this is the oldest one
            emitter.instruction("mov rax, r10");                                // keep walking outwards
            emitter.instruction("jmp __rt_main_activation_older");              // look at its own predecessor
            emitter.label("__rt_main_activation_oldest");
            emitter.instruction("cmp QWORD PTR [rax + 16], rax");               // an ownership guard stores its own address here
            emitter.instruction("je __rt_main_activation_none");                // main published no record
            emitter.instruction("cmp QWORD PTR [rax + 24], 0");                 // the frame reader of a PHP function
            emitter.instruction("je __rt_main_activation_done");                // main has none: its record survives
            emitter.label("__rt_main_activation_none");
            emitter.instruction("xor eax, eax");                                // every record belongs to an abandoned frame
        }
    }
    emitter.label("__rt_main_activation_done");
    emitter.instruction("ret");                                                 // the surviving record, or zero
    emit_unwind_routine(emitter);
    emit_exit_unwind_routine(emitter);
}

/// Emits `__rt_unwind_for_exit`.
///
/// `exit()` abandons its frames one `try` at a time. A destructor that throws while the frames
/// inside a `try` are destroyed ends the exit, as in php: the exception lands in that `try`, whose
/// own frame is still intact. A `try` left without a throw is dropped from the handler chain, so
/// what a shutdown function or a later destructor throws never lands in a dead frame. Returns once
/// only the script's own record survives; the stack must be 16-byte aligned.
fn emit_exit_unwind_routine(emitter: &mut Emitter) {
    let result = abi::int_result_reg(emitter);
    let argument = abi::int_arg_reg_name(emitter.target, 0);
    emitter.blank();
    emitter.comment("--- runtime: unwind_for_exit ---");
    emitter.label_global("__rt_unwind_for_exit");
    abi::emit_frame_prologue(emitter, 32);
    // An exception still in flight (exit() in a `finally`) is dropped with the frames.
    abi::emit_store_zero_to_symbol(emitter, "_exc_value", 0);
    emitter.label("__rt_unwind_for_exit_try");
    abi::emit_load_symbol_to_reg(emitter, result, "_exc_handler_top", 0);
    abi::emit_branch_if_zero_wide(emitter, result, "__rt_unwind_for_exit_script");
    abi::store_at_offset(emitter, result, 8);
    abi::emit_load_from_address(emitter, argument, result, 8);
    abi::emit_call_label(emitter, "__rt_exception_cleanup_frames");
    abi::emit_load_symbol_to_reg(emitter, result, "_exc_value", 0);
    abi::emit_branch_if_int_result_nonzero(emitter, "__rt_unwind_for_exit_thrown");
    abi::load_at_offset(emitter, result, 8);
    abi::emit_load_from_address(emitter, result, result, 0);
    abi::emit_store_reg_to_symbol(emitter, result, "_exc_handler_top", 0);
    abi::emit_jump(emitter, "__rt_unwind_for_exit_try");
    emitter.label("__rt_unwind_for_exit_script");
    emit_unwind_to_main(emitter);
    abi::emit_load_symbol_to_reg(emitter, result, "_exc_value", 0);
    abi::emit_branch_if_int_result_nonzero(emitter, "__rt_unwind_for_exit_thrown");
    abi::emit_frame_restore(emitter, 32);
    abi::emit_return(emitter);
    emitter.label("__rt_unwind_for_exit_thrown");
    abi::emit_frame_restore(emitter, 32);
    abi::emit_jump(emitter, "__rt_throw_current");
}

/// Emits `__rt_unwind_to_main`.
///
/// Inside a generator or a fiber, php destroys the locals of its body, then those of the frames
/// that resumed it, out to the script. Every chain is unwound in that order, on the stack that is
/// running: the resumers' stacks still hold their frames. The coroutine keeps an extra reference,
/// never given back, because one of those frames may own it and releasing it would unmap the
/// running stack.
fn emit_unwind_routine(emitter: &mut Emitter) {
    use crate::codegen_support::runtime::fibers::{FIBER_CALLER_OFFSET, FIBER_OWN_CALL_FRAME_OFFSET};
    let result = abi::int_result_reg(emitter);
    let argument = abi::int_arg_reg_name(emitter.target, 0);
    let chain = abi::temp_int_reg(emitter.target);
    emitter.blank();
    emitter.comment("--- runtime: unwind_to_main ---");
    emitter.label_global("__rt_unwind_to_main");
    abi::emit_frame_prologue(emitter, 32);
    emitter.label("__rt_unwind_to_main_coroutine");
    abi::emit_load_symbol_to_reg(emitter, result, "_fiber_current", 0);
    abi::emit_branch_if_zero_wide(emitter, result, "__rt_unwind_to_main_script");
    abi::store_at_offset(emitter, result, 8);
    abi::emit_call_label(emitter, "__rt_incref");
    abi::emit_load_int_immediate(emitter, argument, 0);
    abi::emit_call_label(emitter, "__rt_exception_cleanup_frames");
    // -- continue as the context that resumed this coroutine --
    abi::load_at_offset(emitter, result, 8);
    abi::emit_load_from_address(emitter, result, result, FIBER_CALLER_OFFSET as usize);
    abi::store_at_offset(emitter, result, 16);
    abi::emit_store_reg_to_symbol(emitter, result, "_fiber_current", 0);
    abi::load_at_offset(emitter, result, 16);
    abi::emit_branch_if_zero_wide(emitter, result, "__rt_unwind_to_main_resumer_is_script");
    abi::emit_load_from_address(emitter, chain, result, FIBER_OWN_CALL_FRAME_OFFSET as usize);
    abi::emit_jump(emitter, "__rt_unwind_to_main_resumer");
    emitter.label("__rt_unwind_to_main_resumer_is_script");
    abi::emit_load_symbol_to_reg(emitter, chain, "_fiber_main_saved_call_frame", 0);
    emitter.label("__rt_unwind_to_main_resumer");
    abi::emit_store_reg_to_symbol(emitter, chain, "_exc_call_frame_top", 0);
    abi::emit_jump(emitter, "__rt_unwind_to_main_coroutine");
    // -- the script's own stack: only its own record survives --
    emitter.label("__rt_unwind_to_main_script");
    abi::emit_call_label(emitter, "__rt_main_activation");
    if emitter.target.arch == Arch::X86_64 {
        emitter.instruction("mov rdi, rax");                                    // the record that survives
    }
    abi::emit_call_label(emitter, "__rt_exception_cleanup_frames");
    abi::emit_frame_restore(emitter, 32);
    abi::emit_return(emitter);
}

/// Unwinds every abandoned PHP frame, destroying its locals as php does before it runs the
/// exception handler, the shutdown functions or the fatal report. The stack must be 16-byte
/// aligned; every caller-saved register is clobbered.
pub(crate) fn emit_unwind_to_main(emitter: &mut Emitter) {
    abi::emit_call_label(emitter, "__rt_unwind_to_main");
}

/// Unwinds the frames `exit()` abandons, see `emit_exit_unwind_routine`. Same contract as
/// `emit_unwind_to_main`, except that a throwing destructor resumes in the enclosing `try`.
pub(crate) fn emit_unwind_for_exit(emitter: &mut Emitter) {
    abi::emit_call_label(emitter, "__rt_unwind_for_exit");
}

/// Publishes the call site of a function the engine itself calls: no file and no line, which a
/// backtrace prints as `[internal function]`. Clobbers x9 and x10, or r10.
pub(crate) fn emit_publish_engine_site(emitter: &mut Emitter) {
    let scratch = match emitter.target.arch {
        Arch::AArch64 => "x10",
        Arch::X86_64 => "r10",
    };
    abi::emit_symbol_address(emitter, scratch, "_php_site_engine");
    let site = abi::php_site_symbol(&emitter.target);
    abi::emit_store_reg_to_symbol(emitter, scratch, &site, 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// Both architectures keep the oldest record only when it is neither a guard nor the record
    /// of a PHP function; the unwinding leaves a coroutine, kept alive, before its resumer.
    #[test]
    fn main_activation_inspects_the_oldest_record_on_every_target() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let mut emitter = Emitter::new(Target::parse(name).unwrap());
            emit_main_activation(&mut emitter);
            emit_unwind_to_main(&mut emitter);
            emit_publish_engine_site(&mut emitter);
            let arch = emitter.target.arch;
            let asm = emitter.output();
            let checks = match arch {
                Arch::AArch64 => [
                    "cbnz x10, __rt_main_activation_done",
                    "b.eq __rt_main_activation_none",
                    "cbz x10, __rt_main_activation_done",
                    "bl __rt_exception_cleanup_frames",
                ],
                Arch::X86_64 => [
                    "jnz __rt_main_activation_done",
                    "je __rt_main_activation_none",
                    "je __rt_main_activation_done",
                    "call __rt_exception_cleanup_frames",
                ],
            };
            let mut from = 0;
            for check in checks {
                let at = asm[from..].find(check).unwrap_or_else(|| panic!("{name}: {check} in {asm}"));
                from += at;
            }
            assert!(asm.contains("_php_site_engine"), "{name}: {asm}");
            let unwind = &asm[asm.find("__rt_unwind_to_main:").unwrap()..];
            let [retained, cleaned, resumer] =
                ["__rt_incref", "__rt_exception_cleanup_frames", "_fiber_main_saved_call_frame"]
                    .map(|step| unwind.find(step).unwrap_or_else(|| panic!("{name}: {step}")));
            assert!(retained < cleaned && cleaned < resumer, "{name}: {unwind}");
        }
    }

    /// `exit()` leaves one `try` at a time on every target: it cleans the frames above the newest
    /// handler, throws what a destructor left pending while that handler still stands, and only
    /// then drops it. The script's own frames go last.
    #[test]
    fn exit_unwinding_drops_each_handler_after_its_frames_on_every_target() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let mut emitter = Emitter::new(Target::parse(name).unwrap());
            emit_exit_unwind_routine(&mut emitter);
            let asm = emitter.output();
            let mut from = asm.find("__rt_unwind_for_exit:").unwrap();
            for step in [
                "_exc_handler_top",
                "__rt_exception_cleanup_frames",
                "_exc_value",
                "__rt_unwind_for_exit_thrown",
                "_exc_handler_top",
                "__rt_unwind_for_exit_try",
                "__rt_unwind_for_exit_script:",
                "__rt_unwind_to_main",
                "_exc_value",
                "__rt_unwind_for_exit_thrown:",
                "__rt_throw_current",
            ] {
                let at = asm[from..].find(step).unwrap_or_else(|| panic!("{name}: {step} in {asm}"));
                from += at + step.len();
            }
        }
    }
}
