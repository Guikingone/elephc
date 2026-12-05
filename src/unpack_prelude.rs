//! Purpose:
//! Injects PHP's `unpack()` for formats the native lowering cannot handle, built from synthetic
//! AST nodes.
//!
//! Called from:
//! - `crate::literal_format_split`, which routes every `unpack()` call whose format is not a
//!   literal the native lowering supports to `__elephc_unpack` and prepends [`unpack_declarations`].
//!
//! Key details:
//! - The native lowering decodes only a literal format made of the integer directives
//!   (`C n v N V J P Q`); a format computed at run time (`unpack($format, $bytes)`) or using
//!   `a A Z h H c s S i I l L q f g G d e E x X @` was refused at compile time, which cost the
//!   Laravel build its last blocker.
//! - Follows php-src's `PHP_FUNCTION(unpack)`: `code[repeat|*][name]` components separated by `/`,
//!   `name` + 1-based index for repeated or unnamed fields, `false` plus an E_WARNING when the
//!   input is too short, `ValueError` for an offset outside the data or an unknown code.
//! - Built from typed AST nodes, never parsed from PHP source (prelude rule).
//! - Every supported target is little-endian, so `s S i I l L q Q f d` are little-endian.

use crate::parser::ast::{BinOp, CastType, Expr, Program, Stmt, TypeExpr};
use crate::synthetic_class::*;

/// Reserved function name every routed `unpack()` call is rewritten to.
pub const UNPACK_HELPER: &str = "__elephc_unpack";

/// `$left <op> $right` over two variable names.
fn vv(left: &str, op: BinOp, right: &str) -> Expr {
    e_binop(e_var(left), op, e_var(right))
}

/// `$name <op> int`.
fn vi(name: &str, op: BinOp, value: i64) -> Expr {
    e_binop(e_var(name), op, e_int(value))
}

/// `$name = $name + expr`.
fn add_assign(name: &str, value: Expr) -> Stmt {
    s_assign(name, e_binop(e_var(name), BinOp::Add, value))
}

/// `$code === 'x'`.
fn code_is(code: &str) -> Expr {
    e_binop(e_var("code"), BinOp::StrictEq, e_str(code))
}

/// `str_contains($set, $code)`: whether the format code is one of `set`'s characters.
fn code_in(set: &str) -> Expr {
    e_call("str_contains", vec![e_str(set), e_var("code")])
}

/// Emits an `unpack(): ...` warning through the shared diagnostic sink.
fn warn(message: Expr) -> Stmt {
    s_expr(e_call("__elephc_builtin_warning", vec![message]))
}

/// `"unpack(): Type " . $code . ": " . tail`.
fn type_message(tail: Expr) -> Expr {
    e_concat(e_concat(e_str("unpack(): Type "), e_var("code")), e_concat(e_str(": "), tail))
}

/// Assigns the per-code classification: `kind`, `size`, and the byte-order / sign flags.
fn classify(kind: i64, size: i64, big: bool, signed: bool) -> Vec<Stmt> {
    vec![
        s_assign("kind", e_int(kind)),
        s_assign("size", e_int(size)),
        s_assign("big", e_bool(big)),
        s_assign("signed", e_bool(signed)),
    ]
}

/// The statements reading the repeat count (`digits` or `*`) after a code.
fn parse_count() -> Vec<Stmt> {
    let digit_at_i = || {
        e_binop(
            e_binop(e_var("i"), BinOp::Lt, e_var("flen")),
            BinOp::And,
            e_call("ctype_digit", vec![e_index(e_var("format"), e_var("i"))]),
        )
    };
    vec![
        s_assign("arg", e_int(1)),
        s_assign("star", e_bool(false)),
        s_if(
            e_binop(
                e_binop(e_var("i"), BinOp::Lt, e_var("flen")),
                BinOp::And,
                e_binop(e_index(e_var("format"), e_var("i")), BinOp::StrictEq, e_str("*")),
            ),
            vec![s_assign("arg", e_int(-1)), s_assign("star", e_bool(true)), s_expr(e_post_inc("i"))],
            vec![],
            Some(vec![s_if(
                digit_at_i(),
                vec![
                    s_assign("arg", e_int(0)),
                    s_while(
                        digit_at_i(),
                        vec![
                            s_assign(
                                "arg",
                                e_binop(
                                    e_binop(e_var("arg"), BinOp::Mul, e_int(10)),
                                    BinOp::Add,
                                    e_binop(
                                        e_call("ord", vec![e_index(e_var("format"), e_var("i"))]),
                                        BinOp::Sub,
                                        e_int(48),
                                    ),
                                ),
                            ),
                            s_expr(e_post_inc("i")),
                        ],
                    ),
                ],
                vec![],
                None,
            )]),
        ),
    ]
}

