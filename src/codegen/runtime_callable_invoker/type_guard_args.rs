//! Purpose:
//! Checks a boxed argument a descriptor invoker binds to a declared parameter whose type a tag
//! list cannot decide: a class, `array`, `object`, `iterable`, `callable`, or a union. A value the
//! declaration refuses raises php's `TypeError`; one a union converts (`true` for `int|string`)
//! is replaced by the converted value.
//!
//! Called from:
//! - `owned_value_args::coerce()` for a regular parameter and the variadic loop of the parent
//!   module for each collected element.
//!
//! Key details:
//! - The verdict comes from the helper typed-property reference cells use for the same declared
//!   type, so a parameter and a property accept, convert and refuse the same values. The helper is
//!   called with a descriptor that asks for a verdict instead of a throw: the refusal is worded
//!   and raised from the invoker, which knows the callee, the parameter and the call site.
//! - `callable` is a member no property type has: it is answered by `__rt_is_callable_mixed`, and
//!   the rest of the union, when there is one, by the helper.
//! - A converting declaration always hands back an OWNED box (the retained argument or the
//!   replacement), so the caller reports one owner in both cases.

use super::*;

/// How an invoker judges one declared parameter, resolved while the module is at hand.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::codegen) struct ParameterTypeGuard {
    /// The weak and the strict verdict helpers; `None` for a declaration that is only `callable`.
    helpers: Option<(String, String)>,
    /// The descriptor record asking the helper for a verdict.
    verdict_record: String,
    /// Whether any php callable binds.
    callable: bool,
    /// Judges a callable only the callee's class reaches: php checks the parameter in its scope.
    callable_judge: Option<String>,
    /// Whether the program links the interpreter, whose objects are callable only to it.
    eval_bridge: bool,
    /// Whether an accepted value can be replaced by a converted one.
    converts: bool,
    /// The declared type.
    declared: PhpType,
    /// The declared type, spelled the way php spells it in a `TypeError`.
    type_name: String,
}

impl ParameterTypeGuard {
    /// The declared type's php spelling, for a refusal whose prefix is built at run time.
    pub(super) fn type_name(&self) -> &str {
        &self.type_name
    }

    /// Whether every value of the unboxed storage type `source` binds as it stands, so the
    /// argument needs no run-time verdict.
    pub(super) fn takes_storage(&self, source: &PhpType) -> bool {
        let takes = |declared: &PhpType| match source {
            PhpType::Array(_) | PhpType::AssocArray { .. } => matches!(
                declared,
                PhpType::Array(_) | PhpType::AssocArray { .. } | PhpType::Iterable
            ),
            PhpType::Object(_) => matches!(declared, PhpType::Object(class) if class.is_empty()),
            other => declared == other,
        };
        match &self.declared {
            PhpType::Union(members) => members.iter().any(takes),
            declared => takes(declared),
        }
    }
}

/// Whether `member` is a declaration part the shared verdict helper models.
fn helper_models(member: &PhpType) -> bool {
    matches!(
        member,
        PhpType::Int
            | PhpType::Float
            | PhpType::Str
            | PhpType::Bool
            | PhpType::False
            | PhpType::Void
            | PhpType::Array(_)
            | PhpType::AssocArray { .. }
            | PhpType::Iterable
            | PhpType::Object(_)
            | PhpType::Callable
    )
}

/// Splits a declared type into the part the helper judges and whether `callable` is a member.
///
/// `None` for a declaration that needs no check here: `mixed`, the scalars and nullable scalars
/// the scalar guard converts, the literal types, and the storage-only types of the extensions.
pub(in crate::codegen) fn judged_declaration(declared: &PhpType) -> Option<(Option<PhpType>, bool)> {
    // `Callable` is the descriptor storage of a parameter declared `Closure`: only an instance of
    // that class binds, not every callable.
    let is_callable = |member: &PhpType| matches!(member, PhpType::DeclaredCallable);
    match declared {
        PhpType::Callable => Some((Some(PhpType::Object("Closure".to_string())), false)),
        PhpType::Array(_) | PhpType::AssocArray { .. } | PhpType::Iterable | PhpType::Object(_) => {
            Some((Some(declared.clone()), false))
        }
        other if is_callable(other) => Some((None, true)),
        PhpType::Union(members) => {
            let callable = members.iter().any(is_callable);
            let rest = members.iter().filter(|member| !is_callable(member)).cloned().collect::<Vec<_>>();
            if !rest.iter().all(helper_models)
                || (!callable && scalar_param_args::nullable_scalar_member(declared).is_some())
            {
                return None;
            }
            match rest.len() {
                0 => Some((None, callable)),
                1 if callable => Some((rest.into_iter().next(), true)),
                _ => Some((Some(PhpType::Union(rest)), callable)),
            }
        }
        _ => None,
    }
}

