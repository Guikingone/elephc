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
//! - `eval($source)` also compiles when `$source` is a local assigned once, by a statement
//!   directly in its scope body (the program or a function), to a literal, and the file never
//!   mentions the variable anywhere else (see `eligible_assignments`): its value cannot differ
//!   on any path that reaches the eval.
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

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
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
    let eligible = eligible_assignments(&program, source);
    let mut pass = InlineEval::new(
        canonical.display().to_string(),
        canonical.parent().map(|dir| dir.display().to_string()).unwrap_or_default(),
        eligible,
    );
    walk_program(program, &mut pass)
}

/// The walker pass that replaces eligible `eval` statements by their fragment.
struct InlineEval {
    /// Canonical path of the file being read.
    file: String,
    /// Directory of that file.
    dir: String,
    /// Source positions of the single-assignment literal locals `eval($var)` may read.
    eligible: HashSet<(u32, u32)>,
    /// Ids of the scopes being walked, innermost last (0 is the program).
    scopes: Vec<usize>,
    /// Scopes opened so far, to number the next one.
    opened: usize,
    /// `(scope id, variable)` to the literal an eligible assignment already seen gave it.
    bound: RefCell<HashMap<(usize, String), String>>,
}

impl InlineEval {
    /// Builds the pass for one file with the assignments it may read through `eval($var)`.
    fn new(file: String, dir: String, eligible: HashSet<(u32, u32)>) -> Self {
        InlineEval { file, dir, eligible, scopes: vec![0], opened: 0, bound: RefCell::new(HashMap::new()) }
    }

    /// Opens a function, method or closure scope.
    fn open_scope(&mut self) {
        self.opened += 1;
        self.scopes.push(self.opened);
    }

    /// Closes the innermost scope.
    fn close_scope(&mut self) {
        self.scopes.pop();
    }

    /// The literal source `eval(arg)` evaluates: the literal itself, or the literal the variable
    /// `arg` was given by its single eligible assignment in the current scope.
    fn eval_source(&self, call: &Expr) -> Option<String> {
        if let Some(source) = literal_eval_source(call) {
            return Some(source.to_string());
        }
        let ExprKind::FunctionCall { name, args } = &call.kind else { return None };
        if !name.as_str().trim_start_matches('\\').eq_ignore_ascii_case("eval") {
            return None;
        }
        let [Expr { kind: ExprKind::Variable(variable), .. }] = args.as_slice() else { return None };
        let scope = *self.scopes.last()?;
        self.bound.borrow().get(&(scope, variable.clone())).cloned()
    }
}

/// Finds the assignments `eval($var)` may treat as the variable's only value.
///
/// A candidate is `$name = '<literal>';` directly in the program or a function body. It is kept
/// only when every occurrence of `$name` in the file is that assignment or an `eval($name)`
/// argument, and the file names no construct that reads or writes variables by name
/// (`compact`, `extract`, `get_defined_vars`, `$$`, `${`, a quoted `'name'`). A variable no
/// other code touches holds the literal on every path that gets past the assignment, and the
/// pass only reads it in the same scope after the assignment.
fn eligible_assignments(program: &Program, source: &str) -> HashSet<(u32, u32)> {
    let lower = source.to_ascii_lowercase();
    if ["compact(", "extract(", "get_defined_vars", "$$", "${", "parse_str(", "include", "require"]
        .iter()
        .any(|needle| lower.contains(needle))
    {
        return HashSet::new();
    }
    let mut found = HashSet::new();
    fn scan(list: &[Stmt], source: &str, found: &mut HashSet<(u32, u32)>) {
        for stmt in list {
            match &stmt.kind {
                StmtKind::Assign { name, value } if matches!(value.kind, ExprKind::StringLiteral(_)) => {
                    let evals = count_occurrences_matching(source, name);
                    if let Some(evals) = evals {
                        let mentions = count_text(source, &format!("${name}"));
                        if mentions == 1 + evals {
                            found.insert((stmt.span.line, stmt.span.col));
                        }
                    }
                }
                StmtKind::NamespaceBlock { body, .. } => scan(body, source, found),
                StmtKind::FunctionDecl { body, .. } => scan(body, source, found),
                _ => {}
            }
        }
    }
    scan(program, source, &mut found);
    found
}

/// Counts the `eval($name)` uses of `name` in `source`, or `None` when the name also appears
/// quoted (`compact('name')`, an array key) where it could stand for the variable.
fn count_occurrences_matching(source: &str, name: &str) -> Option<usize> {
    if source.contains(&format!("'{name}'")) || source.contains(&format!("\"{name}\"")) {
        return None;
    }
    let mut count = 0;
    let lower = source.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find("eval") {
        let rest = lower[from + at + 4..].trim_start();
        if let Some(inner) = rest.strip_prefix('(') {
            let inner = inner.trim_start();
            if let Some(after) = inner.strip_prefix(&format!("${}", name.to_ascii_lowercase())) {
                if after.trim_start().starts_with(')') {
                    count += 1;
                }
            }
        }
        from += at + 4;
    }
    Some(count)
}

/// Counts whole-name occurrences of `needle` (`$name`, not `$name2`) in `source`.
fn count_text(source: &str, needle: &str) -> usize {
    let mut count = 0;
    let mut from = 0;
    while let Some(at) = source[from..].find(needle) {
        let end = from + at + needle.len();
        let next = source[end..].chars().next();
        if !next.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            count += 1;
        }
        from = end;
    }
    count
}

impl Pass for InlineEval {
    /// Leaves magic constants to their own passes.
    fn transform_magic(&self, _span: Span, constant: MagicConstant) -> ExprKind {
        ExprKind::MagicConstant(constant)
    }

    /// A function body is a variable scope of its own.
    fn enter_function(&mut self, _name: &str) {
        self.open_scope();
    }

    /// Leaves a function body's scope.
    fn leave_function(&mut self) {
        self.close_scope();
    }

    /// A method body is a variable scope of its own.
    fn enter_method(&mut self, _name: &str, _type_params: &[crate::parser::ast::TypeParam]) {
        self.open_scope();
    }

    /// Leaves a method body's scope.
    fn leave_method(&mut self) {
        self.close_scope();
    }

    /// A closure body is a variable scope of its own.
    fn enter_closure(&mut self, _span: Span) {
        self.open_scope();
    }

    /// Leaves a closure body's scope.
    fn leave_closure(&mut self) {
        self.close_scope();
    }

    /// Replaces `eval('...')`, `$x = eval('...')`, `return eval('...')` and `echo eval('...')`
    /// by the fragment's statements.
    fn transform_stmt(&self, stmt: Stmt) -> Stmt {
        if let StmtKind::Assign { name, value: Expr { kind: ExprKind::StringLiteral(literal), .. } } = &stmt.kind {
            if self.eligible.contains(&(stmt.span.line, stmt.span.col)) {
                if let Some(scope) = self.scopes.last() {
                    self.bound.borrow_mut().insert((*scope, name.clone()), literal.clone());
                }
            }
        }
        let (call, delivery) = match &stmt.kind {
            StmtKind::ExprStmt(call) => (call, Delivery::Discard),
            StmtKind::Assign { name, value } => (value, Delivery::Assign(name.clone())),
            StmtKind::Return(Some(value)) => (value, Delivery::Return),
            StmtKind::Echo(value) => (value, Delivery::Echo),
            _ => return stmt,
        };
        let Some(fragment) = self.eval_source(call) else {
            return stmt;
        };
        let Some(body) = self.fragment_body(&fragment, call.span) else {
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
            walk_program(program, &mut InlineEval::new(self.file.clone(), self.dir.clone(), HashSet::new()));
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