/// The statements reading the field name up to `/` and skipping the separator.
fn parse_name() -> Vec<Stmt> {
    vec![
        s_assign("name", e_str("")),
        s_while(
            e_binop(
                e_binop(e_var("i"), BinOp::Lt, e_var("flen")),
                BinOp::And,
                e_binop(e_index(e_var("format"), e_var("i")), BinOp::StrictNotEq, e_str("/")),
            ),
            vec![
                s_assign("name", e_concat(e_var("name"), e_index(e_var("format"), e_var("i")))),
                s_expr(e_post_inc("i")),
            ],
        ),
        s_if(e_binop(e_var("i"), BinOp::Lt, e_var("flen")), vec![s_expr(e_post_inc("i"))], vec![], None),
    ]
}

/// Classification of every format code, as an if / else-if chain.
fn classification() -> Stmt {
    let mut arms: Vec<(Expr, Vec<Stmt>)> = Vec::new();
    // a / A / Z: `size` bytes, or the rest of the data for `*`.
    let string_size = |kind: i64| {
        let mut body = classify(kind, 0, false, false);
        body.push(s_assign(
            "size",
            e_ternary(e_var("star"), vv("dlen", BinOp::Sub, "pos"), e_var("arg")),
        ));
        body.push(s_assign("arg", e_int(1)));
        body
    };
    arms.push((code_is("a"), string_size(1)));
    arms.push((code_is("A"), string_size(2)));
    arms.push((code_is("Z"), string_size(3)));
    // H / h: `arg` nibbles, or two per remaining byte for `*`.
    let hex_size = |kind: i64| {
        let mut body = classify(kind, 0, false, false);
        body.push(s_assign(
            "nibbles",
            e_ternary(
                e_var("star"),
                e_binop(vv("dlen", BinOp::Sub, "pos"), BinOp::Mul, e_int(2)),
                e_var("arg"),
            ),
        ));
        body.push(s_assign(
            "size",
            e_binop(e_binop(e_var("nibbles"), BinOp::Add, e_int(1)), BinOp::ShiftRight, e_int(1)),
        ));
        body.push(s_assign("arg", e_int(1)));
        body
    };
    arms.push((code_is("H"), hex_size(4)));
    arms.push((code_is("h"), hex_size(5)));
    arms.push((code_is("c"), classify(6, 1, false, true)));
    arms.push((code_is("C"), classify(6, 1, false, false)));
    arms.push((code_is("s"), classify(6, 2, false, true)));
    arms.push((code_in("Sv"), classify(6, 2, false, false)));
    arms.push((code_is("n"), classify(6, 2, true, false)));
    arms.push((code_in("il"), classify(6, 4, false, true)));
    arms.push((code_in("ILV"), classify(6, 4, false, false)));
    arms.push((code_is("N"), classify(6, 4, true, false)));
    arms.push((code_is("q"), classify(6, 8, false, true)));
    arms.push((code_in("QP"), classify(6, 8, false, false)));
    arms.push((code_is("J"), classify(6, 8, true, false)));
    arms.push((code_in("fg"), classify(7, 4, false, false)));
    arms.push((code_is("G"), classify(7, 4, true, false)));
    arms.push((code_in("de"), classify(7, 8, false, false)));
    arms.push((code_is("E"), classify(7, 8, true, false)));
    arms.push((code_is("x"), classify(8, 1, false, false)));
    arms.push((code_is("X"), classify(9, 0, false, false)));
    arms.push((code_is("@"), classify(10, 0, false, false)));
    s_else_if(
        arms,
        Some(vec![s_throw(e_new_fq(
            "ValueError",
            vec![e_concat(e_str("Invalid format type "), e_var("code"))],
        ))]),
    )
}

