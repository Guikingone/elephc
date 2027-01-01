//! Purpose:
//! Lowers `is_a()` / `is_subclass_of()` runtime class-name relations through the shared
//! runtime lookup helpers instead of emitting an ancestor table at every call site.
//!
//! Called from:
//! - The typed is_a/is_subclass_of builtin lowerer in `types.rs`.
//!
//! Key details:
//! - `__rt_class_name_is_a` resolves both names through the module's compiled class/interface
//!   index and walks parents and interfaces through `__rt_exception_matches`; an eval bridge,
//!   when linked, settles names that only the interpreter declared.
//! - Object and boxed-object subjects keep their concrete runtime class name; a callable
//!   descriptor is a `Closure` only when it carries an object handle, and a `Closure` string
//!   relation matches only itself (it has no class-info entry in the runtime lookup).
//! - A runtime `$allow_string` flag gates only string subjects through PHP truthiness; object
//!   and Closure subjects ignore it.

use super::*;

/// Target name supplied to a class relation: a compile-time literal or a runtime string value.
enum RelationTarget<'a> {
    Literal(&'a str),
    Value(ValueId),
}

/// Emits a relation test for a dynamic string subject and a literal target.
pub(super) fn lower(
    ctx: &mut FunctionContext<'_>, inst: &Instruction, subject: ValueId,
    target: &str, exclude_self: bool,
) -> Result<()> {
    let flag = inst.operands.get(2).copied();
    let literal_flag = match flag {
        Some(value) => const_bool_operand(ctx, value)?,
        None => Some(exclude_self),
    };
    // No class name holds a NUL byte, so such a target names no class.
    if literal_flag == Some(false) || target.contains('\0') {
        emit_bool_result(ctx, false);
        return store_if_result(ctx, inst);
    }
    let subject_ty = ctx.value_php_type(subject)?;
    emit_compact_relation(
        ctx,
        inst,
        subject,
        &subject_ty,
        RelationTarget::Literal(target),
        exclude_self,
    )
}

/// Emits a relation test whose target class name is only known at runtime
/// (`is_a($name, $name, true)`, `is_subclass_of($object, $name)`).
pub(super) fn lower_runtime_target(
    ctx: &mut FunctionContext<'_>, inst: &Instruction, subject: ValueId,
    target: ValueId, exclude_self: bool,
) -> Result<()> {
    let subject_ty = ctx.value_php_type(subject)?;
    if ctx.module.required_runtime_features.eval_bridge {
        // An eval-declared object carries the class id of its nearest compiled ancestor, so the
        // compiled lookup would miss the eval class itself. Objects go to the eval bridge.
        match subject_ty {
            PhpType::Object(_) => {
                return super::super::lower_eval_object_is_a_dynamic(
                    ctx, inst, subject, target, exclude_self,
                );
            }
            PhpType::Mixed | PhpType::Union(_) => {
                let object_label = ctx.next_label("class_relation_eval_object");
                let done = ctx.next_label("class_relation_eval_done");
                ctx.load_value_to_reg(subject, abi::int_result_reg(ctx.emitter))?;
                abi::emit_call_label(ctx.emitter, "__rt_mixed_unbox");
                match ctx.emitter.target.arch {
                    Arch::AArch64 => {
                        ctx.emitter.instruction("cmp x0, #6");                     // runtime tag 6 means the subject is an object
                        ctx.emitter.instruction(&format!("b.eq {object_label}")); // ask the eval bridge about an object subject
                    }
                    Arch::X86_64 => {
                        ctx.emitter.instruction("cmp rax, 6");                     // runtime tag 6 means the subject is an object
                        ctx.emitter.instruction(&format!("je {object_label}"));   // ask the eval bridge about an object subject
                    }
                }
                emit_runtime_target(ctx, inst, subject, &subject_ty, target, exclude_self)?;
                abi::emit_jump(ctx.emitter, &done);
                ctx.emitter.label(&object_label);
                // A literal target keeps the named relation query objects always used.
                match optional_const_string_operand(ctx, target)? {
                    Some(literal) => super::super::lower_eval_object_is_a(
                        ctx, inst, subject, &literal, exclude_self,
                    )?,
                    None => super::super::lower_eval_object_is_a_dynamic(
                        ctx, inst, subject, target, exclude_self,
                    )?,
                }
                ctx.emitter.label(&done);
                return Ok(());
            }
            _ => {}
        }
    }
    emit_runtime_target(ctx, inst, subject, &subject_ty, target, exclude_self)
}

/// Emits the compact compiled-metadata half of a runtime-target relation.
fn emit_runtime_target(
    ctx: &mut FunctionContext<'_>, inst: &Instruction, subject: ValueId,
    subject_ty: &PhpType, target: ValueId, exclude_self: bool,
) -> Result<()> {
    emit_compact_relation(
        ctx,
        inst,
        subject,
        subject_ty,
        RelationTarget::Value(target),
        exclude_self,
    )
}

