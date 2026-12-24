//! Purpose:
//! Parses literal eval fragments and builds shared AOT plans.
//!
//! Called from:
//! - The eval AOT facade and sibling analysis modules.
//!
//! Key details:
//! - Source profiles, deterministic names, and parsed-program decisions remain centralized.

use super::*;

/// Parses a literal eval fragment with the builtin visibility of its physical call site.
pub(crate) fn parse_literal_fragment(fragment: &str, strict_php: bool) -> Option<Program> {
    let source = format!("<?php {}", fragment);
    // Each parsed eval fragment carries its own source identity, so a span in the fragment can
    // never alias the ROOT file's equal coordinates in span-keyed maps such as
    // `builtin_call_types` and the binding keys (issue #1291). The id comes from a synthetic
    // counter that `reset_source_ids` does not rewind and that starts above the include range, so
    // it cannot alias an INCLUDED or autoloaded file's id either: the include counter restarts at
    // the start of every compile, which is why sharing it left a narrower alias gap.
    let source_id = crate::span::Span::fresh_synthetic_source_id();
    let tokens = crate::lexer::tokenize_with_mode_and_source_id(
        &source,
        crate::source::SourceMode::Php,
        source_id,
    )
    .ok()?;
    let source_mode = if strict_php {
        crate::source::SourceMode::Php
    } else {
        crate::source::SourceMode::Lfc
    };
    let program = crate::parser::parse_with_mode(&tokens, source_mode).ok()?;
    // A fragment is a label scope of its own. An invalid jump or label leaves it unplanned, like a parse
    // error, so the runtime bridge reports it when the `eval` actually runs.
    crate::goto_lowering::lower_program(program, fragment).ok()
}

/// The message php's `ParseError` carries for a literal fragment that does not parse and the
/// fragment line it reports, or `None` when it parses or fails in a way this does not word (a
/// lexical error, a bad `goto`).
///
/// The parser reports the failing position; the token there is described the way php names it
/// (`token ";"`, `identifier "x"`, `variable "$x"`, `end of file`). php sometimes appends an
/// `expecting ...` clause its grammar tables know; this wording does not, so the message of a
/// fragment php answers with one differs from php's by that tail.
pub(crate) fn literal_fragment_syntax_error(fragment: &str, strict_php: bool) -> Option<(String, u32)> {
    let source = format!("<?php {}", fragment);
    let source_id = crate::span::Span::fresh_synthetic_source_id();
    let tokens = crate::lexer::tokenize_with_mode_and_source_id(&source, crate::source::SourceMode::Php, source_id).ok()?;
    let mode = if strict_php { crate::source::SourceMode::Php } else { crate::source::SourceMode::Lfc };
    let error = crate::parser::parse_with_mode(&tokens, mode).err()?;
    let line = source.lines().nth((error.span.line as usize).saturating_sub(1))?;
    let rest = line.get((error.span.col as usize).saturating_sub(1)..).unwrap_or("");
    // The end of the input has no position of its own: php reports the fragment's last line.
    let error_line = if error.span.line == 0 { source.lines().count() as u32 } else { error.span.line };
    let mut message = format!("syntax error, unexpected {}", describe_token(rest));
    // An opening tag can only be met where a statement starts, and php says so.
    if rest.trim_start().starts_with("<?") {
        message.push_str(", expecting end of file");
    }
    Some((message, error_line))
}

