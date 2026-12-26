//! Purpose:
//! End-to-end tests of the incremental zlib functions and their context classes.
//!
//! Called from:
//! - `cargo test --test codegen_tests_ext zlib_contexts`.
//!
//! Key details:
//! - Every expected text is the output of php 8.5 for the same program; compressed bytes
//!   are only compared through a round trip, because they depend on the zlib version.

use crate::support::*;

/// Data split anywhere is decompressed for each encoding, binary bytes and large outputs
/// included, and the status and byte count follow the stream.
#[test]
fn contexts_convert_data_piece_by_piece() {
    let out = compile_and_run(
        r#"<?php
$data = '';
for ($i = 0; $i < 9000; $i++) { $data .= chr($i % 256) . "\0" . $i; }
foreach ([ZLIB_ENCODING_RAW, ZLIB_ENCODING_GZIP, ZLIB_ENCODING_DEFLATE] as $encoding) {
    $deflate = deflate_init($encoding, ['level' => 9]);
    $packed = '';
    foreach (str_split($data, 5000) as $part) { $packed .= deflate_add($deflate, $part, ZLIB_NO_FLUSH); }
    $packed .= deflate_add($deflate, '', ZLIB_FINISH);
    $inflate = inflate_init($encoding);
    $unpacked = '';
    foreach (str_split($packed, 777) as $part) { $unpacked .= inflate_add($inflate, $part); }
    var_dump($unpacked === $data, strlen($packed) < strlen($data));
    var_dump(inflate_get_status($inflate) === ZLIB_STREAM_END, inflate_get_read_len($inflate) === strlen($packed));
}
var_dump(gzinflate($packed = deflate_add(deflate_init(ZLIB_ENCODING_RAW), 'one shot', ZLIB_FINISH)));
$c = inflate_init(ZLIB_ENCODING_RAW, new ArrayObject());
var_dump(inflate_add($c, $packed), inflate_add($c, $packed), inflate_add($c, ''));
"#,
    );
    assert_eq!(
        out,
        format!(
            "{}string(8) \"one shot\"\nstring(8) \"one shot\"\nstring(8) \"one shot\"\nstring(0) \"\"\n",
            "bool(true)\n".repeat(12)
        )
    );
}

/// Preset dictionaries, given as a string or a list, and their two failures.
#[test]
fn contexts_use_preset_dictionaries() {
    let out = compile_and_run_capture(
        r#"<?php
$words = ['quick', 'brown', 'fox'];
$packed = deflate_add(deflate_init(ZLIB_ENCODING_DEFLATE, ['dictionary' => $words]), 'quick brown fox', ZLIB_FINISH);
var_dump(inflate_add(inflate_init(ZLIB_ENCODING_DEFLATE, ['dictionary' => $words]), $packed));
var_dump(inflate_add(inflate_init(ZLIB_ENCODING_DEFLATE, ['dictionary' => "quick\0brown\0fox\0"]), $packed));
var_dump(inflate_add(inflate_init(ZLIB_ENCODING_DEFLATE, ['dictionary' => 'other']), $packed));
var_dump(inflate_add(inflate_init(ZLIB_ENCODING_DEFLATE), $packed));
$raw = deflate_add(deflate_init(ZLIB_ENCODING_RAW, ['dictionary' => $words]), 'quick fox', ZLIB_FINISH);
var_dump(inflate_add(inflate_init(ZLIB_ENCODING_RAW, ['dictionary' => $words]), $raw));
"#,
    );
    assert_eq!(
        out.stdout,
        "string(15) \"quick brown fox\"\nstring(15) \"quick brown fox\"\nbool(false)\nbool(false)\nstring(9) \"quick fox\"\n"
    );
    for warning in [
        "Warning: inflate_add(): Dictionary does not match expected dictionary (incorrect adler32 hash)",
        "Warning: inflate_add(): Inflating this data requires a preset dictionary, please specify it in the options array of inflate_init()",
    ] {
        assert_eq!(out.stderr.matches(warning).count(), 1, "{}", out.stderr);
    }
}

