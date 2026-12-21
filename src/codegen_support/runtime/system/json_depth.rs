//! Purpose:
//! Emits JSON depth enter/exit runtime helpers.
//! Provides the runtime assembly used by JSON builtins on the selected target.
//!
//! Called from:
//! - `crate::codegen_support::runtime::system` during runtime emission.
//!
//! Key details:
//! - Encode and decode/validate paths intentionally use different caller-side limits to match PHP depth semantics.
//! - Depth comparison does not scan the JSON source. Callers note a candidate pointer first; `__rt_json_throw_error` materializes coordinates.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;
use crate::codegen_support::abi;

/// __rt_json_depth_enter: increment `_json_active_depth` and compare against
/// `_json_depth_limit`. When the depth crosses the limit, route through
/// `__rt_json_throw_error(JSON_ERROR_DEPTH)`; when the throw flag is clear
/// the helper returns and the encoder keeps producing partial output (the
/// error slot stays populated for `json_last_error()` to surface).
///
/// This helper does not compute line or column. A decode caller that needs a
/// depth-error location stores the opening token with
/// `__rt_json_note_error_candidate` before the call.
///
/// The depth counter is incremented unconditionally so the matching exit
/// helper can decrement once per container regardless of whether the
/// limit was breached.
pub(crate) fn emit_json_depth_enter(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_enter_x86_64(emitter);
        return;
    }

    emitter.blank();
    emitter.comment("--- runtime: json_depth_enter ---");
    emitter.label_global("__rt_json_depth_enter");

    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_json_active_depth");
    emitter.instruction("ldr x10, [x9]");                                       // load the current encoding depth
    emitter.instruction("add x10, x10, #1");                                    // bump the depth for the new container
    emitter.instruction("str x10, [x9]");                                       // publish the bumped depth
    crate::codegen_support::abi::emit_symbol_address(emitter, "x11", "_json_depth_limit");
    emitter.instruction("ldr x11, [x11]");                                      // load the user-supplied / default depth limit
    emitter.instruction("cmp x10, x11");                                        // is the new depth still within the budget?
    emitter.instruction("b.le __rt_json_depth_enter_ok");                       // budget is fine, keep going (encode semantics: <= limit OK)
    emitter.instruction("stp x29, x30, [sp, #-16]!");                           // save frame pointer and link register before the throw helper
    emitter.instruction("mov x29, sp");                                         // establish a stable frame for the helper call
    emitter.instruction("mov x0, #1");                                          // JSON_ERROR_DEPTH = 1
    emitter.instruction("bl __rt_json_throw_error");                            // record the error and throw when JSON_THROW_ON_ERROR is set
    emitter.instruction("ldp x29, x30, [sp], #16");                             // restore frame pointer and link register after a no-throw return
    emitter.label("__rt_json_depth_enter_ok");
    emitter.instruction("ret");                                                 // return to the container encoder
}

/// __rt_json_depth_exit: decrement `_json_active_depth` so a sibling
/// container can re-use the slot it just freed.
pub(crate) fn emit_json_depth_exit(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        emit_exit_x86_64(emitter);
        return;
    }

    emitter.blank();
    emitter.comment("--- runtime: json_depth_exit ---");
    emitter.label_global("__rt_json_depth_exit");

    crate::codegen_support::abi::emit_symbol_address(emitter, "x9", "_json_active_depth");
    emitter.instruction("ldr x10, [x9]");                                       // load the current encoding depth
    emitter.instruction("sub x10, x10, #1");                                    // step back out of the just-finished container
    emitter.instruction("str x10, [x9]");                                       // publish the decremented depth
    emitter.instruction("ret");                                                 // return to the container encoder
}

/// x86_64-specific implementation of `__rt_json_depth_enter`.
/// Uses RIP-relative addressing to load/store `_json_active_depth` and
/// `_json_depth_limit`. Sets `rax = 1` (`JSON_ERROR_DEPTH`) before calling
/// `__rt_json_throw_error` and restores the caller frame (`rbp`/`rsp`) on return.
fn emit_enter_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: json_depth_enter ---");
    emitter.label_global("__rt_json_depth_enter");

    abi::emit_load_symbol_to_reg(emitter, "rax", "_json_active_depth", 0);      // load the current encoding depth
    emitter.instruction("add rax, 1");                                          // bump the depth for the new container
    abi::emit_store_reg_to_symbol(emitter, "rax", "_json_active_depth", 0);     // publish the bumped depth
    abi::emit_load_symbol_to_reg(emitter, "rdx", "_json_depth_limit", 0);       // load the depth limit
    emitter.instruction("cmp rax, rdx");                                        // is the new depth still within the budget?
    emitter.instruction("jle __rt_json_depth_enter_ok_x");                      // budget is fine, keep going (encode semantics: <= limit OK)
    emitter.instruction("push rbp");                                            // preserve the caller frame pointer before the throw helper
    emitter.instruction("mov rbp, rsp");                                        // establish a stable frame for the helper call
    emitter.instruction("mov rax, 1");                                          // JSON_ERROR_DEPTH = 1
    emitter.instruction("call __rt_json_throw_error");                          // record the error and throw when JSON_THROW_ON_ERROR is set
    emitter.instruction("mov rsp, rbp");                                        // unwind the helper frame
    emitter.instruction("pop rbp");                                             // restore the caller frame pointer
    emitter.label("__rt_json_depth_enter_ok_x");
    emitter.instruction("ret");                                                 // return to the container encoder
}