/// Names the token at the start of `rest` as php's parser does in a syntax error.
fn describe_token(rest: &str) -> String {
    let rest = rest.trim_start();
    let mut chars = rest.chars();
    let Some(first) = chars.next() else { return "end of file".to_string() };
    let word = |text: &str| text.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '\\').collect::<String>();
    if first == '$' {
        let name = word(&rest[1..]);
        if !name.is_empty() {
            return format!("variable \"${name}\"");
        }
    }
    if first.is_alphabetic() || first == '_' {
        let name = word(rest);
        const KEYWORDS: &[&str] = &[
            "abstract", "and", "array", "as", "break", "callable", "case", "catch", "class", "clone", "const",
            "continue", "declare", "default", "do", "echo", "else", "elseif", "empty", "enddeclare", "endfor",
            "endforeach", "endif", "endswitch", "endwhile", "extends", "final", "finally", "fn", "for", "foreach",
            "function", "global", "goto", "if", "implements", "include", "include_once", "instanceof", "insteadof",
            "interface", "isset", "list", "match", "namespace", "new", "or", "print", "private", "protected",
            "public", "readonly", "require", "require_once", "return", "static", "switch", "throw", "trait", "try",
            "unset", "use", "var", "while", "xor", "yield",
        ];
        return if KEYWORDS.contains(&name.to_ascii_lowercase().as_str()) {
            format!("token \"{}\"", name.to_ascii_lowercase())
        } else {
            format!("identifier \"{name}\"")
        };
    }
    if first.is_ascii_digit() {
        let number: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_').collect();
        let kind = if number.contains('.') || number.to_ascii_lowercase().contains('e') && !number.starts_with("0x") { "double" } else { "integer" };
        return format!("{kind} \"{number}\"");
    }
    for operator in [
        "<=>", "**=", "...", "<<=", ">>=", "===", "!==", "??=", "?->", "++", "--", "->", "=>", "::", "==", "!=", "<>",
        "<=", ">=", "&&", "||", "??", "+=", "-=", "*=", "/=", ".=", "%=", "&=", "|=", "^=", "<<", ">>", "**",
    ] {
        if rest.starts_with(operator) {
            return format!("token \"{operator}\"");
        }
    }
    format!("token \"{first}\"")
}

/// Parses a literal eval fragment and applies call-site magic-constant metadata when available.
pub(crate) fn parse_literal_fragment_with_source_path(
    fragment: &str,
    source_path: Option<&str>,
    strict_php: bool,
) -> Option<Program> {
    let program = parse_literal_fragment(fragment, strict_php)?;
    Some(match source_path {
        Some(source_path) => crate::magic_constants::substitute_file_and_scope_constants(
            program,
            Path::new(source_path),
        ),
        None => program,
    })
}
/// Returns a deterministic internal function name for a literal eval fragment and source profile.
pub(crate) fn eir_function_name(fragment: &str, strict_php: bool) -> String {
    format!(
        "{}_{}_{:016x}",
        EIR_AOT_FUNCTION_PREFIX,
        if strict_php { "strict" } else { "elephc" },
        stable_fragment_hash(fragment)
    )
}

/// Returns whether `name` is an internal function compiled from a literal eval fragment, either
/// form above.
pub(crate) fn is_eir_fragment_function_name(name: &str) -> bool {
    name.starts_with(EIR_AOT_FUNCTION_PREFIX)
}

/// Returns a deterministic internal function name for a profiled scope-aware eval fragment.
pub(crate) fn eir_scope_function_name(fragment: &str, strict_php: bool) -> String {
    format!(
        "{}_scope_{}_{:016x}",
        EIR_AOT_FUNCTION_PREFIX,
        if strict_php { "strict" } else { "elephc" },
        stable_fragment_hash(fragment)
    )
}

/// Builds the shared literal eval AOT plan for scan, lowering, and codegen decisions.
pub(crate) fn plan_literal_fragment_with_static_calls<F>(
    fragment: &str,
    strict_php: bool,
    static_call_supported: F,
) -> EvalAotPlan
where
    F: Fn(&str, &[Expr]) -> bool,
{
    plan_literal_fragment_with_static_and_method_calls(
        fragment,
        strict_php,
        static_call_supported,
        |_, _, _| false,
    )
}

/// Builds the shared literal eval AOT plan with function and static-method support.
pub(crate) fn plan_literal_fragment_with_static_and_method_calls<F, M>(
    fragment: &str,
    strict_php: bool,
    static_call_supported: F,
    static_method_supported: M,
) -> EvalAotPlan
where
    F: Fn(&str, &[Expr]) -> bool,
    M: Fn(&StaticReceiver, &str, &[Expr]) -> bool,
{
    let Some(program) = parse_literal_fragment(fragment, strict_php) else {
        return parse_error_plan();
    };
    // No call site is known, but the optimizer the plan runs through accepts no `MagicConstant`:
    // lower them against a neutral path. The plan only decides what the fragment needs, so the
    // placeholder text of `__FILE__`/`__DIR__` never reaches the program.
    let program = crate::magic_constants::substitute_file_and_scope_constants(program, Path::new(""));
    plan_parsed_literal_fragment_with_static_and_method_calls(
        fragment,
        strict_php,
        program,
        static_call_supported,
        static_method_supported,
    )
}