/// Emits `is_a()` / `is_subclass_of()` through `__rt_class_name_is_a`.
fn emit_compact_relation(
    ctx: &mut FunctionContext<'_>,
    inst: &Instruction,
    subject: ValueId,
    subject_ty: &PhpType,
    target: RelationTarget<'_>,
    exclude_self: bool,
) -> Result<()> {
    let flag = inst.operands.get(2).copied();
    let literal_flag = match flag {
        Some(value) => const_bool_operand(ctx, value)?,
        None => Some(exclude_self),
    };
    let result = abi::int_result_reg(ctx.emitter).to_string();
    let string_subject = ctx.next_label("class_relation_string_subject");
    let object_subject = ctx.next_label("class_relation_object_subject");
    let mixed_object = ctx.next_label("class_relation_mixed_object");
    let closure_subject = ctx.next_label("class_relation_closure_subject");
    let mixed_closure = ctx.next_label("class_relation_mixed_closure");
    let matched = ctx.next_label("class_relation_match");
    let false_result = ctx.next_label("class_relation_false");
    let done = ctx.next_label("class_relation_done");

    // Frame: [0) subject name ptr, [8) its length, [16) target ptr, [24) its length,
    // [32) the `$allow_string` truthiness for a runtime flag.
    abi::emit_reserve_temporary_stack(ctx.emitter, 48);
    let (ptr_reg, len_reg) = abi::string_result_regs(ctx.emitter);
    match target {
        RelationTarget::Literal(name) => {
            let (label, len) = ctx.data.add_string(name.as_bytes());
            abi::emit_symbol_address(ctx.emitter, ptr_reg, &label);
            abi::emit_load_int_immediate(ctx.emitter, len_reg, len as i64);
        }
        RelationTarget::Value(value) => {
            ctx.load_string_value_to_regs(value, ptr_reg, len_reg)?;
        }
    }
    // A run-time class_alias() name is the class it aliases.
    abi::emit_call_label(ctx.emitter, "__rt_class_alias_resolve");
    abi::emit_store_to_sp(ctx.emitter, ptr_reg, 16);
    abi::emit_store_to_sp(ctx.emitter, len_reg, 24);
    if literal_flag.is_none() {
        predicates::emit_value_truthiness(ctx, flag.expect("runtime flag exists"), "is_a")?;
        abi::emit_store_to_sp(ctx.emitter, &result, 32);
    }

    match subject_ty {
        PhpType::Str => {
            ctx.load_string_value_to_regs(subject, ptr_reg, len_reg)?;
            abi::emit_store_to_sp(ctx.emitter, ptr_reg, 0);
            abi::emit_store_to_sp(ctx.emitter, len_reg, 8);
            abi::emit_jump(ctx.emitter, &string_subject);
        }
        PhpType::Object(_) => {
            ctx.load_value_to_reg(subject, &result)?;
            let scratch = match ctx.emitter.target.arch {
                Arch::AArch64 => "x9",
                Arch::X86_64 => "r10",
            };
            crate::codegen_support::sentinels::emit_branch_if_null_container(
                ctx.emitter,
                &result,
                scratch,
                &false_result,
            );
            emit_dynamic_object_class_name(ctx, "get_class");
            abi::emit_store_to_sp(ctx.emitter, ptr_reg, 0);
            abi::emit_store_to_sp(ctx.emitter, len_reg, 8);
            abi::emit_jump(ctx.emitter, &object_subject);
        }
        PhpType::Callable => {
            ctx.load_value_to_reg(subject, &result)?;
            abi::emit_jump(ctx.emitter, &closure_subject);
        }
        _ => {
            ctx.load_value_to_reg(subject, &result)?;
            abi::emit_call_label(ctx.emitter, "__rt_mixed_unbox");
            match ctx.emitter.target.arch {
                Arch::AArch64 => {
                    ctx.emitter.instruction("cmp x0, #6");                    // runtime tag 6 means the subject is an object
                    ctx.emitter.instruction(&format!("b.eq {mixed_object}")); // resolve an object subject's class name
                    ctx.emitter.instruction("cmp x0, #10");                   // runtime tag 10 means a callable descriptor
                    ctx.emitter.instruction(&format!("b.eq {mixed_closure}")); // resolve a Closure subject's descriptor identity
                    ctx.emitter.instruction("cmp x0, #1");                    // runtime tag 1 means a class-name string
                    ctx.emitter.instruction(&format!("b.ne {false_result}")); // any other value names no class
                    ctx.emitter.instruction("str x1, [sp, #0]");              // save the unboxed subject name pointer
                    ctx.emitter.instruction("str x2, [sp, #8]");              // save the unboxed subject name length
                    ctx.emitter.instruction(&format!("b {string_subject}"));  // compare the subject name through the runtime lookup
                }
                Arch::X86_64 => {
                    ctx.emitter.instruction("cmp rax, 6");                    // runtime tag 6 means the subject is an object
                    ctx.emitter.instruction(&format!("je {mixed_object}"));   // resolve an object subject's class name
                    ctx.emitter.instruction("cmp rax, 10");                   // runtime tag 10 means a callable descriptor
                    ctx.emitter.instruction(&format!("je {mixed_closure}"));  // resolve a Closure subject's descriptor identity
                    ctx.emitter.instruction("cmp rax, 1");                    // runtime tag 1 means a class-name string
                    ctx.emitter.instruction(&format!("jne {false_result}"));  // any other value names no class
                    ctx.emitter.instruction("mov QWORD PTR [rsp], rdi");      // save the unboxed subject name pointer
                    ctx.emitter.instruction("mov QWORD PTR [rsp + 8], rdx");  // save the unboxed subject name length
                    ctx.emitter.instruction(&format!("jmp {string_subject}")); // compare the subject name through the runtime lookup
                }
            }
        }
    }

    // -- string subject: `__rt_class_name_is_a` compares both runtime names --
    ctx.emitter.label(&string_subject);
    if literal_flag == Some(false) {
        abi::emit_jump(ctx.emitter, &false_result);
    } else {
        abi::emit_load_temporary_stack_slot(ctx.emitter, ptr_reg, 0);
        abi::emit_load_temporary_stack_slot(ctx.emitter, len_reg, 8);
        abi::emit_call_label(ctx.emitter, "__rt_class_alias_resolve");
        abi::emit_store_to_sp(ctx.emitter, ptr_reg, 0);
        abi::emit_store_to_sp(ctx.emitter, len_reg, 8);
        emit_runtime_relation_call(ctx, exclude_self);
        if !exclude_self {
            let skip_closure = ctx.next_label("class_relation_skip_closure_name");
            let source_closure = ctx.next_label("class_relation_source_closure_name");
            let closure_matched = ctx.next_label("class_relation_closure_name_match");
            abi::emit_branch_if_int_result_nonzero(ctx.emitter, &skip_closure);
            emit_match(ctx, 0, "Closure", &source_closure);
            emit_match(ctx, 0, "\\Closure", &source_closure);
            abi::emit_load_int_immediate(ctx.emitter, &result, 0);
            abi::emit_jump(ctx.emitter, &skip_closure);
            ctx.emitter.label(&source_closure);
            emit_match(ctx, 16, "Closure", &closure_matched);
            emit_match(ctx, 16, "\\Closure", &closure_matched);
            abi::emit_load_int_immediate(ctx.emitter, &result, 0);
            abi::emit_jump(ctx.emitter, &skip_closure);
            ctx.emitter.label(&closure_matched);
            abi::emit_load_int_immediate(ctx.emitter, &result, 1);
            ctx.emitter.label(&skip_closure);
        }
        if literal_flag.is_none() {
            match ctx.emitter.target.arch {
                Arch::AArch64 => {
                    abi::emit_load_temporary_stack_slot(ctx.emitter, "x9", 32);
                    ctx.emitter.instruction("and x0, x0, x9");                // gate the string relation by PHP truthiness of the flag
                }
                Arch::X86_64 => {
                    abi::emit_load_temporary_stack_slot(ctx.emitter, "r10", 32);
                    ctx.emitter.instruction("and rax, r10");                  // gate the string relation by PHP truthiness of the flag
                }
            }
        }
        abi::emit_jump(ctx.emitter, &done);
    }

    // -- mixed object subject: convert its object pointer to the concrete class name --
    ctx.emitter.label(&mixed_object);
    match ctx.emitter.target.arch {
        Arch::AArch64 => {
            ctx.emitter.instruction("mov x0, x1");                            // move the unboxed object pointer into the result register
        }
        Arch::X86_64 => {
            ctx.emitter.instruction("mov rax, rdi");                          // move the unboxed object pointer into the result register
        }
    }
    let scratch = match ctx.emitter.target.arch {
        Arch::AArch64 => "x9",
        Arch::X86_64 => "r10",
    };
    crate::codegen_support::sentinels::emit_branch_if_null_container(
        ctx.emitter,
        &result,
        scratch,
        &false_result,
    );
    emit_dynamic_object_class_name(ctx, "get_class");
    abi::emit_store_to_sp(ctx.emitter, ptr_reg, 0);
    abi::emit_store_to_sp(ctx.emitter, len_reg, 8);

    // -- object subject: the concrete class name, without consulting the string flag --
    ctx.emitter.label(&object_subject);
    emit_runtime_relation_call(ctx, exclude_self);
    abi::emit_jump(ctx.emitter, &done);

    // -- mixed closure subject: move its descriptor payload into the result register --
    ctx.emitter.label(&mixed_closure);
    match ctx.emitter.target.arch {
        Arch::AArch64 => {
            ctx.emitter.instruction("mov x0, x1");                            // move the unboxed descriptor payload into the result register
        }
        Arch::X86_64 => {
            ctx.emitter.instruction("mov rax, rdi");                          // move the unboxed descriptor payload into the result register
        }
    }
    abi::emit_jump(ctx.emitter, &closure_subject);

    // -- closure subject: only a descriptor with an object handle is a Closure, related to
    // itself when `exclude_self` is unset --
    ctx.emitter.label(&closure_subject);
    if exclude_self {
        abi::emit_jump(ctx.emitter, &false_result);
    } else {
        let closure_identity = ctx.next_label("class_relation_closure_identity");
        predicates::emit_descriptor_closure_branch(
            ctx, &result, &closure_identity, &false_result,
        );
        ctx.emitter.label(&closure_identity);
        emit_match(ctx, 16, "Closure", &matched);
        emit_match(ctx, 16, "\\Closure", &matched);
        abi::emit_jump(ctx.emitter, &false_result);
    }

    ctx.emitter.label(&matched);
    emit_bool_result(ctx, true);
    abi::emit_jump(ctx.emitter, &done);
    ctx.emitter.label(&false_result);
    emit_bool_result(ctx, false);
    ctx.emitter.label(&done);
    abi::emit_release_temporary_stack(ctx.emitter, 48);
    store_if_result(ctx, inst)
}

