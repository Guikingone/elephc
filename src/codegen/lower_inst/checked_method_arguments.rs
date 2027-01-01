//! Purpose:
//! Checks the arguments of a method call whose receiver class is known only at run time against
//! the parameters of the class the dispatch selected, and binds the ones that need php's
//! coercion or refusal.
//!
//! Called from:
//! - `method_dispatch::lower_mixed_method_call()` and the narrowed-interface dispatch, which own
//!   one [`CheckedExits`] per call site.
//! - `method_dispatch::lower_mixed_method_candidate_call()`, per candidate class.
//!
//! Key details:
//! - Lowering types such a call without a signature, so nothing upstream converted or refused an
//!   argument. An arm compares the runtime tag of each boxed argument with the tags its declared
//!   type takes as they stand, and keeps the direct call when every argument fits.
//! - Any other argument leaves for the site's shared exit, which calls the method through its
//!   callable descriptor: the invoker converts, refuses with php's `TypeError` and fills defaults
//!   exactly as it does for `[$object, 'method'](...)`.
//! - The exit is outside the arms and its label is the site's, so arms that differ by class only
//!   still merge (`arm_dedup`).
//! - By-reference arguments reach the invoker as markers over the cells the direct call uses;
//!   the same writebacks follow.

use super::*;
use crate::codegen_support::callable_invoker_args;

use super::method_call_types::{
    CallArgMaterialization, MethodCallTarget, MixedMethodCandidate, RefArgCellLifetime,
};

/// How one argument binds to one declared parameter without a conversion.
#[derive(Debug, PartialEq)]
enum Fit {
    /// The static type of the argument is enough.
    Always,
    /// A boxed argument fits when it has one of these tags, or is an object of one of the classes.
    AtRunTime { tags: Vec<i64>, classes: Vec<String> },
    /// The argument always needs php's conversion or refusal.
    Never,
}

/// What [`emit_argument_checks`] left of the arm that called it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CheckedArm {
    /// No argument needs a check that this module can make: the arm keeps its own guards.
    Unchecked,
    /// The checks are emitted; control reaches the direct call only when every argument fits.
    Checked,
    /// The arm always leaves for the exit: there is no direct call to emit.
    AlwaysExits,
}

/// The shared exit of one call site and the candidates whose arms can take it.
pub(super) struct CheckedExits {
    label: String,
    candidates: Vec<MixedMethodCandidate>,
}

impl CheckedExits {
    /// Reserves the exit label of a call site.
    pub(super) fn new(ctx: &mut FunctionContext<'_>) -> Self {
        Self { label: ctx.next_label("checked_method_arguments"), candidates: Vec::new() }
    }
}

/// The type `declared` judges arguments by, or `None` when it takes anything.
///
/// The storage-only types of the compiler extensions keep the checks they already have.
fn members(declared: &PhpType) -> Option<Vec<&PhpType>> {
    let members = match declared {
        PhpType::Union(members) => members.iter().collect::<Vec<_>>(),
        other => vec![other],
    };
    members
        .iter()
        .all(|member| {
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
                    | PhpType::DeclaredCallable
            )
        })
        .then_some(members)
}

/// The runtime tags of the values one member of a declaration takes as they stand.
fn member_tags(member: &PhpType, alone: bool) -> &'static [i64] {
    match member {
        // A lone `float` parameter is loaded through the numeric cast, which widens an int; the
        // body of a union one reads the box itself.
        PhpType::Float if alone => &[2, 0],
        PhpType::Int => &[0],
        PhpType::Float => &[2],
        PhpType::Str => &[1],
        PhpType::Bool => &[3],
        PhpType::Void => &[8],
        PhpType::Array(_) | PhpType::AssocArray { .. } | PhpType::Iterable => &[4, 5],
        PhpType::Callable | PhpType::DeclaredCallable => &[10],
        PhpType::Object(class) if class.is_empty() => &[6],
        // A closure travels as its descriptor.
        PhpType::Object(class) if class.trim_start_matches('\\').eq_ignore_ascii_case("Closure") => &[10],
        _ => &[],
    }
}

