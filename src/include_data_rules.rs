//! Purpose:
//! Finds what a program writes into its data files besides literals (the object and the call
//! Symfony's cache wraps a stored object in), and builds the code that makes those values when
//! such a file is included: no compiled unit can answer a file first written at run time.
//!
//! Called from:
//! - `crate::include_twins::declarations()`, for a program that includes a computed path.
//!
//! Key details:
//! - The rules come from the program's own string literals: the text
//!   `new class() implements \X { public function m(): mixed { return <value>; } }` around a
//!   run-time value, and the literal `\f(`. The reader accepts those exact bytes and nothing else.
//! - The reader (`elephc_datafile::Rules`) describes the value; the functions here build it, so a
//!   class constant, a call or an object is always made by compiled code.
//! - An object's value is made at each call of its method, as the file's own code would.

use elephc_datafile::Rules;

use crate::names::Name;
use crate::parser::ast::visit::{walk_nodes, Node};
use crate::parser::ast::{BinOp, Expr, ExprKind, Program, StaticReceiver, Stmt, StmtKind};
use crate::synthetic_class::{
    class, e_binop, e_call, e_index, e_int, e_new_fq, e_null, e_this, e_this_prop, e_var, function, method,
    s_array_assign, s_assign, s_foreach, s_if, s_prop_assign, s_return, t_array,
    t_int, t_mixed,
};

/// Name of the generated function turning a description into its value.
pub(crate) const DATA_VALUE_FUNCTION: &str = "__elephc_include_data_value";
/// Name of the generated function storing a value at a path of nested arrays.
const DATA_PLACE_FUNCTION: &str = "__elephc_include_data_place";

const OBJECT_START: &str = "new class() implements \\";
const METHOD_START: &str = " { public function ";
const VALUE_START: &str = "(): mixed { return ";
const OBJECT_END: &str = "; } }";

/// What a program writes, with the names the generated code needs.
#[derive(Default)]
pub(crate) struct Written {
    pub rules: Rules,
    /// The interface and the method of each object of `rules`.
    objects: Vec<(String, String)>,
}

/// Reads the rules off the string literals of `program`.
pub(crate) fn written(program: &[Stmt]) -> Written {
    let mut found = Written::default();
    let mut writes_objects = false;
    let mut calls: Vec<String> = Vec::new();
    walk_nodes(program, &mut |node| {
        let Node::Expr(Expr { kind: ExprKind::StringLiteral(text), .. }) = node else { return };
        writes_objects |= text.contains(OBJECT_START);
        if let Some(name) = called_name(text) {
            calls.push(name.to_string());
        }
    });
    if writes_objects {
        walk_nodes(program, &mut |node| {
            let Node::Expr(expr) = node else { return };
            if !matches!(expr.kind, ExprKind::BinaryOp { op: BinOp::Concat, .. }) {
                return;
            }
            let mut text = String::new();
            flatten(expr, &mut text);
            if let Some(object) = object_shape(&text) {
                if !found.objects.contains(&object) {
                    found.objects.push(object);
                }
            }
        });
    }
    let mut interfaces = crate::fast_hash::FastSet::default();
    let mut callable = crate::fast_hash::FastSet::default();
    let mut declared: Vec<(String, Vec<String>)> = Vec::new();
    walk_nodes(program, &mut |node| {
        let Node::Stmt(stmt) = node else { return };
        match &stmt.kind {
            // Only the one method the object defines may be abstract.
            StmtKind::InterfaceDecl { name, extends, methods, .. } => {
                if let ([], [only]) = (extends.as_slice(), methods.as_slice()) {
                    if only.params.is_empty() && !only.is_static {
                        interfaces.insert((name.to_ascii_lowercase(), only.name.to_ascii_lowercase()));
                    }
                }
            }
            StmtKind::FunctionDecl { name, params, .. } => {
                let one_argument = params.first().is_some_and(|(_, _, _, by_ref)| !by_ref)
                    && params.iter().skip(1).all(|(_, _, default, _)| default.is_some());
                if one_argument {
                    callable.insert(name.to_ascii_lowercase());
                }
                declared.push((name.clone(), vec![name.to_ascii_lowercase()]));
            }
            // A function of an included file: each file declaring it gives one variant.
            StmtKind::FunctionVariantGroup { name, variants } => {
                declared.push((name.clone(), variants.iter().map(|name| name.to_ascii_lowercase()).collect()));
            }
            _ => {}
        }
    });
    found.objects.retain(|(interface, method)| {
        interfaces.contains(&(interface.to_ascii_lowercase(), method.to_ascii_lowercase()))
    });
    for (name, bodies) in declared {
        let known = |list: &[String]| list.iter().any(|seen| seen.eq_ignore_ascii_case(&name));
        if known(&calls) && !known(&found.rules.functions) && bodies.iter().all(|body| callable.contains(body)) {
            found.rules.functions.push(name);
        }
    }
    found.rules.functions.sort();
    found.rules.objects = found
        .objects
        .iter()
        .map(|(interface, method)| {
            (
                [OBJECT_START, interface, METHOD_START, method, VALUE_START].concat(),
                OBJECT_END.to_string(),
            )
        })
        .collect();
    found
}

