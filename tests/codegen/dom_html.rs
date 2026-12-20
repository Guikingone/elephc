//! Purpose:
//! Integration tests for the Termwind-facing DOM HTML subset: `loadHTML`,
//! `getElementsByTagName('body')`, child walks, attributes, node types, and
//! sibling pointers.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Fixtures compile PHP to a native binary and assert stdout. They cover the
//!   `HtmlRenderer::parse` tree walk for a simple styled `div`, not tables or
//!   code renderers.

use crate::support::*;

#[path = "dom_html_review.rs"]
mod review;

#[path = "dom_html_current_review.rs"]
mod current_review;

/// Verifies Termwind's `LIBXML_*` flag integers match php-src / libxml2.
#[test]
fn test_libxml_termwind_flag_values() {
    let out = compile_and_run(
        "<?php echo LIBXML_NOXMLDECL, ',', LIBXML_HTML_NODEFDTD, ',', LIBXML_NOERROR, ',', LIBXML_NOBLANKS, ',', LIBXML_COMPACT;",
    );
    assert_eq!(out, "2,4,32,256,65536");
}

/// Verifies weak scalar coercion still applies to the built prelude's constructor.
#[test]
fn test_dom_document_constructor_coerces_scalar_arguments() {
    let out = compile_and_run(
        "<?php $doc = new DOMDocument(1, 9000000000); echo $doc->nodeName;",
    );
    assert_eq!(out, "#document");
}

/// Verifies `loadHTML` wraps a fragment in html/body and `item(0)` returns body.
#[test]
fn test_load_html_body_item() {
    let out = compile_and_run(
        r#"<?php
$dom = new DOMDocument();
$dom->loadHTML('<div class="text-green-500">Hi</div>', LIBXML_NOERROR | LIBXML_COMPACT | LIBXML_HTML_NODEFDTD | LIBXML_NOBLANKS | LIBXML_NOXMLDECL);
$body = $dom->getElementsByTagName('body')->item(0);
echo $body->nodeName;
"#,
    );
    assert_eq!(out, "body");
}

/// Verifies the Termwind-style walk: body child is a `div` with class and text.
#[test]
fn test_termwind_div_class_walk() {
    let out = compile_and_run(
        r#"<?php
$dom = new DOMDocument();
$html = ' <div class="text-green-500">Hi</div>';
$dom->loadHTML($html, LIBXML_NOERROR | LIBXML_COMPACT | LIBXML_HTML_NODEFDTD | LIBXML_NOBLANKS | LIBXML_NOXMLDECL);
$body = $dom->getElementsByTagName('body')->item(0);
$div = $body->childNodes->item(0);
echo $div instanceof DOMElement ? 'E' : 'x';
echo ':';
echo $div->nodeName;
echo ':';
echo $div->getAttribute('class');
echo ':';
$text = $div->childNodes->item(0);
echo $text instanceof DOMText ? 'T' : 'x';
echo ':';
echo $text->nodeValue;
"#,
    );
    assert_eq!(out, "E:div:text-green-500:T:Hi");
}

/// Verifies `foreach` over `childNodes` matches Termwind's `Node::getChildNodes`.
#[test]
fn test_child_nodes_foreach() {
    let out = compile_and_run(
        r#"<?php
$dom = new DOMDocument();
$dom->loadHTML('<div><span>A</span><b>B</b></div>', LIBXML_NOERROR | LIBXML_NOBLANKS);
$body = $dom->getElementsByTagName('body')->item(0);
$div = $body->childNodes->item(0);
foreach ($div->childNodes as $child) {
    echo $child->nodeName, ':', $child->nodeValue, ';';
}
"#,
    );
    assert_eq!(out, "span:A;b:B;");
}

/// Verifies `previousSibling` / `nextSibling` and comment node identity.
#[test]
fn test_siblings_and_comment() {
    let out = compile_and_run(
        r#"<?php
$dom = new DOMDocument();
$dom->loadHTML('<div>A<!--c-->B</div>', LIBXML_NOERROR | LIBXML_NOBLANKS);
$div = $dom->getElementsByTagName('div')->item(0);
$first = $div->childNodes->item(0);
$comment = $first->nextSibling;
$last = $comment->nextSibling;
echo $first->nodeValue;
echo $comment instanceof DOMComment ? 'C' : 'x';
echo $comment->nodeValue;
echo $last->nodeValue;
echo $last->previousSibling === $comment ? 'P' : 'x';
echo $first->previousSibling === null ? 'N' : 'x';
"#,
    );
    assert_eq!(out, "ACcBPN");
}

