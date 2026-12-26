//! Purpose:
//! Builds the zlib prelude as AST: the `extern "elephc_zlib"` block, the two context
//! classes, the option helpers and the six public functions.
//!
//! Called from:
//! - `crate::zlib_prelude::zlib_declarations`.
//!
//! Key details:
//! - Option checks run in php-src's order (`ext/zlib/zlib.c`), because the first invalid
//!   option decides the error.
//! - A context object owns its bridge handle and frees it in its destructor.
//! - Bridge results are lengths; negative ones are the codes of `crates/elephc-zlib`.

use crate::parser::ast::{BinOp, CType, CastType, Expr, Program, Stmt, TypeExpr};
use crate::synthetic_class::*;

const FLUSH_MODES: &str = "must be one of ZLIB_NO_FLUSH, ZLIB_PARTIAL_FLUSH, ZLIB_SYNC_FLUSH, ZLIB_FULL_FLUSH, ZLIB_BLOCK, or ZLIB_FINISH";
const ENCODINGS: [i64; 3] = [-15, 31, 15];
/// `ZLIB_SYNC_FLUSH`, the default flush mode.
const SYNC_FLUSH: i64 = 2;
/// The bridge's code for a stream that needs a dictionary it was not given.
const DICTIONARY_MISSING: i64 = -2;
/// The bridge's code for a dictionary that does not match the stream.
const DICTIONARY_MISMATCH: i64 = -3;

/// Builds the whole surface.
pub(super) fn zlib_declarations() -> Program {
    internal_declarations(|| {
        let mut declarations = externs();
        declarations.extend([
            context_class("InflateContext", "inflate_init"),
            context_class("DeflateContext", "deflate_init"),
            dictionary_function(),
            option_function(),
            window_bits_function(),
            inflate_init(),
            deflate_init(),
            inflate_add(),
            deflate_add(),
            getter("inflate_get_status", "elephc_zlib_status"),
            getter("inflate_get_read_len", "elephc_zlib_total_in"),
        ]);
        declarations
    })
}

/// Declares the bridge's C functions.
fn externs() -> Vec<Stmt> {
    let bridge = |name: &str| extern_fn(name, "elephc_zlib");
    vec![
        bridge("elephc_zlib_inflate_init")
            .param("bits", CType::Int)
            .param("dictionary", CType::Str)
            .param("dictionary_len", CType::Int)
            .returns(CType::Int)
            .build(),
        bridge("elephc_zlib_deflate_init")
            .param("level", CType::Int)
            .param("bits", CType::Int)
            .param("memory", CType::Int)
            .param("strategy", CType::Int)
            .param("dictionary", CType::Str)
            .param("dictionary_len", CType::Int)
            .returns(CType::Int)
            .build(),
        bridge("elephc_zlib_add")
            .param("handle", CType::Int)
            .param("data", CType::Str)
            .param("data_len", CType::Int)
            .param("flush", CType::Int)
            .returns(CType::Int)
            .build(),
        bridge("elephc_zlib_output").param("handle", CType::Int).returns(CType::Ptr).build(),
        bridge("elephc_zlib_status").param("handle", CType::Int).returns(CType::Int).build(),
        bridge("elephc_zlib_total_in").param("handle", CType::Int).returns(CType::Int).build(),
        bridge("elephc_zlib_error").param("handle", CType::Int).returns(CType::Str).build(),
        bridge("elephc_zlib_free").param("handle", CType::Int).returns(CType::Void).build(),
    ]
}

/// `if ($condition) { ... }`.
fn when(condition: Expr, body: Vec<Stmt>) -> Stmt {
    s_if(condition, body, vec![], None)
}

/// `throw new $class($message);`
fn throw(class: &str, message: Expr) -> Stmt {
    s_throw(e_new_fq(class, vec![message]))
}

/// Raises a PHP warning.
fn warn(message: Expr) -> Stmt {
    s_expr(e_call("__elephc_builtin_warning", vec![message]))
}

/// `$name` is none of `allowed`.
fn is_none_of(name: &str, allowed: &[i64]) -> Expr {
    allowed
        .iter()
        .map(|value| e_binop(e_var(name), BinOp::StrictNotEq, e_int(*value)))
        .reduce(|left, right| e_binop(left, BinOp::And, right))
        .expect("at least one allowed value")
}

