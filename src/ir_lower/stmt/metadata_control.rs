//! Purpose:
//! No-op metadata markers and shared control-flow helpers.
//!
//! Called from:
//! - `crate::ir_lower::stmt`.
//!
//! Key details:
//! - Preserves statement ordering, CFG shape, EIR effects, and ownership contracts.

use super::*;

/// Preserves physical declaration identity for later native binding activation.
pub(super) fn lower_class_like_activation(
    ctx: &mut LoweringContext<'_, '_>,
    name: &str,
    kind: crate::parser::ast::ClassLikeKind,
    source_path: &std::path::Path,
    starts_inactive: bool,
    span: Span,
) {
    // The event with a dummy span raises a class php binds while compiling its file. php binds
    // it there only when the parent is already declared; otherwise the statement declares it.
    let mut early_skip = None;
    if !starts_inactive && kind != crate::parser::ast::ClassLikeKind::Function {
        if span == Span::dummy() {
            early_skip = crate::ir_lower::class_activation_guard::skip_unless_declared(ctx, name);
        } else {
            crate::ir_lower::class_activation_guard::load_dependencies(ctx, name, span);
        }
    }
    let source = ctx.source_catalog.as_ref().and_then(|catalog| catalog.id_for_path(source_path));
    let immediate = match source {
        Some(source) => {
            let immediate = Immediate::class_like_activation(source, span, kind, ctx.intern_string(name));
            if starts_inactive { immediate.starting_inactive() } else { immediate }
        }
        None => Immediate::UnresolvedSource(Box::new(source_path.to_path_buf())),
    };
    ctx.emit_void(Op::ClassLikeActivate, Vec::new(), Some(immediate),
        Op::ClassLikeActivate.default_effects(), Some(span));
    if !starts_inactive && kind == crate::parser::ast::ClassLikeKind::Class {
        crate::ir_lower::property_default_errors::emit_class_activation_deprecations(ctx, name, span);
    }
    if let Some(php_name) = crate::class_file_variants::php_name(name).filter(|_| !starts_inactive) {
        name_file_variant(ctx, name, php_name, span);
    }
    if let Some(after) = early_skip {
        ctx.builder.terminate(Terminator::Br { target: after, args: Vec::new() });
        ctx.builder.position_at_end(after);
    }
}

/// Gives the class compiled as `compiled` its PHP name for the rest of the run: the by-name lookups
/// resolve `php_name` through the run-time alias table from here on.
fn name_file_variant(ctx: &mut LoweringContext<'_, '_>, compiled: &str, php_name: &str, span: Span) {
    let names = [compiled, php_name].map(|name| {
        let data = ctx.intern_string(name);
        ctx.emit_value(Op::ConstStr, Vec::new(), Some(Immediate::Data(data)), PhpType::Str,
            Op::ConstStr.default_effects(), Some(span)).value
    });
    let target = crate::ir::RuntimeFnId::ClassAlias;
    ctx.emit_value(Op::RuntimeCall, names.to_vec(),
        Some(Immediate::RuntimeCall(crate::ir::RuntimeCallTarget::Function(target))), PhpType::Bool,
        target.effects(), Some(span));
}

/// Emits a no-op marker for declaration-only or frontend-only statements.
pub(super) fn lower_noop(ctx: &mut LoweringContext<'_, '_>, span: Span) {
    ctx.emit_void(
        Op::Nop,
        Vec::new(),
        None,
        Op::Nop.default_effects(),
        Some(span),
    );
}

/// Records a function variant group in high-level EIR metadata form.
pub(super) fn lower_function_variant_group(
    ctx: &mut LoweringContext<'_, '_>,
    name: &str,
    variants: &[String],
    span: Span,
) {
    let label = format!("{}:{}", name, variants.join(","));
    let data = ctx.intern_string(&label);
    ctx.emit_void(
        Op::FunctionVariantDispatch,
        Vec::new(),
        Some(Immediate::Data(data)),
        Op::FunctionVariantDispatch.default_effects(),
        Some(span),
    );
}

