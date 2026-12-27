//! Purpose:
//! Builds the synthetic `ReflectionReference` compatibility class.
//!
//! Called from:
//! - `crate::types::checker::builtin_types::reflection::inject_builtin_reflection()`.
//!
//! Key details:
//! - `fromArrayElement()` is built as AST over the internal `__elephc_array_element_ref_cell`
//!   probe, which reads the element's reference cell at run time; the id spells that cell address as 20 raw bytes.

use super::*;
use crate::parser::ast::StaticReceiver;

/// Builds PHP's final `ReflectionReference` shell and its public method contracts.
pub(super) fn builtin_reflection_reference() -> FlattenedClass {
    FlattenedClass {
        name: "ReflectionReference".to_string(),
        span: dummy(),
        extends: None,
        implements: Vec::new(),
        is_abstract: false,
        is_final: true,
        is_readonly_class: false,
        properties: vec![builtin_property(
            "__id",
            Visibility::Private,
            Some(TypeExpr::Str),
            empty_string(),
        ), builtin_property(
            "__hold",
            Visibility::Private,
            Some(array_type()),
            empty_array(),
        )],
        methods: vec![
            builtin_reflection_private_constructor_method(),
            builtin_reflection_reference_from_array_element_method(),
            builtin_reflection_reference_hold_method(),
            builtin_reflection_class_string_method("getId", "__id"),
        ],
        attributes: Vec::new(),
        constants: Vec::new(),
        used_traits: Vec::new(),
        trait_aliases: Vec::new(),
    }
}

/// Builds `ReflectionReference::fromArrayElement(array $array, int|string $key): ?ReflectionReference`.
///
/// The array is taken by value, like php. The body asks `__elephc_array_element_ref_cell` for the
/// element's reference cell (`-1` absent, `0` plain or single-owner, otherwise the cell address):
/// an absent key throws `ReflectionException`, a plain element answers `null`, and a live
/// reference becomes a `ReflectionReference` whose id spells the cell address as 20 raw bytes, so
/// every element bound to the same cell reports the same 20 raw bytes.
fn builtin_reflection_reference_from_array_element_method() -> ClassMethod {
    let span = dummy();
    let cell = || variable_expr("cell", span);
    // `$array` is declared without a type so the call hands the array over as it is: an `array`
    // parameter is copied on entry, and the copy holds every reference marker one more time, which
    // makes the probe see an owner that php does not have. The guard below is php's own check.
    let array_guard = Stmt::new(
        StmtKind::If {
            condition: Expr::new(
                ExprKind::Not(Box::new(function_call(
                    "is_array",
                    vec![variable_expr("array", span)],
                    span,
                ))),
                span,
            ),
            then_body: vec![Stmt::new(
                StmtKind::Throw(Expr::new(
                    ExprKind::NewObject {
                        class_name: Name::unqualified("TypeError"),
                        args: vec![concat_expr(
                            concat_expr(
                                string_lit(
                                    "ReflectionReference::fromArrayElement(): Argument #1 ($array) must be of type array, ",
                                    span,
                                ),
                                function_call(
                                    "get_debug_type",
                                    vec![variable_expr("array", span)],
                                    span,
                                ),
                                span,
                            ),
                            string_lit(" given", span),
                            span,
                        )],
                    },
                    span,
                )),
                span,
            )],
            elseif_clauses: Vec::new(),
            else_body: None,
        },
        span,
    );
    let probe = Stmt::new(
        StmtKind::Assign {
            name: "cell".to_string(),
            value: function_call(
                "__elephc_array_element_ref_cell",
                vec![variable_expr("array", span), variable_expr("key", span)],
                span,
            ),
        },
        span,
    );
    let absent = Stmt::new(
        StmtKind::If {
            condition: binary_expr(
                cell(),
                BinOp::StrictEq,
                Expr::new(ExprKind::IntLiteral(-1), span),
                span,
            ),
            then_body: vec![throw_new_reflection_exception(
                string_lit("Array key not found", span),
                span,
            )],
            elseif_clauses: Vec::new(),
            else_body: None,
        },
        span,
    );
    let plain = Stmt::new(
        StmtKind::If {
            condition: binary_expr(
                cell(),
                BinOp::StrictEq,
                Expr::new(ExprKind::IntLiteral(0), span),
                span,
            ),
            then_body: vec![Stmt::new(StmtKind::Return(Some(null_value(span))), span)],
            elseif_clauses: Vec::new(),
            else_body: None,
        },
        span,
    );
    let create = Stmt::new(
        StmtKind::Assign {
            name: "reference".to_string(),
            value: Expr::new(
                ExprKind::NewObject {
                    class_name: Name::unqualified("ReflectionReference"),
                    args: Vec::new(),
                },
                span,
            ),
        },
        span,
    );
    // The id is the cell address spelled as eight little-endian bytes, repeated to 20 bytes: equal
    // for every element bound to one cell and different for different cells. php hashes the
    // address with sha1 instead, but sha1 links the crypto bridge into every program that names
    // this class.
    let address_byte = |shift: i64| {
        function_call(
            "chr",
            vec![binary_expr(
                binary_expr(
                    cell(),
                    BinOp::ShiftRight,
                    Expr::new(ExprKind::IntLiteral(shift), span),
                    span,
                ),
                BinOp::BitAnd,
                Expr::new(ExprKind::IntLiteral(255), span),
                span,
            )],
            span,
        )
    };
    let address = (1..8).fold(address_byte(0), |text, index| {
        concat_expr(text, address_byte(index * 8), span)
    });
    let set_id = Stmt::new(
        StmtKind::PropertyAssign {
            object: Box::new(variable_expr("reference", span)),
            property: "__id".to_string(),
            value: function_call(
                "substr",
                vec![
                    function_call(
                        "str_repeat",
                        vec![address, Expr::new(ExprKind::IntLiteral(3), span)],
                        span,
                    ),
                    Expr::new(ExprKind::IntLiteral(0), span),
                    Expr::new(ExprKind::IntLiteral(20), span),
                ],
                span,
            ),
        },
        span,
    );
    // php's ReflectionReference owns a share of the reference it describes. The object keeps a
    // private one-element array whose element is bound to the same cell, so the ordinary array
    // release drops that share when the object dies. The binding lives in its own method: a method
    // that writes its by-value `$array` parameter would copy the array on entry, and the copy would
    // hold the reference once more while the probe above reads its owners.
    let hold = Stmt::new(
        StmtKind::PropertyAssign {
            object: Box::new(variable_expr("reference", span)),
            property: "__hold".to_string(),
            value: Expr::new(
                ExprKind::StaticMethodCall {
                    receiver: StaticReceiver::Named(Name::unqualified("ReflectionReference")),
                    method: "__hold".to_string(),
                    args: vec![variable_expr("array", span), variable_expr("key", span)],
                },
                span,
            ),
        },
        span,
    );
    let give_back = Stmt::new(
        StmtKind::Return(Some(variable_expr("reference", span))),
        span,
    );
    ClassMethod {
        type_params: Vec::new(),
        name: "fromArrayElement".to_string(),
        visibility: Visibility::Public,
        is_static: true,
        is_abstract: false,
        is_final: false,
        has_body: true,
        params: vec![
            ("array".to_string(), None, None, false),
            (
                "key".to_string(),
                Some(TypeExpr::Union(vec![TypeExpr::Int, TypeExpr::Str])),
                None,
                false,
            ),
        ],
        param_attributes: Vec::new(),
        variadic: None,
        variadic_by_ref: false,
        variadic_type: None,
        return_type: Some(TypeExpr::Nullable(Box::new(TypeExpr::Named(
            Name::unqualified("ReflectionReference"),
        )))),
        by_ref_return: false,
        body: vec![array_guard, probe, absent, plain, create, set_id, hold, give_back],
        span,
        attributes: Vec::new(),
    }
}

