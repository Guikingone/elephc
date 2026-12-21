//! Purpose:
//! Eval registry entry and implementation for `set_time_limit`.
//!
//! Called from:
//! - `crate::interpreter::builtins::network_env`.
//!
//! Key details:
//! - php returns `true` for every argument probed on php 8.5.10 CLI (`0`, `30`, `-1`,
//!   `PHP_INT_MAX`, `true`, `"5"`, `null`); no input was found that returns `false`, so the
//!   constant answer is exact.
//! - `$seconds` is still COERCED, because the coercion is observable: `set_time_limit("x")` is a
//!   catchable `TypeError` naming the parameter, and `set_time_limit([])` likewise. Skipping the
//!   coercion would turn both into a silent success.
//! - `$seconds <= 0` means "no limit" in php and an elephc program has no limit either, so those
//!   calls are FULLY faithful -- including Symfony's `set_time_limit(0)`. A POSITIVE `$seconds`
//!   is a named divergence: php CLI really arms the timer and aborts with
//!   `Fatal error: Maximum execution time of N second(s) exceeded`, and elephc has no execution
//!   -time interrupt to arm. See `src/builtins/system/set_time_limit.rs` for the measurement.
//! - The new value is stored in the host's live `max_execution_time` directive through the
//!   compiled `ini_set()` wrapper, so `ini_get('max_execution_time')` sees it.

use super::*;

eval_builtin! {
    contract: "set_time_limit",
    area: NetworkEnv,
    direct: NetworkEnv,
    values: NetworkEnv,
}

/// Evaluates PHP `set_time_limit(...)` from unevaluated call-site expressions.
pub(in crate::interpreter) fn eval_builtin_set_time_limit(
    args: &[EvalExpr],
    context: &mut ElephcEvalContext,
    scope: &mut ElephcEvalScope,
    values: &mut impl RuntimeValueOps,
) -> Result<RuntimeCellHandle, EvalStatus> {
    if args.len() != 1 {
        return eval_throw_argument_count_error(
            &format!(
                "set_time_limit() expects exactly 1 argument, {} given",
                args.len()
            ),
            context,
            values,
        );
    }
    let seconds = eval_expr(&args[0], context, scope, values)?;
    eval_set_time_limit_result(seconds, context, values)
}

/// Evaluates PHP `set_time_limit(...)` from already-evaluated argument cells (the named/spread
/// and dynamic-call route).
pub(in crate::interpreter) fn eval_set_time_limit_values(
    evaluated_args: &[RuntimeCellHandle],
    context: &mut ElephcEvalContext,
    values: &mut impl RuntimeValueOps,
) -> Result<RuntimeCellHandle, EvalStatus> {
    let [seconds] = evaluated_args else {
        return Err(EvalStatus::RuntimeFatal);
    };
    eval_set_time_limit_result(*seconds, context, values)
}

/// Coerces `$seconds` at php's weak-typing boundary and answers the `true` php always answers.
pub(in crate::interpreter) fn eval_set_time_limit_result(
    seconds: RuntimeCellHandle,
    context: &mut ElephcEvalContext,
    values: &mut impl RuntimeValueOps,
) -> Result<RuntimeCellHandle, EvalStatus> {
    // The coercion's REFUSAL is observable as a catchable TypeError; its value moves the live
    // directive that the host program owns, through the host's compiled `ini_set()` wrapper
    // (`__elephc_ini_time_limit_set`), so `ini_get('max_execution_time')` and the CPU timer
    // answer exactly as after a compiled `set_time_limit()`. A host that links no ini wrapper
    // has no directive to move.
    let seconds = eval_require_int_arg(seconds, "set_time_limit", 1, "seconds", context, values)?;
    if context.native_function("ini_set").is_some() {
        let name = values.string("max_execution_time")?;
        let text = values.string(&seconds.to_string())?;
        eval_host_prelude_values_result("ini_set", &[name, text], context, values)?;
    }
    values.bool_value(true)
}
