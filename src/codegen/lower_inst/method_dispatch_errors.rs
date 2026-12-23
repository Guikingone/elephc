//! Purpose:
//! Emits the catchable `Error`s a method call raises once the receiver is known not to be a
//! callable object of a class that declares that method: non-object receivers and
//! `Call to undefined method`.
//!
//! Called from:
//! - `method_dispatch::lower_method_call` for a statically non-object receiver.
//! - `method_dispatch::lower_mixed_method_call` after the native class ladder misses.
//!
//! Key details:
//! - Bool receivers name `true` or `false`. PHP does not say `on bool`.
//! - EIR selects magic hooks, binds their arguments and owns exceptional cleanup.
//! - This emitter only diagnoses native dispatch misses and receiver types.

use super::*;

/// One runtime class that declares the method at a count this call does not satisfy.
struct ArityMismatch {
    class_id: u64,
    message: String,
}

/// Throws PHP's catchable member-call `Error` for a receiver whose static type is not an object.
///
/// `Int`, `Float`, `Str`, `Bool`, `Array` and `Void` name the runtime type.
/// `Bool` loads the value so `false` and `true` stay distinct. Any other representation,
/// including iterables and pointers, stays a compile error: those values can still be objects.
pub(super) fn emit_static_non_object_method_error(
    ctx: &mut FunctionContext<'_>,
    object: ValueId,
    method_name: &str,
    object_ty: &PhpType,
) -> Result<()> {
    if *object_ty == PhpType::Callable {
        super::exceptions::emit_error(ctx, &format!("Call to undefined method Closure::{method_name}()"));
        return Ok(());
    }
    match static_member_type_name(object_ty)? {
        Some(type_name) => emit_member_function_error(ctx, method_name, type_name),
        None => {
            ctx.load_value_to_result(object)?;
            emit_bool_member_error(ctx, method_name, "method_on_false");
        }
    }
    Ok(())
}

/// Throws the member-call `Error` for a boxed receiver whose runtime tag is not an object.
///
/// The unboxed tag is still in the integer result and the payload is still in the mixed
/// payload register. Tag 8 stays `on null`. A bool payload selects `on true` or `on false`.
///
/// The tag-to-type-name ladder is ONE shared leaf (`non_object_type_name_helper`); the site only
/// builds `Call to a member function m() on <type>` and raises it through the shared dynamic
/// throw, instead of carrying eleven compare arms and eleven static raises. A zero-length name
/// marks a `Closure`, whose message is the undefined-method one.
pub(super) fn emit_mixed_non_object_method_fatal(
    ctx: &mut FunctionContext<'_>,
    method_name: &str,
) {
    if super::exceptions::shares_dynamic_throw(ctx) {
        emit_non_object_tail_call(ctx, method_name);
        return;
    }
    let helper = non_object_type_name_helper(ctx);
    abi::emit_call_label(ctx.emitter, &helper);
    let (_, len_reg) = abi::string_result_regs(ctx.emitter);
    let closure_label = ctx.next_label("mixed_method_on_closure");
    match ctx.emitter.target.arch {
        Arch::AArch64 => {
            ctx.emitter.instruction(&format!("cbz {len_reg}, {closure_label}")); // a zero-length name marks a Closure receiver
        }
        Arch::X86_64 => {
            ctx.emitter.instruction(&format!("test {len_reg}, {len_reg}"));     // a zero-length name marks a Closure receiver
            ctx.emitter.instruction(&format!("jz {closure_label}"));            // Closure receivers raise the undefined-method message
        }
    }
    super::runtime_class_messages::emit_concat_static_prefix(
        ctx,
        &format!("Call to a member function {method_name}() on "),
    );
    abi::emit_call_label(ctx.emitter, "__rt_str_persist");
    super::exceptions::emit_error_from_string_result(ctx);
    ctx.emitter.label(&closure_label);
    super::exceptions::emit_error(ctx, &format!("Call to undefined method Closure::{method_name}()"));
}

