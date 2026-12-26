//! Purpose:
//! Preserves php's errors for the names `newInstanceWithoutConstructor()` cannot build: abstract
//! classes, enums, the contract's internal-final classes and interfaces.
//!
//! Called from:
//! - The dynamic constructorless allocation entry, before the candidate lookup and on its miss.
//!
//! Key details:
//! - Native SimpleXML factory allocation deliberately bypasses this strict guard.
//! - The saved class string is popped before the shared catchable error emitters run.
//! - Internal-final classes must be refused here as well as in the statically known path:
//!   a nullsafe/dynamic `ReflectionClass` call has no compile-time class name. They are never
//!   candidates, so only a miss compares their names and an ordinary class pays nothing.

use super::*;

/// Rejects known abstract and enum names before the candidate lookup.
pub(super) fn emit_constructorless_abstract_refusals(
    ctx: &mut FunctionContext<'_>,
    inst: &Instruction,
) {
    if matches!(inst.immediate, Some(Immediate::Bool(true))) { return; }
    let mut classes = ctx.module.class_infos.iter()
        .filter(|(_, info)| info.is_abstract)
        .map(|(name, _)| (name.clone(), "abstract class"))
        .chain(ctx.module.enum_infos.keys().map(|name| (name.clone(), "enum")))
        .collect::<Vec<_>>();
    classes.sort();
    if classes.is_empty() { return; }
    let done = ctx.next_label("constructorless_refusal_done");
    let labels = classes.iter().map(|(class, _)| {
        let label = ctx.next_label("constructorless_abstract_error");
        emit_branch_if_dynamic_new_mixed_class_name_matches(ctx, class, &label);
        label
    }).collect::<Vec<_>>();
    abi::emit_jump(ctx.emitter, &done);
    for ((class, kind), label) in classes.iter().zip(&labels) {
        ctx.emitter.label(label);
        abi::emit_release_temporary_stack(ctx.emitter, 16);
        super::super::exceptions::emit_error(ctx, &format!("Cannot instantiate {kind} {class}"));
    }
    ctx.emitter.label(&done);
}

/// Rejects, once no candidate matched, an internal-final class and an interface. Falls through
/// with the class string still saved when the name is neither.
pub(super) fn emit_constructorless_miss_refusals(ctx: &mut FunctionContext<'_>, inst: &Instruction) {
    if matches!(inst.immediate, Some(Immediate::Bool(true))) { return; }
    let classes = elephc_builtin_contract::INTERNAL_FINAL_CLASSES;
    let labels = classes.iter().map(|class| {
        let label = ctx.next_label("constructorless_internal_final_error");
        emit_branch_if_dynamic_new_mixed_class_name_matches(ctx, class, &label);
        label
    }).collect::<Vec<_>>();
    let done = ctx.next_label("constructorless_miss_refusal_done");
    let (text_ptr, text_len) = abi::string_result_regs(ctx.emitter);
    abi::emit_load_temporary_stack_slot(ctx.emitter, text_ptr, 0);
    abi::emit_load_temporary_stack_slot(ctx.emitter, text_len, 8);
    abi::emit_call_label(ctx.emitter, "__rt_instanceof_lookup");
    match ctx.emitter.target.arch {
        Arch::AArch64 => {
            ctx.emitter.instruction(&format!("cbz x0, {done}"));                // an unknown name keeps the class-not-found path
            ctx.emitter.instruction(&format!("cbz x2, {done}"));                // kind 0 is a class, any other an interface
        }
        Arch::X86_64 => {
            ctx.emitter.instruction("test rax, rax");                           // did the name resolve to metadata?
            ctx.emitter.instruction(&format!("je {done}"));                     // an unknown name keeps the class-not-found path
            ctx.emitter.instruction("test rdx, rdx");                           // kind 0 is a class, any other an interface
            ctx.emitter.instruction(&format!("je {done}"));                     // a class keeps the class-not-found path
        }
    }
    abi::emit_load_temporary_stack_slot(ctx.emitter, text_ptr, 0);
    abi::emit_load_temporary_stack_slot(ctx.emitter, text_len, 8);
    super::super::runtime_class_messages::emit_concat_static_prefix(ctx, "Cannot instantiate interface ");
    abi::emit_call_label(ctx.emitter, "__rt_str_persist");
    abi::emit_release_temporary_stack(ctx.emitter, 16);
    super::super::exceptions::emit_error_from_string_result(ctx);
    for (class, label) in classes.iter().zip(&labels) {
        ctx.emitter.label(label);
        abi::emit_release_temporary_stack(ctx.emitter, 16);
        super::super::exceptions::emit_reflection_exception_at(
            ctx,
            &format!(
                "Class {class} is an internal class marked as final that cannot be instantiated without invoking its constructor"
            ),
            None,
        );
    }
    ctx.emitter.label(&done);
}
