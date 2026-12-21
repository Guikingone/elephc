//! Purpose:
//! Emits target dispatch for JSON validator runtime helpers.
//! Provides the runtime assembly used by JSON builtins on the selected target.
//!
//! Called from:
//! - `crate::codegen_support::runtime::system` during runtime emission.
//!
//! Key details:
//! - The exported validator must share JSON state slots with decode and encode entry points.
//! - Public decode and validate calls publish their original source slice.
//!   Errors materialize coordinates once from `__rt_json_throw_error`; empty
//!   input has no location. String failures point at the token opener.
//! - Token coordinates follow PHP 8.6, extending PHP 8.2-8.5 base messages.

use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// php's parser stack holds 10000 slots (`YYMAXDEPTH`): an array level costs 2 and an object
/// level 4, so php answers a syntax error at 4999 nested arrays or 2500 nested objects whatever
/// `$depth` allows. The same ceiling bounds this validator's native recursion.
const PARSER_STACK_SLOTS: i64 = 9998;

/// Emits the open-bracket slot accounting: adds `weight` to `_json_active_slots` and jumps to
/// `syntax_label` when php's parser stack would overflow. Scratch: `x9`/`x10`/`x12` or `rcx`.
fn emit_slots_enter(emitter: &mut Emitter, weight: i64, syntax_label: &str) {
    use crate::codegen_support::abi;
    if emitter.target.arch == Arch::X86_64 {
        abi::emit_load_symbol_to_reg(emitter, "rcx", "_json_active_slots", 0); // current parser stack slots in use
        emitter.instruction(&format!("add rcx, {weight}"));                     // this bracket takes its weight of slots
        abi::emit_store_reg_to_symbol(emitter, "rcx", "_json_active_slots", 0); // publish the new count
        emitter.instruction(&format!("cmp rcx, {PARSER_STACK_SLOTS}"));         // php's parser stack limit
        emitter.instruction(&format!("jge {syntax_label}"));                    // beyond it php reports a syntax error
    } else {
        abi::emit_symbol_address(emitter, "x9", "_json_active_slots");
        emitter.instruction("ldr x12, [x9]");                                   // current parser stack slots in use
        emitter.instruction(&format!("add x12, x12, #{weight}"));               // this bracket takes its weight of slots
        emitter.instruction("str x12, [x9]");                                   // publish the new count
        emitter.instruction(&format!("mov x10, #{PARSER_STACK_SLOTS}"));        // php's parser stack limit
        emitter.instruction("cmp x12, x10");                                    // compare the slots in use with the limit
        emitter.instruction(&format!("b.ge {syntax_label}"));                   // beyond it php reports a syntax error
    }
}

/// Emits the close-bracket slot accounting: gives `weight` slots back.
fn emit_slots_exit(emitter: &mut Emitter, weight: i64) {
    use crate::codegen_support::abi;
    if emitter.target.arch == Arch::X86_64 {
        abi::emit_load_symbol_to_reg(emitter, "rcx", "_json_active_slots", 0); // current parser stack slots in use
        emitter.instruction(&format!("sub rcx, {weight}"));                     // the closed bracket releases its slots
        abi::emit_store_reg_to_symbol(emitter, "rcx", "_json_active_slots", 0); // publish the new count
    } else {
        abi::emit_symbol_address(emitter, "x10", "_json_active_slots");
        emitter.instruction("ldr x12, [x10]");                                  // current parser stack slots in use
        emitter.instruction(&format!("sub x12, x12, #{weight}"));               // the closed bracket releases its slots
        emitter.instruction("str x12, [x10]");                                  // publish the new count
    }
}

mod aarch64;
mod diagnostics;
mod x86_64;
#[cfg(test)]
mod tests;

/// __rt_json_validate(json_ptr, json_len) -> bool
///
/// Recursive-descent JSON validator implementing the RFC 8259 grammar:
/// literals (`null` / `true` / `false`), numbers (`-?(0|[1-9][0-9]*)
/// (.[0-9]+)?([eE][+-]?[0-9]+)?`), strings with escape validation
/// (`\"`, `\\`, `\/`, `\b`, `\f`, `\n`, `\r`, `\t`, `\uHHHH`), arrays,
/// and objects. Recursion depth is enforced against `_json_depth_limit`,
/// and on overflow `JSON_ERROR_DEPTH` is recorded; on a malformed token
/// `JSON_ERROR_SYNTAX` is recorded. Both error paths route through
/// `__rt_json_throw_error`, which raises `JsonException` whenever
/// `JSON_THROW_ON_ERROR` is set in `_json_active_flags`.
///
/// State globals (single-threaded; helpers call each other recursively
/// so the source slice is parked in BSS rather than threaded through the
/// stack frames):
///   _json_validate_ptr   : source pointer
///   _json_validate_len   : source length
///   _json_validate_idx   : current source index (0-based)
///   _json_active_depth   : current nesting depth
///   _json_depth_limit    : maximum allowed nesting depth
///
/// Input ABI:
///   ARM64: x1 = json ptr, x2 = json len
///   x86_64: rax = json ptr, rdx = json len
/// Output: x0/rax = 1 on success, 0 on failure.
pub(crate) fn emit_json_validate(emitter: &mut Emitter) {
    if emitter.target.arch == Arch::X86_64 {
        x86_64::emit(emitter);
    } else {
        aarch64::emit(emitter);
    }
    diagnostics::emit_decode_syntax_error(emitter);
}