/// Whether the helper of `declared` can answer with a converted value: a union with a scalar.
fn declaration_converts(declared: &PhpType) -> bool {
    matches!(declared, PhpType::Union(members) if members.iter().any(|member| matches!(
        member,
        PhpType::Int | PhpType::Float | PhpType::Str | PhpType::Bool | PhpType::False
    )))
}

/// Builds the guard of one declared parameter type, asking `helpers` for the pair of verdict
/// helpers of the part they judge. `collector` marks the element type of a variadic parameter;
/// `eval_bridge` tells that the program links the interpreter, and `callable_judge` names the
/// shared body that judges a callable from inside the callee's class.
pub(in crate::codegen) fn parameter_type_guard(
    data: &mut DataSection,
    declared: &PhpType,
    collector: bool,
    eval_bridge: bool,
    callable_judge: Option<&str>,
    helpers: impl FnOnce(&PhpType) -> (String, String),
) -> Option<ParameterTypeGuard> {
    // The scalar guard binds a plain scalar parameter; a collector has no guard of its own.
    let scalar_element = collector
        && matches!(declared, PhpType::Int | PhpType::Float | PhpType::Str | PhpType::Bool);
    let (judged, callable) = if scalar_element {
        (Some(declared.clone()), false)
    } else {
        judged_declaration(declared)?
    };
    let converts = scalar_element || judged.as_ref().is_some_and(declaration_converts);
    Some(ParameterTypeGuard {
        helpers: judged.as_ref().map(helpers),
        verdict_record: data.add_words(crate::codegen::lower_inst::verdict_only_refusal_record()),
        callable,
        callable_judge: callable_judge.filter(|_| callable).map(str::to_string),
        eval_bridge,
        converts,
        declared: declared.clone(),
        type_name: crate::types::diagnostic_names::php_property_type_name(declared),
    })
}

/// Branches to `accept` when the interpreter says the box on top of the stack is callable.
///
/// An object of a class `eval()` declared, and a closure it created, have no native callable
/// shape: only the eval context that owns the object knows. The stack is balanced either way.
fn emit_accept_eval_callable(emitter: &mut Emitter, accept: &str, other: &str) {
    let result = abi::int_result_reg(emitter);
    let first = abi::int_arg_reg_name(emitter.target, 0);
    let second = abi::int_arg_reg_name(emitter.target, 1);
    abi::emit_load_temporary_stack_slot(emitter, first, 0);
    let owner = emitter.target.extern_symbol("__elephc_eval_callable_owner_context");
    abi::emit_call_label(emitter, &owner);
    abi::emit_branch_if_int_result_zero(emitter, other);
    abi::emit_reg_move(emitter, first, result);
    abi::emit_load_temporary_stack_slot(emitter, second, 0);
    let judge = emitter.target.extern_symbol("__elephc_eval_is_callable");
    abi::emit_call_label(emitter, &judge);
    abi::emit_branch_if_int_result_nonzero(emitter, accept);
    emitter.label(other);
}