/// Calls the per-method helper that raises the non-object member-call `Error`; it never returns.
///
/// In: the unbox tag and payload where `__rt_mixed_unbox` left them. The line travels in the
/// fourth argument register and the file record in the fifth, which the payload does not occupy.
fn emit_non_object_tail_call(ctx: &mut FunctionContext<'_>, method_name: &str) {
    let helper = non_object_type_name_helper(ctx);
    let throw = super::exceptions::ensure_dynamic_throw_helper(ctx, "Error", "_spl_error_class_id");
    let key = format!("non_object_method_tail:{method_name}");
    let label = ctx.keyed_global_label(&key, "non_object_method_tail");
    if ctx.shared.first_keyed_helper_emission(&key) {
        let frame_slot_base = ctx.emitter.frame_slot_base.take();
        let scope = ctx.emitter.begin_out_of_line();
        ctx.emit_keyed_helper(&key, |ctx| {
            let nested = abi::nested_call_reg(ctx.emitter);
            let line_arg = abi::int_arg_reg_name(ctx.emitter.target, 3);
            ctx.emitter.label_global(&label);
            crate::codegen::shared_helper::emit_helper_entry(ctx);
            abi::emit_reg_move(ctx.emitter, nested, line_arg);
            abi::emit_push_reg(ctx.emitter, abi::int_arg_reg_name(ctx.emitter.target, 4));
            abi::emit_call_label(ctx.emitter, &helper);
            let (_, len_reg) = abi::string_result_regs(ctx.emitter);
            let closure_label = ctx.next_label("mixed_method_on_closure");
            let raise_label = ctx.next_label("mixed_method_raise");
            match ctx.emitter.target.arch {
                Arch::AArch64 => {
                    ctx.emitter.instruction(&format!("cbz {len_reg}, {closure_label}")); // a zero-length name marks a Closure receiver
                }
                Arch::X86_64 => {
                    ctx.emitter.instruction(&format!("test {len_reg}, {len_reg}")); // a zero-length name marks a Closure receiver
                    ctx.emitter.instruction(&format!("jz {closure_label}"));    // Closure receivers raise the undefined-method message
                }
            }
            super::runtime_class_messages::emit_concat_static_prefix(
                ctx,
                &format!("Call to a member function {method_name}() on "),
            );
            abi::emit_jump(ctx.emitter, &raise_label);
            ctx.emitter.label(&closure_label);
            let (data_label, len) = ctx
                .data
                .add_string(format!("Call to undefined method Closure::{method_name}()").as_bytes());
            let (ptr_reg, len_reg) = abi::string_result_regs(ctx.emitter);
            abi::emit_symbol_address(ctx.emitter, ptr_reg, &data_label);
            abi::emit_load_int_immediate(ctx.emitter, len_reg, len as i64);
            ctx.emitter.label(&raise_label);
            abi::emit_call_label(ctx.emitter, "__rt_str_persist");
            let throw_line = abi::int_arg_reg_name(ctx.emitter.target, 0);
            abi::emit_reg_move(ctx.emitter, throw_line, nested);
            let file_arg = abi::int_arg_reg_name(ctx.emitter.target, super::exceptions::DYNAMIC_THROW_FILE_ARG);
            abi::emit_load_temporary_stack_slot(ctx.emitter, file_arg, 0);
            abi::emit_call_label(ctx.emitter, &throw);
        });
        ctx.emitter.end_out_of_line(scope);
        ctx.emitter.frame_slot_base = frame_slot_base;
    }
    let line = ctx.current_source_location().map_or(0, |(_, line)| line);
    let line_arg = abi::int_arg_reg_name(ctx.emitter.target, 3);
    abi::emit_load_int_immediate(ctx.emitter, line_arg, i64::from(line));
    super::exceptions::emit_load_source_file_record(ctx, abi::int_arg_reg_name(ctx.emitter.target, 4));
    abi::emit_call_label(ctx.emitter, &label);
}

