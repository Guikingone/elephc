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
//!   substituted here, as are the scope constants (`__CLASS__`, `__FUNCTION__`, ...), which the
//!   fragment does not take from the host's lexical position.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::magic_constants::walker::{walk_program, Pass};
use crate::parser::ast::{BinOp, Expr, ExprKind, MagicConstant, Program, Stmt, StmtKind};
use crate::span::Span;

mod hoist;
mod redeclare;

/// Source identity of every inlined fragment: a diagnostic whose span carries one of these was
/// raised by the fragment itself, not by the program around it.
static FRAGMENT_IDS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Compiles each statement a fragment's own diagnostic points at as the exception php throws when
/// that statement runs, so one eval that cannot run no longer fails the whole build.
///
/// php binds an eval at run time: code before the failing statement (in the fragment and around
/// it) has already run, and the failure is a catchable throw. `error` is a refusal of `program`;
/// each diagnostic raised by an inlined fragment replaces the innermost fragment statement
/// holding it by a `throw` of the class php raises there (`Error`, `ArgumentCountError`), but only
/// for a diagnostic that IS a php run-time error with a known class and message. Returns
/// whether anything was replaced, in which case the caller checks the program again; diagnostics
/// of the surrounding program are left alone and still fail the build.
pub fn contain_in_program(program: &mut Program, error: &crate::errors::CompileError) -> bool {
    let ids = FRAGMENT_IDS.lock().map(|ids| ids.clone()).unwrap_or_default();
    if ids.is_empty() {
        return false;
    }
    let mut replacements: Vec<(Span, &'static str, String)> = Vec::new();
    let mut fatals: Vec<(Span, String)> = Vec::new();
    for diagnostic in error.flatten() {
        // php's redeclaration is a compile fatal of the fragment, which no `catch` sees.
        if let Some(fatal) = redeclare::fatal_for(program, &ids, &diagnostic.message) {
            fatals.push(fatal);
            continue;
        }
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
        let Some((class, message)) = php_exception_for(&diagnostic.message, given) else { continue };
        replacements.push((span, class, message));
    }
    let mut replaced = false;
    for (span, message) in fatals {
        replaced |= redeclare::replace_with_fatal(program, span, &message);
    }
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
fn php_exception_for(message: &str, given: usize) -> Option<(&'static str, String)> {
    if let Some(class) = message.strip_prefix("Undefined class: ") {
        return Some(("\\Error", format!("Class \"{}\" not found", class.trim_start_matches('\\'))));
    }
    if let Some(function) = message.strip_prefix("Undefined function: ") {
        return Some(("\\Error", format!("Call to undefined function {}()", function.trim_start_matches('\\'))));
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
            return None;
        };
        let expected: usize = count.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0);
        let plural = if expected == 1 { "" } else { "s" };
        return Some((
            "\\ArgumentCountError",
            format!("{function}() expects {bound} {expected} argument{plural}, {given} given"),
        ));
    }
    // Every other diagnostic is an elephc refusal of a program php may run fine: it stays a
    // build error rather than becoming a throw that changes what the program does.
    None
}

/// The statement that throws `class(message)` where an eval that cannot run stood.
fn throw_stub(class: &str, message: &str, span: Span) -> Stmt {
    use crate::synthetic_class::{e_new_fq, e_str, s_throw};
    // The `new` carries the position too: it is what the throwable records as its file and line.
    let mut thrown = e_new_fq(class, vec![e_str(message)]);
    thrown.span = span;
    let mut stub = s_throw(thrown);
    stub.span = span;
    stub
}

/// Numbers the hidden temporaries that carry a fragment's value.
static EVAL_TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// The end of the name php gives the code of an `eval`.
const FRAGMENT_PATH_SUFFIX: &str = ") : eval()'d code";

/// Whether `path` names the code of an inlined literal `eval` rather than a file.
pub fn is_fragment_path(path: &Path) -> bool {
    path.to_string_lossy().ends_with(FRAGMENT_PATH_SUFFIX)
}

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
    pass.targets = hoist::Targets::of(&program);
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
    /// The callees the file shows to exist, whose arguments an eval may be moved out of.
    targets: hoist::Targets,
}