/// The function named by a literal spelling the start of its call, `\f(`.
fn called_name(text: &str) -> Option<&str> {
    let name = text.strip_prefix('\\')?.strip_suffix('(')?;
    is_name(name).then_some(name)
}

/// Whether `name` spells a name, qualified or not.
fn is_name(name: &str) -> bool {
    name.split('\\').all(|part| {
        part.bytes().next().is_some_and(|byte| !byte.is_ascii_digit())
            && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80)
    })
}

/// Writes a concatenation as the text it makes, each run-time operand standing as a NUL.
fn flatten(expr: &Expr, out: &mut String) {
    match &expr.kind {
        ExprKind::BinaryOp { left, op: BinOp::Concat, right } => {
            flatten(left, out);
            flatten(right, out);
        }
        ExprKind::StringLiteral(text) => out.push_str(text),
        ExprKind::ClassConstant { receiver: StaticReceiver::Named(name) } => {
            out.push_str(name.as_str().trim_start_matches('\\'));
        }
        _ => out.push('\0'),
    }
}

/// The interface and method of the object `text` writes around one run-time value.
fn object_shape(text: &str) -> Option<(String, String)> {
    let (_, rest) = text.split_once(OBJECT_START)?;
    let (interface, rest) = rest.split_once(METHOD_START)?;
    let (method, rest) = rest.split_once(VALUE_START)?;
    let rest = rest.strip_prefix('\0')?;
    (rest.starts_with(OBJECT_END) && is_name(interface) && is_name(method) && !method.contains('\\'))
        .then(|| (interface.to_string(), method.to_string()))
}

/// Name of the class of object number `index`.
fn object_class(index: usize) -> String {
    format!("__ElephcIncludeDataObject{index}")
}

/// `$place[$index] === $value`.
fn place_is(index: i64, value: usize) -> Expr {
    e_binop(e_index(e_var("place"), e_int(index)), BinOp::StrictEq, e_int(value as i64))
}

/// `if ($place[2] === <index>) { $item = <value>; }`.
fn when_which(index: usize, value: Expr) -> Stmt {
    s_if(place_is(2, index), vec![s_assign("item", value)], Vec::new(), None)
}

