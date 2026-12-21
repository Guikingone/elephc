//! Purpose:
//! Emits the runtime behind PHP's `header_register_callback()`: registration of the single
//! callback, the runner that fires it once when the response headers are about to be sent, and
//! the per-request release.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` through
//!   `crate::codegen_support::runtime::system`.
//! - `header_register_callback()` lowering calls `__rt_header_callback_register`.
//! - `__rt_note_output_start` calls `__rt_header_callback_run` before the first real output byte
//!   leaves the output-buffering stack, and `__rt_ob_flush_all` calls it after the final drain, so
//!   a response that produced no output still fires it.
//! - `--web` calls `__rt_header_callback_release` between requests.
//!
//! Key details:
//! - php keeps ONE callback: a later registration replaces (and releases) the earlier one. A
//!   registration after the headers went out is accepted and ignored, as in php.
//! - The slot holds one reference to the normalized descriptor and one to the boxed argument
//!   container, the pair `__rt_callable_invoke_owned_descriptor_args` consumes.
//! - The runner clears the slots BEFORE calling, so the callback's own output (which re-enters
//!   the output path while the headers are still unsent) cannot fire it a second time, and the
//!   callback runs at most once per request.

use crate::codegen_support::runtime::portable::{Asm, Cond};
use crate::codegen_support::{abi, emit::Emitter};

/// The data words of the slot, each eight bytes: descriptor, argument container, scope word.
pub(crate) const HEADER_CALLBACK_WORDS: [&str; 3] =
    ["_rt_hdrcb_descriptor", "_rt_hdrcb_arguments", "_rt_hdrcb_scope"];

const R_DESCRIPTOR: usize = 8;
const R_ARGUMENTS: usize = 16;
const R_SCOPE: usize = 24;
const R_OLD_DESCRIPTOR: usize = 32;
const R_OLD_ARGUMENTS: usize = 40;
const FRAME: usize = 64;

/// Emits `__rt_header_callback_register`, `__rt_header_callback_run` and
/// `__rt_header_callback_release`.
pub fn emit_header_callback(emitter: &mut Emitter) {
    assert!(FRAME - 16 >= R_OLD_ARGUMENTS);
    emit_register(emitter);
    emit_run(emitter);
    emit_release(emitter);
}

/// Moves the stored pair into the frame, clears the slots and releases both owners.
///
/// The slots are cleared before the release because a destructor the release runs may register
/// again. Falls through when the slot was empty.
fn emit_drop_stored(a: &mut Asm<'_>, prefix: &str) {
    let ret = a.ret;
    let none = format!("{prefix}_none");
    abi::emit_load_symbol_to_reg(a.e, ret, "_rt_hdrcb_descriptor", 0);
    a.bri(Cond::Eq, ret, 0, &none);
    a.store(ret, R_OLD_DESCRIPTOR);
    abi::emit_load_symbol_to_reg(a.e, ret, "_rt_hdrcb_arguments", 0);
    a.store(ret, R_OLD_ARGUMENTS);
    for symbol in HEADER_CALLBACK_WORDS {
        abi::emit_store_zero_to_symbol(a.e, symbol, 0);
    }
    a.load(ret, R_OLD_ARGUMENTS);
    a.call("__rt_decref_mixed");
    a.load(ret, R_OLD_DESCRIPTOR);
    a.call("__rt_callable_descriptor_release");
    a.label(&none);
}