impl InlineEval {
    /// Builds the pass for one file with the assignments it may read through `eval($var)`.
    fn new(file: String, dir: String, eligible: HashSet<(u32, u32)>) -> Self {
        InlineEval {
            file,
            dir,
            eligible,
            scopes: vec![0],
            opened: 0,
            bound: RefCell::new(HashMap::new()),
            targets: hoist::Targets::default(),
        }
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
            return Some(source.into_owned());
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

/// How often each variable name is bound or used across a program, and whether the program
/// reaches variables by a computed name.
#[derive(Default)]
struct NameUses {
    /// Occurrences per name: every binding position (assignment target, parameter, `global`,
    /// `static`, `foreach` key and value, closure `use`, `catch` variable, list target,
    /// increment, by-reference bind) and every read, plus each string literal equal to the name
    /// (an array key or a `compact()` argument may stand for the variable).
    counts: HashMap<String, usize>,
    /// `eval($name)` uses per name, a subset of `counts`.
    eval_uses: HashMap<String, usize>,
    /// A construct that reads or writes variables by a name the AST does not show.
    blocked: bool,
}

impl NameUses {
    /// Counts one occurrence of `name`.
    fn bump(&mut self, name: &str) {
        *self.counts.entry(name.to_string()).or_default() += 1;
    }

    /// Counts the parameters of a function, method or closure.
    fn params(&mut self, params: &[(String, Option<crate::parser::ast::TypeExpr>, Option<Expr>, bool)], variadic: &Option<String>) {
        for (name, ..) in params {
            self.bump(name);
        }
        if let Some(name) = variadic {
            self.bump(name);
        }
    }

    /// Counts the parameters of every method of a class-like declaration.
    fn methods(&mut self, methods: &[crate::parser::ast::ClassMethod]) {
        for method in methods {
            self.params(&method.params, &method.variadic);
        }
    }

    /// Reads one statement.
    fn stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Assign { name, .. } | StmtKind::TypedAssign { name, .. } | StmtKind::StaticVar { name, .. } => {
                self.bump(name)
            }
            StmtKind::RefAssign { target, .. } => self.bump(target),
            StmtKind::ArrayAssign { array, .. } | StmtKind::ArrayPush { array, .. } => self.bump(array),
            StmtKind::Foreach { key_var, value_var, .. } => {
                if let Some(key) = key_var {
                    self.bump(key);
                }
                self.bump(value_var);
            }
            StmtKind::ListUnpack { vars, .. } | StmtKind::Global { vars } => {
                for var in vars {
                    self.bump(var);
                }
            }
            StmtKind::Try { catches, .. } => {
                for variable in catches.iter().filter_map(|catch| catch.variable.as_ref()) {
                    self.bump(variable);
                }
            }
            StmtKind::FunctionDecl { params, variadic, .. } => self.params(params, variadic),
            StmtKind::ClassDecl { methods, .. }
            | StmtKind::EnumDecl { methods, .. }
            | StmtKind::TraitDecl { methods, .. }
            | StmtKind::InterfaceDecl { methods, .. } => self.methods(methods),
            StmtKind::Include { .. } => self.blocked = true,
            _ => {}
        }
    }

    /// Reads one expression.
    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Variable(name)
            | ExprKind::PreIncrement(name)
            | ExprKind::PostIncrement(name)
            | ExprKind::PreDecrement(name)
            | ExprKind::PostDecrement(name)
            | ExprKind::StringLiteral(name) => self.bump(name),
            ExprKind::ClosureCall { var, .. } => self.bump(var),
            ExprKind::Closure { params, variadic, captures, capture_refs, .. } => {
                self.params(params, variadic);
                for name in captures.iter().chain(capture_refs) {
                    self.bump(name);
                }
            }
            ExprKind::Runtime(runtime) => {
                if matches!(**runtime, crate::parser::ast::RuntimeExpr::VariableVariable(_)) {
                    self.blocked = true;
                }
            }
            ExprKind::IncludeValue { .. } => self.blocked = true,
            ExprKind::FunctionCall { name, args } => {
                let called = name.as_str().trim_start_matches('\\').to_ascii_lowercase();
                if matches!(called.as_str(), "compact" | "extract" | "get_defined_vars" | "parse_str") {
                    self.blocked = true;
                }
                if called == "eval" {
                    if let [Expr { kind: ExprKind::Variable(variable), .. }] = args.as_slice() {
                        *self.eval_uses.entry(variable.clone()).or_default() += 1;
                    }
                }
            }
            _ => {}
        }
    }
}