/// Builds the literal eval AOT plan with call-site source and static-method metadata.
pub(crate) fn plan_literal_fragment_with_source_path_and_static_and_method_calls<F, M>(
    fragment: &str,
    source_path: Option<&str>,
    strict_php: bool,
    static_call_supported: F,
    static_method_supported: M,
) -> EvalAotPlan
where
    F: Fn(&str, &[Expr]) -> bool,
    M: Fn(&StaticReceiver, &str, &[Expr]) -> bool,
{
    let Some(program) =
        parse_literal_fragment_with_source_path(fragment, source_path, strict_php)
    else {
        return parse_error_plan();
    };
    plan_parsed_literal_fragment_with_static_and_method_calls(
        fragment,
        strict_php,
        program,
        static_call_supported,
        static_method_supported,
    )
}

/// Returns a conservative plan for fragments that cannot be parsed statically.
pub(super) fn parse_error_plan() -> EvalAotPlan {
    EvalAotPlan {
        function_name: None,
        eir_program: None,
        scope_function_name: None,
        scope_eir_program: None,
        reads: BTreeSet::new(),
        quiet_reads: BTreeSet::new(),
        array_read_constraints: BTreeSet::new(),
        assoc_array_read_constraints: BTreeSet::new(),
        float_predicate_read_constraints: BTreeSet::new(),
        writes: BTreeSet::new(),
        scope_direct_writes: BTreeSet::new(),
        scope_flush_writes: BTreeSet::new(),
        creates_unknown_vars: true,
        needs_eval_context: true,
        needs_global_scope: true,
        fallback_reason: Some(EvalAotFallbackReason::ParseError),
    }
}

/// Builds the shared literal eval AOT plan from an already parsed fragment program.
pub(super) fn plan_parsed_literal_fragment_with_static_and_method_calls<F, M>(
    fragment: &str,
    strict_php: bool,
    program: Program,
    static_call_supported: F,
    static_method_supported: M,
) -> EvalAotPlan
where
    F: Fn(&str, &[Expr]) -> bool,
    M: Fn(&StaticReceiver, &str, &[Expr]) -> bool,
{
    // A fragment with an include in VALUE position runs through the bridge. The resolver never
    // expanded it -- the fragment is parsed here, long after resolution -- and the optimizer
    // passes the AOT plan runs over it treat an unexpanded value include as unreachable, so
    // `eval('function f($p) { return include $p; }')` crashed the compiler.
    if crate::ast_usage::collect(&program).value_include {
        return EvalAotPlan {
            fallback_reason: Some(EvalAotFallbackReason::IncludeOrRequire),
            ..parse_error_plan()
        };
    }
    let mut scope_access = collect_scope_accesses(&program);
    scope_access.reads = collect_scope_reads_before_writes(&program);
    let quiet_reads = scope_access
        .reads
        .difference(&scope_access.warning_reads)
        .cloned()
        .collect();
    let folded_program = with_implicit_eval_return(fold_static_builtin_calls_in_program(
        program.clone(),
        strict_php,
    ));
    let support = EirStaticCallPredicates {
        function: &static_call_supported,
        static_method: &static_method_supported,
        strict_php,
    };
    let eir_program =
        program_is_eir_function_safe(&folded_program, &support).then_some(folded_program.clone());
    let scope_names = scope_access
        .reads
        .union(&scope_access.writes)
        .cloned()
        .collect::<BTreeSet<_>>();
    let scope_eir_safe = eir_program.is_none()
        && !scope_names.is_empty()
        && !scope_access.creates_unknown_vars
        && program_is_eir_scope_function_safe(&folded_program, &support, &scope_names);
    let scope_flush_local =
        scope_eir_safe && scope_access.reads.is_empty() && !scope_access.writes.is_empty();
    let scope_direct = scope_eir_safe && !scope_access.reads.is_empty();
    let scope_direct_writes = if scope_direct {
        scope_access.writes.clone()
    } else {
        BTreeSet::new()
    };
    let scope_flush_writes = if scope_flush_local {
        scope_access.writes.clone()
    } else {
        BTreeSet::new()
    };
    let array_read_constraint_sets =
        collect_array_scope_read_constraint_sets(&folded_program, &scope_access.reads);
    let array_read_constraints = array_read_constraint_sets.array_like;
    let assoc_array_read_constraints = array_read_constraint_sets.assoc;
    let float_predicate_read_constraints =
        collect_float_predicate_scope_read_constraints(&folded_program, &scope_access.reads);
    let scope_eir_program = (scope_direct || scope_flush_local).then_some(folded_program);
    let is_fully_static_no_bridge = eir_program.is_some();
    let has_scope_eir = scope_eir_program.is_some();
    let needs_global_scope =
        !is_fully_static_no_bridge && !has_scope_eir && scope_access.has_scope_access();
    EvalAotPlan {
        function_name: eir_program
            .as_ref()
            .map(|_| eir_function_name(fragment, strict_php)),
        eir_program,
        scope_function_name: scope_eir_program
            .as_ref()
            .map(|_| eir_scope_function_name(fragment, strict_php)),
        scope_eir_program,
        reads: scope_access.reads,
        quiet_reads,
        array_read_constraints,
        assoc_array_read_constraints,
        float_predicate_read_constraints,
        writes: scope_access.writes,
        scope_direct_writes,
        scope_flush_writes,
        creates_unknown_vars: scope_access.creates_unknown_vars,
        needs_eval_context: !is_fully_static_no_bridge && !has_scope_eir,
        needs_global_scope,
        fallback_reason: (!is_fully_static_no_bridge && !has_scope_eir)
            .then(|| classify_fallback_reason(&program)),
    }
}

