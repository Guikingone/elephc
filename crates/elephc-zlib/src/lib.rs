//! Purpose:
//! The `elephc_zlib` bridge: the native contexts behind PHP's `InflateContext` and
//! `DeflateContext`, which keep a zlib stream open between calls.
//!
//! Called from:
//! - Compiled PHP programs through the `extern "elephc_zlib"` declarations of the
//!   compiler's zlib prelude (`src/zlib_prelude`).
//!
//! Key details:
//! - The loops follow php-src's `ext/zlib/zlib.c` step for step, buffer growth included:
//!   how much room zlib is given decides when it reports `Z_BUF_ERROR`.
//! - A context owns its last output; the prelude copies it before the next call.
//! - Handles are addresses made by `Box::into_raw`. The PHP object holds the only one and
//!   its destructor frees it; 0 is never a context and every entry point accepts it.
//! - The stream is boxed with its context because zlib keeps a pointer back to it.

mod ffi;

use std::ffi::{c_int, c_uint};
use std::mem::size_of;

use ffi::*;

/// How much `inflate_add()` grows its output at a time.
const INFLATE_CHUNK: usize = 8192;
/// How much `deflate_add()` grows its output at a time.
const DEFLATE_CHUNK: usize = 64;

/// zlib reported an error; `elephc_zlib_status` tells which one.
const FAILED: i64 = -1;
/// The stream asks for a preset dictionary the context does not have.
const DICTIONARY_MISSING: i64 = -2;
/// The context's dictionary is not the one the stream was compressed with.
const DICTIONARY_MISMATCH: i64 = -3;

/// Which way a context converts.
#[derive(Clone, Copy, PartialEq)]
enum Direction {
    Inflate,
    Deflate,
}

/// One open zlib stream.
pub struct Context {
    stream: Stream,
    direction: Direction,
    /// zlib's status after the last call, as `inflate_get_status()` reports it.
    status: c_int,
    /// The dictionary an inflating stream may still ask for.
    dictionary: Option<Vec<u8>>,
    output: Vec<u8>,
}

impl Drop for Context {
    /// Ends the zlib stream; harmless when its initialization failed.
    fn drop(&mut self) {
        unsafe {
            match self.direction {
                Direction::Inflate => inflateEnd(&mut self.stream),
                Direction::Deflate => deflateEnd(&mut self.stream),
            };
        }
    }
}

impl Context {
    /// Returns a boxed context whose stream is not initialized yet.
    fn new(direction: Direction, dictionary: Option<Vec<u8>>) -> Box<Context> {
        Box::new(Context {
            // SAFETY: every field is an integer or a pointer, for which zero is valid, and
            // zlib reads null allocators as its own.
            stream: unsafe { std::mem::zeroed() },
            direction,
            status: Z_OK,
            dictionary,
            output: Vec::new(),
        })
    }

    /// Opens a decompressing context; `bits` is zlib's window argument.
    fn inflating(bits: c_int, dictionary: Option<Vec<u8>>) -> Option<Box<Context>> {
        let mut context = Context::new(Direction::Inflate, dictionary);
        let size = size_of::<Stream>() as c_int;
        if unsafe { inflateInit2_(&mut context.stream, bits, zlibVersion(), size) } != Z_OK {
            return None;
        }
        // Raw data has no header to ask for the dictionary, so it is given at once.
        if bits < 0 && context.dictionary.as_ref().is_some_and(|bytes| !bytes.is_empty()) {
            context.use_dictionary();
        }
        Some(context)
    }

    /// Opens a compressing context.
    fn deflating(
        level: c_int,
        bits: c_int,
        memory: c_int,
        strategy: c_int,
        dictionary: Option<Vec<u8>>,
    ) -> Option<Box<Context>> {
        let mut context = Context::new(Direction::Deflate, None);
        let size = size_of::<Stream>() as c_int;
        let stream = &mut context.stream;
        let opened = unsafe {
            deflateInit2_(stream, level, Z_DEFLATED, bits, memory, strategy, zlibVersion(), size)
        };
        if opened != Z_OK {
            return None;
        }
        if let Some(bytes) = dictionary {
            unsafe { deflateSetDictionary(stream, bytes.as_ptr(), bytes.len() as c_uint) };
        }
        Some(context)
    }

