//! Purpose:
//! Defers a call of a user function or constructor that passes too few arguments to its run
//! time, where php raises `ArgumentCountError`.
//!
//! Called from:
//! - `Checker::infer_new_object_type()` and the `FunctionCall` arm of expression inference.
//!
//! Key details:
//! - Only in a project with autoloaded class files (`demotable_runtime_faults`), like the method
//!   form `autoload::runtime_faults` compiles, and never under `--strict-locals`: a standalone
//!   script keeps the compile-time diagnostic.
//! - Only a plain positional call: a spread or a named argument decides its arity at run time.
//! - The site is recorded as `ThrowAccessKind::TooFewArguments` for lowering to throw.

use crate::errors::CompileError;
use crate::parser::ast::{Expr, ExprKind};
use crate::span::Span;
use crate::types::checker::Checker;
use crate::types::TypeEnv;

impl Checker {
    /// Records `expr` as a run-time `ArgumentCountError` when `args` cannot satisfy `required`
    /// parameters, checking the argument values php still evaluates. Returns whether it did.
    /// `callee` is php's spelling (`f`, `C::__construct`); `exactly` picks "exactly" over
    /// "at least".
    pub(crate) fn defer_too_few_arguments(
        &mut self,
        callee: &str,
        target: &str,
        args: &[Expr],
        required: usize,
        exactly: bool,
        span: Span,
        env: &TypeEnv,
    ) -> Result<bool, CompileError> {
        if args.len() >= required
            || !self.demotable_runtime_faults
            || self.strict_locals
            || args
                .iter()
                .any(|arg| matches!(arg.kind, ExprKind::Spread(_) | ExprKind::NamedArg { .. }))
        {
            return Ok(false);
        }
        for arg in args {
            self.infer_type(arg, env)?;
        }
        let file = Span::source_paths_snapshot()
            .get(&span.source_id())
            .cloned()
            .unwrap_or_default();
        let message = format!(
            "Too few arguments to function {callee}(), {} passed in {file} on line {} and {} {required} expected",
            args.len(),
            span.line,
            if exactly { "exactly" } else { "at least" },
        );
        crate::types::checker::record_throw_access_site(
            &mut self.throw_access_sites,
            self.current_loop_storage_scope.clone(),
            span,
            crate::types::ThrowAccessInfo {
                span,
                kind: crate::types::ThrowAccessKind::TooFewArguments {
                    target: target.to_string(),
                    message,
                },
            },
        );
        Ok(true)
    }
}