/// `x`, `X` and `@`: move the read position, then continue with the next component.
fn position_codes() -> Stmt {
    let star_ignored = |code: &str| {
        s_if(
            e_var("star"),
            vec![warn(e_str(&format!("unpack(): Type {code}: '*' ignored"))), s_assign("arg", e_int(1))],
            vec![],
            None,
        )
    };
    s_if(
        // A zero count (`X0`, `@0`) runs no repetition at all, as php's per-repetition loop does.
        e_binop(vi("kind", BinOp::Gt, 8), BinOp::And, vi("arg", BinOp::StrictNotEq, 0)),
        vec![
            s_else_if(
                vec![
                    (
                        // `X` backs up `arg` bytes and clamps at the start without a warning.
                        vi("kind", BinOp::StrictEq, 9),
                        vec![
                            star_ignored("X"),
                            s_assign("pos", e_binop(e_var("pos"), BinOp::Sub, e_var("arg"))),
                            s_if(vi("pos", BinOp::Lt, 0), vec![s_assign("pos", e_int(0))], vec![], None),
                        ],
                    ),
                ],
                // `@n` moves to the absolute offset `n`; `@*` and an offset past the end warn.
                Some(vec![s_if(
                    e_var("star"),
                    vec![warn(type_message(e_str("outside of string"))), s_assign("pos", e_int(0))],
                    vec![],
                    Some(vec![s_if(
                        vv("arg", BinOp::Gt, "dlen"),
                        vec![warn(type_message(e_str("outside of string")))],
                        vec![],
                        Some(vec![s_assign("pos", e_var("arg"))]),
                    )]),
                )]),
            ),
            s_continue(1),
        ],
        vec![],
        None,
    )
}

/// Reads `size` bytes at `pos` into the unsigned (or sign-extended) integer `$v`.
fn read_integer() -> Vec<Stmt> {
    let byte = |index: Expr| e_call("ord", vec![e_index(e_var("data"), index)]);
    let fold = |index: Expr| {
        s_assign(
            "v",
            e_binop(e_binop(e_var("v"), BinOp::ShiftLeft, e_int(8)), BinOp::BitOr, byte(index)),
        )
    };
    vec![
        s_assign("v", e_int(0)),
        s_if(
            e_var("big"),
            vec![s_for(
                Some(s_assign("b", e_int(0))),
                Some(vv("b", BinOp::Lt, "size")),
                Some(s_expr(e_post_inc("b"))),
                vec![fold(e_binop(e_var("pos"), BinOp::Add, e_var("b")))],
            )],
            vec![],
            Some(vec![s_for(
                Some(s_assign("b", e_binop(e_var("size"), BinOp::Sub, e_int(1)))),
                Some(vi("b", BinOp::GtEq, 0)),
                Some(s_expr(e_post_dec("b"))),
                vec![fold(e_binop(e_var("pos"), BinOp::Add, e_var("b")))],
            )]),
        ),
        s_if(
            e_binop(e_var("signed"), BinOp::And, vi("size", BinOp::Lt, 8)),
            vec![
                s_assign(
                    "half",
                    e_binop(
                        e_int(1),
                        BinOp::ShiftLeft,
                        e_binop(e_binop(e_var("size"), BinOp::Mul, e_int(8)), BinOp::Sub, e_int(1)),
                    ),
                ),
                s_if(
                    vv("v", BinOp::GtEq, "half"),
                    vec![s_assign(
                        "v",
                        e_binop(e_var("v"), BinOp::Sub, e_binop(e_var("half"), BinOp::ShiftLeft, e_int(1))),
                    )],
                    vec![],
                    None,
                ),
            ],
            vec![],
            None,
        ),
    ]
}