/// Emits `__rt_header_callback_register(descriptor, boxed_arguments, scope)`: replaces the stored
/// callback, taking ownership of both references.
fn emit_register(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: header_callback_register ---");
    emitter.label_global("__rt_header_callback_register");
    abi::emit_frame_prologue(emitter, FRAME);
    let mut a = Asm::new(emitter, "__rt_header_callback_register");
    let [t0, ..] = a.t;
    for (index, slot) in [R_DESCRIPTOR, R_ARGUMENTS, R_SCOPE].into_iter().enumerate() {
        let argument = a.arg(index);
        a.store(argument, slot);
    }
    a.note("-- headers already sent: php accepts the call and never fires the callback --");
    abi::emit_load_symbol_to_reg(a.e, t0, "_headers_sent", 0);
    a.bri(Cond::Eq, t0, 0, "install");
    let ret = a.ret;
    a.load(ret, R_ARGUMENTS);
    a.call("__rt_decref_mixed");
    a.load(ret, R_DESCRIPTOR);
    a.call("__rt_callable_descriptor_release");
    a.jmp("finish");
    a.label("install");
    a.note("-- php keeps one callback: release the one this replaces --");
    emit_drop_stored(&mut a, "drop");
    for (slot, symbol) in [
        (R_DESCRIPTOR, "_rt_hdrcb_descriptor"),
        (R_ARGUMENTS, "_rt_hdrcb_arguments"),
        (R_SCOPE, "_rt_hdrcb_scope"),
    ] {
        a.load(t0, slot);
        abi::emit_store_reg_to_symbol(a.e, t0, symbol, 0);
    }
    a.label("finish");
    abi::emit_frame_restore(a.e, FRAME);
    abi::emit_return(a.e);
}

/// Emits `__rt_header_callback_run`, which calls the stored callback once and discards its result.
fn emit_run(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: header_callback_run ---");
    emitter.label_global("__rt_header_callback_run");
    abi::emit_frame_prologue(emitter, FRAME);
    let mut a = Asm::new(emitter, "__rt_header_callback_run");
    let [t0, ..] = a.t;
    let ret = a.ret;
    abi::emit_load_symbol_to_reg(a.e, ret, "_rt_hdrcb_descriptor", 0);
    a.bri(Cond::Eq, ret, 0, "done");
    a.store(ret, R_DESCRIPTOR);
    abi::emit_load_symbol_to_reg(a.e, t0, "_rt_hdrcb_arguments", 0);
    a.store(t0, R_ARGUMENTS);
    abi::emit_load_symbol_to_reg(a.e, t0, "_rt_hdrcb_scope", 0);
    a.store(t0, R_SCOPE);
    a.note("-- cleared before the call: the callback's own output re-enters the output path --");
    for symbol in HEADER_CALLBACK_WORDS {
        abi::emit_store_zero_to_symbol(a.e, symbol, 0);
    }
    let (descriptor, arguments, scope) = (a.arg(0), a.arg(1), a.arg(2));
    a.load(descriptor, R_DESCRIPTOR);
    a.load(arguments, R_ARGUMENTS);
    a.load(scope, R_SCOPE);
    a.call("__rt_callable_invoke_owned_descriptor_args");
    a.note("-- the callback's return value, in the result register, is discarded --");
    a.call("__rt_decref_mixed");
    a.label("done");
    abi::emit_frame_restore(a.e, FRAME);
    abi::emit_return(a.e);
}

/// Emits `__rt_header_callback_release`, which drops a callback that never fired. `--web` uses it
/// between requests.
fn emit_release(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: header_callback_release ---");
    emitter.label_global("__rt_header_callback_release");
    abi::emit_frame_prologue(emitter, FRAME);
    let mut a = Asm::new(emitter, "__rt_header_callback_release");
    emit_drop_stored(&mut a, "drop");
    abi::emit_frame_restore(a.e, FRAME);
    abi::emit_return(a.e);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// Verifies the three helpers are emitted on every target and reach the owned-args
    /// invocation boundary and the release helpers.
    #[test]
    fn header_callback_helpers_are_emitted_on_all_targets() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let target = Target::parse(name).expect("supported target");
            let mut emitter = Emitter::new(target);
            emit_header_callback(&mut emitter);
            let assembly = emitter.output();
            for label in [
                "__rt_header_callback_register:",
                "__rt_header_callback_run:",
                "__rt_header_callback_release:",
            ] {
                assert!(assembly.contains(label), "{name}: {label}");
            }
            for helper in [
                "__rt_callable_invoke_owned_descriptor_args",
                "__rt_callable_descriptor_release",
                "__rt_decref_mixed",
                "_rt_hdrcb_descriptor",
            ] {
                assert!(assembly.contains(helper), "{name}: {helper}");
            }
        }
    }
}