/// Records one selected function variant.
pub(super) fn lower_function_variant_mark(
    ctx: &mut LoweringContext<'_, '_>,
    name: &str,
    variant: &str,
    span: Span,
) {
    let label = format!("{}:{}", name, variant);
    let data = ctx.intern_string(&label);
    ctx.emit_void(
        Op::FunctionVariantMark,
        Vec::new(),
        Some(Immediate::Data(data)),
        Op::FunctionVariantMark.default_effects(),
        Some(span),
    );
}

/// Emits a branch to `target` if the current block can still fall through.
pub(super) fn branch_to(ctx: &mut LoweringContext<'_, '_>, target: BlockId) {
    if !ctx.builder.insertion_block_is_terminated() {
        ctx.builder.terminate(Terminator::Br {
            target,
            args: Vec::new(),
        });
    }
}

/// Finds the active loop target and its lexical index for a one-based control level.
pub(super) fn loop_target(
    ctx: &LoweringContext<'_, '_>,
    level: usize,
) -> Option<(usize, LoopFrame)> {
    let level = level.max(1);
    ctx.loop_stack
        .len()
        .checked_sub(level)
        .and_then(|index| ctx.loop_stack.get(index).copied().map(|frame| (index, frame)))
}

/// Selects the strongest array write opcode valid for a lowered array value.
pub(super) fn array_set_op(ir_type: IrType) -> Op {
    match ir_type {
        IrType::Heap(crate::ir::IrHeapKind::Array) => Op::ArraySet,
        IrType::Heap(crate::ir::IrHeapKind::Hash) => Op::HashSet,
        IrType::Heap(crate::ir::IrHeapKind::Buffer) => Op::BufferSet,
        _ => Op::RuntimeCall,
    }
}

/// Returns true when a lowered index value is a boxed `Mixed`/`Union` cell that
/// may hold either an integer or a string array key (e.g. a foreach loop key,
/// which `Op::IterCurrentKey` always produces as Mixed). Such writes go through
/// `Op::ArraySetMixedKey` so the key tag is dispatched at runtime instead of
/// coercing it to int (which would collapse a string key onto int 0).
pub(super) fn index_is_boxed_mixed_key(ir_type: IrType) -> bool {
    matches!(
        ir_type,
        IrType::Heap(crate::ir::IrHeapKind::Mixed)
            | IrType::Heap(crate::ir::IrHeapKind::Union)
    )
}

/// Returns true when the index expression is a foreach loop key known to hold an
/// integer at runtime (its source was a concretely-indexed array), so the
/// destination write can keep the indexed `ArraySet` path with int coercion
/// instead of promoting to a hash. See `LoweringContext::mark_foreach_int_key`.
pub(super) fn index_is_foreach_int_key(ctx: &LoweringContext<'_, '_>, index: &Expr) -> bool {
    if let ExprKind::Variable(name) = &index.kind {
        return ctx.is_foreach_int_key(name);
    }
    false
}

/// Extracts an integer switch case value from literal cases.
pub(super) fn int_case_value(expr: &Expr) -> Option<i64> {
    match &expr.kind {
        ExprKind::IntLiteral(value) => Some(*value),
        _ => None,
    }
}

/// Emits a boolean constant value.
pub(super) fn emit_const_bool(
    ctx: &mut LoweringContext<'_, '_>,
    value: bool,
    span: Option<Span>,
) -> LoweredValue {
    let value = ctx
        .builder
        .emit_with_effects(
            Op::ConstBool,
            Vec::new(),
            Some(Immediate::Bool(value)),
            IrType::I64,
            PhpType::Bool,
            Ownership::NonHeap,
            Op::ConstBool.default_effects(),
            span,
        )
        .expect("const_bool produces a value");
    LoweredValue {
        value,
        ir_type: IrType::I64,
    }
}

/// Emits a null sentinel value.
pub(super) fn emit_null_value(ctx: &mut LoweringContext<'_, '_>, span: Option<Span>) -> LoweredValue {
    let value = ctx
        .builder
        .emit_with_effects(
            Op::ConstNull,
            Vec::new(),
            None,
            IrType::I64,
            PhpType::Void,
            Ownership::NonHeap,
            Op::ConstNull.default_effects(),
            span,
        )
        .expect("const_null produces a value");
    LoweredValue {
        value,
        ir_type: IrType::I64,
    }
}
