//! Purpose:
//! Proves final string storage for consuming appends, borrowed builtin reads and offset receivers.
//!
//! Called from:
//! - Function-body lowering to check provisional string storage after the complete body.
//! - `stmt::string_append::try_lower` for eligible plain string assignments.
//!
//! Key details:
//! - Parameters, captures, globals, reference cells and eval-visible slots cannot be consumed.
//! - Publication moves the runtime result directly, without another acquire or old-owner release.
//! - Final slot widening retries the body with ordinary argument and assignment ownership.
//! - A `(string)` cast that borrowed a local is retried the same way when that slot
//!   ends up freeing the load. The retry copies only those locals.
//! - A local bound in place to an `int`/`float`/`bool` by-reference parameter whose slot ends
//!   up boxed is retried through a typed temporary (`ref_place_args`).

use super::*;

impl LoweringContext<'_, '_> {
    /// Retries ordinary ownership lowering if later statements invalidate string storage proofs.
    pub(crate) fn lower_with_final_string_storage(&mut self, lower: impl Fn(&mut Self)) {
        let checkpoint = self.snapshot();
        lower(self);
        let invalidated_append = self.builder.function().instructions.iter().any(|inst| {
            if inst.op != Op::StrAppend { return false; }
            let Some(Immediate::LocalSlot(slot)) = inst.immediate else { return true; };
            let plain_string_slot = |slot: LocalSlotId| {
                self.builder.function().locals.get(slot.as_raw() as usize).is_some_and(|local| {
                    local.kind == LocalKind::PhpLocal && local.ir_type == IrType::Str
                        && local.php_type == PhpType::Str
                })
            };
            // The RHS local was proved a plain string slot when the append was lowered; a later
            // store or `unset` can still widen it to Mixed storage, whose load copies an owner
            // the append never releases.
            let rhs_widened = inst.operands.get(1).is_some_and(|operand| {
                self.builder.value_defining_instruction(*operand).is_some_and(|source| {
                    source.op == Op::LoadLocal && match source.immediate {
                        Some(Immediate::LocalSlot(rhs_slot)) => !plain_string_slot(rhs_slot),
                        _ => true,
                    }
                })
            });
            !plain_string_slot(slot) || rhs_widened
        });
        let invalidated_read = self.borrowed_string_call_operands.iter().any(|value| {
            let Some(inst) = self.builder.value_defining_instruction(*value) else { return false; };
            if !matches!(inst.op, Op::LoadLocal | Op::LoadStaticLocal | Op::LoadRefCell) { return false; }
            let Some(Immediate::LocalSlot(slot)) = inst.immediate else { return true; };
            self.builder.local_php_type(slot).codegen_repr() != self.builder.value_php_type(*value).codegen_repr()
        });
        let owned_offsets: HashSet<_> = self.string_offset_receivers.iter().filter_map(|(span, value)| {
            let inst = self.builder.value_defining_instruction(*value)?;
            let Some(Immediate::LocalSlot(slot)) = inst.immediate else { return None; };
            crate::ir::local_load_coercion_owns_result(
                &self.builder.local_php_type(slot), &self.builder.value_php_type(*value),
            ).then_some(*span)
        }).collect();
        let widened_casts = self.widened_borrowed_string_cast_locals();
        let widened_typed_refs = self.widened_typed_ref_locals();
        if invalidated_append || invalidated_read || !owned_offsets.is_empty() || !widened_casts.is_empty()
            || !widened_typed_refs.is_empty()
        {
            // Replay the existing ownership path instead of repairing a consuming
            // store piecemeal: widened loads, acquires and old-owner releases must agree.
            // The cast replay copies only locals whose finished slot frees the load.
            self.restore(checkpoint);
            self.owned_string_offset_sites.extend(owned_offsets);
            self.owned_string_cast_locals = widened_casts;
            self.typed_ref_temp_locals.extend(widened_typed_refs);
            if invalidated_append { self.consuming_string_append_enabled = false; }
            if invalidated_read { self.borrowed_string_calls_enabled = false; }
            lower(self);
        }
    }

    /// Returns locals a `(string)` cast borrowed whose finished slot frees that load.
    ///
    /// The cast is lowered before a later store can widen the slot, so the first
    /// pass borrows. Codegen then detaches an owned string from the widened slot
    /// and the borrowed cast would leak it. The replay copies those locals only.
    fn widened_borrowed_string_cast_locals(&self) -> HashSet<String> {
        self.provisional_borrowed_string_casts.iter().filter(|name| {
            let locals = self.builder.function().locals.iter().filter(|local| {
                local.name.as_deref().is_some_and(|stored| {
                    stored.strip_suffix("#cow").unwrap_or(stored) == name.as_str()
                })
            });
            let mut found = false;
            let mut owns = false;
            for local in locals {
                found = true;
                owns |= crate::ir::local_load_coercion_owns_result(&local.php_type, &PhpType::Str);
            }
            !found || owns
        }).cloned().collect()
    }

    /// Returns locals bound to a concrete scalar by-reference parameter whose finished slot is
    /// boxed Mixed storage.
    ///
    /// The call hands the callee the slot's address as raw scalar storage, so a later store
    /// that widens the slot would leave the callee writing a raw payload over a boxed cell.
    /// The replay passes those locals through a typed temporary and assigns it back.
    fn widened_typed_ref_locals(&self) -> HashSet<String> {
        self.provisional_typed_ref_locals.iter().filter(|name| {
            !self.typed_ref_temp_locals.contains(*name)
                && self.builder.function().locals.iter().any(|local| {
                    local.name.as_deref().is_some_and(|stored| {
                        stored.strip_suffix("#cow").unwrap_or(stored) == name.as_str()
                    }) && local.php_type.codegen_repr() == PhpType::Mixed
                })
        }).cloned().collect()
    }

    /// Proves an initialized local can hand its string owner to a consuming append.
    pub(crate) fn consuming_string_slot(&self, name: &str, span: Span) -> Option<LocalSlotId> {
        if !self.consuming_string_append_enabled { return None; }
        let slot = *self.local_slots.get(name)?;
        let local = self.builder.function().locals.get(slot.as_raw() as usize)?;
        (local.kind == LocalKind::PhpLocal && local.ir_type == IrType::Str
            && local.php_type == PhpType::Str && self.local_type(name) == PhpType::Str
            && !self.builder.function().params.iter().any(|param| param.name == name)
            && self.slot_is_initialized(slot) && !self.local_uses_global_storage(name)
            && !self.extern_globals.contains_key(name) && !self.is_ref_bound_local(name)
            && !self.has_eval_barrier() && !self.eval_executed()
            && !self.should_store_to_eval_scope(name)
            && !self.is_recorded_retype_site(span, name)
            && !self.is_recorded_mixed_storage_site(span, name)).then_some(slot)
    }

    /// Installs an append's replacement owner without acquiring or retiring the consumed owner.
    pub(crate) fn store_consumed_string(
        &mut self, name: &str, slot: LocalSlotId, value: LoweredValue, span: Span,
    ) {
        self.clear_static_callable_local(name);
        self.clear_reflection_class_local(name);
        self.clear_reflection_function_local(name);
        self.clear_reflection_property_local(name);
        self.clear_reflection_method_local(name);
        self.clear_reflection_arg_array_local(name);
        self.clear_fiber_start_sig(name);
        self.store_slot_with_op(slot, value, Op::StoreLocal, Some(span));
        self.set_local_type(name, PhpType::Str);
    }

}
