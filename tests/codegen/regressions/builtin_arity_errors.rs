//! Purpose:
//! Run tests for builtin calls with a wrong argument count: php compiles the program and throws a
//! catchable `ArgumentCountError` when the call runs, so the compiler must do the same.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - Expected output is what `php -n` prints for the same program; the cases are the builtins the
//!   `error_tests` used to pin compile-time arity refusals for.

use super::*;

/// Every builtin called with one argument too few (or, when all are optional, one too many).
#[test]
fn test_builtin_arity_errors_are_thrown_when_the_call_runs() {
    let out = compile_and_run(
        r####"<?php
try { abs(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { acos(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { addcslashes(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { addslashes(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_any(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_chunk(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_column(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_combine(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_count_values(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_fill(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_fill_keys(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_filter(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_find(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_first(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_flip(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_is_list(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_key_exists(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_key_first(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_keys(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_last(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_map(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_pad(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_product(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_rand(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_reduce(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_reverse(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_search(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_slice(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_sum(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_unique(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { array_values(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { asin(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { atan(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { atan2(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { base64_decode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { base64_encode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { base_convert(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { basename(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { bcadd(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { bcceil(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { bcfloor(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { bcpowmod(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { bcround(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { bcscale(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { bcsqrt(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { bin2hex(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { bindec(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { boolval(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { call_user_func(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { call_user_func_array(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ceil(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { chdir(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { checkdate(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { chop(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { chr(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { chunk_split(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { class_implements(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { class_uses(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { clearstatcache(1, 1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { constant(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { copy(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { cos(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { cosh(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { count(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { count_chars(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { crc32(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ctype_alnum(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ctype_alpha(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ctype_cntrl(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ctype_digit(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ctype_graph(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ctype_lower(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ctype_print(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ctype_punct(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ctype_space(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ctype_upper(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ctype_xdigit(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { date(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { date_default_timezone_get(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { date_default_timezone_set(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { debug_backtrace(1, 1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { debug_print_backtrace(1, 1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { decbin(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { dechex(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { decoct(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { defined(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { deg2rad(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { dirname(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { disk_free_space(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { disk_total_space(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { enum_exists(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { error_reporting(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { exp(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { explode(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fclose(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fdatasync(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fdiv(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { feof(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fflush(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fgetc(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fgetcsv(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fgets(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { file(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { file_exists(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { file_get_contents(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { file_put_contents(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fileatime(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { filectime(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { filegroup(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fileinode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { filemtime(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fileowner(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fileperms(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { filesize(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { filetype(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { floatval(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { floor(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fmod(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fnmatch(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fopen(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fpassthru(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fprintf(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fputcsv(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fread(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fseek(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fstat(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fsync(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ftell(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ftruncate(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { function_exists(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { fwrite(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gc_collect_cycles(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gc_disable(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gc_enable(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gc_enabled(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gc_mem_caches(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gc_status(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_called_class(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_class(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_class_methods(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_class_vars(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_declared_classes(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_declared_interfaces(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_declared_traits(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_defined_constants(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_defined_functions(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_defined_vars(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_error_handler(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_exception_handler(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_extension_funcs(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_included_files(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_loaded_extensions(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_mangled_object_vars(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_parent_class(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_required_files(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_resource_id(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_resource_type(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { get_resources(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { getcwd(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { getdate(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { getenv(1, 1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gethostbyaddr(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gethostbyname(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gethostname(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { getmypid(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { getprotobyname(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { getprotobynumber(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { getservbyname(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { getservbyport(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gettype(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { glob(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gmdate(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gzcompress(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gzdeflate(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gzinflate(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { gzuncompress(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { hash(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { hash_algos(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { hash_equals(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { hash_file(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { hash_hmac(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { header(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { hex2bin(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { hexdec(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { hrtime(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { html_entity_decode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { htmlentities(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { htmlspecialchars(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { http_response_code(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { hypot(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { iconv(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { iconv_get_encoding(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { iconv_mime_decode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { iconv_mime_decode_headers(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { iconv_mime_encode(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { iconv_set_encoding(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { iconv_strlen(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { iconv_strpos(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { iconv_strrpos(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { iconv_substr(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { implode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { in_array(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { inet_ntop(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { inet_pton(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { intdiv(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { interface_exists(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { intval(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ip2long(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_a(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_array(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_bool(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_countable(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_dir(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_double(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_executable(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_file(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_finite(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_float(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_infinite(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_int(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_integer(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_iterable(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_link(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_long(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_nan(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_null(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_numeric(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_object(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_readable(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_resource(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_scalar(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_string(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_subclass_of(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_writable(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { is_writeable(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { join(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { json_decode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { json_encode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { json_last_error(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { json_last_error_msg(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { json_validate(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { lcfirst(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { lchgrp(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { lchown(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { link(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { linkinfo(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { localtime(1, 1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { log(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { log10(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { long2ip(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { lstat(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ltrim(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_check_encoding(1, 1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_chr(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_convert_case(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_convert_encoding(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_convert_kana(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_decode_mimeheader(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_decode_numericentity(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_detect_encoding(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_detect_order(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_encode_mimeheader(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_encode_numericentity(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_encoding_aliases(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_ereg_match(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_ereg_replace_callback(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_get_info(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_http_input(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_http_output(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_internal_encoding(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_language(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_lcfirst(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_list_encodings(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_ltrim(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_ord(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_output_handler(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_preferred_mime_name(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_regex_encoding(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_regex_set_options(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_rtrim(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_scrub(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_send_mail(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_split(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_str_pad(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_str_split(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_strcut(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_strimwidth(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_stripos(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_stristr(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_strlen(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_strpos(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_strrchr(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_strrichr(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_strripos(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_strrpos(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_strstr(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_strtolower(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_strtoupper(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_strwidth(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_substitute_character(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_substr(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_substr_count(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_trim(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mb_ucfirst(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { md5(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { memory_get_peak_usage(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { memory_get_usage(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { memory_reset_peak_usage(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { method_exists(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { microtime(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { mkdir(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { number_format(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_clean(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_end_clean(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_end_flush(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_flush(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_get_clean(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_get_contents(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_get_flush(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_get_length(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_get_level(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_get_status(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_implicit_flush(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_list_handlers(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ob_start(1, 1, 1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { octdec(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { opendir(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { openssl_cipher_iv_length(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { openssl_decrypt(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { openssl_get_cipher_methods(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ord(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { parse_url(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { pcntl_alarm(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { pcntl_fork(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { pcntl_getpriority(1, 1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { pcntl_setpriority(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { pcntl_setqos_class(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { php_uname(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { pi(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { popen(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { posix_errno(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { posix_get_last_error(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { posix_geteuid(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { posix_getpgrp(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { posix_isatty(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { posix_kill(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { posix_setpgid(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { posix_setsid(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { posix_strerror(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { pow(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { preg_last_error(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { preg_last_error_msg(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { preg_quote(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { preg_split(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { print_r(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { printf(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { property_exists(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { putenv(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { quoted_printable_encode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { quotemeta(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { rad2deg(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { random_int(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { range(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { rawurldecode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { rawurlencode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { readfile(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { readline(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { readlink(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { realpath(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { realpath_cache_get(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { realpath_cache_size(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { rename(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { restore_error_handler(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { restore_exception_handler(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { rewind(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { rmdir(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { round(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { rtrim(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { scandir(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { serialize(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { set_error_handler(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { set_exception_handler(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { sha1(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { shell_exec(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { sin(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { sinh(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { sleep(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { spl_autoload(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { spl_autoload_call(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { spl_autoload_functions(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { spl_autoload_register(1, 1, 1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { spl_autoload_unregister(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { spl_classes(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { sprintf(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { sqrt(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stat(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { str_contains(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { str_ends_with(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { str_pad(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { str_repeat(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { str_split(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { str_starts_with(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { str_word_count(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strcasecmp(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strcmp(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strcspn(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_bucket_append(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_bucket_make_writeable(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_bucket_new(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_bucket_prepend(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_context_create(1, 1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_context_get_default(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_context_get_options(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_context_get_params(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_context_set_default(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_context_set_option(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_context_set_params(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_copy_to_stream(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_filter_append(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_filter_prepend(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_filter_register(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_filter_remove(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_get_contents(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_get_filters(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_get_line(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_get_meta_data(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_get_transports(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_get_wrappers(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_is_local(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_isatty(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_resolve_include_path(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_set_blocking(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_set_chunk_size(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_set_read_buffer(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_set_timeout(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_set_write_buffer(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_socket_enable_crypto(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_socket_get_name(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_socket_pair(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_socket_sendto(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_socket_shutdown(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_wrapper_register(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_wrapper_restore(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stream_wrapper_unregister(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strip_tags(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stripos(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { stripslashes(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strlen(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strncasecmp(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strncmp(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strpos(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strrev(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strripos(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strrpos(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strspn(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strstr(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strtolower(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strtotime(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strtoupper(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { strval(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { substr(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { substr_compare(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { substr_count(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { substr_replace(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { symlink(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { sys_get_temp_dir(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { tan(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { tanh(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { tempnam(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { time(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { tmpfile(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { trait_exists(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { trigger_error(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { trim(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ucfirst(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { ucwords(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { umask(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { unlink(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { unserialize(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { urldecode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { urlencode(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { usleep(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { var_dump(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { vfprintf(1, 1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { vprintf(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { vsprintf(1); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
try { wordwrap(); echo "no error\n"; } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
"####,
    );
    assert_eq!(
        out,
        r####"abs() expects exactly 1 argument, 0 given
acos() expects exactly 1 argument, 0 given
addcslashes() expects exactly 2 arguments, 1 given
addslashes() expects exactly 1 argument, 0 given
array_any() expects exactly 2 arguments, 1 given
array_chunk() expects at least 2 arguments, 1 given
array_column() expects at least 2 arguments, 1 given
array_combine() expects exactly 2 arguments, 1 given
array_count_values() expects exactly 1 argument, 0 given
array_fill() expects exactly 3 arguments, 2 given
array_fill_keys() expects exactly 2 arguments, 1 given
array_filter() expects at least 1 argument, 0 given
array_find() expects exactly 2 arguments, 1 given
array_first() expects exactly 1 argument, 0 given
array_flip() expects exactly 1 argument, 0 given
array_is_list() expects exactly 1 argument, 0 given
array_key_exists() expects exactly 2 arguments, 1 given
array_key_first() expects exactly 1 argument, 0 given
array_keys() expects at least 1 argument, 0 given
array_last() expects exactly 1 argument, 0 given
array_map() expects at least 2 arguments, 1 given
array_pad() expects exactly 3 arguments, 2 given
array_product() expects exactly 1 argument, 0 given
array_rand() expects at least 1 argument, 0 given
array_reduce() expects at least 2 arguments, 1 given
array_reverse() expects at least 1 argument, 0 given
array_search() expects at least 2 arguments, 1 given
array_slice() expects at least 2 arguments, 1 given
array_sum() expects exactly 1 argument, 0 given
array_unique() expects at least 1 argument, 0 given
array_values() expects exactly 1 argument, 0 given
asin() expects exactly 1 argument, 0 given
atan() expects exactly 1 argument, 0 given
atan2() expects exactly 2 arguments, 1 given
base64_decode() expects at least 1 argument, 0 given
base64_encode() expects exactly 1 argument, 0 given
base_convert() expects exactly 3 arguments, 2 given
basename() expects at least 1 argument, 0 given
bcadd() expects at least 2 arguments, 1 given
bcceil() expects exactly 1 argument, 0 given
bcfloor() expects exactly 1 argument, 0 given
bcpowmod() expects at least 3 arguments, 2 given
bcround() expects at least 1 argument, 0 given
bcscale() expects at most 1 argument, 2 given
bcsqrt() expects at least 1 argument, 0 given
bin2hex() expects exactly 1 argument, 0 given
bindec() expects exactly 1 argument, 0 given
boolval() expects exactly 1 argument, 0 given
call_user_func() expects at least 1 argument, 0 given
call_user_func_array() expects exactly 2 arguments, 1 given
ceil() expects exactly 1 argument, 0 given
chdir() expects exactly 1 argument, 0 given
checkdate() expects exactly 3 arguments, 2 given
chop() expects at least 1 argument, 0 given
chr() expects exactly 1 argument, 0 given
chunk_split() expects at least 1 argument, 0 given
class_implements() expects at least 1 argument, 0 given
class_uses() expects at least 1 argument, 0 given
clearstatcache() expects at most 2 arguments, 3 given
constant() expects exactly 1 argument, 0 given
copy() expects at least 2 arguments, 1 given
cos() expects exactly 1 argument, 0 given
cosh() expects exactly 1 argument, 0 given
count() expects at least 1 argument, 0 given
count_chars() expects at least 1 argument, 0 given
crc32() expects exactly 1 argument, 0 given
ctype_alnum() expects exactly 1 argument, 0 given
ctype_alpha() expects exactly 1 argument, 0 given
ctype_cntrl() expects exactly 1 argument, 0 given
ctype_digit() expects exactly 1 argument, 0 given
ctype_graph() expects exactly 1 argument, 0 given
ctype_lower() expects exactly 1 argument, 0 given
ctype_print() expects exactly 1 argument, 0 given
ctype_punct() expects exactly 1 argument, 0 given
ctype_space() expects exactly 1 argument, 0 given
ctype_upper() expects exactly 1 argument, 0 given
ctype_xdigit() expects exactly 1 argument, 0 given
date() expects at least 1 argument, 0 given
date_default_timezone_get() expects exactly 0 arguments, 1 given
date_default_timezone_set() expects exactly 1 argument, 0 given
debug_backtrace() expects at most 2 arguments, 3 given
debug_print_backtrace() expects at most 2 arguments, 3 given
decbin() expects exactly 1 argument, 0 given
dechex() expects exactly 1 argument, 0 given
decoct() expects exactly 1 argument, 0 given
defined() expects exactly 1 argument, 0 given
deg2rad() expects exactly 1 argument, 0 given
dirname() expects at least 1 argument, 0 given
disk_free_space() expects exactly 1 argument, 0 given
disk_total_space() expects exactly 1 argument, 0 given
enum_exists() expects at least 1 argument, 0 given
error_reporting() expects at most 1 argument, 2 given
exp() expects exactly 1 argument, 0 given
explode() expects at least 2 arguments, 1 given
fclose() expects exactly 1 argument, 0 given
fdatasync() expects exactly 1 argument, 0 given
fdiv() expects exactly 2 arguments, 1 given
feof() expects exactly 1 argument, 0 given
fflush() expects exactly 1 argument, 0 given
fgetc() expects exactly 1 argument, 0 given
fgetcsv() expects at least 1 argument, 0 given
fgets() expects at least 1 argument, 0 given
file() expects at least 1 argument, 0 given
file_exists() expects exactly 1 argument, 0 given
file_get_contents() expects at least 1 argument, 0 given
file_put_contents() expects at least 2 arguments, 1 given
fileatime() expects exactly 1 argument, 0 given
filectime() expects exactly 1 argument, 0 given
filegroup() expects exactly 1 argument, 0 given
fileinode() expects exactly 1 argument, 0 given
filemtime() expects exactly 1 argument, 0 given
fileowner() expects exactly 1 argument, 0 given
fileperms() expects exactly 1 argument, 0 given
filesize() expects exactly 1 argument, 0 given
filetype() expects exactly 1 argument, 0 given
floatval() expects exactly 1 argument, 0 given
floor() expects exactly 1 argument, 0 given
fmod() expects exactly 2 arguments, 1 given
fnmatch() expects at least 2 arguments, 1 given
fopen() expects at least 2 arguments, 1 given
fpassthru() expects exactly 1 argument, 0 given
fprintf() expects at least 2 arguments, 1 given
fputcsv() expects at least 2 arguments, 1 given
fread() expects exactly 2 arguments, 1 given
fseek() expects at least 2 arguments, 1 given
fstat() expects exactly 1 argument, 0 given
fsync() expects exactly 1 argument, 0 given
ftell() expects exactly 1 argument, 0 given
ftruncate() expects exactly 2 arguments, 1 given
function_exists() expects exactly 1 argument, 0 given
fwrite() expects at least 2 arguments, 1 given
gc_collect_cycles() expects exactly 0 arguments, 1 given
gc_disable() expects exactly 0 arguments, 1 given
gc_enable() expects exactly 0 arguments, 1 given
gc_enabled() expects exactly 0 arguments, 1 given
gc_mem_caches() expects exactly 0 arguments, 1 given
gc_status() expects exactly 0 arguments, 1 given
get_called_class() expects exactly 0 arguments, 1 given
get_class() expects at most 1 argument, 2 given
get_class_methods() expects exactly 1 argument, 0 given
get_class_vars() expects exactly 1 argument, 0 given
get_declared_classes() expects exactly 0 arguments, 1 given
get_declared_interfaces() expects exactly 0 arguments, 1 given
get_declared_traits() expects exactly 0 arguments, 1 given
get_defined_constants() expects at most 1 argument, 2 given
get_defined_functions() expects at most 1 argument, 2 given
get_defined_vars() expects exactly 0 arguments, 1 given
get_error_handler() expects exactly 0 arguments, 1 given
get_exception_handler() expects exactly 0 arguments, 1 given
get_extension_funcs() expects exactly 1 argument, 0 given
get_included_files() expects exactly 0 arguments, 1 given
get_loaded_extensions() expects at most 1 argument, 2 given
get_mangled_object_vars() expects exactly 1 argument, 0 given
get_parent_class() expects at most 1 argument, 2 given
get_required_files() expects exactly 0 arguments, 1 given
get_resource_id() expects exactly 1 argument, 0 given
get_resource_type() expects exactly 1 argument, 0 given
get_resources() expects at most 1 argument, 2 given
getcwd() expects exactly 0 arguments, 1 given
getdate() expects at most 1 argument, 2 given
getenv() expects at most 2 arguments, 3 given
gethostbyaddr() expects exactly 1 argument, 0 given
gethostbyname() expects exactly 1 argument, 0 given
gethostname() expects exactly 0 arguments, 1 given
getmypid() expects exactly 0 arguments, 1 given
getprotobyname() expects exactly 1 argument, 0 given
getprotobynumber() expects exactly 1 argument, 0 given
getservbyname() expects exactly 2 arguments, 1 given
getservbyport() expects exactly 2 arguments, 1 given
gettype() expects exactly 1 argument, 0 given
glob() expects at least 1 argument, 0 given
gmdate() expects at least 1 argument, 0 given
gzcompress() expects at least 1 argument, 0 given
gzdeflate() expects at least 1 argument, 0 given
gzinflate() expects at least 1 argument, 0 given
gzuncompress() expects at least 1 argument, 0 given
hash() expects at least 2 arguments, 1 given
hash_algos() expects exactly 0 arguments, 1 given
hash_equals() expects exactly 2 arguments, 1 given
hash_file() expects at least 2 arguments, 1 given
hash_hmac() expects at least 3 arguments, 2 given
header() expects at least 1 argument, 0 given
hex2bin() expects exactly 1 argument, 0 given
hexdec() expects exactly 1 argument, 0 given
hrtime() expects at most 1 argument, 2 given
html_entity_decode() expects at least 1 argument, 0 given
htmlentities() expects at least 1 argument, 0 given
htmlspecialchars() expects at least 1 argument, 0 given
http_response_code() expects at most 1 argument, 2 given
hypot() expects exactly 2 arguments, 1 given
iconv() expects exactly 3 arguments, 2 given
iconv_get_encoding() expects at most 1 argument, 2 given
iconv_mime_decode() expects at least 1 argument, 0 given
iconv_mime_decode_headers() expects at least 1 argument, 0 given
iconv_mime_encode() expects at least 2 arguments, 1 given
iconv_set_encoding() expects exactly 2 arguments, 1 given
iconv_strlen() expects at least 1 argument, 0 given
iconv_strpos() expects at least 2 arguments, 1 given
iconv_strrpos() expects at least 2 arguments, 1 given
iconv_substr() expects at least 2 arguments, 1 given
implode() expects at least 1 argument, 0 given
in_array() expects at least 2 arguments, 1 given
inet_ntop() expects exactly 1 argument, 0 given
inet_pton() expects exactly 1 argument, 0 given
intdiv() expects exactly 2 arguments, 1 given
interface_exists() expects at least 1 argument, 0 given
intval() expects at least 1 argument, 0 given
ip2long() expects exactly 1 argument, 0 given
is_a() expects at least 2 arguments, 1 given
is_array() expects exactly 1 argument, 0 given
is_bool() expects exactly 1 argument, 0 given
is_countable() expects exactly 1 argument, 0 given
is_dir() expects exactly 1 argument, 0 given
is_double() expects exactly 1 argument, 0 given
is_executable() expects exactly 1 argument, 0 given
is_file() expects exactly 1 argument, 0 given
is_finite() expects exactly 1 argument, 0 given
is_float() expects exactly 1 argument, 0 given
is_infinite() expects exactly 1 argument, 0 given
is_int() expects exactly 1 argument, 0 given
is_integer() expects exactly 1 argument, 0 given
is_iterable() expects exactly 1 argument, 0 given
is_link() expects exactly 1 argument, 0 given
is_long() expects exactly 1 argument, 0 given
is_nan() expects exactly 1 argument, 0 given
is_null() expects exactly 1 argument, 0 given
is_numeric() expects exactly 1 argument, 0 given
is_object() expects exactly 1 argument, 0 given
is_readable() expects exactly 1 argument, 0 given
is_resource() expects exactly 1 argument, 0 given
is_scalar() expects exactly 1 argument, 0 given
is_string() expects exactly 1 argument, 0 given
is_subclass_of() expects at least 2 arguments, 1 given
is_writable() expects exactly 1 argument, 0 given
is_writeable() expects exactly 1 argument, 0 given
join() expects at least 1 argument, 0 given
json_decode() expects at least 1 argument, 0 given
json_encode() expects at least 1 argument, 0 given
json_last_error() expects exactly 0 arguments, 1 given
json_last_error_msg() expects exactly 0 arguments, 1 given
json_validate() expects at least 1 argument, 0 given
lcfirst() expects exactly 1 argument, 0 given
lchgrp() expects exactly 2 arguments, 1 given
lchown() expects exactly 2 arguments, 1 given
link() expects exactly 2 arguments, 1 given
linkinfo() expects exactly 1 argument, 0 given
localtime() expects at most 2 arguments, 3 given
log() expects at least 1 argument, 0 given
log10() expects exactly 1 argument, 0 given
long2ip() expects exactly 1 argument, 0 given
lstat() expects exactly 1 argument, 0 given
ltrim() expects at least 1 argument, 0 given
mb_check_encoding() expects at most 2 arguments, 3 given
mb_chr() expects at least 1 argument, 0 given
mb_convert_case() expects at least 2 arguments, 1 given
mb_convert_encoding() expects at least 2 arguments, 1 given
mb_convert_kana() expects at least 1 argument, 0 given
mb_decode_mimeheader() expects exactly 1 argument, 0 given
mb_decode_numericentity() expects at least 2 arguments, 1 given
mb_detect_encoding() expects at least 1 argument, 0 given
mb_detect_order() expects at most 1 argument, 2 given
mb_encode_mimeheader() expects at least 1 argument, 0 given
mb_encode_numericentity() expects at least 2 arguments, 1 given
mb_encoding_aliases() expects exactly 1 argument, 0 given
mb_ereg_match() expects at least 2 arguments, 1 given
mb_ereg_replace_callback() expects at least 3 arguments, 2 given
mb_get_info() expects at most 1 argument, 2 given
mb_http_input() expects at most 1 argument, 2 given
mb_http_output() expects at most 1 argument, 2 given
mb_internal_encoding() expects at most 1 argument, 2 given
mb_language() expects at most 1 argument, 2 given
mb_lcfirst() expects at least 1 argument, 0 given
mb_list_encodings() expects exactly 0 arguments, 1 given
mb_ltrim() expects at least 1 argument, 0 given
mb_ord() expects at least 1 argument, 0 given
mb_output_handler() expects exactly 2 arguments, 1 given
mb_preferred_mime_name() expects exactly 1 argument, 0 given
mb_regex_encoding() expects at most 1 argument, 2 given
mb_regex_set_options() expects at most 1 argument, 2 given
mb_rtrim() expects at least 1 argument, 0 given
mb_scrub() expects at least 1 argument, 0 given
mb_send_mail() expects at least 3 arguments, 2 given
mb_split() expects at least 2 arguments, 1 given
mb_str_pad() expects at least 2 arguments, 1 given
mb_str_split() expects at least 1 argument, 0 given
mb_strcut() expects at least 2 arguments, 1 given
mb_strimwidth() expects at least 3 arguments, 2 given
mb_stripos() expects at least 2 arguments, 1 given
mb_stristr() expects at least 2 arguments, 1 given
mb_strlen() expects at least 1 argument, 0 given
mb_strpos() expects at least 2 arguments, 1 given
mb_strrchr() expects at least 2 arguments, 1 given
mb_strrichr() expects at least 2 arguments, 1 given
mb_strripos() expects at least 2 arguments, 1 given
mb_strrpos() expects at least 2 arguments, 1 given
mb_strstr() expects at least 2 arguments, 1 given
mb_strtolower() expects at least 1 argument, 0 given
mb_strtoupper() expects at least 1 argument, 0 given
mb_strwidth() expects at least 1 argument, 0 given
mb_substitute_character() expects at most 1 argument, 2 given
mb_substr() expects at least 2 arguments, 1 given
mb_substr_count() expects at least 2 arguments, 1 given
mb_trim() expects at least 1 argument, 0 given
mb_ucfirst() expects at least 1 argument, 0 given
md5() expects at least 1 argument, 0 given
memory_get_peak_usage() expects at most 1 argument, 2 given
memory_get_usage() expects at most 1 argument, 2 given
memory_reset_peak_usage() expects exactly 0 arguments, 1 given
method_exists() expects exactly 2 arguments, 1 given
microtime() expects at most 1 argument, 2 given
mkdir() expects at least 1 argument, 0 given
number_format() expects at least 1 argument, 0 given
ob_clean() expects exactly 0 arguments, 1 given
ob_end_clean() expects exactly 0 arguments, 1 given
ob_end_flush() expects exactly 0 arguments, 1 given
ob_flush() expects exactly 0 arguments, 1 given
ob_get_clean() expects exactly 0 arguments, 1 given
ob_get_contents() expects exactly 0 arguments, 1 given
ob_get_flush() expects exactly 0 arguments, 1 given
ob_get_length() expects exactly 0 arguments, 1 given
ob_get_level() expects exactly 0 arguments, 1 given
ob_get_status() expects at most 1 argument, 2 given
ob_implicit_flush() expects at most 1 argument, 2 given
ob_list_handlers() expects exactly 0 arguments, 1 given
ob_start() expects at most 3 arguments, 4 given
octdec() expects exactly 1 argument, 0 given
opendir() expects at least 1 argument, 0 given
openssl_cipher_iv_length() expects exactly 1 argument, 0 given
openssl_decrypt() expects at least 3 arguments, 2 given
openssl_get_cipher_methods() expects at most 1 argument, 2 given
ord() expects exactly 1 argument, 0 given
parse_url() expects at least 1 argument, 0 given
pcntl_alarm() expects exactly 1 argument, 0 given
pcntl_fork() expects exactly 0 arguments, 1 given
pcntl_getpriority() expects at most 2 arguments, 3 given
pcntl_setpriority() expects at least 1 argument, 0 given
pcntl_setqos_class() expects exactly 1 argument, 2 given
php_uname() expects at most 1 argument, 2 given
pi() expects exactly 0 arguments, 1 given
popen() expects exactly 2 arguments, 1 given
posix_errno() expects exactly 0 arguments, 1 given
posix_get_last_error() expects exactly 0 arguments, 1 given
posix_geteuid() expects exactly 0 arguments, 1 given
posix_getpgrp() expects exactly 0 arguments, 1 given
posix_isatty() expects exactly 1 argument, 0 given
posix_kill() expects exactly 2 arguments, 1 given
posix_setpgid() expects exactly 2 arguments, 1 given
posix_setsid() expects exactly 0 arguments, 1 given
posix_strerror() expects exactly 1 argument, 0 given
pow() expects exactly 2 arguments, 1 given
preg_last_error() expects exactly 0 arguments, 1 given
preg_last_error_msg() expects exactly 0 arguments, 1 given
preg_quote() expects at least 1 argument, 0 given
preg_split() expects at least 2 arguments, 1 given
print_r() expects at least 1 argument, 0 given
printf() expects at least 1 argument, 0 given
property_exists() expects exactly 2 arguments, 1 given
putenv() expects exactly 1 argument, 0 given
quoted_printable_encode() expects exactly 1 argument, 0 given
quotemeta() expects exactly 1 argument, 0 given
rad2deg() expects exactly 1 argument, 0 given
random_int() expects exactly 2 arguments, 1 given
range() expects at least 2 arguments, 1 given
rawurldecode() expects exactly 1 argument, 0 given
rawurlencode() expects exactly 1 argument, 0 given
readfile() expects at least 1 argument, 0 given
readline() expects at most 1 argument, 2 given
readlink() expects exactly 1 argument, 0 given
realpath() expects exactly 1 argument, 0 given
realpath_cache_get() expects exactly 0 arguments, 1 given
realpath_cache_size() expects exactly 0 arguments, 1 given
rename() expects at least 2 arguments, 1 given
restore_error_handler() expects exactly 0 arguments, 1 given
restore_exception_handler() expects exactly 0 arguments, 1 given
rewind() expects exactly 1 argument, 0 given
rmdir() expects at least 1 argument, 0 given
round() expects at least 1 argument, 0 given
rtrim() expects at least 1 argument, 0 given
scandir() expects at least 1 argument, 0 given
serialize() expects exactly 1 argument, 0 given
set_error_handler() expects at least 1 argument, 0 given
set_exception_handler() expects exactly 1 argument, 0 given
sha1() expects at least 1 argument, 0 given
shell_exec() expects exactly 1 argument, 0 given
sin() expects exactly 1 argument, 0 given
sinh() expects exactly 1 argument, 0 given
sleep() expects exactly 1 argument, 0 given
spl_autoload() expects at least 1 argument, 0 given
spl_autoload_call() expects exactly 1 argument, 0 given
spl_autoload_functions() expects exactly 0 arguments, 1 given
spl_autoload_register() expects at most 3 arguments, 4 given
spl_autoload_unregister() expects exactly 1 argument, 0 given
spl_classes() expects exactly 0 arguments, 1 given
sprintf() expects at least 1 argument, 0 given
sqrt() expects exactly 1 argument, 0 given
stat() expects exactly 1 argument, 0 given
str_contains() expects exactly 2 arguments, 1 given
str_ends_with() expects exactly 2 arguments, 1 given
str_pad() expects at least 2 arguments, 1 given
str_repeat() expects exactly 2 arguments, 1 given
str_split() expects at least 1 argument, 0 given
str_starts_with() expects exactly 2 arguments, 1 given
str_word_count() expects at least 1 argument, 0 given
strcasecmp() expects exactly 2 arguments, 1 given
strcmp() expects exactly 2 arguments, 1 given
strcspn() expects at least 2 arguments, 1 given
stream_bucket_append() expects exactly 2 arguments, 1 given
stream_bucket_make_writeable() expects exactly 1 argument, 0 given
stream_bucket_new() expects exactly 2 arguments, 1 given
stream_bucket_prepend() expects exactly 2 arguments, 1 given
stream_context_create() expects at most 2 arguments, 3 given
stream_context_get_default() expects at most 1 argument, 2 given
stream_context_get_options() expects exactly 1 argument, 0 given
stream_context_get_params() expects exactly 1 argument, 0 given
stream_context_set_default() expects exactly 1 argument, 0 given
stream_context_set_option() expects at least 2 arguments, 1 given
stream_context_set_params() expects exactly 2 arguments, 1 given
stream_copy_to_stream() expects at least 2 arguments, 1 given
stream_filter_append() expects at least 2 arguments, 1 given
stream_filter_prepend() expects at least 2 arguments, 1 given
stream_filter_register() expects exactly 2 arguments, 1 given
stream_filter_remove() expects exactly 1 argument, 0 given
stream_get_contents() expects at least 1 argument, 0 given
stream_get_filters() expects exactly 0 arguments, 1 given
stream_get_line() expects at least 2 arguments, 1 given
stream_get_meta_data() expects exactly 1 argument, 0 given
stream_get_transports() expects exactly 0 arguments, 1 given
stream_get_wrappers() expects exactly 0 arguments, 1 given
stream_is_local() expects exactly 1 argument, 0 given
stream_isatty() expects exactly 1 argument, 0 given
stream_resolve_include_path() expects exactly 1 argument, 0 given
stream_set_blocking() expects exactly 2 arguments, 1 given
stream_set_chunk_size() expects exactly 2 arguments, 1 given
stream_set_read_buffer() expects exactly 2 arguments, 1 given
stream_set_timeout() expects at least 2 arguments, 1 given
stream_set_write_buffer() expects exactly 2 arguments, 1 given
stream_socket_enable_crypto() expects at least 2 arguments, 1 given
stream_socket_get_name() expects exactly 2 arguments, 1 given
stream_socket_pair() expects exactly 3 arguments, 2 given
stream_socket_sendto() expects at least 2 arguments, 1 given
stream_socket_shutdown() expects exactly 2 arguments, 1 given
stream_wrapper_register() expects at least 2 arguments, 1 given
stream_wrapper_restore() expects exactly 1 argument, 0 given
stream_wrapper_unregister() expects exactly 1 argument, 0 given
strip_tags() expects at least 1 argument, 0 given
stripos() expects at least 2 arguments, 1 given
stripslashes() expects exactly 1 argument, 0 given
strlen() expects exactly 1 argument, 0 given
strncasecmp() expects exactly 3 arguments, 2 given
strncmp() expects exactly 3 arguments, 2 given
strpos() expects at least 2 arguments, 1 given
strrev() expects exactly 1 argument, 0 given
strripos() expects at least 2 arguments, 1 given
strrpos() expects at least 2 arguments, 1 given
strspn() expects at least 2 arguments, 1 given
strstr() expects at least 2 arguments, 1 given
strtolower() expects exactly 1 argument, 0 given
strtotime() expects at least 1 argument, 0 given
strtoupper() expects exactly 1 argument, 0 given
strval() expects exactly 1 argument, 0 given
substr() expects at least 2 arguments, 1 given
substr_compare() expects at least 3 arguments, 2 given
substr_count() expects at least 2 arguments, 1 given
substr_replace() expects at least 3 arguments, 2 given
symlink() expects exactly 2 arguments, 1 given
sys_get_temp_dir() expects exactly 0 arguments, 1 given
tan() expects exactly 1 argument, 0 given
tanh() expects exactly 1 argument, 0 given
tempnam() expects exactly 2 arguments, 1 given
time() expects exactly 0 arguments, 1 given
tmpfile() expects exactly 0 arguments, 1 given
trait_exists() expects at least 1 argument, 0 given
trigger_error() expects at least 1 argument, 0 given
trim() expects at least 1 argument, 0 given
ucfirst() expects exactly 1 argument, 0 given
ucwords() expects at least 1 argument, 0 given
umask() expects at most 1 argument, 2 given
unlink() expects at least 1 argument, 0 given
unserialize() expects at least 1 argument, 0 given
urldecode() expects exactly 1 argument, 0 given
urlencode() expects exactly 1 argument, 0 given
usleep() expects exactly 1 argument, 0 given
var_dump() expects at least 1 argument, 0 given
vfprintf() expects exactly 3 arguments, 2 given
vprintf() expects exactly 2 arguments, 1 given
vsprintf() expects exactly 2 arguments, 1 given
wordwrap() expects at least 1 argument, 0 given
"####
    );
}
