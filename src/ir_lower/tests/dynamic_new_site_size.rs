//! Purpose:
//! Size guard for `new $class(...)` in programs with many classes.
//!
//! Called from:
//! - `cargo test --lib ir_lower::tests::dynamic_new_site_size`.
//!
//! Key details:
//! - A site must cost the same however many Throwable or by-reference constructors the program
//!   declares: CacheItem::pack of a Symfony app once lowered to 478829 instructions because each
//!   of its two sites held one arm per such class.

/// Instructions of the function holding the sites, in a program of `count` classes.
fn site_instructions(count: usize) -> usize {
    let mut source = String::from(
        "<?php function pack_it(string $c, array $meta, object $o): mixed { \
         $a = new $c($o->value, $meta + ['k' => 1]); return new $c($a, $meta); } \
         $h = new stdClass; $h->value = 1; echo pack_it($argc > 1 ? 'C1' : 'E3', [], $h) !== null;\n",
    );
    for i in 1..=count {
        match i % 3 {
            0 => source.push_str(&format!(
                "class E{i} extends RuntimeException {{ public function __construct(mixed $v = null, mixed $m = null, $z = null, $y = null) {{ parent::__construct('e'); }} }}\n"
            )),
            1 => source.push_str(&format!(
                "class C{i} {{ public function __construct(mixed $v = null, mixed $m = null, $z = null, $y = null) {{}} }}\n"
            )),
            _ => source.push_str(&format!(
                "class R{i} {{ public function __construct(mixed &$v = null, mixed $m = null, $z = null, $y = null) {{}} }}\n"
            )),
        }
    }
    let module = super::lower_source(&source);
    module
        .functions
        .iter()
        .find(|function| function.name == "pack_it")
        .expect("pack_it is lowered")
        .instructions
        .len()
}

/// The site's instruction count does not grow with the number of classes.
#[test]
fn dynamic_new_site_size_is_independent_of_the_class_count() {
    let small = site_instructions(330);
    let large = site_instructions(660);
    assert_eq!(small, large, "a `new $class` site grew with the class count");
    assert!(small < 400, "{small} instructions for two sites");
}
