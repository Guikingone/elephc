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
//! - Exception unwinding must not use this cursor: a stack's records are released on that stack.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;
use crate::codegen_support::runtime::fibers::{FIBER_CALLER_OFFSET, FIBER_OWN_CALL_FRAME_OFFSET};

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
    emitter.label("__rt_trace_record_check");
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
    emitter.instruction("ret");                                                 // the record, or zero at the end of the walk
}