    /// Hands the pending dictionary to an inflating stream; true when zlib accepts it.
    fn use_dictionary(&mut self) -> bool {
        self.dictionary.take().is_some_and(|bytes| unsafe {
            inflateSetDictionary(&mut self.stream, bytes.as_ptr(), bytes.len() as c_uint) == Z_OK
        })
    }

    /// Points the stream at `input` and at an output buffer of `room` bytes.
    fn begin(&mut self, input: &[u8], room: usize) {
        self.output = vec![0; room];
        self.stream.next_in = input.as_ptr();
        self.stream.avail_in = input.len() as c_uint;
        self.stream.next_out = self.output.as_mut_ptr();
        self.stream.avail_out = room as c_uint;
    }

    /// Adds `more` bytes after a full output buffer.
    fn grow(&mut self, more: usize) {
        let used = self.output.len();
        self.output.resize(used + more, 0);
        self.stream.next_out = self.output[used..].as_mut_ptr();
        self.stream.avail_out = more as c_uint;
    }

    /// Ends a call: drops the unused output and the borrowed input, returns the length.
    fn finish(&mut self) -> i64 {
        self.output.truncate(self.output.len() - self.stream.avail_out as usize);
        self.stream.next_in = std::ptr::null();
        self.stream.avail_in = 0;
        self.output.len() as i64
    }

    /// Ends a failed call with `code` and no output.
    fn fail(&mut self, code: i64) -> i64 {
        self.finish();
        self.output = Vec::new();
        code
    }

    /// `inflate_add()`: decompresses `input`, returns the output length or an error code.
    fn inflate_add(&mut self, input: &[u8], flush: c_int) -> i64 {
        // A finished stream is reset only now, so its byte count stays readable until here.
        if self.status == Z_STREAM_END {
            self.status = Z_OK;
            unsafe { inflateReset(&mut self.stream) };
        }
        if input.is_empty() && flush != Z_FINISH {
            self.output = Vec::new();
            return 0;
        }
        self.begin(input, input.len().max(INFLATE_CHUNK));
        loop {
            self.status = unsafe { inflate(&mut self.stream, flush) };
            let full = self.stream.avail_out == 0;
            match self.status {
                Z_OK if full => self.grow(INFLATE_CHUNK),
                Z_BUF_ERROR if full && flush == Z_FINISH => self.grow(INFLATE_CHUNK),
                Z_OK | Z_BUF_ERROR | Z_STREAM_END => return self.finish(),
                Z_NEED_DICT if self.dictionary.is_none() => return self.fail(DICTIONARY_MISSING),
                Z_NEED_DICT => {
                    if !self.use_dictionary() {
                        return self.fail(DICTIONARY_MISMATCH);
                    }
                }
                _ => return self.fail(FAILED),
            }
        }
    }

    /// `deflate_add()`: compresses `input`, returns the output length or an error code.
    fn deflate_add(&mut self, input: &[u8], flush: c_int) -> i64 {
        if input.is_empty() && flush != Z_FINISH {
            self.output = Vec::new();
            return 0;
        }
        // PHP_ZLIB_BUFFER_SIZE_GUESS
        let guess = (input.len() as f64 * 1.015) as usize + 10 + 8 + 4 + 1;
        self.begin(input, guess.max(DEFLATE_CHUNK));
        loop {
            self.status = unsafe { deflate(&mut self.stream, flush) };
            if self.status != Z_OK || self.stream.avail_out != 0 {
                break;
            }
            self.grow(DEFLATE_CHUNK);
        }
        match self.status {
            Z_OK => self.finish(),
            Z_STREAM_END => {
                let length = self.finish();
                unsafe { deflateReset(&mut self.stream) };
                length
            }
            _ => self.fail(FAILED),
        }
    }
}

