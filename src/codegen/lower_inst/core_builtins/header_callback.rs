//! Purpose:
//! Lowers `header_register_callback()`'s typed Core operation onto the single-callback slot the
//! output path fires.
//!
//! Called from:
//! - `crate::codegen::lower_inst::core_builtins::lower_core_builtin`.
//!
//! Key details:
//! - The slot takes its own owners, like the shutdown queue: a retained descriptor and a boxed
//!   copy of the (empty) argument container. The scope word names no class, as php-src's SAPI
//!   calls the callback from the engine; the descriptor was already resolved at the
//!   registration site, so a private method callable there still runs (php warns and skips it).
//! - A later registration replaces the earlier callback inside `__rt_header_callback_register`.
//! - php-src's `header_register_callback()` always returns `true` for a valid callback.

use crate::codegen::abi;
use crate::codegen::callable_descriptor;
use crate::codegen::Result;
use crate::ir::Instruction;

use super::super::super::context::FunctionContext;
use super::super::expect_operand;

/// Stores the descriptor and argument container of one `header_register_callback()` call.
pub(super) fn lower_header_register_callback(
    ctx: &mut FunctionContext<'_>,
    inst: &Instruction,
) -> Result<()> {
    let descriptor = expect_operand(inst, 0)?;
    let container = expect_operand(inst, 1)?;
    let result = abi::int_result_reg(ctx.emitter);
    ctx.load_value_to_result(descriptor)?;
    callable_descriptor::emit_retain_current_descriptor(ctx.emitter);
    abi::emit_push_reg(ctx.emitter, result);
    super::super::callables::emit_normalized_invoker_arg_container(ctx, container, false)?;
    let target = ctx.emitter.target;
    abi::emit_reg_move(ctx.emitter, abi::int_arg_reg_name(target, 1), result);
    abi::emit_pop_reg(ctx.emitter, abi::int_arg_reg_name(target, 0));
    // The engine calls the callback with no class scope, as php-src's SAPI does.
    let scope = crate::codegen::runtime_callable_invoker::CALLABLE_PROFILE_WARN_BY_REF;
    abi::emit_load_int_immediate(ctx.emitter, abi::int_arg_reg_name(target, 2), scope);
    abi::emit_call_label(ctx.emitter, "__rt_header_callback_register");
    abi::emit_load_int_immediate(ctx.emitter, result, 1);
    Ok(())
}