/// Verifies HTML whitespace remains visible even when `LIBXML_NOBLANKS` is requested.
#[test]
fn test_noblanks_preserves_html_whitespace_text() {
    let out = compile_and_run(
        r#"<?php
$dom = new DOMDocument();
$dom->loadHTML("<div>\n  <span>x</span>\n</div>", LIBXML_NOERROR | LIBXML_NOBLANKS);
$div = $dom->getElementsByTagName('div')->item(0);
echo $div->childNodes->length;
echo ':';
echo $div->childNodes->item(0)->nodeName;
"#,
    );
    assert_eq!(out, "3:#text");
}

/// Verifies `saveXML` on a child and `ownerDocument` identity for Termwind `getHtml`.
#[test]
fn test_save_xml_and_owner_document() {
    let out = compile_and_run(
        r#"<?php
$dom = new DOMDocument();
$dom->loadHTML('<div class="text-green-500">Hi</div>', LIBXML_NOERROR | LIBXML_NOBLANKS | LIBXML_NOXMLDECL);
$div = $dom->getElementsByTagName('div')->item(0);
echo $div->ownerDocument instanceof DOMDocument ? 'D' : 'x';
echo ':';
echo $div->ownerDocument->saveXML($div);
"#,
    );
    assert_eq!(out, "D:<div class=\"text-green-500\">Hi</div>");
}

/// Verifies several attributes on one element stay addressable by name.
#[test]
fn test_multiple_attributes() {
    let out = compile_and_run(
        r#"<?php
$dom = new DOMDocument();
$dom->loadHTML('<div class="text-green-500" id="hero" hidden>Hi</div>', LIBXML_NOERROR | LIBXML_NOBLANKS);
$div = $dom->getElementsByTagName('div')->item(0);
echo $div->getAttribute('class'), '|', $div->getAttribute('id'), '|', $div->getAttribute('hidden'), '|', $div->getAttribute('missing');
"#,
    );
    assert_eq!(out, "text-green-500|hero||");
}

/// Verifies namespaced unqualified `LIBXML_*` and `\DOMDocument` as Termwind spells them.
#[test]
fn test_namespaced_termwind_call_shape() {
    let out = compile_and_run(
        r#"<?php
namespace Termwind;
$dom = new \DOMDocument();
$dom->loadHTML('<span class="font-bold">Ok</span>', LIBXML_NOERROR | LIBXML_NOBLANKS);
$body = $dom->getElementsByTagName('body')->item(0);
$el = $body->childNodes->item(0);
echo $el->nodeName, ':', $el->getAttribute('class'), ':', $el->nodeValue;
"#,
    );
    assert_eq!(out, "span:font-bold:Ok");
}

/// `extension_loaded('dom')` is true exactly when the program carries a DOM surface (Symfony's
/// `XmlUtils` refuses to load a file otherwise), and `$list[$i]` reads a `DOMNodeList` item like
/// php 8.5's dimension handler: null for an out-of-range or non-numeric offset, an `Error` on write.
#[test]
fn test_dom_extension_loaded_and_nodelist_dimension_reads() {
    let out = compile_and_run(
        r#"<?php
$d = new DOMDocument();
$d->loadXML('<a><b>1</b><b>2</b></a>');
$l = $d->getElementsByTagName('b');
var_dump(extension_loaded('dom'), extension_loaded('DOM'), $l instanceof ArrayAccess);
echo $l[0]->nodeValue, $l[1]->nodeValue, "\n";
var_dump(isset($l[0]), isset($l[5]), $l[5] ?? 'dflt', $l['x']);
try { $l[0] = 1; } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
try { unset($l[0]); } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
"#,
    );
    assert_eq!(
        out,
        "bool(true)\nbool(true)\nbool(false)\n12\nbool(true)\nbool(false)\nstring(4) \"dflt\"\nNULL\nError: Cannot use object of type DOMNodeList as array\nError: Cannot use object of type DOMNodeList as array\n"
    );
}

/// A `DOMNodeList` held in an untyped array element and an untyped property is read by offset
/// through the runtime class-id dimension tables, and stays not-ArrayAccess.
#[test]
fn test_dom_nodelist_dimension_reads_on_mixed_receivers() {
    let out = compile_and_run(
        r#"<?php
class Holder { public $list; }
$d = new DOMDocument();
$d->loadXML('<r><a>1</a><a>2</a></r>');
$bag = ['l' => $d->getElementsByTagName('a')];
$h = new Holder();
$h->list = $d->getElementsByTagName('a');
echo $bag['l'][1]->nodeValue, $h->list[0]->nodeValue, "\n";
var_dump(isset($bag['l'][1]), isset($h->list[5]), $bag['l'][7], $bag['l'] instanceof ArrayAccess);
try { $bag['l'][0] = 1; } catch (Error $e) { echo $e->getMessage(), "\n"; }
"#,
    );
    assert_eq!(
        out,
        "21\nbool(true)\nbool(false)\nNULL\nbool(false)\nCannot use object of type DOMNodeList as array\n"
    );
}
