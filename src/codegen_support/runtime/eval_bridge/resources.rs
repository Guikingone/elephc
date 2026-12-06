//! Purpose:
//! Exposes the shared resource inventory as an owned eval-compatible Mixed snapshot.
//!
//! Called from:
//! - `super::emit_eval_bridge_runtime()` when Magician support is linked.
//!
//! Key details:
//! - The filter selector follows __rt_get_resources; resource entries retain canonical cells.
//! - The wrapper adopts the returned hash instead of introducing another owner.

use super::*;
use crate::codegen_support::emit_box_current_owned_value_as_mixed;
use crate::types::PhpType;

/// Adapts the native inventory's C ABI result into the boxed-cell ABI used by eval.
pub(super) fn emit_resource_inventory_wrapper(emitter: &mut Emitter) {
    label_c_global(emitter, "__elephc_eval_resource_inventory");
    abi::emit_frame_prologue(emitter, 16);
    if emitter.target.arch == Arch::X86_64 {
        emitter.instruction("mov rax, rdi");                                    // resource inventory consumes its selector in the result register
    }
    abi::emit_call_label(emitter, "__rt_get_resources");
    emit_box_current_owned_value_as_mixed(emitter, &PhpType::AssocArray {
        key: Box::new(PhpType::Int), value: Box::new(PhpType::Mixed),
    });
    abi::emit_frame_restore(emitter, 16);
    emitter.instruction("ret");                                                 // transfer ownership of the boxed inventory to Magician
    emit_resource_state_wrapper(emitter);
    emit_default_context_options_wrappers(emitter);
}

/// Shares the host's default stream context with eval: its options live in the runtime's single
/// `_stream_context_options` slot, which is where a host `fopen()` without a context reads them.
///
/// - `__elephc_eval_default_context_options()` returns the options as an owned boxed array, or
///   null while none are set.
/// - `__elephc_eval_default_context_set_options(cell)` installs a boxed array (a list or null
///   clears) and returns 1.
fn emit_default_context_options_wrappers(emitter: &mut Emitter) {
    label_c_global(emitter, "__elephc_eval_default_context_options");
    abi::emit_frame_prologue(emitter, 16);
    match emitter.target.arch {
        Arch::AArch64 => {
            abi::emit_load_symbol_to_reg(emitter, "x0", "_stream_context_options", 0);
            emitter.instruction("cbz x0, __elephc_eval_default_context_options_done"); // no options: Magician builds the empty array
        }
        Arch::X86_64 => {
            abi::emit_load_symbol_to_reg(emitter, "rax", "_stream_context_options", 0);
            emitter.instruction("test rax, rax");                               // no options: Magician builds the empty array
            emitter.instruction("jz __elephc_eval_default_context_options_done"); // return null
        }
    }
    abi::emit_call_label(emitter, "__rt_incref");                               // the boxed cell takes its own share of the hash
    emit_box_current_owned_value_as_mixed(emitter, &PhpType::AssocArray {
        key: Box::new(PhpType::Str), value: Box::new(PhpType::Mixed),
    });
    emitter.label("__elephc_eval_default_context_options_done");
    abi::emit_frame_restore(emitter, 16);
    emitter.instruction("ret");                                                 // transfer the boxed options (or null) to Magician

    label_c_global(emitter, "__elephc_eval_default_context_set_options");
    abi::emit_frame_prologue(emitter, 16);
    match emitter.target.arch {
        Arch::AArch64 => {
            emitter.instruction("bl __rt_mixed_unbox");                         // x0 = tag, x1 = payload of the boxed options
            emitter.instruction("mov x9, x1");                                  // keep the hash pointer
            emitter.instruction("cmp x0, #5");                                  // an associative array carries the options hash
            emitter.instruction("b.eq __elephc_eval_default_context_set_options_store"); // install it
            emitter.instruction("mov x9, xzr");                                 // a list, null or anything else carries no options
            emitter.label("__elephc_eval_default_context_set_options_store");
            emitter.instruction("mov x0, x9");                                  // the options hash, or 0 to clear
            emitter.instruction("bl __rt_stream_context_options_set");          // retain the new owner and release the old one
            emitter.instruction("mov x0, #1");                                  // report success
        }
        Arch::X86_64 => {
            emitter.instruction("mov rax, rdi");                                // the boxed options cell
            emitter.instruction("call __rt_mixed_unbox");                       // rax = tag, rdi = payload of the boxed options
            emitter.instruction("mov r10, rdi");                                // keep the hash pointer
            emitter.instruction("cmp rax, 5");                                  // an associative array carries the options hash
            emitter.instruction("je __elephc_eval_default_context_set_options_store"); // install it
            emitter.instruction("xor r10d, r10d");                              // a list, null or anything else carries no options
            emitter.label("__elephc_eval_default_context_set_options_store");
            emitter.instruction("mov rax, r10");                                // the options hash, or 0 to clear
            emitter.instruction("call __rt_stream_context_options_set");        // retain the new owner and release the old one
            emitter.instruction("mov eax, 1");                                  // report success
        }
    }
    abi::emit_frame_restore(emitter, 16);
    emitter.instruction("ret");                                                 // the shared default context holds the new options
}