/// Gives an AOT eval fragment PHP's implicit `null` result on every fallthrough path.
fn with_implicit_eval_return(mut program: Program) -> Program {
    let span = program
        .last()
        .map(|statement| statement.span)
        .unwrap_or_else(Span::dummy);
    program.push(Stmt::new(
        StmtKind::Return(Some(Expr::new(ExprKind::Null, span))),
        span,
    ));
    // The empty span set is the CORRECT value here, not a shortcut: `binding_decision_spans`
    // protects statements the CHECKER already filed a local-binding decision against, and an
    // eval fragment is planned straight from its parse — no checker has run over it yet, so
    // there is no decision for DCE's tail-sinking clone to duplicate. The branch-boxed store
    // sites are empty for the same reason: they are also checker output.
    crate::optimize::eliminate_dead_code(
        program,
        crate::fast_hash::FastSet::default(),
        crate::fast_hash::FastSet::default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A literal eval fragment is tokenized with its own source identity, so its spans can never
    /// alias the root file's (or another fragment's) equal coordinates in span-keyed maps such as
    /// `builtin_call_types` (issue #1291). The coordinates stay identical; only the identity
    /// differs.
    #[test]
    fn literal_fragment_spans_carry_a_distinct_source_id() {
        let first = parse_literal_fragment("echo strlen('x');", false).expect("first fragment");
        let second = parse_literal_fragment("echo strlen('x');", false).expect("second fragment");
        let span_of = |program: &Program| program.first().expect("one statement").span;

        let first_span = span_of(&first);
        let second_span = span_of(&second);
        assert_ne!(first_span.source_id(), 0, "a fragment must not reuse the root source id");
        assert_ne!(
            first_span.source_id(),
            second_span.source_id(),
            "each fragment parse gets its own identity"
        );
        assert_eq!(
            (first_span.line, first_span.col),
            (second_span.line, second_span.col),
            "the same fragment keeps its coordinates; only the identity differs"
        );
        // An include-resolution reset must not rewind the synthetic counter, or a later fragment
        // could reuse an included file's identity (issue #1291).
        crate::span::Span::reset_source_ids();
        let third = parse_literal_fragment("echo strlen('x');", false).expect("third fragment");
        assert_ne!(
            first_span.source_id(),
            span_of(&third).source_id(),
            "a fragment after an include reset keeps a fresh identity"
        );
    }
}
