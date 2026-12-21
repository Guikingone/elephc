//! Purpose:
//! Publishes the elephc-tz date-parser C ABI into the late-bound runtime function-pointer slots
//! read by `__rt_strtotime` / `__rt_strtotime_error`.
//!
//! Called from:
//! - The `strtotime`, `__elephc_strtotime_raw` and `__elephc_strtotime_error` EIR lowerers,
//!   immediately before they call the shared runtime helper.
//!
//! Key details:
//! - Call-site publication keeps programs without date parsing free of bridge symbol references.
//! - Both entries are published for every supported target.

use crate::codegen_support::abi;
use crate::codegen_support::emit::Emitter;
use crate::codegen_support::platform::Arch;

/// Publishes `elephc_strtotime` and `elephc_strtotime_error` into their runtime slots.
pub(crate) fn publish_elephc_strtotime_function_pointers(emitter: &mut Emitter) {
    const ENTRIES: &[(&str, &str)] = &[
        ("elephc_strtotime", "_elephc_strtotime_fn"),
        ("elephc_strtotime_error", "_elephc_strtotime_error_fn"),
    ];
    match emitter.target.arch {
        Arch::AArch64 => {
            for (c_name, slot) in ENTRIES {
                let extern_symbol = emitter.target.extern_symbol(c_name);
                abi::emit_extern_symbol_address(emitter, "x9", &extern_symbol);
                abi::emit_symbol_address(emitter, "x10", slot);
                emitter.instruction("str x9, [x10]");                           // publish one elephc-tz date-parser entry into its late-bound runtime slot
            }
        }
        Arch::X86_64 => {
            for (c_name, slot) in ENTRIES {
                let extern_symbol = emitter.target.extern_symbol(c_name);
                abi::emit_extern_symbol_address(emitter, "r9", &extern_symbol);
                abi::emit_store_reg_to_symbol(emitter, "r9", slot, 0);         // publish one elephc-tz date-parser entry into its late-bound runtime slot
            }
        }
    }
}