/// `$name < $low || $name > $high`.
fn is_outside(name: &str, low: i64, high: i64) -> Expr {
    e_binop(
        e_binop(e_var(name), BinOp::Lt, e_int(low)),
        BinOp::Or,
        e_binop(e_var(name), BinOp::Gt, e_int(high)),
    )
}

/// The final context class `name`, which only `factory` can create.
///
/// The catalog marks it uncloneable and not serializable; `$handle` is the object's only
/// link to its zlib stream.
fn context_class(name: &str, factory: &str) -> Stmt {
    class(name)
        .final_()
        .private_prop("handle", TypeExpr::Int, Some(e_int(0)))
        .private_static_prop("__elephc_pending_handle", TypeExpr::Int, Some(e_int(0)))
        .method(method("__construct").body(vec![
            when(
                e_not(e_self_static_prop("__elephc_pending_handle")),
                vec![throw(
                    "Error",
                    e_str(&format!("Cannot directly construct {name}, use {factory}() instead")),
                )],
            ),
            s_prop_assign(e_this(), "handle", e_self_static_prop("__elephc_pending_handle")),
            s_self_static_prop_assign("__elephc_pending_handle", e_int(0)),
        ]))
        .method(
            method("__elephc_from_handle")
                .static_()
                .param("handle", TypeExpr::Int)
                .returns(t_class(name))
                .body(vec![
                    s_self_static_prop_assign("__elephc_pending_handle", e_var("handle")),
                    s_return(e_new_self(vec![])),
                ]),
        )
        .method(
            method("__elephc_handle")
                .returns(TypeExpr::Int)
                .returning(e_this_prop("handle")),
        )
        .method(
            method("__destruct")
                .body(vec![s_expr(e_call("elephc_zlib_free", vec![e_this_prop("handle")]))]),
        )
        .method(method("__debugInfo").returns(t_array()).returning(e_array(vec![])))
        .method(method("__clone").private().body(vec![]))
        .build()
}

/// `__elephc_zlib_dictionary()`: the `dictionary` option as bytes, null when there is none.
/// A list becomes its strings, each followed by a NUL byte.
fn dictionary_function() -> Stmt {
    let argument = |message: &str| {
        e_concat(e_var("function"), e_str(&format!("(): Argument #2 ($options) {message}")))
    };
    let given = e_ternary(
        e_binop(e_var("value"), BinOp::StrictEq, e_bool(true)),
        e_str("true"),
        e_ternary(
            e_binop(e_var("value"), BinOp::StrictEq, e_bool(false)),
            e_str("false"),
            e_call("get_debug_type", vec![e_var("value")]),
        ),
    );
    function("__elephc_zlib_dictionary")
        .param("function", TypeExpr::Str)
        .param("options", t_array())
        .returns(t_nullable(TypeExpr::Str))
        .body(vec![
            when(
                e_not(e_call("array_key_exists", vec![e_str("dictionary"), e_var("options")])),
                vec![s_return(e_null())],
            ),
            s_assign("value", e_index(e_var("options"), e_str("dictionary"))),
            when(
                e_call("is_string", vec![e_var("value")]),
                vec![s_return(e_cast(CastType::String, e_var("value")))],
            ),
            when(
                e_not(e_call("is_array", vec![e_var("value")])),
                vec![throw(
                    "TypeError",
                    e_concat_all(vec![
                        argument("must be of type zero-terminated string or array, "),
                        given,
                        e_str(" given"),
                    ]),
                )],
            ),
            when(
                e_binop(e_call("count", vec![e_var("value")]), BinOp::StrictEq, e_int(0)),
                vec![s_return(e_null())],
            ),
            s_assign("bytes", e_str("")),
            s_foreach(
                e_var("value"),
                None,
                "item",
                vec![
                    s_assign("word", e_cast(CastType::String, e_var("item"))),
                    when(
                        e_binop(e_var("word"), BinOp::StrictEq, e_str("")),
                        vec![throw("ValueError", argument("must not contain empty strings"))],
                    ),
                    when(
                        e_call("str_contains", vec![e_var("word"), e_str("\0")]),
                        vec![throw(
                            "ValueError",
                            argument("must not contain strings with null bytes"),
                        )],
                    ),
                    s_assign(
                        "bytes",
                        e_concat_all(vec![e_var("bytes"), e_var("word"), e_str("\0")]),
                    ),
                ],
            ),
            s_return(e_var("bytes")),
        ])
        .build()
}