/// Copies a PHP string argument; a negative length means "none".
///
/// # Safety
///
/// `pointer` must be valid for `len` bytes when `len` is positive.
unsafe fn optional_bytes(pointer: *const u8, len: i64) -> Option<Vec<u8>> {
    match len {
        i64::MIN..=-1 => None,
        0 => Some(Vec::new()),
        _ => Some(unsafe { std::slice::from_raw_parts(pointer, len as usize) }.to_vec()),
    }
}

/// Borrows the context behind a handle; `None` for 0.
///
/// # Safety
///
/// `handle` must be 0 or a live handle of this bridge.
unsafe fn context<'a>(handle: i64) -> Option<&'a mut Context> {
    unsafe { (handle as *mut Context).as_mut() }
}

/// Returns the handle of an opened context, or 0.
fn handle(context: Option<Box<Context>>) -> i64 {
    context.map_or(0, |context| Box::into_raw(context) as i64)
}

/// Opens an inflating context; 0 when zlib refuses.
///
/// # Safety
///
/// `dictionary` must be valid for `dictionary_len` bytes, or `dictionary_len` negative.
#[no_mangle]
pub unsafe extern "C" fn elephc_zlib_inflate_init(
    bits: i64,
    dictionary: *const u8,
    dictionary_len: i64,
) -> i64 {
    handle(Context::inflating(bits as c_int, unsafe {
        optional_bytes(dictionary, dictionary_len)
    }))
}

/// Opens a deflating context; 0 when zlib refuses.
///
/// # Safety
///
/// `dictionary` must be valid for `dictionary_len` bytes, or `dictionary_len` negative.
#[no_mangle]
pub unsafe extern "C" fn elephc_zlib_deflate_init(
    level: i64,
    bits: i64,
    memory: i64,
    strategy: i64,
    dictionary: *const u8,
    dictionary_len: i64,
) -> i64 {
    let dictionary = unsafe { optional_bytes(dictionary, dictionary_len) };
    handle(Context::deflating(
        level as c_int,
        bits as c_int,
        memory as c_int,
        strategy as c_int,
        dictionary,
    ))
}

/// Converts `data`; returns the output length, or one of the negative error codes.
///
/// # Safety
///
/// `handle` must be 0 or live, and `data` valid for `data_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn elephc_zlib_add(handle: i64, data: *const u8, data_len: i64, flush: i64) -> i64 {
    let Some(context) = (unsafe { context(handle) }) else {
        return FAILED;
    };
    let input = if data_len > 0 {
        unsafe { std::slice::from_raw_parts(data, data_len as usize) }
    } else {
        &[]
    };
    match context.direction {
        Direction::Inflate => context.inflate_add(input, flush as c_int),
        Direction::Deflate => context.deflate_add(input, flush as c_int),
    }
}

/// Returns the address of the last output, valid until the context's next call.
///
/// # Safety
///
/// `handle` must be 0 or live.
#[no_mangle]
pub unsafe extern "C" fn elephc_zlib_output(handle: i64) -> *const u8 {
    unsafe { context(handle) }.map_or(std::ptr::null(), |context| context.output.as_ptr())
}

/// Returns zlib's status after the last call.
///
/// # Safety
///
/// `handle` must be 0 or live.
#[no_mangle]
pub unsafe extern "C" fn elephc_zlib_status(handle: i64) -> i64 {
    unsafe { context(handle) }.map_or(0, |context| i64::from(context.status))
}

/// Returns how many bytes the stream has read since it was opened or last reset.
///
/// # Safety
///
/// `handle` must be 0 or live.
#[no_mangle]
pub unsafe extern "C" fn elephc_zlib_total_in(handle: i64) -> i64 {
    unsafe { context(handle) }.map_or(0, |context| context.stream.total_in as i64)
}

