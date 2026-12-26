//! Purpose:
//! The part of zlib's C interface the incremental contexts use: the `z_stream`
//! structure, its return codes and the streaming entry points.
//!
//! Called from:
//! - `crate::Context`.
//!
//! Key details:
//! - Nothing is linked here except in this crate's own tests; the final link of the
//!   compiled program provides zlib.
//! - `Stream` must keep zlib's field order: its size is passed to the `Init2_` functions,
//!   which refuse a mismatch.

use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};

pub const Z_NO_FLUSH: c_int = 0;
pub const Z_FINISH: c_int = 4;
pub const Z_OK: c_int = 0;
pub const Z_STREAM_END: c_int = 1;
pub const Z_NEED_DICT: c_int = 2;
pub const Z_BUF_ERROR: c_int = -5;
pub const Z_DEFLATED: c_int = 8;

/// zlib's `z_stream`.
#[repr(C)]
pub struct Stream {
    pub next_in: *const u8,
    pub avail_in: c_uint,
    pub total_in: c_ulong,
    pub next_out: *mut u8,
    pub avail_out: c_uint,
    pub total_out: c_ulong,
    pub msg: *const c_char,
    pub state: *mut c_void,
    pub zalloc: *mut c_void,
    pub zfree: *mut c_void,
    pub opaque: *mut c_void,
    pub data_type: c_int,
    pub adler: c_ulong,
    pub reserved: c_ulong,
}

#[cfg_attr(test, link(name = "z"))]
extern "C" {
    pub fn zlibVersion() -> *const c_char;
    pub fn zError(status: c_int) -> *const c_char;
    pub fn inflateInit2_(stream: *mut Stream, bits: c_int, version: *const c_char, size: c_int) -> c_int;
    pub fn inflate(stream: *mut Stream, flush: c_int) -> c_int;
    pub fn inflateReset(stream: *mut Stream) -> c_int;
    pub fn inflateSetDictionary(stream: *mut Stream, bytes: *const u8, len: c_uint) -> c_int;
    pub fn inflateEnd(stream: *mut Stream) -> c_int;
    pub fn deflateInit2_(
        stream: *mut Stream,
        level: c_int,
        method: c_int,
        bits: c_int,
        memory: c_int,
        strategy: c_int,
        version: *const c_char,
        size: c_int,
    ) -> c_int;
    pub fn deflate(stream: *mut Stream, flush: c_int) -> c_int;
    pub fn deflateReset(stream: *mut Stream) -> c_int;
    pub fn deflateSetDictionary(stream: *mut Stream, bytes: *const u8, len: c_uint) -> c_int;
    pub fn deflateEnd(stream: *mut Stream) -> c_int;
}