/// `__elephc_zlib_option()`: an integer option, or its default when the key is absent.
fn option_function() -> Stmt {
    function("__elephc_zlib_option")
        .param("options", t_array())
        .param("name", TypeExpr::Str)
        .param("default", TypeExpr::Int)
        .returns(TypeExpr::Int)
        .body(vec![
            when(
                e_call("array_key_exists", vec![e_var("name"), e_var("options")]),
                vec![s_return(e_cast(CastType::Int, e_index(e_var("options"), e_var("name"))))],
            ),
            s_return(e_var("default")),
        ])
        .build()
}

/// `__elephc_zlib_bits()`: zlib's window argument for an encoding and a window size.
fn window_bits_function() -> Stmt {
    let missing = || e_binop(e_int(15), BinOp::Sub, e_var("window"));
    function("__elephc_zlib_bits")
        .param("encoding", TypeExpr::Int)
        .param("window", TypeExpr::Int)
        .returns(TypeExpr::Int)
        .body(vec![s_return(e_ternary(
            e_binop(e_var("encoding"), BinOp::Lt, e_int(0)),
            e_binop(e_var("encoding"), BinOp::Add, missing()),
            e_binop(e_var("encoding"), BinOp::Sub, missing()),
        ))])
        .build()
}

/// `$name = (int) ($settings[$name] ?? $default)`, with php's rule that null counts as 0.
fn read_option(name: &str, default: i64) -> Stmt {
    s_assign(
        name,
        e_call("__elephc_zlib_option", vec![e_var("settings"), e_str(name), e_int(default)]),
    )
}

/// The start of both `init` functions: an options object is read as its properties.
fn read_settings() -> Stmt {
    s_assign("settings", e_cast(CastType::Array, e_var("options")))
}

/// The end of both `init` functions: the dictionary, the bridge call and the object.
fn open(function_name: &str, class_name: &str, kind: &str, leading: Vec<Expr>) -> Vec<Stmt> {
    let mut arguments = leading;
    arguments.push(e_null_coalesce(e_var("dictionary"), e_str("")));
    arguments.push(e_ternary(
        e_binop(e_var("dictionary"), BinOp::StrictEq, e_null()),
        e_int(-1),
        e_call("strlen", vec![e_null_coalesce(e_var("dictionary"), e_str(""))]),
    ));
    vec![
        s_assign(
            "dictionary",
            e_call("__elephc_zlib_dictionary", vec![e_str(function_name), e_var("settings")]),
        ),
        s_assign("raw", e_call(&format!("elephc_zlib_{kind}_init"), arguments)),
        when(
            e_binop(e_var("raw"), BinOp::StrictEq, e_int(0)),
            vec![
                warn(e_str(&format!("{function_name}(): Failed allocating zlib.{kind} context"))),
                s_return(e_bool(false)),
            ],
        ),
        s_return(e_static_call(class_name, "__elephc_from_handle", vec![e_var("raw")])),
    ]
}

/// The window argument of both bridge `init` calls.
fn bits() -> Expr {
    e_call("__elephc_zlib_bits", vec![e_var("encoding"), e_var("window")])
}

/// The shared signature of both `init` functions.
fn init_function(name: &str, class_name: &str, body: Vec<Stmt>) -> Stmt {
    function(name)
        .param("encoding", TypeExpr::Int)
        .param_default("options", t_union(vec![t_array(), t_class("object")]), e_array(vec![]))
        .returns(t_union(vec![t_class(class_name), TypeExpr::False]))
        .body(body)
        .build()
}

/// `inflate_init()`.
fn inflate_init() -> Stmt {
    let mut body = vec![
        read_settings(),
        read_option("window", 15),
        when(
            is_outside("window", 8, 15),
            vec![throw(
                "ValueError",
                e_concat_all(vec![
                    e_str("zlib window size (logarithm) ("),
                    e_var("window"),
                    e_str(") must be within 8..15"),
                ]),
            )],
        ),
        when(
            is_none_of("encoding", &ENCODINGS),
            vec![throw(
                "ValueError",
                e_str("Encoding mode must be ZLIB_ENCODING_RAW, ZLIB_ENCODING_GZIP or ZLIB_ENCODING_DEFLATE"),
            )],
        ),
    ];
    body.extend(open("inflate_init", "InflateContext", "inflate", vec![bits()]));
    init_function("inflate_init", "InflateContext", body)
}

