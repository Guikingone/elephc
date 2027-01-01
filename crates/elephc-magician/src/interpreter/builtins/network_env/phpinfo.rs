//! Purpose:
//! Eval registry entry and implementation for `phpinfo`.
//!
//! Called from:
//! - `crate::interpreter::builtins::network_env` direct and by-value dispatch.
//!
//! Key details:
//! - The compiled program prints the page: its injected `__elephc_phpinfo` function knows the
//!   modules, the configuration and the SAPI of the binary, so eval prints the same page.

use super::*;

/// The compiled function that prints the page.
const HOST_FUNCTION: &str = "__elephc_phpinfo";

/// `INFO_ALL`, the default of `$flags`.
const INFO_ALL: i64 = 4_294_967_295;

eval_builtin! {
    contract: "phpinfo",
    area: NetworkEnv,
    direct: NetworkEnv,
    values: NetworkEnv,
}

/// Evaluates PHP `phpinfo($flags?)` and prints the page of the running binary.
pub(in crate::interpreter) fn eval_builtin_phpinfo(
    args: &[EvalExpr],
    context: &mut ElephcEvalContext,
    scope: &mut ElephcEvalScope,
    values: &mut impl RuntimeValueOps,
) -> Result<RuntimeCellHandle, EvalStatus> {
    match args {
        [] => eval_phpinfo_result(None, context, values),
        [flags] => {
            let flags = eval_expr(flags, context, scope, values)?;
            eval_phpinfo_result(Some(flags), context, values)
        }
        _ => Err(EvalStatus::RuntimeFatal),
    }
}

/// Calls the compiled page printer and returns its boolean.
pub(in crate::interpreter) fn eval_phpinfo_result(
    flags: Option<RuntimeCellHandle>,
    context: &mut ElephcEvalContext,
    values: &mut impl RuntimeValueOps,
) -> Result<RuntimeCellHandle, EvalStatus> {
    let Some(function) = context.native_function(HOST_FUNCTION) else {
        return eval_throw_error("Call to undefined function phpinfo()", context, values);
    };
    let default = match flags {
        Some(_) => None,
        None => Some(values.int(INFO_ALL)?),
    };
    let value = flags.or(default).expect("the flags or their default");
    let argument = EvaluatedCallArg { evaluation_owner: None, name: None, value: value.borrowed(), ref_target: None };
    let result = bind_evaluated_native_function_args(&function, vec![argument], context, values)
        .and_then(|bound| eval_native_function_with_values(function, bound, context, values));
    finish_eval_argument_values(result, default, context, values)
}