/// Calls `__rt_class_name_is_a` on the saved names, with the eval bridge fallback when linked.
fn emit_runtime_relation_call(ctx: &mut FunctionContext<'_>, exclude_self: bool) {
    emit_runtime_relation_call_attempt(ctx, exclude_self, "__rt_class_name_is_a");
    if ctx.module.required_runtime_features.eval_bridge {
        let skip_eval = ctx.next_label("class_relation_eval_skip");
        abi::emit_branch_if_int_result_nonzero(ctx.emitter, &skip_eval);
        let symbol = ctx.emitter.target.extern_symbol("__elephc_eval_class_name_is_a");
        emit_runtime_relation_call_attempt(ctx, exclude_self, &symbol);
        ctx.emitter.label(&skip_eval);
    }
}

/// Loads the saved names and calls one runtime relation helper.
fn emit_runtime_relation_call_attempt(
    ctx: &mut FunctionContext<'_>, exclude_self: bool, symbol: &str,
) {
    for index in 0..4 {
        abi::emit_load_temporary_stack_slot(
            ctx.emitter,
            abi::int_arg_reg_name(ctx.emitter.target, index),
            index * 8,
        );
    }
    abi::emit_load_int_immediate(
        ctx.emitter,
        abi::int_arg_reg_name(ctx.emitter.target, 4),
        i64::from(exclude_self),
    );
    abi::emit_call_label(ctx.emitter, symbol);
}

