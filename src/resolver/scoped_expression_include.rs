//! Purpose:
//! Compiles an `include`/`require` written inside an expression into the file's body, run in
//! the caller's own frame where the expression is evaluated, for a build without the
//! interpreter when the file is not one an include unit can answer.
//!
//! Called from:
//! - `super::exprs::resolve_expr()` for `ExprKind::IncludeValue`.
//!
//! Key details:
//! - The node becomes an assignment whose prelude is the statement form's expansion
//!   (`expand_value_include`), so it runs only when the expression is evaluated (short circuits,
//!   ternary arms, `??`, loop conditions) and after the operands to its left.
//! - The body shares the caller's variables, `$this`, `func_get_args()` and warnings exactly as
//!   `$x = require X;` does.
//! - The include-once facts of the expansion are a copy: the expression may not run, and the
//!   runtime guard and mark decide what a later `include_once` sees.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::errors::CompileError;
use crate::fast_hash::FastSet as HashSet;
use crate::parser::ast::{Expr, ExprKind, StmtKind};
use crate::span::Span;

use super::discovery::FunctionVariantRegistry;
use super::engine_includes::{expand_value_include, IncludeValueCapture};
use super::files::resolve_path;
use super::include_path::{fold_include_path, stays_runtime_include};
use super::state::ResolveState;

/// Numbers the hidden temporaries of the expansions.
static EXPRESSION_INCLUDE_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// The expression that stands for `include path`, or `None` when the include keeps its ordinary
/// compilation: the interpreter is linked, the path is not static, the file does not exist, or
/// an include unit can answer it.
#[allow(clippy::too_many_arguments)]
pub(super) fn expand_in_expression(
    path: &Expr,
    once: bool,
    required: bool,
    base_dir: &Path,
    declared_once: &HashSet<PathBuf>,
    include_chain: &mut Vec<PathBuf>,
    state: &ResolveState,
    function_variants: &FunctionVariantRegistry,
    span: Span,
) -> Result<Option<Expr>, CompileError> {
    if !crate::no_interpreter::is_enabled() || stays_runtime_include(path, state) {
        return Ok(None);
    }
    let Ok(folded) = fold_include_path(path, state) else {
        return Ok(None);
    };
    let Ok(file) = crate::source::canonical(&resolve_path(&folded, base_dir)) else {
        return Ok(None);
    };
    // An include unit answers an eligible file only under its absolute path; a relative one is
    // resolved here, at compile time, like the statement form.
    if std::path::Path::new(&folded).is_absolute()
        && crate::opcache_preload_sources::unit_file_is_eligible(&file, &state.conditional_defines)
    {
        return Ok(None);
    }
    let result = crate::names::generated_local_name(&format!(
        "__elephc_incx_{}",
        EXPRESSION_INCLUDE_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let mut prelude = expand_value_include(
        span,
        path,
        once,
        required,
        IncludeValueCapture::Assign(result.clone()),
        base_dir,
        &mut declared_once.clone(),
        include_chain,
        &mut state.clone(),
        function_variants,
    )?;
    let Some(StmtKind::Assign { value, .. }) = prelude.pop().map(|stmt| stmt.kind) else {
        return Err(CompileError::new(span, "include expansion lost its value"));
    };
    let target = Expr::new(ExprKind::Variable(result), span);
    Ok(Some(Expr::new(
        ExprKind::Assignment {
            target: Box::new(target),
            value: Box::new(value),
            result_target: None,
            prelude,
            conditional_value_temp: None,
        },
        span,
    )))
}