/// Updates an eval resource by canonical cell identity without taking ownership of its handle.
fn emit_resource_state_wrapper(emitter: &mut Emitter) {
    label_c_global(emitter, "__elephc_eval_resource_state");
    match emitter.target.arch {
        Arch::AArch64 => {
            abi::emit_load_symbol_to_reg(emitter, "x9", "_resource_inventory_head", 0);
            emitter.label("__elephc_eval_resource_state_next");
            emitter.instruction("cbz x9, __elephc_eval_resource_state_done");   // an untracked or retired cell requires no update
            emitter.instruction("ldr x10, [x9, #40]");                          // compare the canonical identity, never a recycled handle
            emitter.instruction("cmp x10, x0");                                 // is this the resource's weak inventory node?
            emitter.instruction("b.eq __elephc_eval_resource_state_found");     // update its shared metadata
            emitter.instruction("ldr x9, [x9]");                                // inspect the next incarnation
            emitter.instruction("b __elephc_eval_resource_state_next");         // continue identity lookup
            emitter.label("__elephc_eval_resource_state_found");
            emitter.instruction("cmp x1, #0");                                  // negative subtype requests an explicit close
            emitter.instruction("b.lt __elephc_eval_resource_state_closed");    // preserve the ID in a closed sentinel
            emitter.instruction("str x1, [x9, #24]");                           // publish the eval resource's exact PHP subtype
            emitter.instruction("str x1, [x0, #16]");                           // keep canonical boxed type metadata in sync
            emitter.instruction("b __elephc_eval_resource_state_done");         // complete an open resource update
            emitter.label("__elephc_eval_resource_state_closed");
            emitter.instruction("mov x10, #1");                                 // mark this incarnation closed
            emitter.instruction("str x10, [x9, #32]");                          // exclude it from open-resource filters
            emitter.instruction("ldr x10, [x9, #8]");                           // read its stable PHP ID
            emitter.instruction("neg x10, x10");                                // encode the closed identity as a negative payload
            emitter.instruction("str x10, [x9, #16]");                          // invalidate the inventory's raw handle
            emitter.instruction("str x10, [x0, #8]");                           // all aliases observe the same closed state
        }
        Arch::X86_64 => {
            abi::emit_load_symbol_to_reg(emitter, "r10", "_resource_inventory_head", 0);
            emitter.label("__elephc_eval_resource_state_next");
            emitter.instruction("test r10, r10");                               // detect the end of the weak inventory
            emitter.instruction("jz __elephc_eval_resource_state_done");        // no update for untracked or retired cells
            emitter.instruction("cmp QWORD PTR [r10 + 40], rdi");               // match canonical identity, never a recycled descriptor
            emitter.instruction("je __elephc_eval_resource_state_found");       // update shared metadata
            emitter.instruction("mov r10, QWORD PTR [r10]");                    // inspect the next incarnation
            emitter.instruction("jmp __elephc_eval_resource_state_next");       // continue identity lookup
            emitter.label("__elephc_eval_resource_state_found");
            emitter.instruction("test rsi, rsi");                               // negative subtype requests an explicit close
            emitter.instruction("js __elephc_eval_resource_state_closed");      // preserve the ID in a closed sentinel
            emitter.instruction("mov QWORD PTR [r10 + 24], rsi");               // publish the precise eval resource subtype
            emitter.instruction("mov QWORD PTR [rdi + 16], rsi");               // keep the canonical cell consistent
            emitter.instruction("jmp __elephc_eval_resource_state_done");       // complete an open resource update
            emitter.label("__elephc_eval_resource_state_closed");
            emitter.instruction("mov QWORD PTR [r10 + 32], 1");                 // exclude closed resources from open filters
            emitter.instruction("mov r11, QWORD PTR [r10 + 8]");                // read the stable PHP resource ID
            emitter.instruction("neg r11");                                     // encode closed identity as a negative payload
            emitter.instruction("mov QWORD PTR [r10 + 16], r11");               // invalidate the inventory's raw handle
            emitter.instruction("mov QWORD PTR [rdi + 8], r11");                // update every retained alias through its canonical cell
        }
    }
    emitter.label("__elephc_eval_resource_state_done");
    emitter.instruction("ret");                                                 // the eval resource owner has already performed the actual close
}
