//! Purpose:
//! Compiles a literal `eval('...')` as ordinary code: the fragment is parsed at build time and
//! spliced into the statement that evaluates it, so it shares the caller's variables, is
//! type-checked, optimized and lowered like the rest of the program, and needs no interpreter.
//!
//! Called from:
//! - `crate::source::finalize_physical_program()`, per physical file, before magic constants.
//!
//! Key details:
//! - Only builds without the interpreter use it; `--with-eval` keeps `eval` interpreted.
//! - Only the statement shapes whose value has a home are inlined: `eval(...);`,
//!   `$x = eval(...);`, `return eval(...);` and `echo eval(...);`. Any other position, a
//!   non-literal source, a fragment that does not parse, one that includes a file, yields or
//!   holds an `eval` that stays dynamic, and every eval under `--strict-php` keep the runtime
//!   `eval`.
//! - The fragment runs as an included file would (`crate::resolver::inline_eval_fragment`): in a
//!   global namespace block, a `return` leaves the fragment and yields the eval's value, and an
//!   eval without one yields NULL.
//! - php names the fragment `<file>(<line>) : eval()'d code`; `__FILE__` and `__DIR__` are
//!   substituted here. Scope constants (`__CLASS__`, `__FUNCTION__`, ...) follow the host's
//!   lexical position, which the magic-constant pass resolves right after this one.

use std::cell::Cell;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::magic_constants::walker::{walk_program, Pass};
use crate::parser::ast::{Expr, ExprKind, MagicConstant, Program, Stmt, StmtKind};
use crate::span::Span;

/// Numbers the hidden temporaries that carry a fragment's value.
static EVAL_TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Inlines every literal `eval` of `program`, a file read from `path`, that can be compiled.
pub fn apply(program: Program, path: &Path, source: &str) -> Program {
    // `--strict-php` hides the extension builtins from eval, so a fragment must reach the
    // runtime visibility check instead of failing the build.
    // A build that opted into the interpreter (`--with-eval`, `elephc.toml`) keeps `eval` an
    // interpreter call; the pass is what lets a build WITHOUT one compile its literal evals.
    if !crate::no_interpreter::is_enabled()
        || crate::strict_php::is_enabled()
        || !source.to_ascii_lowercase().contains("eval")
    {
        return program;
    }
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut pass = InlineEval {
        file: canonical.display().to_string(),
        dir: canonical.parent().map(|dir| dir.display().to_string()).unwrap_or_default(),
    };
    walk_program(program, &mut pass)
}

/// The walker pass that replaces eligible `eval` statements by their fragment.
struct InlineEval {
    /// Canonical path of the file being read.
    file: String,
    /// Directory of that file.
    dir: String,
}

impl Pass for InlineEval {
    /// Leaves magic constants to their own passes.
    fn transform_magic(&self, _span: Span, constant: MagicConstant) -> ExprKind {
        ExprKind::MagicConstant(constant)
    }

