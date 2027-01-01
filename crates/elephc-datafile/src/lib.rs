//! Purpose:
//! Lets a compiled program include a data file written after the build (Symfony's secrets vault
//! writes one and includes it): a file that only returns a literal is read, never executed.
//!
//! Called from:
//! - `__rt_compiled_include`, on its branch for a path no compiled unit answers.
//!
//! Key details:
//! - The answer is `serialize()` text for the runtime's `unserialize()`, made of `N`, `b`, `i`,
//!   `d`, `s` and `a` only: no file can create an object or a reference. An object or a call the
//!   program itself writes into its files is described in those tags (`deferred`), and made by
//!   compiled code.
//! - Anything outside the grammar is refused, and the include then fails as for a missing file.

mod deferred;
mod parse;
mod revalidate;
mod template;

pub use template::{encode_table, match_table, Template};

pub use deferred::{Rules, DEFERRED_ID};
pub use parse::Scalar;
pub use revalidate::{digest, read_if_changed, reads};

/// Whether `source` is a file that only returns a literal the reader accepts.
pub fn is_data_source(source: &[u8]) -> bool {
    source.len() as u64 <= MAX_BYTES && parse::serialize_return(source).is_some()
}

use std::cell::RefCell;
use std::io::Read;
use std::path::Path;

/// Files larger than this are refused.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

thread_local! { static ANSWER: RefCell<Vec<u8>> = RefCell::new(Vec::new()); }

/// The serialized value of the data file at `path`, or `None` when it is not a readable regular
/// file under `root` (empty: unconfined) holding one literal `return`.
pub fn read(path: &[u8], root: &[u8]) -> Option<Vec<u8>> {
    parse::serialize_return(&source(path, root)?)
}

/// The content of the regular file at `path`, under `root` (empty: unconfined) and within
/// `MAX_BYTES`.
fn source(path: &[u8], root: &[u8]) -> Option<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;
    let real = std::fs::canonicalize(std::ffi::OsStr::from_bytes(path)).ok()?;
    if !root.is_empty() && !real.starts_with(Path::new(std::ffi::OsStr::from_bytes(root))) {
        return None;
    }
    // The type is asked before opening: opening a FIFO would block.
    if !std::fs::metadata(&real).ok()?.is_file() {
        return None;
    }
    let mut source = Vec::new();
    std::fs::File::open(&real).ok()?.take(MAX_BYTES + 1).read_to_end(&mut source).ok()?;
    if source.len() as u64 > MAX_BYTES {
        return None;
    }
    Some(source)
}

/// Reads the one scalar literal that starts at byte `offset` of `source`, after any white space
/// and comments: an int, a float (an int too large for one is a float, as in php), a quoted
/// string without interpolation, `true`, `false`, `null`, or a signed number.
///
/// Returns the value and the offset just past it, or `None` for anything else, arrays included.
/// What follows the literal is left to the caller.
pub fn read_scalar(source: &[u8], offset: usize) -> Option<(Scalar, usize)> {
    parse::scalar_at(source, offset)
}

/// C entry: returns a borrowed pointer to the serialized value and stores its length, or null.
/// The buffer lives until the thread's next call.
///
/// # Safety
/// Each pointer must be readable for its length, and `out_len` writable.
#[no_mangle]
pub unsafe extern "C" fn elephc_datafile_read(
    path: *const u8,
    path_len: usize,
    root: *const u8,
    root_len: usize,
    out_len: *mut usize,
) -> *const u8 {
    let answer = std::panic::catch_unwind(|| {
        read(
            std::slice::from_raw_parts(path, path_len),
            std::slice::from_raw_parts(root, root_len),
        )
    });
    let Ok(Some(text)) = answer else { return std::ptr::null() };
    ANSWER.with(|slot| {
        *slot.borrow_mut() = text;
        let slot = slot.borrow();
        *out_len = slot.len();
        slot.as_ptr()
    })
}

/// C entry for a compiled data file: null while the file holds the bytes it was built from (or
/// is absent). Otherwise a pointer to the new serialized value with its length in `out_len`, the
/// length being zero when the new content is refused.
///
/// # Safety
/// `path` must be readable for `path_len`, `digest` for 32 bytes, and `out_len` writable.
#[no_mangle]
pub unsafe extern "C" fn elephc_datafile_changed(
    path: *const u8,
    path_len: usize,
    size: u64,
    digest: *const [u8; 32],
    out_len: *mut usize,
) -> *const u8 {
    let answer = std::panic::catch_unwind(|| {
        read_if_changed(std::slice::from_raw_parts(path, path_len), size, &*digest)
    });
    let text = match answer {
        Ok(None) => return std::ptr::null(),
        Ok(Some(text)) => text.unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    ANSWER.with(|slot| {
        *slot.borrow_mut() = text;
        let slot = slot.borrow();
        *out_len = slot.len();
        slot.as_ptr()
    })
}