/// Turns the IEEE-754 bit pattern in `$v` into `$value` (4- or 8-byte).
fn decode_float() -> Vec<Stmt> {
    let pow2 = |exponent: Expr| e_call("pow", vec![e_float(2.0), exponent]);
    let build = |shift: i64, exp_mask: i64, frac_mask: i64, implicit: i64, bias: i64, sign_shift: i64| {
        vec![
            s_assign(
                "sign",
                e_binop(e_binop(e_var("v"), BinOp::ShiftRight, e_int(sign_shift)), BinOp::BitAnd, e_int(1)),
            ),
            s_assign(
                "ex",
                e_binop(e_binop(e_var("v"), BinOp::ShiftRight, e_int(shift)), BinOp::BitAnd, e_int(exp_mask)),
            ),
            s_assign("fr", e_binop(e_var("v"), BinOp::BitAnd, e_int(frac_mask))),
            s_if(
                vi("ex", BinOp::StrictEq, exp_mask),
                vec![s_assign(
                    "value",
                    e_ternary(vi("fr", BinOp::StrictNotEq, 0), e_const("NAN"), e_const("INF")),
                )],
                vec![],
                Some(vec![s_if(
                    vi("ex", BinOp::StrictEq, 0),
                    vec![s_assign(
                        "value",
                        e_binop(e_cast(CastType::Float, e_var("fr")), BinOp::Mul, pow2(e_int(1 - bias))),
                    )],
                    vec![],
                    Some(vec![s_assign(
                        "value",
                        e_binop(
                            e_binop(e_cast(CastType::Float, e_var("fr")), BinOp::Add, e_float(implicit as f64)),
                            BinOp::Mul,
                            pow2(e_binop(e_var("ex"), BinOp::Sub, e_int(bias))),
                        ),
                    )]),
                )]),
            ),
            s_if(
                vi("sign", BinOp::StrictEq, 1),
                vec![s_assign("value", e_neg(e_var("value")))],
                vec![],
                None,
            ),
        ]
    };
    vec![s_if(
        vi("size", BinOp::StrictEq, 4),
        // float: 1 + 8 + 23 bits, bias 127 (the mantissa scale folds the 23 bits in: 150).
        build(23, 255, 8_388_607, 8_388_608, 150, 31),
        vec![],
        // double: 1 + 11 + 52 bits, bias 1023 (1075 with the 52 mantissa bits).
        Some(build(52, 2047, 4_503_599_627_370_495, 4_503_599_627_370_496, 1075, 63)),
    )]
}

/// The value of one `a`/`A`/`Z`/`h`/`H` field.
fn read_string_value() -> Vec<Stmt> {
    vec![
        s_assign("raw", e_call("substr", vec![e_var("data"), e_var("pos"), e_var("size")])),
        s_else_if(
            vec![
                (vi("kind", BinOp::StrictEq, 1), vec![s_assign("value", e_var("raw"))]),
                (
                    vi("kind", BinOp::StrictEq, 2),
                    vec![s_assign("value", e_call("rtrim", vec![e_var("raw"), e_str(" \t\r\n\0")]))],
                ),
                (
                    vi("kind", BinOp::StrictEq, 3),
                    vec![
                        s_assign("nul", e_call("strpos", vec![e_var("raw"), e_str("\0")])),
                        s_assign(
                            "value",
                            e_ternary(
                                e_binop(e_var("nul"), BinOp::StrictEq, e_bool(false)),
                                e_var("raw"),
                                e_call("substr", vec![e_var("raw"), e_int(0), e_var("nul")]),
                            ),
                        ),
                    ],
                ),
            ],
            Some(vec![
                s_assign("hex", e_call("bin2hex", vec![e_var("raw")])),
                s_if(
                    vi("kind", BinOp::StrictEq, 5),
                    vec![
                        s_assign("swapped", e_str("")),
                        s_for(
                            Some(s_assign("b", e_int(0))),
                            Some(e_binop(e_var("b"), BinOp::Lt, e_call("strlen", vec![e_var("hex")]))),
                            Some(s_assign("b", e_binop(e_var("b"), BinOp::Add, e_int(2)))),
                            vec![s_assign(
                                "swapped",
                                e_concat(
                                    e_var("swapped"),
                                    e_concat(
                                        e_index(e_var("hex"), e_binop(e_var("b"), BinOp::Add, e_int(1))),
                                        e_index(e_var("hex"), e_var("b")),
                                    ),
                                ),
                            )],
                        ),
                        s_assign("hex", e_var("swapped")),
                    ],
                    vec![],
                    None,
                ),
                s_assign("value", e_call("substr", vec![e_var("hex"), e_int(0), e_var("nibbles")])),
            ]),
        ),
    ]
}