/// Builds the private helper `ReflectionReference::__hold(array $array, int|string $key): array`.
///
/// It answers `[&$array[$key]]`: a one-element array whose element is a reference bound to the same
/// cell as `$array[$key]`, which `fromArrayElement()` stores in the object so the object owns a
/// share of that reference for as long as it lives.
fn builtin_reflection_reference_hold_method() -> ClassMethod {
    let span = dummy();
    let element = Expr::new(
        ExprKind::ArrayReference(Box::new(Expr::new(
            ExprKind::ArrayAccess {
                array: Box::new(variable_expr("array", span)),
                index: Box::new(variable_expr("key", span)),
            },
            span,
        ))),
        span,
    );
    ClassMethod {
        type_params: Vec::new(),
        name: "__hold".to_string(),
        visibility: Visibility::Private,
        is_static: true,
        is_abstract: false,
        is_final: false,
        has_body: true,
        params: vec![
            ("array".to_string(), None, None, false),
            (
                "key".to_string(),
                Some(TypeExpr::Union(vec![TypeExpr::Int, TypeExpr::Str])),
                None,
                false,
            ),
        ],
        param_attributes: Vec::new(),
        variadic: None,
        variadic_by_ref: false,
        variadic_type: None,
        return_type: Some(array_type()),
        by_ref_return: false,
        body: vec![Stmt::new(
            StmtKind::Return(Some(Expr::new(ExprKind::ArrayLiteral(vec![element]), span))),
            span,
        )],
        span,
        attributes: Vec::new(),
    }
}