/// `deflate_init()`.
fn deflate_init() -> Stmt {
    let refuse = |message: &str| vec![throw("ValueError", e_str(&format!("deflate_init(): {message}")))];
    let mut body = vec![
        read_settings(),
        read_option("level", -1),
        when(is_outside("level", -1, 9), refuse("\"level\" option must be between -1 and 9")),
        read_option("memory", 8),
        when(is_outside("memory", 1, 9), refuse("\"memory\" option must be between 1 and 9")),
        read_option("window", 15),
        when(is_outside("window", 8, 15), refuse("\"window\" option must be between 8 and 15")),
        read_option("strategy", 0),
        when(
            is_outside("strategy", 0, 4),
            refuse("\"strategy\" option must be one of ZLIB_FILTERED, ZLIB_HUFFMAN_ONLY, ZLIB_RLE, ZLIB_FIXED, or ZLIB_DEFAULT_STRATEGY"),
        ),
        when(
            is_none_of("encoding", &ENCODINGS),
            refuse("Argument #1 ($encoding) must be one of ZLIB_ENCODING_RAW, ZLIB_ENCODING_GZIP, or ZLIB_ENCODING_DEFLATE"),
        ),
    ];
    body.extend(open(
        "deflate_init",
        "DeflateContext",
        "deflate",
        vec![e_var("level"), bits(), e_var("memory"), e_var("strategy")],
    ));
    init_function("deflate_init", "DeflateContext", body)
}

/// Builds an `add` function; `failure` handles a negative `$length`.
fn add_function(name: &str, class_name: &str, mut failure: Vec<Stmt>) -> Stmt {
    failure.push(s_return(e_bool(false)));
    function(name)
        .param("context", t_class(class_name))
        .param("data", TypeExpr::Str)
        .param_default("flush_mode", TypeExpr::Int, e_int(SYNC_FLUSH))
        .returns(t_union(vec![TypeExpr::Str, TypeExpr::False]))
        .body(vec![
            when(
                is_outside("flush_mode", 0, 5),
                vec![throw(
                    "ValueError",
                    e_str(&format!("{name}(): Argument #3 ($flush_mode) {FLUSH_MODES}")),
                )],
            ),
            s_assign("raw", e_method_call(e_var("context"), "__elephc_handle", vec![])),
            s_assign(
                "length",
                e_call(
                    "elephc_zlib_add",
                    vec![
                        e_var("raw"),
                        e_var("data"),
                        e_call("strlen", vec![e_var("data")]),
                        e_var("flush_mode"),
                    ],
                ),
            ),
            when(e_binop(e_var("length"), BinOp::Lt, e_int(0)), failure),
            when(
                e_binop(e_var("length"), BinOp::StrictEq, e_int(0)),
                vec![s_return(e_str(""))],
            ),
            s_return(e_call(
                "__elephc_ptr_read_string",
                vec![e_call("elephc_zlib_output", vec![e_var("raw")]), e_var("length")],
            )),
        ])
        .build()
}

/// `inflate_add()`.
fn inflate_add() -> Stmt {
    let on_code = |code: i64, message: &str| {
        when(
            e_binop(e_var("length"), BinOp::StrictEq, e_int(code)),
            vec![warn(e_str(&format!("inflate_add(): {message}"))), s_return(e_bool(false))],
        )
    };
    add_function(
        "inflate_add",
        "InflateContext",
        vec![
            on_code(DICTIONARY_MISMATCH, "Dictionary does not match expected dictionary (incorrect adler32 hash)"),
            on_code(DICTIONARY_MISSING, "Inflating this data requires a preset dictionary, please specify it in the options array of inflate_init()"),
            warn(e_concat(e_str("inflate_add(): "), e_call("elephc_zlib_error", vec![e_var("raw")]))),
        ],
    )
}

/// `deflate_add()`.
fn deflate_add() -> Stmt {
    add_function(
        "deflate_add",
        "DeflateContext",
        vec![warn(e_concat_all(vec![
            e_str("deflate_add(): zlib error ("),
            e_call("elephc_zlib_error", vec![e_var("raw")]),
            e_str(")"),
        ]))],
    )
}

/// An `inflate_get_*()` function answering one bridge counter.
fn getter(name: &str, export: &str) -> Stmt {
    function(name)
        .param("context", t_class("InflateContext"))
        .returns(TypeExpr::Int)
        .body(vec![s_return(e_call(
            export,
            vec![e_method_call(e_var("context"), "__elephc_handle", vec![])],
        ))])
        .build()
}