/// Judges the borrowed box in the integer result register.
///
/// `refuse` raises the `TypeError`; it is entered with the unboxed tag and payload in their
/// registers and must not return. Answers `true` when the result register now holds an owned
/// box, `false` when the argument was left in place.
pub(super) fn emit_guard(
    emitter: &mut Emitter,
    ctx: &mut InvokerEmitContext,
    guard: &ParameterTypeGuard,
    refuse: impl FnOnce(&mut Emitter, &mut InvokerEmitContext),
) -> bool {
    let result = abi::int_result_reg(emitter);
    let first = abi::int_arg_reg_name(emitter.target, 0);
    let accept = ctx.next_label("type_guard_accept");
    let done = ctx.next_label("type_guard_done");
    let refused = ctx.next_label("type_guard_refused");
    abi::emit_push_reg(emitter, result);
    if guard.callable {
        // -- any php callable binds, judged under php's own name rules --
        let profile = abi::symbol_scratch_reg(emitter);
        let value = abi::secondary_scratch_reg(emitter);
        abi::emit_symbol_address(emitter, profile, "_callable_strict_profile");
        abi::emit_load_int_immediate(emitter, value, i64::from(crate::strict_php::is_enabled()));
        abi::emit_store_to_address(emitter, value, profile, 0);
        abi::emit_load_temporary_stack_slot(emitter, result, 0);
        abi::emit_call_label(emitter, "__rt_is_callable_mixed");
        abi::emit_branch_if_int_result_nonzero(emitter, &accept);
        if let Some(judge) = &guard.callable_judge {
            abi::emit_load_temporary_stack_slot(emitter, result, 0);
            abi::emit_call_label(emitter, judge);
            abi::emit_branch_if_int_result_nonzero(emitter, &accept);
        }
        if guard.eval_bridge {
            emit_accept_eval_callable(emitter, &accept, &ctx.next_label("type_guard_not_eval"));
        }
    }
    let names_declaration = ctx.decl_line != 0;
    if let Some((weak, strict)) = &guard.helpers {
        let call = |emitter: &mut Emitter, label: &str| {
            // A deprecation the conversion raises names the declaration, as php's does.
            let sited = guard.converts && names_declaration;
            if sited {
                emit_decl_site_enter(emitter);
            }
            abi::emit_load_temporary_stack_slot(emitter, first, if sited { 16 } else { 0 });
            abi::emit_symbol_address(emitter, abi::int_arg_reg_name(emitter.target, 1), &guard.verdict_record);
            abi::emit_call_label(emitter, label);
            if sited {
                // Restoring the site stores through the symbol scratch register: the verdict waits.
                let (verdict, kept) = (abi::symbol_scratch_reg(emitter), abi::secondary_scratch_reg(emitter));
                abi::emit_reg_move(emitter, kept, verdict);
                emit_decl_site_leave(emitter);
                abi::emit_reg_move(emitter, verdict, kept);
            }
        };
        if guard.converts {
            let strict_label = ctx.next_label("type_guard_strict");
            let judged = ctx.next_label("type_guard_judged");
            scalar_param_args::emit_branch_if_strict_caller(emitter, &strict_label);
            call(emitter, weak);
            abi::emit_jump(emitter, &judged);
            emitter.label(&strict_label);
            call(emitter, strict);
            emitter.label(&judged);
        } else {
            call(emitter, weak);
        }
        // -- the helper leaves 0 (accepted), 1 (replaced) or 2 (refused) in the scratch register --
        let verdict = abi::symbol_scratch_reg(emitter);
        match emitter.target.arch {
            Arch::AArch64 => {
                emitter.instruction(&format!("cbz {verdict}, {accept}"));       // the declaration takes the value as it stands
                emitter.instruction(&format!("cmp {verdict}, #2"));             // was the value refused?
                emitter.instruction(&format!("b.ne {done}"));                   // no: the result register holds its owned replacement
            }
            Arch::X86_64 => {
                emitter.instruction(&format!("test {verdict}, {verdict}"));     // does the declaration take the value as it stands?
                emitter.instruction(&format!("jz {accept}"));                   // yes: bind the argument itself
                emitter.instruction(&format!("cmp {verdict}, 2"));              // was the value refused?
                emitter.instruction(&format!("jne {done}"));                    // no: the result register holds its owned replacement
            }
        }
    }
    emitter.label(&refused);
    abi::emit_load_temporary_stack_slot(emitter, result, 0);
    abi::emit_call_label(emitter, "__rt_mixed_unbox");
    refuse(emitter, ctx);
    emitter.label(&accept);
    abi::emit_load_temporary_stack_slot(emitter, result, 0);
    if guard.converts {
        abi::emit_incref_if_refcounted(emitter, &PhpType::Mixed);
    }
    emitter.label(&done);
    abi::emit_release_temporary_stack(emitter, 16);
    guard.converts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen_support::platform::{Platform, Target};

    /// The interpreter is asked about a value only once it owns it, and both answers leave the
    /// box where the guard keeps it, on every architecture.
    #[test]
    fn eval_callables_are_judged_by_their_owner_context() {
        for target in [
            Target::new(Platform::MacOS, Arch::AArch64),
            Target::new(Platform::Linux, Arch::AArch64),
            Target::new(Platform::Linux, Arch::X86_64),
        ] {
            let mut emitter = Emitter::new(target);
            emit_accept_eval_callable(&mut emitter, "accept", "other");
            let asm = emitter.output();
            let owner = asm.find(&target.extern_symbol("__elephc_eval_callable_owner_context")).unwrap();
            let judge = asm.find(&target.extern_symbol("__elephc_eval_is_callable")).unwrap();
            assert!(owner < asm.find("other").unwrap() && asm.find("other").unwrap() < judge, "{asm}");
            assert!(judge < asm.find("accept").unwrap(), "{asm}");
            assert!(!asm.contains("push") && !asm.contains("]!"), "{asm}");
        }
    }
}