/// The classes and functions that make the described values:
///
/// ```php
/// final class __ElephcIncludeDataObject0 implements \X {
///     private array $value;
///     public function __construct(array $value) { $this->value = $value; }
///     public function m(): mixed { return __elephc_include_data_value($this->value); }
/// }
/// function __elephc_include_data_value(array $expression): mixed {
///     $value = $expression[0];
///     foreach ($expression[1] as $place) {
///         $item = null;
///         if ($place[1] === 0) { $item = \constant($place[2]); }
///         elseif ($place[1] === 1) {
///             if ($place[2] === 0) { $item = \f(__elephc_include_data_value($place[3])); }
///         } else {
///             if ($place[2] === 0) { $item = new __ElephcIncludeDataObject0($place[3]); }
///         }
///         $value = __elephc_include_data_place($value, $place[0], 0, $item);
///     }
///     return $value;
/// }
/// function __elephc_include_data_place(mixed $node, array $path, int $at, mixed $value): mixed {
///     if ($at === \count($path)) { return $value; }
///     $node[$path[$at]] = __elephc_include_data_place($node[$path[$at]], $path, $at + 1, $value);
///     return $node;
/// }
/// ```
pub(crate) fn declarations(written: &Written) -> Program {
    let body = || e_index(e_var("place"), e_int(3));
    let mut out: Program = written
        .objects
        .iter()
        .enumerate()
        .map(|(index, (interface, name))| {
            class(&object_class(index))
                .final_()
                .implements(interface)
                .private_prop("value", t_array(), None)
                .method(
                    method("__construct")
                        .param("value", t_array())
                        .body(vec![s_prop_assign(e_this(), "value", e_var("value"))]),
                )
                .method(
                    method(name)
                        .returns(t_mixed())
                        .returning(e_call(DATA_VALUE_FUNCTION, vec![e_this_prop("value")])),
                )
                .build()
        })
        .collect();
    let calls = written
        .rules
        .functions
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let mut call = e_call(name, vec![e_call(DATA_VALUE_FUNCTION, vec![body()])]);
            if let ExprKind::FunctionCall { name: called, .. } = &mut call.kind {
                *called = Name::from(name.clone());
            }
            when_which(index, call)
        })
        .collect();
    let objects = (0..written.objects.len())
        .map(|index| when_which(index, e_new_fq(&object_class(index), vec![body()])))
        .collect();
    out.push(
        function(DATA_VALUE_FUNCTION)
            .param("expression", t_array())
            .returns(t_mixed())
            .body(vec![
                s_assign("value", e_index(e_var("expression"), e_int(0))),
                s_foreach(
                    e_index(e_var("expression"), e_int(1)),
                    None,
                    "place",
                    vec![
                        s_assign("item", e_null()),
                        s_if(
                            place_is(1, 0),
                            vec![s_assign(
                                "item",
                                e_call("constant", vec![e_index(e_var("place"), e_int(2))]),
                            )],
                            vec![(place_is(1, 1), calls)],
                            Some(objects),
                        ),
                        s_assign(
                            "value",
                            e_call(
                                DATA_PLACE_FUNCTION,
                                vec![
                                    e_var("value"),
                                    e_index(e_var("place"), e_int(0)),
                                    e_int(0),
                                    e_var("item"),
                                ],
                            ),
                        ),
                    ],
                ),
                s_return(e_var("value")),
            ])
            .build(),
    );
    let key = || e_index(e_var("path"), e_var("at"));
    out.push(
        function(DATA_PLACE_FUNCTION)
            .param("node", t_mixed())
            .param("path", t_array())
            .param("at", t_int())
            .param("value", t_mixed())
            .returns(t_mixed())
            .body(vec![
                s_if(
                    e_binop(e_var("at"), BinOp::StrictEq, e_call("count", vec![e_var("path")])),
                    vec![s_return(e_var("value"))],
                    Vec::new(),
                    None,
                ),
                s_array_assign(
                    "node",
                    key(),
                    e_call(
                        DATA_PLACE_FUNCTION,
                        vec![
                            e_index(e_var("node"), key()),
                            e_var("path"),
                            e_binop(e_var("at"), BinOp::Add, e_int(1)),
                            e_var("value"),
                        ],
                    ),
                ),
                s_return(e_var("node")),
            ])
            .build(),
    );
    out
}

#[cfg(test)]
mod tests {
    //! Unit tests of the shapes read off a program's literals.

    use super::*;
    use crate::parser::ast::Program;

    /// The parsed and name-resolved program of `source`.
    fn program(source: &str) -> Program {
        let parsed = crate::parser::parse(&crate::lexer::tokenize(source).unwrap()).unwrap();
        crate::name_resolver::resolve(parsed).unwrap()
    }

    const DECLARED: &str = "namespace N;\ninterface V { public function get(): mixed; }\n\
        interface Two { public function a(): mixed; public function b(): mixed; }\n\
        function make(array $a, int $b = 1) {}\nfunction pair($a, $b) {}\n";

    /// The object text around a run-time value and the start of a call give the rules.
    #[test]
    fn literals_give_the_rules() {
        let found = written(&program(&format!(
            "<?php\n{DECLARED}$t = \"return [{{$e}}, new class() implements \\\\\".V::class.\" {{ public function get(): mixed {{ return {{$v}}; }} }}];\";\n\
             $c = '\\N\\make('.$x.')'; $p = '\\N\\pair('; $s = '\\system(';\n"
        )));
        assert_eq!(found.objects, [("N\\V".to_string(), "get".to_string())]);
        assert_eq!(found.rules.functions, ["N\\make"]);
        assert_eq!(
            found.rules.objects,
            [(
                "new class() implements \\N\\V { public function get(): mixed { return ".to_string(),
                "; } }".to_string()
            )]
        );
    }

    /// An interface the object does not complete, a fixed value or another body give none.
    #[test]
    fn other_texts_give_none() {
        for text in [
            "\"new class() implements \\\\N\\\\Two { public function a(): mixed { return {$v}; } }\"",
            "\"new class() implements \\\\N\\\\V { public function get(): mixed { return 1; } }\" . $v",
            "\"new class() implements \\\\N\\\\V { public function get(): mixed { return {$v}; } function w() {} }\"",
            "\"new class() implements \\\\N\\\\V { public function other(): mixed { return {$v}; } }\"",
        ] {
            let found = written(&program(&format!("<?php\n{DECLARED}$t = {text};\n")));
            assert!(found.rules.is_empty(), "{text}");
        }
    }
}
