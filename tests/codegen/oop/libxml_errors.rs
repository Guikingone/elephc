//! Purpose:
//! Errors of the XML parser as `libxml_get_errors()` and `libxml_get_last_error()` report them.
//!
//! Called from:
//! - `cargo test --test codegen_tests_oop libxml_errors`.
//!
//! Key details:
//! - Symfony's `lint:xliff` and `XmlUtils` read level, code, line and column from this list.
//! - Expected texts come from php 8.5.
//! - Needs the managed libxml2 package.

use crate::support::*;

/// `loadXML()`, `load()` and SimpleXML list every error with its position and print nothing.
#[test]
fn internal_errors_list_level_code_position_message_and_file() {
    if skip_without_xml_native("internal_errors_list_level_code_position_message_and_file") { return; }
    let out = compile_and_run_capture(
        r#"<?php
function show(string $title): void {
    echo $title, "\n";
    foreach (libxml_get_errors() as $e) echo json_encode([$e->level, $e->code, $e->column, $e->message, basename($e->file), $e->line]), "\n";
    $last = libxml_get_last_error(); echo $last ? $last->code : 'none', "\n"; libxml_clear_errors();
}
$bad = "<r>\n <a>x</b>\n &nope;\n</r>";
var_dump(libxml_use_internal_errors(true));
$d = new DOMDocument();
var_dump($d->loadXML($bad)); show('dom');
var_dump($d->loadXML($bad, LIBXML_NOERROR | LIBXML_NOWARNING)); show('silent');
var_dump($d->loadXML("<?xml version='1.1'?><r/>")); show('notice');
var_dump($d->loadXML('<ok/>')); show('valid');
var_dump(simplexml_load_string($bad)); show('string');
try { new SimpleXMLElement($bad); } catch (Exception $e) { echo $e->getMessage(), "\n"; }
show('constructor');
file_put_contents('bad.xml', $bad);
var_dump($d->load('bad.xml')); show('file');
var_dump($d->load('./no/../missing.xml'));
echo str_replace(getcwd(), '', libxml_get_last_error()->message), json_encode([libxml_get_last_error()->level, libxml_get_last_error()->column, libxml_get_last_error()->line]), "\n";
unlink('bad.xml');
"#,
    );
    assert!(out.success, "{}", out.stderr);
    let errors = |file: &str| {
        format!("[3,76,10,\"Opening and ending tag mismatch: a line 2 and b\\n\",\"{file}\",2]\n[3,26,8,\"Entity 'nope' not defined\\n\",\"{file}\",3]\n26\n")
    };
    let bad = errors("");
    assert_eq!(
        out.stdout,
        format!(
            "bool(false)\nbool(false)\ndom\n{bad}bool(false)\nsilent\n{bad}bool(true)\nnotice\n[1,97,20,\"Unsupported version '1.1'\\n\",\"\",1]\n97\nbool(true)\nvalid\nnone\nbool(false)\nstring\n{bad}String could not be parsed as XML\nconstructor\n{bad}bool(false)\nfile\n{}bool(false)\nfailed to load external entity \"/missing.xml\"\n\n[1,0,0]\n",
            errors("bad.xml")
        )
    );
    assert_eq!(out.stderr, "");
}

/// With internal errors off the warnings are printed, and the last error stays readable.
#[test]
fn printed_errors_keep_the_last_error_and_name_the_file() {
    if skip_without_xml_native("printed_errors_keep_the_last_error_and_name_the_file") { return; }
    let out = compile_and_run_capture(
        r#"<?php
$d = new DOMDocument();
file_put_contents('cut.xml', "<r>\n<a>");
var_dump($d->load('cut.xml'), libxml_get_last_error()->code, count(libxml_get_errors()));
file_put_contents('cut.xml', '');
var_dump($d->load('cut.xml'), $d->load('missing.xml'));
unlink('cut.xml');
"#,
    );
    assert!(out.success, "{}", out.stderr);
    assert_eq!(out.stdout, "bool(false)\nint(77)\nint(0)\nbool(false)\nbool(false)\n");
    for text in [
        "Warning: DOMDocument::load(): Premature end of data in tag a line 2 in ",
        "cut.xml, line: 2",
        "Warning: DOMDocument::load(): Document is empty in ",
        "cut.xml, line: 1",
        "Warning: DOMDocument::load(): I/O warning : failed to load external entity \"/",
        "/missing.xml\"",
    ] {
        assert!(out.stderr.contains(text), "missing {text:?} in {}", out.stderr);
    }
}