/// The repeat loop shared by every value-producing code.
fn repeat_loop() -> Stmt {
    let key = e_ternary(
        e_binop(
            e_binop(e_var("arg"), BinOp::StrictNotEq, e_int(1)),
            BinOp::Or,
            e_binop(e_var("name"), BinOp::StrictEq, e_str("")),
        ),
        e_concat(e_var("name"), e_cast(CastType::String, e_binop(e_var("k"), BinOp::Add, e_int(1)))),
        e_var("name"),
    );
    s_while(
        vv("k", BinOp::NotEq, "reps"),
        vec![
            s_if(
                e_binop(e_binop(e_var("pos"), BinOp::Add, e_var("size")), BinOp::LtEq, e_var("dlen")),
                vec![
                    // `x` only skips a byte; every other code stores one field.
                    s_if(
                        vi("kind", BinOp::StrictNotEq, 8),
                        vec![
                            s_if(
                                vi("kind", BinOp::LtEq, 5),
                                read_string_value(),
                                vec![],
                                Some({
                                    let mut body = read_integer();
                                    body.push(s_if(
                                        vi("kind", BinOp::StrictEq, 7),
                                        decode_float(),
                                        vec![],
                                        Some(vec![s_assign("value", e_var("v"))]),
                                    ));
                                    body
                                }),
                            ),
                            s_assign("key", key),
                            s_array_assign("result", e_var("key"), e_var("value")),
                        ],
                        vec![],
                        None,
                    ),
                    add_assign("pos", e_var("size")),
                ],
                vec![],
                Some(vec![s_if(
                    vi("reps", BinOp::Lt, 0),
                    vec![s_break(1)],
                    vec![],
                    Some(vec![
                        warn(type_message(e_concat_all(vec![
                            e_str("not enough input values, need "),
                            e_var("size"),
                            e_str(" values but only "),
                            e_binop(e_var("dlen"), BinOp::Sub, e_var("pos")),
                            e_str(" were provided"),
                        ]))),
                        s_return(e_bool(false)),
                    ]),
                )]),
            ),
            s_expr(e_post_inc("k")),
        ],
    )
}

/// `function __elephc_unpack(string $format, string $data, int $offset = 0): array|false`.
fn unpack_function() -> Stmt {
    let mut component = vec![s_assign("code", e_index(e_var("format"), e_var("i"))), s_expr(e_post_inc("i"))];
    component.extend(parse_count());
    component.extend(parse_name());
    component.push(s_assign("nibbles", e_int(0)));
    component.push(classification());
    component.push(position_codes());
    component.push(s_assign("reps", e_ternary(vi("kind", BinOp::LtEq, 5), e_int(1), e_var("arg"))));
    component.push(s_assign("k", e_int(0)));
    component.push(repeat_loop());
    let body = vec![
        s_assign("dlen", e_call("strlen", vec![e_var("data")])),
        s_if(
            e_binop(vi("offset", BinOp::Lt, 0), BinOp::Or, vv("offset", BinOp::Gt, "dlen")),
            vec![s_throw(e_new_fq(
                "ValueError",
                vec![e_str("unpack(): Argument #3 ($offset) must be contained in argument #2 ($data)")],
            ))],
            vec![],
            None,
        ),
        s_assign("data", e_call("substr", vec![e_var("data"), e_var("offset")])),
        s_assign("dlen", e_call("strlen", vec![e_var("data")])),
        s_assign("pos", e_int(0)),
        s_assign("i", e_int(0)),
        s_assign("flen", e_call("strlen", vec![e_var("format")])),
        s_typed_assign(t_mixed(), "value", e_null()),
        s_assign("result", e_array(vec![])),
        s_while(vv("i", BinOp::Lt, "flen"), component),
        s_return(e_var("result")),
    ];
    function(UNPACK_HELPER)
        .param("format", TypeExpr::Str)
        .param("data", TypeExpr::Str)
        .param_default("offset", TypeExpr::Int, e_int(0))
        .returns(t_union(vec![t_array(), TypeExpr::False]))
        .body(body)
        .build()
}

/// The synthetic declarations a program routing `unpack()` here needs.
pub fn unpack_declarations() -> Program {
    internal_declarations(|| vec![unpack_function()])
}