/// The runtime tag every value of the unboxed static type `source` carries.
fn static_tag(source: &PhpType) -> Option<i64> {
    Some(match source {
        PhpType::Int => 0,
        PhpType::Str => 1,
        PhpType::Float => 2,
        PhpType::Bool | PhpType::False => 3,
        PhpType::Array(_) => 4,
        PhpType::AssocArray { .. } => 5,
        PhpType::Object(_) => 6,
        PhpType::Void | PhpType::Never => 8,
        PhpType::Resource(_) => 9,
        PhpType::Callable | PhpType::DeclaredCallable => 10,
        _ => return None,
    })
}

/// Decides how an argument of static type `source` binds to `declared`. `is_a` answers whether a
/// class name is known to be the other or one of its descendants.
fn fit(declared: &PhpType, source: &PhpType, is_a: impl Fn(&str, &str) -> bool) -> Fit {
    let Some(members) = members(declared) else { return Fit::Always };
    let tags = members
        .iter()
        .flat_map(|member| member_tags(member, members.len() == 1))
        .copied()
        .collect::<Vec<_>>();
    let classes = members
        .iter()
        .filter_map(|member| match member {
            PhpType::Object(class) if !class.is_empty() => {
                Some(class.trim_start_matches('\\').to_string())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    match source.codegen_repr() {
        PhpType::Mixed | PhpType::Union(_) => Fit::AtRunTime { tags, classes },
        PhpType::TaggedScalar if tags.contains(&0) && tags.contains(&8) => Fit::Always,
        PhpType::TaggedScalar => Fit::Never,
        PhpType::Object(class) if !tags.contains(&6) => {
            let class = class.trim_start_matches('\\');
            if classes.iter().any(|target| is_a(class, target)) {
                Fit::Always
            } else if classes.is_empty() {
                Fit::Never
            } else {
                Fit::AtRunTime { tags: Vec::new(), classes }
            }
        }
        unboxed => match static_tag(&unboxed) {
            Some(tag) if tags.contains(&tag) => Fit::Always,
            Some(3) if source == &PhpType::False && members.contains(&&PhpType::False) => Fit::Always,
            Some(_) => Fit::Never,
            // A representation without a tag of its own keeps the direct call.
            None => Fit::Always,
        },
    }
}

/// The declared type of the argument at `index` (receiver excluded), or `None` when the source
/// declares none, takes it by reference, or does not show the parameter.
fn declared_parameter(
    signature: &crate::types::FunctionSig,
    variadic_last: bool,
    index: usize,
) -> Option<PhpType> {
    let regular = crate::types::call_args::regular_param_count(signature);
    if index < regular {
        let declared = signature.declared_params.get(index).copied().unwrap_or(false)
            && !signature.ref_params.get(index).copied().unwrap_or(false);
        return declared.then(|| signature.params[index].1.clone());
    }
    if !variadic_last {
        return None;
    }
    let collector = crate::types::signatures::variadic_param_index(signature)?;
    if signature.ref_params.get(collector).copied().unwrap_or(false) {
        return None;
    }
    // A collector named arguments can fill has a wider storage than its source element type.
    if let Some(element) = crate::types::signatures::variadic_source_element_type_expr(signature) {
        return Some(crate::ir_lower::type_expr_to_php_type(element));
    }
    if !signature.declared_params.get(collector).copied().unwrap_or(false) {
        return None;
    }
    match &signature.params[collector].1 {
        PhpType::Array(element) => Some(element.as_ref().clone()),
        _ => None,
    }
}

/// Whether the method `target` names has a body a descriptor can call.
fn has_descriptor(ctx: &FunctionContext<'_>, target: &MethodCallTarget) -> bool {
    super::method_resolution::class_method_already_emitted(
        ctx, &target.impl_class, &target.method_key, false,
    )
}

/// Whether the argument at `index` is a boxed caller cell bound to a by-reference parameter whose
/// body reads and writes an unboxed cell.
///
/// The body cannot take that cell as it is: it would store a raw payload where every other alias
/// reads a box. The invoker stages a cell of the parameter's type and writes the result back.
fn needs_staged_reference(
    ctx: &FunctionContext<'_>,
    candidate: &MixedMethodCandidate,
    index: usize,
    value: ValueId,
) -> Result<bool> {
    let target = &candidate.target;
    if !target.ref_params.get(index).copied().unwrap_or(false)
        || target.params.get(index).is_none_or(|parameter| parameter.codegen_repr() == PhpType::Mixed)
    {
        return Ok(false);
    }
    Ok(reference_arguments::caller_cell_type(ctx, value)?
        .is_some_and(|cell| cell.codegen_repr() == PhpType::Mixed))
}

/// Checks the arguments of `inst` against the parameters `candidate` declares, leaving for the
/// exit when one does not fit. The receiver stays in its callee-saved register.
pub(super) fn emit_argument_checks(
    ctx: &mut FunctionContext<'_>,
    inst: &Instruction,
    candidate: &MixedMethodCandidate,
    site_packed_tail: bool,
    exits: &mut CheckedExits,
) -> Result<CheckedArm> {
    if !has_descriptor(ctx, &candidate.target) {
        return Ok(CheckedArm::Unchecked);
    }
    let Some(signature) = ctx
        .module
        .class_infos
        .get(&candidate.target.impl_class)
        .and_then(|class| class.methods.get(&candidate.target.method_key))
    else {
        return Ok(CheckedArm::Unchecked);
    };
    let mut checks = Vec::new();
    let mut never = false;
    for (index, value) in inst.operands.iter().skip(1).enumerate() {
        if needs_staged_reference(ctx, candidate, index, *value)? {
            never = true;
            continue;
        }
        let Some(declared) =
            declared_parameter(signature, candidate.variadic_last && !site_packed_tail, index)
        else {
            continue;
        };
        let source = ctx.raw_value_php_type(*value)?;
        let is_a = |class: &str, ancestor: &str| {
            super::method_dispatch::class_is_same_or_subclass(ctx, class, ancestor)
                || super::array_access_runtime::class_implements_interface(ctx, class, ancestor)
        };
        match fit(&declared, &source, is_a) {
            Fit::Always => {}
            Fit::Never => never = true,
            Fit::AtRunTime { tags, classes } => {
                checks.push((*value, source.codegen_repr(), tags, classes));
            }
        }
    }
    if !never && checks.is_empty() {
        return Ok(CheckedArm::Checked);
    }
    exits.candidates.push(candidate.clone());
    if never {
        abi::emit_jump(ctx.emitter, &exits.label);
        return Ok(CheckedArm::AlwaysExits);
    }
    for (value, source, tags, classes) in checks {
        emit_runtime_fit(ctx, value, &source, &tags, &classes, &exits.label)?;
    }
    Ok(CheckedArm::Checked)
}

/// Falls through when `value` has one of `tags` or is an object of one of `classes`, and branches
/// to `exit` otherwise.
fn emit_runtime_fit(
    ctx: &mut FunctionContext<'_>,
    value: ValueId,
    source: &PhpType,
    tags: &[i64],
    classes: &[String],
    exit: &str,
) -> Result<()> {
    let fits = ctx.next_label("method_argument_fits");
    let result = abi::int_result_reg(ctx.emitter);
    ctx.emitter.comment("-- check a boxed argument against the selected method's parameter --");
    ctx.load_value_to_result(value)?;
    if !matches!(source, PhpType::Object(_)) {
        abi::emit_call_label(ctx.emitter, "__rt_mixed_unbox");
        for tag in tags {
            emit_branch_if_tag(ctx, *tag, true, &fits);
        }
        if classes.is_empty() {
            abi::emit_jump(ctx.emitter, exit);
            ctx.emitter.label(&fits);
            return Ok(());
        }
        emit_branch_if_tag(ctx, 6, false, exit);
        let payload = crate::codegen_support::mixed_unbox_payload_reg(ctx.emitter.target);
        abi::emit_reg_move(ctx.emitter, result, payload);
    }
    // -- an object fits when its class is one of the declared ones --
    let matched = ctx.next_label("method_argument_class");
    let first = abi::int_arg_reg_name(ctx.emitter.target, 0);
    abi::emit_push_reg(ctx.emitter, result);
    for class in classes {
        let Some((id, kind)) = objects::classify_named_target(ctx, class) else { continue };
        abi::emit_load_temporary_stack_slot(ctx.emitter, first, 0);
        objects::emit_match_call(ctx, id, kind, "__rt_exception_matches");
        abi::emit_branch_if_int_result_nonzero(ctx.emitter, &matched);
    }
    abi::emit_release_temporary_stack(ctx.emitter, 16);
    abi::emit_jump(ctx.emitter, exit);
    ctx.emitter.label(&matched);
    abi::emit_release_temporary_stack(ctx.emitter, 16);
    ctx.emitter.label(&fits);
    Ok(())
}

/// Branches to `label` when the unboxed tag in the result register is (or is not) `tag`.
fn emit_branch_if_tag(ctx: &mut FunctionContext<'_>, tag: i64, equal: bool, label: &str) {
    match ctx.emitter.target.arch {
        Arch::AArch64 => {
            let branch = if equal { "b.eq" } else { "b.ne" };
            ctx.emitter.instruction(&format!("cmp x0, #{tag}"));                // compare the argument's runtime tag
            ctx.emitter.instruction(&format!("{branch} {label}"));              // take the branch this tag decides
        }
        Arch::X86_64 => {
            let branch = if equal { "je" } else { "jne" };
            ctx.emitter.instruction(&format!("cmp rax, {tag}"));                // compare the argument's runtime tag
            ctx.emitter.instruction(&format!("{branch} {label}"));              // take the branch this tag decides
        }
    }
}

/// The by-reference parameters a candidate takes among the arguments the site passes, which decide
/// how the exit hands them over.
fn reference_shape(candidate: &MixedMethodCandidate, passed: usize) -> Vec<Option<PhpType>> {
    (0..passed)
        .map(|index| {
            candidate.target.ref_params.get(index).copied().unwrap_or(false)
                .then(|| candidate.target.params[index].codegen_repr())
        })
        .collect()
}

/// Emits the site's exit: selects the descriptor of the receiver's method and invokes it with the
/// arguments boxed as the caller wrote them. Emits nothing when no arm can take it.
pub(super) fn emit_exits(
    ctx: &mut FunctionContext<'_>,
    inst: &Instruction,
    receiver_reg: &str,
    exits: CheckedExits,
    unmatched: &str,
    done: &str,
) -> Result<()> {
    if exits.candidates.is_empty() {
        return Ok(());
    }
    let passed = inst.operands.len().saturating_sub(1);
    let template_reg = abi::symbol_scratch_reg(ctx.emitter);
    // One entry per descriptor: classes inheriting the same method share it.
    let mut entries: Vec<(String, String, usize)> = Vec::new();
    let mut shapes: Vec<(Vec<Option<PhpType>>, String)> = Vec::new();
    let mut labels = Vec::with_capacity(exits.candidates.len());
    for candidate in &exits.candidates {
        let descriptor = method_descriptor(ctx, &candidate.target)?;
        let shape = reference_shape(candidate, passed);
        let shape = match shapes.iter().position(|(known, _)| *known == shape) {
            Some(index) => index,
            None => {
                let label = ctx.next_label("checked_method_invoke");
                shapes.push((shape, label));
                shapes.len() - 1
            }
        };
        let known = entries.iter().find(|(known, _, at)| *known == descriptor && *at == shape);
        labels.push(match known {
            Some((_, label, _)) => label.clone(),
            None => {
                let label = ctx.next_label("checked_method_descriptor");
                entries.push((descriptor, label.clone(), shape));
                label
            }
        });
    }

    // -- select the descriptor of the receiver's class --
    ctx.emitter.label(&exits.label);
    super::method_dispatch::emit_class_branches(
        ctx, receiver_reg, &exits.candidates, &labels, unmatched,
    );
    for (descriptor, label, shape) in &entries {
        ctx.emitter.label(label);
        abi::emit_symbol_address(ctx.emitter, template_reg, descriptor);
        abi::emit_jump(ctx.emitter, &shapes[*shape].1);
    }
    for (shape, label) in &shapes {
        ctx.emitter.label(label);
        emit_descriptor_call(ctx, inst, receiver_reg, template_reg, shape)?;
        abi::emit_jump(ctx.emitter, done);
    }
    Ok(())
}

/// Returns the module's static descriptor for the method `target` names.
fn method_descriptor(ctx: &mut FunctionContext<'_>, target: &MethodCallTarget) -> Result<String> {
    let signature = ctx
        .module
        .class_infos
        .get(&target.impl_class)
        .and_then(|class| class.methods.get(&target.method_key))
        .cloned()
        .ok_or_else(|| {
            CodegenIrError::invalid_module(format!(
                "checked method call without a signature for {}::{}",
                target.impl_class, target.method_key
            ))
        })?;
    super::callables::runtime_instance_method_descriptor_template(
        ctx,
        &target.impl_class,
        &target.method_key,
        &target.method_key,
        &target.impl_class,
        &signature,
    )
    .map(|template| template.descriptor_label)
}

/// Binds the receiver to the descriptor in `template_reg` and invokes it.
fn emit_descriptor_call(
    ctx: &mut FunctionContext<'_>,
    inst: &Instruction,
    receiver_reg: &str,
    template_reg: &str,
    shape: &[Option<PhpType>],
) -> Result<()> {
    abi::emit_push_reg(ctx.emitter, template_reg);
    abi::emit_push_reg(ctx.emitter, receiver_reg);
    // -- stage the caller's cells before the descriptor exists, as the direct call does --
    let mut param_types = vec![PhpType::Mixed];
    let mut ref_params = vec![false];
    for parameter in shape {
        param_types.push(parameter.clone().unwrap_or(PhpType::Mixed));
        ref_params.push(parameter.is_some());
    }
    let mut writebacks = plan_ref_arg_writebacks(ctx, &inst.operands, &param_types, &ref_params)?;
    let mut cells = plan_ref_arg_temp_cells(
        ctx, &inst.operands, &param_types, &ref_params, &writebacks, RefArgCellLifetime::CallOnly,
    )?;
    let preleased = plan_preleased_ref_arg_cells(ctx, &inst.operands, &ref_params)?;
    emit_ref_arg_cell_block(ctx, &mut writebacks, &mut cells)?;
    let cell_bytes = ref_arg_cell_block_bytes(&writebacks, &cells);

    let result = abi::int_result_reg(ctx.emitter);
    abi::emit_load_temporary_stack_slot(ctx.emitter, result, cell_bytes + 16);
    super::callables::emit_selected_template_with_saved_receiver_capture(ctx, cell_bytes);
    let descriptor_reg = abi::nested_call_reg(ctx.emitter);
    abi::emit_reg_move(ctx.emitter, descriptor_reg, result);
    let arguments = &inst.operands[1..];
    super::callables::emit_descriptor_reg_invoker_mixed_result_with(
        ctx,
        descriptor_reg,
        "checked_method_call",
        true,
        |ctx| {
            super::callables::emit_invoker_arg_mixed_with(ctx, arguments, |ctx, index, value| {
                let Some(parameter) = shape.get(index).and_then(Option::as_ref) else {
                    return Ok(false);
                };
                // The descriptor and the growing argument array are both on the stack here.
                materialize_ref_arg_address(
                    ctx, value, index + 1, parameter, 32, &writebacks, &cells, 0,
                )?;
                emit_reference_marker(ctx, value, parameter, writebacks.iter().any(|writeback| {
                    writeback.covers(index + 1)
                }))?;
                Ok(true)
            })
        },
    )?;
    super::callables::store_descriptor_invoker_result(ctx, inst)?;
    let call_args = CallArgMaterialization {
        overflow_bytes: 0,
        ref_writebacks: writebacks,
        ref_temp_cells: cells,
        preleased_ref_cells: preleased,
        cleanup_slots: Vec::new(),
        cleanup_bytes: 0,
        cleanup_guard_bytes: 0,
        borrowed_stack_arg_bytes: 0,
    };
    emit_ref_arg_writebacks_guarding_result(ctx, &call_args, inst.result, false)?;
    abi::emit_release_temporary_stack(ctx.emitter, 32);
    Ok(())
}

/// Boxes the cell address in the result register as a reference marker that owns no share.
fn emit_reference_marker(
    ctx: &mut FunctionContext<'_>,
    value: ValueId,
    parameter: &PhpType,
    staged: bool,
) -> Result<()> {
    let stored = if staged { None } else { reference_arguments::caller_cell_type(ctx, value)? };
    let stored = stored.unwrap_or_else(|| parameter.clone()).codegen_repr();
    let address = abi::int_arg_reg_name(ctx.emitter.target, 0);
    let tag = abi::int_arg_reg_name(ctx.emitter.target, 1);
    abi::emit_reg_move(ctx.emitter, address, abi::int_result_reg(ctx.emitter));
    let static_tag = if stored == PhpType::TaggedScalar {
        callable_invoker_args::INVOKER_ARG_TAGGED_SCALAR_SOURCE
    } else {
        i64::from(crate::codegen::runtime_value_tag(&stored))
    };
    abi::emit_load_int_immediate(ctx.emitter, tag, static_tag);
    if matches!(stored, PhpType::Array(_) | PhpType::AssocArray { .. }) {
        emit_container_tag(ctx, address, tag);
    }
    abi::emit_call_label(ctx.emitter, "__rt_invoker_borrowed_ref_marker");
    Ok(())
}

/// Replaces `tag` with the packed or keyed container tag the value at `address` really has.
fn emit_container_tag(ctx: &mut FunctionContext<'_>, address: &str, tag: &str) {
    let done = ctx.next_label("reference_marker_tag");
    let scratch = abi::temp_int_reg(ctx.emitter.target);
    abi::emit_load_from_address(ctx.emitter, scratch, address, 0);
    abi::emit_load_int_immediate(ctx.emitter, tag, 4);
    // -- only the heap kind in front of the payload tells a hash from a packed array --
    match ctx.emitter.target.arch {
        Arch::AArch64 => {
            ctx.emitter.instruction(&format!("cbz {scratch}, {done}"));         // an empty slot has no heap kind to read
            ctx.emitter.instruction(&format!("ldurb w10, [{scratch}, #-8]"));   // load the heap kind byte
            ctx.emitter.instruction("cmp w10, #3");                             // heap kind 3 stores hashes
            ctx.emitter.instruction(&format!("b.ne {done}"));                   // anything else is packed
        }
        Arch::X86_64 => {
            ctx.emitter.instruction(&format!("test {scratch}, {scratch}"));     // does the slot hold a container?
            ctx.emitter.instruction(&format!("jz {done}"));                     // an empty slot has no heap kind to read
            ctx.emitter.instruction(&format!("cmp BYTE PTR [{scratch} - 8], 3")); // heap kind 3 stores hashes
            ctx.emitter.instruction(&format!("jne {done}"));                    // anything else is packed
        }
    }
    abi::emit_load_int_immediate(ctx.emitter, tag, 5);
    ctx.emitter.label(&done);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Judges `source` against `declared` with `B` the only descendant of `A`.
    fn judge(declared: PhpType, source: PhpType) -> Fit {
        fit(&declared, &source, |class, ancestor| class == ancestor || (class == "B" && ancestor == "A"))
    }

    /// An unboxed argument of the declared type keeps the direct call; any other one leaves it.
    #[test]
    fn unboxed_arguments_are_judged_by_their_static_type() {
        let object = |name: &str| PhpType::Object(name.to_string());
        assert_eq!(judge(PhpType::Int, PhpType::Int), Fit::Always);
        assert_eq!(judge(PhpType::Str, PhpType::Int), Fit::Never);
        assert_eq!(judge(PhpType::Float, PhpType::Int), Fit::Always);
        assert_eq!(judge(PhpType::Mixed, PhpType::Int), Fit::Always);
        assert_eq!(judge(object(""), object("A")), Fit::Always);
        assert_eq!(judge(object("A"), object("B")), Fit::Always);
        assert_eq!(judge(object("A"), PhpType::Str), Fit::Never);
        assert_eq!(
            judge(object("B"), object("A")),
            Fit::AtRunTime { tags: vec![], classes: vec!["B".to_string()] }
        );
    }

    /// A union holding `float` without `int` must convert an int, which the body reads boxed.
    #[test]
    fn a_boxed_argument_is_judged_by_its_runtime_tag() {
        let nullable = |ty| PhpType::Union(vec![ty, PhpType::Void]);
        let at_run_time = |tags: &[i64]| Fit::AtRunTime { tags: tags.to_vec(), classes: vec![] };
        assert_eq!(judge(PhpType::Float, PhpType::Mixed), at_run_time(&[2, 0]));
        assert_eq!(judge(nullable(PhpType::Float), PhpType::Mixed), at_run_time(&[2, 8]));
        assert_eq!(judge(nullable(PhpType::Int), PhpType::TaggedScalar), Fit::Always);
        assert_eq!(judge(PhpType::Int, PhpType::TaggedScalar), Fit::Never);
    }
}