/// Every refused argument, in php's order and words, and a damaged stream.
#[test]
fn contexts_refuse_invalid_arguments() {
    let out = compile_and_run(
        r#"<?php
var_dump(inflate_init(31));
function attempt(callable $f): void {
    try { var_dump($f()); } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
}
attempt(fn() => inflate_init(42));
attempt(fn() => inflate_init(42, ['window' => 7]));
attempt(fn() => deflate_init(42));
attempt(fn() => deflate_init(15, ['level' => 42]));
attempt(fn() => deflate_init(15, ['memory' => 0]));
attempt(fn() => deflate_init(15, ['window' => 16]));
attempt(fn() => deflate_init(15, ['strategy' => 9]));
attempt(fn() => inflate_init(15, ['dictionary' => 5]));
attempt(fn() => inflate_init(15, ['dictionary' => ['a', '']]));
attempt(fn() => deflate_init(15, ['dictionary' => ["a\0b"]]));
attempt(fn() => inflate_add(inflate_init(15), 'x', 6));
attempt(fn() => deflate_add(deflate_init(15), 'x', -1));
attempt(fn() => new InflateContext());
attempt(fn() => new DeflateContext());
attempt(fn() => clone inflate_init(15));
attempt(fn() => serialize(deflate_init(15)));
var_dump(@inflate_add($c = inflate_init(15), 'garbage'), inflate_get_status($c) === ZLIB_DATA_ERROR);
"#,
    );
    assert_eq!(
        out,
        "object(InflateContext)#1 (0) {
}
ValueError: Encoding mode must be ZLIB_ENCODING_RAW, ZLIB_ENCODING_GZIP or ZLIB_ENCODING_DEFLATE
ValueError: zlib window size (logarithm) (7) must be within 8..15
ValueError: deflate_init(): Argument #1 ($encoding) must be one of ZLIB_ENCODING_RAW, ZLIB_ENCODING_GZIP, or ZLIB_ENCODING_DEFLATE
ValueError: deflate_init(): \"level\" option must be between -1 and 9
ValueError: deflate_init(): \"memory\" option must be between 1 and 9
ValueError: deflate_init(): \"window\" option must be between 8 and 15
ValueError: deflate_init(): \"strategy\" option must be one of ZLIB_FILTERED, ZLIB_HUFFMAN_ONLY, ZLIB_RLE, ZLIB_FIXED, or ZLIB_DEFAULT_STRATEGY
TypeError: inflate_init(): Argument #2 ($options) must be of type zero-terminated string or array, int given
ValueError: inflate_init(): Argument #2 ($options) must not contain empty strings
ValueError: deflate_init(): Argument #2 ($options) must not contain strings with null bytes
ValueError: inflate_add(): Argument #3 ($flush_mode) must be one of ZLIB_NO_FLUSH, ZLIB_PARTIAL_FLUSH, ZLIB_SYNC_FLUSH, ZLIB_FULL_FLUSH, ZLIB_BLOCK, or ZLIB_FINISH
ValueError: deflate_add(): Argument #3 ($flush_mode) must be one of ZLIB_NO_FLUSH, ZLIB_PARTIAL_FLUSH, ZLIB_SYNC_FLUSH, ZLIB_FULL_FLUSH, ZLIB_BLOCK, or ZLIB_FINISH
Error: Cannot directly construct InflateContext, use inflate_init() instead
Error: Cannot directly construct DeflateContext, use deflate_init() instead
Error: Trying to clone an uncloneable object of class InflateContext
Exception: Serialization of 'DeflateContext' is not allowed
bool(false)
bool(true)
"
    );
}

/// The way Symfony's HTTP client reads a gzip response: a namespaced class keeps the context
/// in an array, probes it, and adds chunks to it. The heap is clean afterwards.
#[test]
fn context_kept_in_an_array_by_a_namespaced_class() {
    let source = r#"<?php
namespace App;
final class Response {
    public ?array $state = [];
    public function add(string $chunk): string|false {
        $this->state['inflate'] ??= \extension_loaded('zlib') ? inflate_init(\ZLIB_ENCODING_GZIP) : null;
        if (false === $chunk = @inflate_add($this->state['inflate'], $chunk)) { return false; }
        if (\ZLIB_STREAM_END === inflate_get_status($this->state['inflate'])) { $this->state = null; }
        return $chunk;
    }
}
$packed = deflate_add(deflate_init(\ZLIB_ENCODING_GZIP), str_repeat('body ', 400), \ZLIB_FINISH);
for ($i = 0; $i < 3; $i++) {
    $response = new Response();
    $body = '';
    foreach (str_split($packed, 9) as $chunk) { $body .= $response->add($chunk); }
    echo strlen($body), ' ', md5($body), ' ', var_export($response->state, true), "\n";
}
var_dump((new Response())->add('not gzip data'));
"#;
    let out = compile_and_run_with_heap_debug(source);
    assert!(out.success, "{}", out.stderr);
    let line = "2000 ae2014a745abe220c677eeb26df1b36f NULL\n";
    assert_eq!(out.stdout, format!("{}bool(false)\n", line.repeat(3)));
    assert!(!out.stderr.contains("bad refcount"), "{}", out.stderr);
}