/// Compares the class string saved at `slot` (pointer, then length) with `candidate`, using the
/// target's string-comparison ABI, and branches to `matched` when they are equal.
fn emit_match(ctx: &mut FunctionContext<'_>, slot: usize, candidate: &str, matched: &str) {
    let (label, len) = ctx.data.add_string(candidate.as_bytes());
    let regs = match ctx.emitter.target.arch {
        Arch::AArch64 => ["x1", "x2", "x3", "x4"],
        Arch::X86_64 => ["rdi", "rsi", "rdx", "rcx"],
    };
    abi::emit_load_temporary_stack_slot(ctx.emitter, regs[0], slot);
    abi::emit_load_temporary_stack_slot(ctx.emitter, regs[1], slot + 8);
    abi::emit_symbol_address(ctx.emitter, regs[2], &label);
    abi::emit_load_int_immediate(ctx.emitter, regs[3], len as i64);
    abi::emit_call_label(ctx.emitter, "__rt_strcasecmp");
    match ctx.emitter.target.arch {
        Arch::AArch64 => {
            ctx.emitter.instruction("cmp x0, #0");                              // test the PHP class-name comparison result
            ctx.emitter.instruction(&format!("b.eq {matched}"));                // accept this related class or interface
        }
        Arch::X86_64 => {
            ctx.emitter.instruction("test rax, rax");                           // test the PHP class-name comparison result
            ctx.emitter.instruction(&format!("je {matched}"));                  // accept this related class or interface
        }
    }
}
