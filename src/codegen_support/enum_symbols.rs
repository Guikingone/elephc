//! Purpose:
//! Names the functions that create enum case singletons, for the module that emits them and the
//! data tables that point at them.
//!
//! Called from:
//! - `crate::codegen::enum_singletons`, which emits and calls the materializers.
//! - `crate::codegen_support::runtime::data::user`, for the `unserialize()` enum table.
//!
//! Key details:
//! - A pure enum has one materializer per case; a backed enum has one for all its cases, because
//!   php creates every case of a backed enum on the first use of any of them.

use crate::names::join_php_symbol;
use crate::types::EnumInfo;

/// Returns the materializer symbol for one enum case of a PURE enum.
///
/// Format: `_enum_init_<enum>_<case>`. Uses the same injective `join_php_symbol()` encoding as
/// `enum_case_symbol()` so the two symbols always agree on how a name was escaped.
pub(crate) fn enum_case_init_symbol(enum_name: &str, case_name: &str) -> String {
    join_php_symbol("_enum_init", &[enum_name, case_name])
}

/// Returns the whole-enum materializer symbol used by BACKED enums.
///
/// Format: `_enum_init_all_<enum>_<first_case>` — derived from the first case so it needs no
/// separate mangling helper and cannot collide with a per-case symbol.
pub(crate) fn enum_init_all_symbol(enum_name: &str, first_case: &str) -> String {
    join_php_symbol("_enum_init_all", &[enum_name, first_case])
}

/// Returns the materializer symbol for a case of an enum already known to exist.
pub(crate) fn materializer_symbol_for(enum_info: &EnumInfo, enum_name: &str, case_name: &str) -> String {
    if enum_info.backing_type.is_some() {
        let first = enum_info
            .cases
            .first()
            .map(|case| case.name.as_str())
            .unwrap_or(case_name);
        enum_init_all_symbol(enum_name, first)
    } else {
        enum_case_init_symbol(enum_name, case_name)
    }
}