/// Finds the assignments `eval($var)` may treat as the variable's only value.
///
/// A candidate is `$name = '<literal>';` directly in the program or a function body. It is kept
/// only when the program's name occurrences (`NameUses`) are exactly that assignment plus the
/// `eval($name)` arguments, and the program reads or writes no variable by computed name
/// (`compact`, `extract`, `get_defined_vars`, `parse_str`, `$$`, an include). A variable no other
/// code binds or mentions holds the literal on every path that gets past the assignment, and the
/// pass only reads it in the same scope after the assignment.
fn eligible_assignments(program: &Program) -> HashSet<(u32, u32)> {
    let mut found = HashSet::new();
    let mut uses = NameUses::default();
    crate::parser::ast::visit::walk_nodes(program, &mut |node| match node {
        crate::parser::ast::visit::Node::Stmt(stmt) => uses.stmt(stmt),
        crate::parser::ast::visit::Node::Expr(expr) => uses.expr(expr),
    });
    if uses.blocked {
        return found;
    }
    fn scan(list: &[Stmt], uses: &NameUses, found: &mut HashSet<(u32, u32)>) {
        for stmt in list {
            match &stmt.kind {
                StmtKind::Assign { name, value } if matches!(value.kind, ExprKind::StringLiteral(_)) => {
                    let evals = uses.eval_uses.get(name).copied().unwrap_or(0);
                    // The assigned literal is itself a string occurrence of its own text only when
                    // it equals the name, which counts against the candidate.
                    if evals > 0 && uses.counts.get(name).copied().unwrap_or(0) == 1 + evals {
                        found.insert((stmt.span.line, stmt.span.col));
                    }
                }
                StmtKind::NamespaceBlock { body, .. } | StmtKind::FunctionDecl { body, .. } => scan(body, uses, found),
                _ => {}
            }
        }
    }
    scan(program, &uses, &mut found);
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
            _ => return self.hoisted(stmt),
        };
        let Some(fragment) = self.eval_source(call) else {
            return self.hoisted(stmt);
        };
        let span = stmt.span;
        let Some(body) = self.fragment_body(&fragment, call.span) else {
            // A fragment that does not parse throws ParseError where it runs, as in php.
            if let Some((message, line)) = crate::eval_aot::literal_fragment_syntax_error(&fragment, crate::strict_php::is_enabled()) {
                // The ParseError names the fragment and its line, as php's does.
                let source_id = Span::fresh_synthetic_source_id();
                Span::register_source_path(source_id, self.fragment_file(call.span));
                let thrown_at = Span::new_in_source(line, 1, source_id);
                let mut replacement = Stmt::new(StmtKind::Synthetic(vec![throw_stub("\\ParseError", &message, thrown_at)]), span);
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
            // Nobody reads the value, so php destroys it right away.
            Delivery::Discard => out.push(crate::synthetic_class::s_expr(
                crate::synthetic_class::e_call("unset", vec![value]),
            )),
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
    /// Compiles the literal evals standing inside `stmt`'s expression, each moved into a
    /// temporary ahead of it; returns `stmt` unchanged when there is none to move.
    fn hoisted(&self, stmt: Stmt) -> Stmt {
        let compiles = |expr: &Expr| self.eval_source(expr).is_some();
        let Some(split) = hoist::split_leading_eval(&stmt, &compiles, &self.targets) else {
            return stmt;
        };
        let (span, source_mode, strict_types) = (stmt.span, stmt.source_mode, stmt.strict_types);
        let last = split.len() - 1;
        let split = split
            .into_iter()
            .enumerate()
            // The last statement is the user's own, whose bodies the walk has already compiled.
            .map(|(index, part)| if index == last { self.transform_stmt(part) } else { self.transform_built(part) })
            .collect();
        let mut replacement = Stmt::new(StmtKind::Synthetic(split), span);
        replacement.source_mode = source_mode;
        replacement.strict_types = strict_types;
        replacement
    }

    /// Compiles the evals of a statement the hoisting built, inside its `if` and `try` bodies too.
    fn transform_built(&self, mut stmt: Stmt) -> Stmt {
        let each = |body: Vec<Stmt>| body.into_iter().map(|part| self.transform_built(part)).collect();
        stmt.kind = match stmt.kind {
            StmtKind::If { condition, then_body, elseif_clauses, else_body } => StmtKind::If {
                condition,
                then_body: each(then_body),
                elseif_clauses,
                else_body: else_body.map(each),
            },
            StmtKind::Try { try_body, catches, finally_body } => StmtKind::Try {
                try_body: each(try_body),
                catches,
                finally_body,
            },
            _ => return self.transform_stmt(stmt),
        };
        // The condition may hold an eval of its own.
        self.transform_stmt(stmt)
    }

    /// The name php gives the code of the `eval` called at `call_span`.
    fn fragment_file(&self, call_span: Span) -> String {
        format!("{}({}{FRAGMENT_PATH_SUFFIX}", self.file, call_span.line)
    }

    /// Parses `fragment` and returns its statements ready to inline, or `None` when it must stay
    /// a runtime `eval`.
    fn fragment_body(&self, fragment: &str, call_span: Span) -> Option<Program> {
        let program = crate::eval_aot::parse_literal_fragment(fragment, crate::strict_php::is_enabled())?;
        let file = self.fragment_file(call_span);
        if let Some(first) = program.first() {
            if let Ok(mut ids) = FRAGMENT_IDS.lock() {
                ids.push(first.span.source_id());
            }
            // Throwables and diagnostics raised by the fragment's statements name it as php does.
            Span::register_source_path(first.span.source_id(), file.clone());
        }
        let program = crate::magic_constants::substitute_literal_file_constants(
            program,
            file.clone(),
            self.dir.clone(),
        );
        // php compiles the fragment on its own: outside its own declarations `__CLASS__`,
        // `__FUNCTION__` and the other scope constants are empty, whatever the host is.
        let program = crate::magic_constants::substitute_scope_constants_in_file(
            program,
            Path::new(&file),
        );
        // Literal evals nested in the fragment compile the same way; one that cannot keeps the
        // whole fragment on the interpreter, which names nested evals its own way.
        let program =
            walk_program(program, &mut InlineEval::new(file, self.dir.clone(), HashSet::new()));
        let mut scan = FragmentScan { blocked: Cell::new(false), depth: 0 };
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

/// Returns the source of `eval('literal')`, the only form this pass compiles. An integer literal
/// is the source php makes of it.
fn literal_eval_source(expr: &Expr) -> Option<Cow<'_, str>> {
    let ExprKind::FunctionCall { name, args } = &expr.kind else {
        return None;
    };
    if !name.as_str().trim_start_matches('\\').eq_ignore_ascii_case("eval") {
        return None;
    }
    match args.as_slice() {
        [Expr { kind: ExprKind::StringLiteral(source), .. }] => Some(Cow::Borrowed(source)),
        [Expr { kind: ExprKind::IntLiteral(value), .. }] => Some(Cow::Owned(value.to_string())),
        [argument] => concatenated_literal(argument).map(Cow::Owned),
        _ => None,
    }
}

/// The value of a `.` chain of string literals.
fn concatenated_literal(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::StringLiteral(value) => Some(value.clone()),
        ExprKind::BinaryOp { left, op: BinOp::Concat, right } => {
            Some(concatenated_literal(left)? + &concatenated_literal(right)?)
        }
        _ => None,
    }
}

/// Finds what keeps a fragment from being spliced: an include, a generator construct or an `eval`
/// that is still a runtime call.
struct FragmentScan {
    /// Set once such a construct is seen.
    blocked: Cell<bool>,
    /// Functions, methods and closures of the fragment around the node being read.
    depth: usize,
}

impl Pass for FragmentScan {
    /// Leaves magic constants alone: the scan only reads.
    fn transform_magic(&self, _span: Span, constant: MagicConstant) -> ExprKind {
        ExprKind::MagicConstant(constant)
    }

    /// A function declared by the fragment is not the host's own code.
    fn enter_function(&mut self, _name: &str) {
        self.depth += 1;
    }

    /// Leaves a function declared by the fragment.
    fn leave_function(&mut self) {
        self.depth -= 1;
    }

    /// A method declared by the fragment is not the host's own code.
    fn enter_method(&mut self, _name: &str, _type_params: &[crate::parser::ast::TypeParam]) {
        self.depth += 1;
    }

    /// Leaves a method declared by the fragment.
    fn leave_method(&mut self) {
        self.depth -= 1;
    }

    /// A closure of the fragment is not the host's own code.
    fn enter_closure(&mut self, _span: Span) {
        self.depth += 1;
    }

    /// Leaves a closure of the fragment.
    fn leave_closure(&mut self) {
        self.depth -= 1;
    }

    /// Flags expressions that stay a runtime eval: a computed nested eval, and a `yield` outside
    /// any function of the fragment, which would turn the host into a generator. A literal include
    /// compiles like any other include.
    fn transform_expr(&self, expr: Expr) -> Expr {
        let yields = matches!(expr.kind, ExprKind::Yield { .. } | ExprKind::YieldFrom(_));
        if (yields && self.depth == 0) || literal_or_dynamic_eval(&expr) {
            self.blocked.set(true);
        }
        expr
    }
}
