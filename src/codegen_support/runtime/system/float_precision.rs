//! Purpose:
//! Emits the runtime behind PHP's `precision` directive: `__rt_set_float_precision` installs a
//! new value for the float-to-string conversions, and `__rt_float_precision_reset` puts the
//! startup value back at a request boundary.
//!
//! Called from:
//! - `crate::codegen_support::runtime::emitters::emit_runtime()` through
//!   `crate::codegen_support::runtime::system`.
//! - The internal `__elephc_set_float_precision()` builtin (the `ini_set('precision', …)` and
//!   `ini_restore('precision')` wrappers) calls `__rt_set_float_precision`.
//! - The `--web` request prologue and the application request begin call
//!   `__rt_float_precision_reset` with the compiled startup value.
//!
//! Key details:
//! - `__rt_ftoa` formats with `snprintf(…, _fmt_g, …)`, so installing a precision rewrites the
//!   eight-byte format text `%.<n>G` in place (n clamped to 0..=40, the stack scratch's room).
//! - `_rt_precision` keeps php's own value, `-1` included: `__rt_ftoa` answers `-1` with the
//!   shortest round-trip rendering (`__rt_ftoa_repr`), as php's `%.*G` does at precision -1.
//! - `serialize_precision` has its own cell, `_rt_serialize_precision`, which `__rt_json_ftoa`
//!   reads directly; `var_dump`, `json_encode`, `var_export` and `serialize` follow it.

use crate::codegen_support::runtime::portable::{Asm, Cond};
use crate::codegen_support::{abi, emit::Emitter};

/// Emits `__rt_set_float_precision(value)` and `__rt_float_precision_reset(startup)`.
pub fn emit_float_precision(emitter: &mut Emitter) {
    emit_set(emitter);
    emit_reset(emitter);
}

/// Emits `__rt_set_float_precision(value)`: stores php's value and rewrites `_fmt_g`.
fn emit_set(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: set_float_precision ---");
    emitter.label_global("__rt_set_float_precision");
    let mut a = Asm::new(emitter, "__rt_set_float_precision");
    let [t0, t1, t2, t3, ..] = a.t;
    let value = a.arg(0);
    abi::emit_store_reg_to_symbol(a.e, value, "_rt_precision", 0);
    a.mov(t1, value);
    a.bri(Cond::Ge, t1, 0, "nonneg");
    a.note("-- -1 selects the shortest rendering `__rt_ftoa` answers itself; the bounded-window entry keeps 17 digits --");
    a.li(t1, 17);
    a.label("nonneg");
    a.bri(Cond::Le, t1, 40, "clamped");
    a.li(t1, 40);
    a.label("clamped");
    a.li(t0, 0x2E25);
    a.note("-- '%' '.' then one or two digits then 'G', as one little-endian word --");
    a.bri(Cond::Ge, t1, 10, "two");
    a.addi(t1, 0x30);
    a.shl(t1, 16);
    a.add(t0, t1);
    a.li(t1, 0x47 << 24);
    a.add(t0, t1);
    a.jmp("store");
    a.label("two");
    a.divmod10(t1, t2);
    a.addi(t1, 0x30);
    a.shl(t1, 16);
    a.add(t0, t1);
    a.addi(t2, 0x30);
    a.shl(t2, 24);
    a.add(t0, t2);
    a.li(t1, 0x47 << 32);
    a.add(t0, t1);
    a.label("store");
    a.symbol(t3, "_fmt_g");
    a.store_word(t0, t3, 0);
    abi::emit_return(a.e);
}

/// Emits `__rt_float_precision_reset(startup)`: reinstalls the startup precision when a request
/// changed it. Frameless: it costs one load and one compare when nothing changed, and otherwise
/// tail-jumps into `__rt_set_float_precision` with the same argument and return address.
fn emit_reset(emitter: &mut Emitter) {
    emitter.blank();
    emitter.comment("--- runtime: float_precision_reset ---");
    emitter.label_global("__rt_float_precision_reset");
    let mut a = Asm::new(emitter, "__rt_float_precision_reset");
    let [t0, ..] = a.t;
    let startup = a.arg(0);
    abi::emit_load_symbol_to_reg(a.e, t0, "_rt_precision", 0);
    a.br(Cond::Eq, t0, startup, "same");
    abi::emit_jump(a.e, "__rt_set_float_precision");
    a.label("same");
    abi::emit_return(a.e);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::Target;

    /// Verifies both helpers are emitted on every target and the setter rewrites the format text.
    #[test]
    fn float_precision_helpers_are_emitted_on_all_targets() {
        for name in ["macos-aarch64", "ios-arm64", "ios-sim-arm64", "linux-aarch64", "linux-x86_64"] {
            let target = Target::parse(name).expect("supported target");
            let mut emitter = Emitter::new(target);
            emit_float_precision(&mut emitter);
            let assembly = emitter.output();
            for needle in [
                "__rt_set_float_precision:",
                "__rt_float_precision_reset:",
                "_fmt_g",
                "_rt_precision",
            ] {
                assert!(assembly.contains(needle), "{name}: {needle}");
            }
        }
    }
}
