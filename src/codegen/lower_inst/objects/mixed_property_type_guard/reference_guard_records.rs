//! Purpose:
//! Builds the static guard records typed-property reference cells and typed static slots carry,
//! and names the compiled helpers that judge a value written through such a reference.
//!
//! Called from:
//! - Every site that allocates a typed-property cell (`emit_owned_reference_property_cell`,
//!   `lower_promote_local_ref_cell`) and `crate::codegen::typed_static_guards::register()`.
//! - `crate::codegen::finalize_user_asm` for the records the by-name allocation rows address.
//!
//! Key details:
//! - A record is six words: the four-word refusal descriptor every guard helper takes, then the
//!   weak and the strict helper of the declared type. `__rt_reference_store_admit` reads the
//!   helpers at fixed offsets, so the layout is shared with `runtime::property_ref_cells`.
//! - The helpers answer like the merged store helper, but a converted value always comes back
//!   boxed: the reference may be a boxed cell or the property's own raw representation, and the
//!   store site narrows the box afterwards.

use super::outlined::{COERCE_PREFIX, REFERENCE_CELL_KEY, REFUSAL_RETURNS_FLAG};
use crate::codegen::context::{keyed_global_label, FunctionContext};
use crate::codegen::data_section::{DataSection, DataWord};
use crate::codegen::shared_state::SharedCodegenState;
use crate::codegen_support::runtime::data::property_reference_record_label;
use crate::ir::Module;
use crate::types::{PhpType, PropertyReferenceGuard};

/// Returns the entry symbol of the helper judging `declared`, asking for its body.
fn helper_label(shared: &mut SharedCodegenState, declared: &PhpType, strict: bool) -> String {
    let mode = if strict { "strict" } else { "weak" };
    let key = format!("{COERCE_PREFIX}:{REFERENCE_CELL_KEY}:{mode}:{declared:?}");
    let label = keyed_global_label(&key, COERCE_PREFIX);
    shared.request_property_guard_helper(&key, &label, declared, strict);
    label
}

/// Builds the words of one guard record, requesting the helpers it points at.
fn record_words(
    data: &mut DataSection,
    shared: &mut SharedCodegenState,
    (suffix, declared): &PropertyReferenceGuard,
) -> Vec<DataWord> {
    let (suffix_label, suffix_len) = data.add_string(suffix.as_bytes());
    let (prefix_label, prefix_len) = data.add_string(b"Cannot assign ");
    vec![
        DataWord::Symbol(suffix_label),
        DataWord::U64(suffix_len as u64),
        DataWord::Symbol(prefix_label),
        DataWord::U64(prefix_len as u64),
        DataWord::Symbol(helper_label(shared, declared, false)),
        DataWord::Symbol(helper_label(shared, declared, true)),
    ]
}

/// Returns the data symbol of the guard record of `guard`; equal guards share one record.
pub(in crate::codegen) fn reference_guard_record(
    ctx: &mut FunctionContext<'_>,
    guard: &PropertyReferenceGuard,
) -> String {
    let words = record_words(ctx.data, ctx.shared, guard);
    ctx.data.add_words(words)
}

/// Defines the records the by-name allocation rows (`_class_ref_prop_offsets_*`) address.
///
/// Runs once per module, before the last drain of the guard helpers, in class-id order.
pub(in crate::codegen) fn register_class_reference_guard_records(
    module: &Module,
    data: &mut DataSection,
    shared: &mut SharedCodegenState,
) {
    let mut classes: Vec<_> = module.class_infos.values().collect();
    classes.sort_by_key(|info| info.class_id);
    classes.dedup_by_key(|info| info.class_id);
    for info in classes {
        for (offset, _, _, guard) in info.owned_reference_property_slots() {
            if let Some(guard) = guard {
                let words = record_words(data, shared, &guard);
                data.add_unique_named_words(property_reference_record_label(info.class_id, offset), words);
            }
        }
    }
}

/// Returns the weak and strict helpers judging `declared`, for a site that words the refusal
/// itself (see [`verdict_only_refusal_record`]). A replacement value comes back boxed and owned.
pub(in crate::codegen) fn declaration_verdict_helpers(
    shared: &mut SharedCodegenState,
    declared: &PhpType,
) -> (String, String) {
    (helper_label(shared, declared, false), helper_label(shared, declared, true))
}

/// The refusal descriptor that makes a verdict helper answer "refused" instead of throwing.
pub(in crate::codegen) fn verdict_only_refusal_record() -> Vec<DataWord> {
    vec![DataWord::U64(0), DataWord::U64(REFUSAL_RETURNS_FLAG), DataWord::U64(0), DataWord::U64(0)]
}