/// x86_64-specific implementation of `__rt_json_depth_exit`.
/// Uses RIP-relative addressing to decrement `_json_active_depth` and
/// stores the result back to the same symbol.
fn emit_exit_x86_64(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: json_depth_exit ---");
    emitter.label_global("__rt_json_depth_exit");

    abi::emit_load_symbol_to_reg(emitter, "rax", "_json_active_depth", 0);      // load the current encoding depth
    emitter.instruction("sub rax, 1");                                          // step back out of the just-finished container
    abi::emit_store_reg_to_symbol(emitter, "rax", "_json_active_depth", 0);     // publish the decremented depth
    emitter.instruction("ret");                                                 // return to the container encoder
}

/// php's json parser stack holds 10000 slots (`YYMAXDEPTH`), so php answers a syntax error from
/// 4999 nested arrays on, whatever `$depth` allows. The decoder is recursive native code: without
/// this ceiling a huge caller depth let a request recurse until the stack overflowed.
const DECODE_NESTING_CAP: i64 = 4998;

/// __rt_json_decode_depth_enter: the decode-side `__rt_json_depth_enter`.
///
/// Same depth accounting and `JSON_ERROR_DEPTH` as the shared helper, plus php's parser stack
/// ceiling: past `DECODE_NESTING_CAP` open containers the error is `JSON_ERROR_SYNTAX` (4), as
/// php reports it. The encoder keeps the plain helper: php's encoder has no such ceiling.
pub(crate) fn emit_json_decode_depth_enter(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: json_decode_depth_enter ---");
    emitter.label_global("__rt_json_decode_depth_enter");
    if emitter.target.arch == Arch::X86_64 {
        abi::emit_load_symbol_to_reg(emitter, "rax", "_json_active_depth", 0);  // load the current nesting depth
        emitter.instruction("add rax, 1");                                      // bump the depth for the new container
        abi::emit_store_reg_to_symbol(emitter, "rax", "_json_active_depth", 0); // publish the bumped depth
        abi::emit_load_symbol_to_reg(emitter, "rdx", "_json_depth_limit", 0);   // load the depth limit
        emitter.instruction("cmp rax, rdx");                                    // is the new depth still within the caller's budget?
        emitter.instruction("jle __rt_json_decode_depth_enter_cap_x");          // within it: check php's parser stack ceiling
        emitter.instruction("mov rdx, 1");                                      // JSON_ERROR_DEPTH = 1
        emitter.instruction("jmp __rt_json_decode_depth_enter_throw_x");        // report it
        emitter.label("__rt_json_decode_depth_enter_cap_x");
        emitter.instruction(&format!("cmp rax, {DECODE_NESTING_CAP}"));         // php's parser stack ceiling in nested containers
        emitter.instruction("jle __rt_json_decode_depth_enter_ok_x");           // below it: fine
        emitter.instruction("mov rdx, 4");                                      // JSON_ERROR_SYNTAX = 4, as php answers a parser stack overflow
        emitter.label("__rt_json_decode_depth_enter_throw_x");
        emitter.instruction("push rbp");                                        // preserve the caller frame pointer before the throw helper
        emitter.instruction("mov rbp, rsp");                                    // establish a stable frame for the helper call
        emitter.instruction("mov rax, rdx");                                    // the error code argument
        emitter.instruction("call __rt_json_throw_error");                      // record the error and throw when JSON_THROW_ON_ERROR is set
        emitter.instruction("mov rsp, rbp");                                    // unwind the helper frame
        emitter.instruction("pop rbp");                                         // restore the caller frame pointer
        emitter.label("__rt_json_decode_depth_enter_ok_x");
        emitter.instruction("ret");                                             // return to the container decoder
        return;
    }
    abi::emit_symbol_address(emitter, "x9", "_json_active_depth");
    emitter.instruction("ldr x10, [x9]");                                       // load the current nesting depth
    emitter.instruction("add x10, x10, #1");                                    // bump the depth for the new container
    emitter.instruction("str x10, [x9]");                                       // publish the bumped depth
    abi::emit_symbol_address(emitter, "x11", "_json_depth_limit");
    emitter.instruction("ldr x11, [x11]");                                      // load the caller's depth limit
    emitter.instruction("mov x0, #1");                                          // JSON_ERROR_DEPTH = 1 when the caller's budget is exceeded
    emitter.instruction("cmp x10, x11");                                        // is the new depth still within the caller's budget?
    emitter.instruction("b.gt __rt_json_decode_depth_enter_throw");             // beyond it: depth error
    emitter.instruction(&format!("mov x12, #{DECODE_NESTING_CAP}"));            // php's parser stack ceiling in nested containers
    emitter.instruction("mov x0, #4");                                          // JSON_ERROR_SYNTAX = 4, as php answers a parser stack overflow
    emitter.instruction("cmp x10, x12");                                        // is the new depth within the ceiling?
    emitter.instruction("b.le __rt_json_decode_depth_enter_ok");                // within it: fine
    emitter.label("__rt_json_decode_depth_enter_throw");
    emitter.instruction("stp x29, x30, [sp, #-16]!");                           // save frame pointer and link register before the throw helper
    emitter.instruction("mov x29, sp");                                         // establish a stable frame for the helper call
    emitter.instruction("bl __rt_json_throw_error");                            // record the error and throw when JSON_THROW_ON_ERROR is set
    emitter.instruction("ldp x29, x30, [sp], #16");                             // restore frame pointer and link register after a no-throw return
    emitter.label("__rt_json_decode_depth_enter_ok");
    emitter.instruction("ret");                                                 // return to the container decoder
}