    /// Replaces `eval('...')`, `$x = eval('...')`, `return eval('...')` and `echo eval('...')`
    /// by the fragment's statements.
    fn transform_stmt(&self, stmt: Stmt) -> Stmt {
        let (call, delivery) = match &stmt.kind {
            StmtKind::ExprStmt(call) => (call, Delivery::Discard),
            StmtKind::Assign { name, value } => (value, Delivery::Assign(name.clone())),
            StmtKind::Return(Some(value)) => (value, Delivery::Return),
            StmtKind::Echo(value) => (value, Delivery::Echo),
            _ => return stmt,
        };
        let Some(fragment) = literal_eval_source(call) else {
            return stmt;
        };
        let Some(body) = self.fragment_body(fragment, call.span) else {
            return stmt;
        };
        let span = stmt.span;
        // Marked generated, so `get_defined_vars()` and eval scope sync never report the temporary.
        let temp = crate::names::generated_local_name(&format!(
            "__elephc_eval_{}",
            EVAL_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let mut out = crate::resolver::inline_eval_fragment(body, &temp, span);
        let value = Expr::new(ExprKind::Variable(temp), span);
        match delivery {
            Delivery::Discard => {}
            Delivery::Assign(name) => out.push(Stmt::new(StmtKind::Assign { name, value }, span)),
            Delivery::Return => out.push(Stmt::new(StmtKind::Return(Some(value)), span)),
            Delivery::Echo => out.push(Stmt::new(StmtKind::Echo(value), span)),
        }
        let mut replacement = Stmt::new(StmtKind::Synthetic(out), span);
        replacement.source_mode = stmt.source_mode;
        replacement.strict_types = stmt.strict_types;
        replacement
    }
}

impl InlineEval {
    /// Parses `fragment` and returns its statements ready to inline, or `None` when it must stay
    /// a runtime `eval`.
    fn fragment_body(&self, fragment: &str, call_span: Span) -> Option<Program> {
        let program = crate::eval_aot::parse_literal_fragment(fragment, crate::strict_php::is_enabled())?;
        let file = format!("{}({}) : eval()'d code", self.file, call_span.line);
        let program = crate::magic_constants::substitute_literal_file_constants(
            program,
            file,
            self.dir.clone(),
        );
        // Literal evals nested in the fragment compile the same way; one that cannot keeps the
        // whole fragment on the interpreter, which names nested evals its own way.
        let program =
            walk_program(program, &mut InlineEval { file: self.file.clone(), dir: self.dir.clone() });
        let mut scan = FragmentScan { blocked: Cell::new(false) };
        walk_program(program.clone(), &mut scan);
        if scan.blocked.get() {
            return None;
        }
        Some(program)
    }
}

/// Whether `expr` is a call to `eval`, whatever its argument.
fn literal_or_dynamic_eval(expr: &Expr) -> bool {
    matches!(&expr.kind, ExprKind::FunctionCall { name, .. }
        if name.as_str().trim_start_matches('\\').eq_ignore_ascii_case("eval"))
}

/// Where the value of the eval goes.
enum Delivery {
    /// `eval(...);`: the value is dropped.
    Discard,
    /// `$name = eval(...);`
    Assign(String),
    /// `return eval(...);`
    Return,
    /// `echo eval(...);`
    Echo,
}

/// Returns the source of `eval('literal')`, the only form this pass compiles.
fn literal_eval_source(expr: &Expr) -> Option<&str> {
    let ExprKind::FunctionCall { name, args } = &expr.kind else {
        return None;
    };
    if !name.as_str().trim_start_matches('\\').eq_ignore_ascii_case("eval") {
        return None;
    }
    match args.as_slice() {
        [Expr { kind: ExprKind::StringLiteral(source), .. }] => Some(source),
        _ => None,
    }
}

/// Finds what keeps a fragment from being spliced: an include, a generator construct or an `eval`
/// that is still a runtime call.
struct FragmentScan {
    /// Set once such a construct is seen.
    blocked: Cell<bool>,
}

impl Pass for FragmentScan {
    /// Leaves magic constants alone: the scan only reads.
    fn transform_magic(&self, _span: Span, constant: MagicConstant) -> ExprKind {
        ExprKind::MagicConstant(constant)
    }

    /// Flags statements that change the namespace or load files.
    fn transform_stmt(&self, stmt: Stmt) -> Stmt {
        if matches!(stmt.kind, StmtKind::Include { .. }) {
            self.blocked.set(true);
        }
        stmt
    }

    /// Flags expressions that load files or turn the host into a generator.
    fn transform_expr(&self, expr: Expr) -> Expr {
        if matches!(
            expr.kind,
            ExprKind::IncludeValue { .. } | ExprKind::Yield { .. } | ExprKind::YieldFrom(_)
        ) || literal_or_dynamic_eval(&expr)
        {
            self.blocked.set(true);
        }
        expr
    }
}