/// Returns the entry of the shared leaf that names the PHP type of a non-object boxed receiver.
///
/// In: the unbox tag in the integer result register and the payload in the payload register.
/// Out: the type name in the string-result registers; a zero length marks a `Closure`. A tag
/// outside the table (never produced by the unbox helper) is named `null`; a bool payload picks
/// `true` or `false`, as PHP words it.
fn non_object_type_name_helper(ctx: &mut FunctionContext<'_>) -> String {
    let key = "non_object_type_name".to_string();
    let label = ctx.keyed_global_label(&key, "non_object_type_name");
    if !ctx.shared.first_keyed_helper_emission(&key) {
        return label;
    }
    let frame_slot_base = ctx.emitter.frame_slot_base.take();
    let scope = ctx.emitter.begin_out_of_line();
    ctx.emit_keyed_helper(&key, |ctx| {
        let target = ctx.emitter.target;
        let tag_reg = abi::int_result_reg(ctx.emitter);
        let payload = crate::codegen_support::mixed_unbox_payload_reg(target);
        let (ptr_reg, len_reg) = abi::string_result_regs(ctx.emitter);
        let compare_reg = abi::temp_int_reg(target);
        ctx.emitter.label_global(&label);
        let mut arms = Vec::new();
        for (tag, type_name) in super::objects::RUNTIME_TAGS
            .iter()
            .filter(|(tag, _)| *tag != super::objects::BOOL_TAG)
        {
            let arm = ctx.next_label(&format!("non_object_type_{type_name}"));
            abi::emit_load_int_immediate(ctx.emitter, compare_reg, i64::from(*tag));
            emit_cmp_regs(ctx, tag_reg, compare_reg);
            abi::emit_branch_if_equal_wide(ctx.emitter, &arm);
            arms.push((*type_name, arm));
        }
        let bool_arm = ctx.next_label("non_object_type_bool");
        abi::emit_load_int_immediate(ctx.emitter, compare_reg, i64::from(super::objects::BOOL_TAG));
        emit_cmp_regs(ctx, tag_reg, compare_reg);
        abi::emit_branch_if_equal_wide(ctx.emitter, &bool_arm);
        // A tag outside the table is not produced by the unbox helper. Name it as null.
        emit_type_name_return(ctx, "null", ptr_reg, len_reg);
        for (type_name, arm) in &arms {
            ctx.emitter.label(arm);
            if *type_name == "Closure" {
                abi::emit_load_int_immediate(ctx.emitter, ptr_reg, 0);
                abi::emit_load_int_immediate(ctx.emitter, len_reg, 0);
                abi::emit_return(ctx.emitter);
            } else {
                emit_type_name_return(ctx, type_name, ptr_reg, len_reg);
            }
        }
        ctx.emitter.label(&bool_arm);
        let false_arm = ctx.next_label("non_object_type_false");
        match target.arch {
            Arch::AArch64 => {
                ctx.emitter.instruction(&format!("cbz {payload}, {false_arm}")); // a zero payload is false
            }
            Arch::X86_64 => {
                ctx.emitter.instruction(&format!("test {payload}, {payload}")); // a zero payload is false
                ctx.emitter.instruction(&format!("jz {false_arm}"));            // the false arm
            }
        }
        emit_type_name_return(ctx, "true", ptr_reg, len_reg);
        ctx.emitter.label(&false_arm);
        emit_type_name_return(ctx, "false", ptr_reg, len_reg);
    });
    ctx.emitter.end_out_of_line(scope);
    ctx.emitter.frame_slot_base = frame_slot_base;
    label
}

/// Loads a static type name into the string-result registers and returns.
fn emit_type_name_return(ctx: &mut FunctionContext<'_>, name: &str, ptr_reg: &str, len_reg: &str) {
    let (data_label, len) = ctx.data.add_string(name.as_bytes());
    abi::emit_symbol_address(ctx.emitter, ptr_reg, &data_label);
    abi::emit_load_int_immediate(ctx.emitter, len_reg, len as i64);
    abi::emit_return(ctx.emitter);
}

