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
//!   directly in its scope body (the program or a function), to a literal, and the parsed program never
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
use std::sync::Mutex;

use crate::magic_constants::walker::{walk_program, Pass};
use crate::parser::ast::{Expr, ExprKind, MagicConstant, Program, Stmt, StmtKind};
use crate::span::Span;

/// Source identity of every inlined fragment: a diagnostic whose span carries one of these was
/// raised by the fragment itself, not by the program around it.
static FRAGMENT_IDS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Compiles each statement a fragment's own diagnostic points at as the exception php throws when
/// that statement runs, so one eval that cannot run no longer fails the whole build.
///
/// php binds an eval at run time: code before the failing statement (in the fragment and around
/// it) has already run, and the failure is a catchable throw. `error` is a refusal of `program`;
/// each diagnostic raised by an inlined fragment replaces the innermost fragment statement
/// holding it by a `throw` of the mapped class (`Error`, `ArgumentCountError`, ...). Returns
/// whether anything was replaced, in which case the caller checks the program again; diagnostics
/// of the surrounding program are left alone and still fail the build.
pub fn contain_in_program(program: &mut Program, error: &crate::errors::CompileError) -> bool {
    let ids = FRAGMENT_IDS.lock().map(|ids| ids.clone()).unwrap_or_default();
    if ids.is_empty() {
        return false;
    }
    let mut replacements: Vec<(Span, &'static str, String)> = Vec::new();
    for diagnostic in error.flatten() {
        let id = diagnostic.span.source_id();
        if id == 0 || !ids.contains(&id) {
            continue;
        }
        let at = (diagnostic.span.line, diagnostic.span.col);
        let mut innermost: Option<Span> = None;
        let mut given = 0;
        crate::parser::ast::visit::walk_nodes(program, &mut |node| match node {
            crate::parser::ast::visit::Node::Stmt(stmt) => {
                let span = stmt.span;
                // A statement's span marks where it starts, so the statement holding the position
                // is the last one, in source order, that starts at or before it.
                if span.source_id() == id && (span.line, span.col) <= at {
                    innermost = Some(span);
                }
            }
            crate::parser::ast::visit::Node::Expr(expr) => {
                if let ExprKind::FunctionCall { args, .. } = &expr.kind {
                    if expr.span.source_id() == id && (expr.span.line, expr.span.col) == at {
                        given = args.len();
                    }
                }
            }
        });
        let Some(span) = innermost else { continue };
        let (class, message) = php_exception_for(&diagnostic.message, given);
        replacements.push((span, class, message));
    }
    let mut replaced = false;
    for (span, class, message) in replacements {
        crate::parser::ast::visit::walk_nodes_mut(program, &mut |node| {
            if let crate::parser::ast::visit::NodeMut::Stmt(stmt) = node {
                if stmt.span == span && !matches!(stmt.kind, StmtKind::Throw(_)) {
                    let mut stub = throw_stub(class, &message, span);
                    stub.source_mode = stmt.source_mode;
                    stub.strict_types = stmt.strict_types;
                    *stmt = stub;
                    replaced = true;
                }
            }
        });
    }
    replaced
}

/// Maps a checker diagnostic raised inside an eval fragment to the exception php throws when the
/// fragment runs: its class and message. `given` is the argument count of the failing call, which
/// an arity diagnostic words (`strlen() expects exactly 1 argument, 0 given`).
fn php_exception_for(message: &str, given: usize) -> (&'static str, String) {
    if let Some(class) = message.strip_prefix("Undefined class: ") {
        return ("\\Error", format!("Class \"{}\" not found", class.trim_start_matches('\\')));
    }
    if let Some(function) = message.strip_prefix("Undefined function: ") {
        return ("\\Error", format!("Call to undefined function {}()", function.trim_start_matches('\\')));
    }
    // `f() takes exactly 1 argument` / `at least N` / `at most N`.
    if let Some((function, rest)) = message.split_once("() takes ") {
        let (bound, count) = if let Some(n) = rest.strip_prefix("exactly ") {
            ("exactly", n)
        } else if let Some(n) = rest.strip_prefix("at least ") {
            ("at least", n)
        } else if let Some(n) = rest.strip_prefix("at most ") {
            ("at most", n)
        } else {
            return ("\\Error", message.to_string());
        };
        let expected: usize = count.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0);
        let plural = if expected == 1 { "" } else { "s" };
        return (
            "\\ArgumentCountError",
            format!("{function}() expects {bound} {expected} argument{plural}, {given} given"),
        );
    }
    ("\\Error", message.to_string())
}

