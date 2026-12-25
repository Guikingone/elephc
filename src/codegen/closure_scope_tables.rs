//! Purpose:
//! Emits the static table of each closure family that has per-scope native entries: for every
//! requested class, the descriptor of the entry compiled with that class as lexical scope.
//!
//! Called from:
//! - `crate::codegen::block_emit`, once per module, before the module's own bodies.
//!
//! Key details:
//! - A family table is `count, (class id, descriptor)*`, with class id -1 for global scope. Every
//!   descriptor of the family points at it, so `__rt_closure_scope_variant` reads at most the
//!   family's own rows: a bind site costs one call whatever the number of closures and classes.
//! - Runs in the serial phase: named tables belong to the main data section.

use std::collections::BTreeMap;

use crate::codegen::shared_state::SharedCodegenState;
use crate::codegen_support::data_section::{DataSection, DataWord};
use crate::codegen_support::emit::Emitter;
use crate::ir::{Function, Module};
use crate::types::PhpType;

use super::shared_helper::emit_shared_helper;
use super::Result;

/// Body that owns the variant descriptors' invokers; nothing calls it.
const TABLES_LABEL: &str = "_eir_shared_closure_scope_tables";

/// Returns the symbol of one closure family's scope table.
pub(super) fn family_label(family: u32) -> String {
    format!("_closure_scope_family_{family}")
}

/// Emits one table per closure family, building every variant's descriptor once.
pub(super) fn emit_closure_scope_tables(
    module: &Module,
    emitter: &mut Emitter,
    data: &mut DataSection,
    shared: &mut SharedCodegenState,
    regalloc_linear: bool,
) -> Result<()> {
    if module.closure_scope_variants.is_empty() {
        return Ok(());
    }
    let closures: std::collections::HashMap<&str, &Function> = module
        .closures
        .iter()
        .map(|function| (function.name.as_str(), function))
        .collect();
    emit_shared_helper(
        module,
        emitter,
        data,
        shared,
        regalloc_linear,
        TABLES_LABEL,
        PhpType::Void,
        "closure scope variant descriptors",
        |ctx| {
            let mut families: BTreeMap<u32, Vec<(u64, String)>> = BTreeMap::new();
            for variant in &module.closure_scope_variants {
                let missing = || super::CodegenIrError::invalid_module("missing scoped closure function");
                let function = closures.get(variant.function_name.as_str()).ok_or_else(missing)?;
                let family = *module
                    .closure_scope_families
                    .get(&variant.function_name)
                    .ok_or_else(missing)?;
                let header = super::lower_inst::emit_static_closure_descriptor(
                    ctx,
                    function,
                    variant.capture_count,
                );
                let class = variant.scope_class_id.map_or(u64::MAX, u64::from);
                families.entry(family).or_default().push((class, header));
            }
            for (family, rows) in families {
                let mut words = vec![DataWord::U64(rows.len() as u64)];
                for (class, header) in rows {
                    words.push(DataWord::U64(class));
                    words.push(DataWord::Symbol(header));
                }
                ctx.data.add_named_words(&family_label(family), words);
            }
            Ok(())
        },
    )
}