/// Throws an arity error for a declared native method, or names the missing runtime method.
///
/// Magic hooks are selected and their arguments are rooted in EIR before reaching this path.
pub(super) fn emit_undefined_or_arity_error(
    ctx: &mut FunctionContext<'_>,
    inst: &Instruction,
    receiver_reg: &str,
    method_name: &str,
) -> Result<()> {
    // The classes declaring the method at another count, and their messages, live in ONE helper per
    // (method, operand count): the site used to carry a class-id ladder and one raise per such
    // class. The helper answers the message of the receiver's class, or nothing.
    let helper = arity_message_helper(ctx, method_name, inst.operands.len())?;
    if super::exceptions::shares_dynamic_throw(ctx) {
        emit_undefined_tail_call(ctx, receiver_reg, method_name, inst.operands.len(), &helper);
        return Ok(());
    }
    let target = ctx.emitter.target;
    abi::emit_push_reg(ctx.emitter, receiver_reg);
    abi::emit_reg_move(ctx.emitter, abi::int_arg_reg_name(target, 0), receiver_reg);
    abi::emit_call_label(ctx.emitter, &helper);
    let undefined = ctx.next_label("mixed_method_undefined");
    let (ptr_reg, _) = abi::string_result_regs(ctx.emitter);
    match target.arch {
        Arch::AArch64 => {
            ctx.emitter.instruction(&format!("cbz {ptr_reg}, {undefined}"));    // no arity message: the method is undefined
        }
        Arch::X86_64 => {
            ctx.emitter.instruction(&format!("test {ptr_reg}, {ptr_reg}"));     // no arity message: the method is undefined
            ctx.emitter.instruction(&format!("jz {undefined}"));                // the method is undefined
        }
    }
    abi::emit_release_temporary_stack(ctx.emitter, 16);
    super::exceptions::emit_argument_count_error_from_string_result(ctx);
    ctx.emitter.label(&undefined);
    abi::emit_load_temporary_stack_slot(ctx.emitter, receiver_reg, 0);
    abi::emit_release_temporary_stack(ctx.emitter, 16);
    emit_undefined_method_fatal(ctx, receiver_reg, method_name);
    Ok(())
}

/// Calls the per-(method, count) helper that raises the arity or undefined-method error of the
/// receiver in `receiver_reg`; it never returns.
fn emit_undefined_tail_call(
    ctx: &mut FunctionContext<'_>,
    receiver_reg: &str,
    method_name: &str,
    operand_count: usize,
    arity_helper: &str,
) {
    let error = super::exceptions::ensure_dynamic_throw_helper(ctx, "Error", "_spl_error_class_id");
    let count_error = super::exceptions::ensure_dynamic_throw_helper(
        ctx,
        "ArgumentCountError",
        "_spl_argument_count_error_class_id",
    );
    let key = format!("undefined_method_tail:{method_name}:{operand_count}");
    let label = ctx.keyed_global_label(&key, "undefined_method_tail");
    if ctx.shared.first_keyed_helper_emission(&key) {
        let frame_slot_base = ctx.emitter.frame_slot_base.take();
        let scope = ctx.emitter.begin_out_of_line();
        ctx.emit_keyed_helper(&key, |ctx| {
            let target = ctx.emitter.target;
            let nested = abi::nested_call_reg(ctx.emitter);
            ctx.emitter.label_global(&label);
            crate::codegen::shared_helper::emit_helper_entry(ctx);
            abi::emit_reg_move(ctx.emitter, nested, abi::int_arg_reg_name(target, 1));
            // Below the receiver: the receiver stays at offset 0 and the file record at 16.
            abi::emit_push_reg(ctx.emitter, abi::int_arg_reg_name(target, 2));
            let object_arg = abi::int_arg_reg_name(target, 0);
            abi::emit_push_reg(ctx.emitter, object_arg);
            let file_arg = abi::int_arg_reg_name(target, super::exceptions::DYNAMIC_THROW_FILE_ARG);
            abi::emit_call_label(ctx.emitter, arity_helper);
            let undefined = ctx.next_label("mixed_method_undefined");
            let (ptr_reg, _) = abi::string_result_regs(ctx.emitter);
            match target.arch {
                Arch::AArch64 => {
                    ctx.emitter.instruction(&format!("cbz {ptr_reg}, {undefined}")); // no arity message: the method is undefined
                }
                Arch::X86_64 => {
                    ctx.emitter.instruction(&format!("test {ptr_reg}, {ptr_reg}")); // no arity message: the method is undefined
                    ctx.emitter.instruction(&format!("jz {undefined}"));        // the method is undefined
                }
            }
            let throw_line = abi::int_arg_reg_name(target, 0);
            abi::emit_reg_move(ctx.emitter, throw_line, nested);
            abi::emit_load_temporary_stack_slot(ctx.emitter, file_arg, 16);
            abi::emit_call_label(ctx.emitter, &count_error);
            ctx.emitter.label(&undefined);
            let receiver = abi::int_result_reg(ctx.emitter);
            abi::emit_load_temporary_stack_slot(ctx.emitter, receiver, 0);
            super::runtime_class_messages::emit_runtime_class_name_to_string_result(
                ctx, receiver, "object",
            );
            super::runtime_class_messages::emit_concat_static_prefix(
                ctx,
                "Call to undefined method ",
            );
            super::runtime_class_messages::emit_concat_static_suffix(
                ctx,
                &format!("::{method_name}()"),
            );
            abi::emit_call_label(ctx.emitter, "__rt_str_persist");
            abi::emit_reg_move(ctx.emitter, throw_line, nested);
            abi::emit_load_temporary_stack_slot(ctx.emitter, file_arg, 16);
            abi::emit_call_label(ctx.emitter, &error);
        });
        ctx.emitter.end_out_of_line(scope);
        ctx.emitter.frame_slot_base = frame_slot_base;
    }
    let line = ctx.current_source_location().map_or(0, |(_, line)| line);
    let target = ctx.emitter.target;
    abi::emit_reg_move(ctx.emitter, abi::int_arg_reg_name(target, 0), receiver_reg);
    abi::emit_load_int_immediate(ctx.emitter, abi::int_arg_reg_name(target, 1), i64::from(line));
    super::exceptions::emit_load_source_file_record(ctx, abi::int_arg_reg_name(target, 2));
    abi::emit_call_label(ctx.emitter, &label);
}

