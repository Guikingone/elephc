//! Purpose:
//! Emits `_refl_statics`, the table `ReflectionFunction::getStaticVariables()` and
//! `ReflectionMethod::getStaticVariables()` read: one row per function or method `static`
//! variable the program lowers.
//!
//! Called from:
//! - `crate::codegen::block_emit`, once every body (main included) has recorded its statics.
//!
//! Key details:
//! - Layout: a count word, then eight words per row: function name pointer and length, variable
//!   name pointer and length, the value symbol, the init-marker symbol, the runtime tag
//!   (16 = tagged scalar), a pad word. `lower_refl_static_local` reads it by row index; the
//!   reflector's synthesized body does the matching by function name.
//! - A method's function name is `Class::method` of the DECLARING class, so an inherited method
//!   shares one row set with its parent, as php 8.1+ shares its statics.
//! - Hidden flag statics (`name#static_initialized`) are not variables a user declared.

use crate::codegen::data_section::{DataSection, DataWord};
use crate::types::PhpType;

/// Name of the table symbol the op reads.
pub(crate) const REFL_STATICS_SYMBOL: &str = "_refl_statics";

/// Adds the table to the data section.
pub(super) fn emit_table(data: &mut DataSection) {
    let records: Vec<_> = data
        .static_locals()
        .iter()
        // Hidden flags are not variables, except the flag of a reference-bound static, whose
        // row tells reflection to read the static's hidden global.
        .filter(|record| {
            !record.variable.contains('#')
                || record.variable.ends_with(crate::closure_statics::STATIC_FLAG_SUFFIX)
        })
        .cloned()
        .collect();
    let mut words = vec![DataWord::U64(records.len() as u64)];
    for record in &records {
        let (function_label, function_len) = data.add_string(record.function.as_bytes());
        let (variable_label, variable_len) = data.add_string(record.variable.as_bytes());
        let ty = record.php_type.codegen_repr();
        let tag = match ty {
            PhpType::TaggedScalar => 16,
            other => crate::codegen::runtime_value_tag(&other) as u64,
        };
        words.push(DataWord::Symbol(function_label));
        words.push(DataWord::U64(function_len as u64));
        words.push(DataWord::Symbol(variable_label));
        words.push(DataWord::U64(variable_len as u64));
        words.push(DataWord::Symbol(record.symbol.clone()));
        words.push(DataWord::Symbol(record.init_symbol.clone()));
        words.push(DataWord::U64(tag));
        words.push(DataWord::U64(0));
    }
    data.add_named_words(REFL_STATICS_SYMBOL, words);
}