/// Returns zlib's message for the last status, a static NUL-terminated string.
///
/// # Safety
///
/// `handle` must be 0 or live.
#[no_mangle]
pub unsafe extern "C" fn elephc_zlib_error(handle: i64) -> *const std::ffi::c_char {
    unsafe { zError(context(handle).map_or(Z_NO_FLUSH, |context| context.status)) }
}

/// Closes a context.
///
/// # Safety
///
/// `handle` must be 0 or live, and is dead afterwards.
#[no_mangle]
pub unsafe extern "C" fn elephc_zlib_free(handle: i64) {
    if handle != 0 {
        drop(unsafe { Box::from_raw(handle as *mut Context) });
    }
}

#[cfg(test)]
mod tests {
    //! Purpose:
    //! Unit tests of the incremental contexts against the system zlib.
    //!
    //! Called from:
    //! - `cargo test -p elephc-zlib`.
    //!
    //! Key details:
    //! - PHP-visible behaviour (messages, options) is covered by the compiler's
    //!   `tests/codegen/zlib_contexts.rs`.

    use super::*;

    const Z_SYNC_FLUSH: c_int = 2;

    /// Compresses `data` in one gzip member.
    fn gzip(data: &[u8], dictionary: Option<Vec<u8>>, bits: c_int) -> Vec<u8> {
        let mut context = Context::deflating(-1, bits, 8, 0, dictionary).expect("opens");
        let length = context.deflate_add(data, Z_FINISH);
        assert_eq!(length, context.output.len() as i64);
        context.output.clone()
    }

    /// Any split of the input gives the same output, beyond one output chunk too.
    #[test]
    fn inflates_input_split_anywhere() {
        let data: Vec<u8> = (0..60_000u32).flat_map(|n| (n % 977).to_le_bytes()).collect();
        let packed = gzip(&data, None, 31);
        for step in [1, 7, 1000, packed.len()] {
            let mut context = Context::inflating(31, None).expect("opens");
            let mut out = Vec::new();
            for part in packed.chunks(step) {
                assert!(context.inflate_add(part, Z_SYNC_FLUSH) >= 0);
                out.extend_from_slice(&context.output);
            }
            assert_eq!(context.status, Z_STREAM_END);
            assert_eq!(context.stream.total_in as usize, packed.len());
            assert!(out == data, "split by {step}");
        }
    }

    /// The dictionary is asked for, checked, and used once.
    #[test]
    fn reports_dictionary_problems() {
        let words = b"the quick brown fox\0".to_vec();
        let packed = gzip(b"the quick brown fox jumps", Some(words.clone()), 15);
        let add = |dictionary| {
            let mut context = Context::inflating(15, dictionary).expect("opens");
            (context.inflate_add(&packed, Z_SYNC_FLUSH), context.output.clone())
        };
        assert_eq!(add(None).0, DICTIONARY_MISSING);
        assert_eq!(add(Some(b"other".to_vec())).0, DICTIONARY_MISMATCH);
        assert_eq!(add(Some(words)).1, b"the quick brown fox jumps");
    }

    /// Damaged data fails without output, and handle 0 is refused everywhere.
    #[test]
    fn reports_errors() {
        let mut context = Context::inflating(15, None).expect("opens");
        assert_eq!(context.inflate_add(b"not zlib data", Z_SYNC_FLUSH), FAILED);
        assert!(context.output.is_empty());
        unsafe {
            assert_eq!(elephc_zlib_add(0, std::ptr::null(), 0, 0), FAILED);
            assert!(elephc_zlib_output(0).is_null());
            elephc_zlib_free(0);
        }
    }

    /// A finished deflating context starts a new member on its next call.
    #[test]
    fn deflating_context_is_reused_after_finish() {
        let mut context = Context::deflating(-1, 31, 8, 0, None).expect("opens");
        context.deflate_add(b"first", Z_FINISH);
        let first = context.output.clone();
        context.deflate_add(b"first", Z_FINISH);
        assert_eq!(context.output, first);
    }
}