/// Returns the entry of the shared helper that names the arity error of a receiver's class.
///
/// In: the receiver object in the first argument register. Out: the static message in the
/// string-result registers when the receiver's class declares the method at another count, a null
/// pointer otherwise. The helper is a leaf with no frame; its messages are data.
fn arity_message_helper(
    ctx: &mut FunctionContext<'_>,
    method_name: &str,
    operand_count: usize,
) -> Result<String> {
    let key = format!("arity_message:{}:{}", php_symbol_key(method_name), operand_count);
    let label = ctx.keyed_global_label(&key, "arity_message");
    if !ctx.shared.first_keyed_helper_emission(&key) {
        return Ok(label);
    }
    let arity = arity_mismatches(ctx, method_name, operand_count)?;
    let messages = arity
        .iter()
        .map(|mismatch| ctx.data.add_string(mismatch.message.as_bytes()))
        .collect::<Vec<_>>();
    let frame_slot_base = ctx.emitter.frame_slot_base.take();
    let scope = ctx.emitter.begin_out_of_line();
    ctx.emit_keyed_helper(&key, |ctx| {
        ctx.emitter.label_global(&label);
        let target = ctx.emitter.target;
        let (ptr_reg, len_reg) = abi::string_result_regs(ctx.emitter);
        let class_id_reg = abi::symbol_scratch_reg(ctx.emitter);
        let compare_reg = abi::temp_int_reg(target);
        abi::emit_load_from_address(ctx.emitter, class_id_reg, abi::int_arg_reg_name(target, 0), 0);
        let labels = arity.iter().map(|_| ctx.next_label("arity_message_class")).collect::<Vec<_>>();
        for (mismatch, class_label) in arity.iter().zip(&labels) {
            abi::emit_load_int_immediate(ctx.emitter, compare_reg, mismatch.class_id as i64);
            emit_cmp_regs(ctx, class_id_reg, compare_reg);
            abi::emit_branch_if_equal_wide(ctx.emitter, class_label);
        }
        abi::emit_load_int_immediate(ctx.emitter, ptr_reg, 0);
        abi::emit_return(ctx.emitter);
        for ((data_label, len), class_label) in messages.iter().zip(&labels) {
            ctx.emitter.label(class_label);
            abi::emit_symbol_address(ctx.emitter, ptr_reg, data_label);
            abi::emit_load_int_immediate(ctx.emitter, len_reg, *len as i64);
            abi::emit_return(ctx.emitter);
        }
    });
    ctx.emitter.end_out_of_line(scope);
    ctx.emitter.frame_slot_base = frame_slot_base;
    Ok(label)
}