/// The statement that throws `class(message)` where an eval that cannot run stood.
fn throw_stub(class: &str, message: &str, span: Span) -> Stmt {
    use crate::synthetic_class::{e_new_fq, e_str, s_throw};
    let mut stub = s_throw(e_new_fq(class, vec![e_str(message)]));
    stub.span = span;
    stub
}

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
    let eligible = eligible_assignments(&program);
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
/// only when, over the whole parsed program, the name occurs exactly as that assignment plus
/// `eval($name)` arguments: the program's debug rendering carries every position that can bind or
/// name a variable (parameters, `global`, `static`, `foreach` targets, `use` lists, array keys),
/// so any extra occurrence disqualifies it. A program that reads or writes variables by name
/// (`compact`, `extract`, `get_defined_vars`, `parse_str`, `$$`, an include) disqualifies every
/// candidate. A variable no other code touches holds the literal on every path that gets past the
/// assignment, and the pass only reads it in the same scope after the assignment.
fn eligible_assignments(program: &Program) -> HashSet<(u32, u32)> {
    let mut found = HashSet::new();
    let mut blocked = false;
    let mut eval_uses: HashMap<String, usize> = HashMap::new();
    crate::parser::ast::visit::walk_nodes(program, &mut |node| match node {
        crate::parser::ast::visit::Node::Stmt(stmt) => {
            if matches!(stmt.kind, StmtKind::Include { .. }) {
                blocked = true;
            }
        }
        crate::parser::ast::visit::Node::Expr(expr) => match &expr.kind {
            ExprKind::FunctionCall { name, args } => {
                let called = name.as_str().trim_start_matches('\\').to_ascii_lowercase();
                if matches!(called.as_str(), "compact" | "extract" | "get_defined_vars" | "parse_str") {
                    blocked = true;
                }
                if called == "eval" {
                    if let [Expr { kind: ExprKind::Variable(variable), .. }] = args.as_slice() {
                        *eval_uses.entry(variable.clone()).or_default() += 1;
                    }
                }
            }
            ExprKind::IncludeValue { .. } => blocked = true,
            _ => {}
        },
    });
    if blocked {
        return found;
    }
    let rendering = format!("{program:?}");
    fn scan(
        list: &[Stmt],
        rendering: &str,
        eval_uses: &HashMap<String, usize>,
        found: &mut HashSet<(u32, u32)>,
    ) {
        for stmt in list {
            match &stmt.kind {
                StmtKind::Assign { name, value } if matches!(value.kind, ExprKind::StringLiteral(_)) => {
                    let evals = eval_uses.get(name).copied().unwrap_or(0);
                    let occurrences = rendering.matches(&format!("{name:?}")).count();
                    if evals > 0 && occurrences == 1 + evals {
                        found.insert((stmt.span.line, stmt.span.col));
                    }
                }
                StmtKind::NamespaceBlock { body, .. } | StmtKind::FunctionDecl { body, .. } => {
                    scan(body, rendering, eval_uses, found)
                }
                _ => {}
            }
        }
    }
    scan(program, &rendering, &eval_uses, &mut found);
    found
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
        let span = stmt.span;
        let Some(body) = self.fragment_body(&fragment, call.span) else {
            // A fragment that does not parse throws ParseError where it runs, as in php.
            if let Some(message) = crate::eval_aot::literal_fragment_syntax_error(&fragment, crate::strict_php::is_enabled()) {
                let mut replacement = Stmt::new(StmtKind::Synthetic(vec![throw_stub("\\ParseError", &message, span)]), span);
                replacement.source_mode = stmt.source_mode;
                replacement.strict_types = stmt.strict_types;
                return replacement;
            }
            return stmt;
        };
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
        if let Some(first) = program.first() {
            if let Ok(mut ids) = FRAGMENT_IDS.lock() {
                ids.push(first.span.source_id());
            }
        }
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