/// The PHP type name for a static non-object receiver, or `None` when the bool must be loaded.
fn static_member_type_name(ty: &PhpType) -> Result<Option<&'static str>> {
    let name = match ty {
        PhpType::Bool => return Ok(None),
        PhpType::False => "false",
        PhpType::Int => "int",
        PhpType::Float => "float",
        PhpType::Str => "string",
        PhpType::Array(_) | PhpType::AssocArray { .. } => "array",
        PhpType::Void | PhpType::Never => "null",
        other => {
            return Err(CodegenIrError::unsupported(format!(
                "method call receiver for PHP type {:?}",
                other
            )));
        }
    };
    Ok(Some(name))
}

/// Throws `Call to a member function {method}() on {type_name}`.
fn emit_member_function_error(ctx: &mut FunctionContext<'_>, method_name: &str, type_name: &str) {
    super::exceptions::emit_error(
        ctx,
        &format!("Call to a member function {method_name}() on {type_name}"),
    );
}

/// Splits the integer result into `on true` and `on false`.
///
/// Zero is `false`. The false arm is reached only by that branch.
fn emit_bool_member_error(ctx: &mut FunctionContext<'_>, method_name: &str, false_prefix: &str) {
    let false_label = ctx.next_label(false_prefix);
    abi::emit_branch_if_int_result_zero(ctx.emitter, &false_label);
    emit_member_function_error(ctx, method_name, "true");
    ctx.emitter.label(&false_label);
    emit_member_function_error(ctx, method_name, "false");
}

/// Throws `Call to undefined method Class::method()` using the receiver's runtime class.
pub(super) fn emit_undefined_method_fatal(
    ctx: &mut FunctionContext<'_>,
    receiver_reg: &str,
    method_name: &str,
) {
    super::runtime_class_messages::emit_runtime_class_name_to_string_result(
        ctx,
        receiver_reg,
        "object",
    );
    super::runtime_class_messages::emit_concat_static_prefix(ctx, "Call to undefined method ");
    super::runtime_class_messages::emit_concat_static_suffix(
        ctx,
        &format!("::{method_name}()"),
    );
    abi::emit_call_label(ctx.emitter, "__rt_str_persist");
    super::exceptions::emit_error_from_string_result(ctx);
}

/// Compares two integer registers. The following branch reads the condition.
fn emit_cmp_regs(ctx: &mut FunctionContext<'_>, left: &str, right: &str) {
    let text = format!("cmp {left}, {right}");
    ctx.emitter.instruction(&text);                                             // compare the receiver class id with this candidate
}

/// Classes that declare `method_name` but not at this operand count.
///
/// A count that is in range for a defaulted or variadic signature is omitted: the native
/// ladder only emits an exact arity, and reporting that call as undefined would be worse
/// than leaving it for the final undefined-method error.
fn arity_mismatches(
    ctx: &FunctionContext<'_>,
    method_name: &str,
    operand_count: usize,
) -> Result<Vec<ArityMismatch>> {
    let method_key = php_symbol_key(method_name);
    let mut mismatches = Vec::new();
    for (class_name, info) in &ctx.module.class_infos {
        let Some(signature) = info.methods.get(&method_key) else {
            continue;
        };
        let source_count =
            crate::codegen_support::source_method_adapters::source_visible_signature(signature)
                .ok()
                .map(|source| source.params.len() + 1);
        if signature.params.len() + 1 == operand_count || source_count == Some(operand_count) {
            continue;
        }
        let Some(message) = arity_message(class_name, method_name, signature, operand_count) else {
            continue;
        };
        mismatches.push(ArityMismatch {
            class_id: info.class_id,
            message,
        });
    }
    mismatches.sort_by_key(|mismatch| mismatch.class_id);
    Ok(mismatches)
}

/// PHP's too-few sentence, without a source location in the middle.
fn arity_message(
    class_name: &str,
    method_name: &str,
    signature: &FunctionSig,
    operand_count: usize,
) -> Option<String> {
    let provided = operand_count.saturating_sub(1);
    let regular = crate::types::call_args::regular_param_count(signature);
    let required = crate::types::call_args::required_param_count(signature);
    if provided < required {
        let bound = if required < regular { "at least" } else { "exactly" };
        return Some(format!(
            "Too few arguments to function {class_name}::{method_name}(), {provided} passed and {bound} {required} expected"
        ));
    }
    None
}
