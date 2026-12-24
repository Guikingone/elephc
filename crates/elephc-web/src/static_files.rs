//! Purpose:
//! Answers GET and HEAD requests for the files of the configured public directory
//! (`--web-static`, `[web] static`) without entering the application.
//!
//! Called from:
//! - The request services of `crate::worker` and `crate::isolated_worker`; the directory
//!   is set by the generated entry stub through `elephc_web_set_static_root`.
//!
//! Key details:
//! - Off unless a directory is configured: a request then costs one `OnceLock` read.
//! - The path is percent-decoded once; NUL, "..", encoded separators, a second layer of
//!   encoding, dot components and `.php` files are handed to the application.
//! - The file is opened first and its real path, read from the descriptor, must lie inside
//!   the real path of the directory, so a symlink cannot be swapped under the check.
//! - Content types follow `php -S` (`sapi/cli/mime_type_map.h`): `; charset=UTF-8` for
//!   `text/*`, none for an unknown extension. `Range` is ignored, as `php -S` ignores it.

use std::convert::Infallible;
use std::fs::File;
use std::future::Future;
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};
use std::time::Instant;

use http_body_util::Either;
use hyper::body::{Body, Bytes, Frame, Incoming, SizeHint};
use hyper::service::{service_fn, Service};
use hyper::{Method, Request, Response};
use tokio::sync::watch;

use crate::listener::PeerInfo;

/// Bytes read per body frame: memory use does not grow with the file.
const CHUNK: usize = 64 * 1024;

/// `extension mime-type` lines, the table `php -S` uses.
const MIME_TYPES: &str = include_str!("static_mime_types.txt");

/// The configured directory; unset means static serving is off.
static STATIC_ROOT: OnceLock<PathBuf> = OnceLock::new();

/// Sets the public directory. Called once, by the generated entry stub, before the server
/// forks its workers.
///
/// # Safety
/// `path` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn elephc_web_set_static_root(path: *const u8, len: usize) {
    use std::os::unix::ffi::OsStrExt;
    let bytes = std::slice::from_raw_parts(path, len);
    let _ = STATIC_ROOT.set(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)));
}

/// An opened regular file of the public directory, ready to be answered.
pub(crate) struct StaticFile {
    file: File,
    length: u64,
    content_type: Option<String>,
}

impl StaticFile {
    /// Builds the response. Hyper drops the body of a `HEAD` answer itself and keeps the
    /// declared length.
    pub(crate) fn into_response(self) -> Response<FileBody> {
        let mut builder = Response::builder()
            .status(200)
            .header(hyper::header::CONTENT_LENGTH, self.length);
        if let Some(content_type) = self.content_type {
            builder = builder.header(hyper::header::CONTENT_TYPE, content_type);
        }
        builder
            .body(FileBody { file: self.file, remaining: self.length })
            .expect("static response headers are valid")
    }
}

/// Streams a file of known length, one chunk at a time.
pub(crate) struct FileBody {
    file: File,
    remaining: u64,
}

impl Body for FileBody {
    type Data = Bytes;
    type Error = io::Error;

    /// Reads the next chunk. Regular files do not block, so the read is done in place; a
    /// file that shrank since it was opened aborts the response instead of padding it.
    fn poll_frame(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, io::Error>>> {
        let this = self.get_mut();
        if this.remaining == 0 {
            return Poll::Ready(None);
        }
        let mut chunk = vec![0; this.remaining.min(CHUNK as u64) as usize];
        match this.file.read(&mut chunk) {
            Ok(0) => Poll::Ready(Some(Err(io::ErrorKind::UnexpectedEof.into()))),
            Ok(read) => {
                chunk.truncate(read);
                this.remaining -= read as u64;
                Poll::Ready(Some(Ok(Frame::data(Bytes::from(chunk)))))
            }
            Err(error) => Poll::Ready(Some(Err(error))),
        }
    }

    /// Ends the body once every declared byte is out.
    fn is_end_stream(&self) -> bool {
        self.remaining == 0
    }

    /// The exact length, so Hyper frames the response with `Content-Length`.
    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.remaining)
    }
}

/// What a connection's static answers share with the application's: the recycle notice, the
/// served mark a draining worker reads, and the access log.
pub(crate) struct Connection {
    pub(crate) served: Arc<AtomicBool>,
    pub(crate) recycle: watch::Sender<bool>,
    pub(crate) access_log: bool,
    pub(crate) peer: PeerInfo,
}

impl Connection {
    /// Turns an opened file into the answer to `method` `path`, with the bookkeeping an
    /// application answer gets. It is not counted against `--max-requests`: no PHP ran.
    fn answer<B>(&self, file: StaticFile, method: &Method, path: &str) -> Response<Either<B, FileBody>> {
        let started = self.access_log.then(Instant::now);
        let mut response = file.into_response().map(Either::Right);
        if *self.recycle.borrow() {
            response.headers_mut().insert(
                hyper::header::CONNECTION,
                hyper::header::HeaderValue::from_static("close"),
            );
        }
        self.served.store(true, Ordering::Relaxed);
        if let Some(started) = started {
            eprintln!(
                "{} \"{method} {path}\" 200 {}ms",
                self.peer.log_peer(),
                started.elapsed().as_millis()
            );
        }
        response
    }
}

/// Puts the public directory in front of `application`: a request naming one of its files is
/// answered here, every other one reaches `application` unchanged.
pub(crate) fn front<S, B>(
    connection: Connection,
    application: S,
) -> impl Service<
    Request<Incoming>,
    Response = Response<Either<B, FileBody>>,
    Error = Infallible,
    Future = impl Future<Output = Result<Response<Either<B, FileBody>>, Infallible>>,
>
where
    S: Service<Request<Incoming>, Response = Response<B>, Error = Infallible>,
    B: Body<Data = Bytes>,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    service_fn(move |request: Request<Incoming>| {
        let pending = match lookup(request.method(), request.uri().path()) {
            Some(file) => Err(connection.answer(file, request.method(), request.uri().path())),
            None => Ok(application.call(request)),
        };
        async move {
            match pending {
                Ok(answer) => answer.await.map(|response| response.map(Either::Left)),
                Err(response) => Ok(response),
            }
        }
    })
}

/// Returns the file that answers `method` `path` (the raw, still encoded request path), or
/// `None` when the application must answer.
pub(crate) fn lookup(method: &Method, path: &str) -> Option<StaticFile> {
    let root = STATIC_ROOT.get()?;
    if method != Method::GET && method != Method::HEAD {
        return None;
    }
    open_inside(root, path)
}

/// Decodes `path` once and returns its components relative to the directory, or `None` when
/// the path is one the server never answers itself.
fn relative_path(path: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let raw = path.strip_prefix('/')?.as_bytes();
    let mut decoded = Vec::with_capacity(raw.len());
    let mut index = 0;
    while index < raw.len() {
        match escape_at(raw, index) {
            Some(b'/') | Some(b'\\') => return None,
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(raw[index]);
                index += 1;
            }
        }
    }
    if decoded.contains(&0)
        || decoded.contains(&b'\\')
        || (0..decoded.len()).any(|at| escape_at(&decoded, at).is_some())
        || decoded.is_empty()
        || decoded.ends_with(b"/")
    {
        return None;
    }
    let mut relative = PathBuf::new();
    for component in decoded.split(|byte| *byte == b'/').filter(|part| !part.is_empty()) {
        relative.push(std::ffi::OsStr::from_bytes(component));
    }
    servable(&relative).then_some(relative)
}

/// The byte the `%XX` escape starting at `index` stands for, if one starts there.
fn escape_at(bytes: &[u8], index: usize) -> Option<u8> {
    match bytes.get(index..index + 3)? {
        [b'%', high, low] => {
            let digit = |byte: u8| (byte as char).to_digit(16);
            Some((digit(*high)? * 16 + digit(*low)?) as u8)
        }
        _ => None,
    }
}

/// Whether a path relative to the directory may be sent: no component starts with a dot
/// (which covers "." and ".."), and it does not name PHP source.
fn servable(relative: &Path) -> bool {
    let hidden = relative
        .components()
        .any(|part| part.as_os_str().as_encoded_bytes().starts_with(b"."));
    let php = relative
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("php"));
    !hidden && !php && relative.components().next().is_some()
}

/// Opens the file `path` names under `root`, keeping it only if it is a regular file whose
/// real location is inside the real directory.
fn open_inside(root: &Path, path: &str) -> Option<StaticFile> {
    let relative = relative_path(path)?;
    // Non-blocking so opening a FIFO returns instead of waiting for a writer.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(root.join(&relative))
        .ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() {
        return None;
    }
    let real = descriptor_path(&file)?;
    let real_root = std::fs::canonicalize(root).ok()?;
    // A link inside the directory must not expose what the request could not name directly.
    if !servable(real.strip_prefix(&real_root).ok()?) {
        return None;
    }
    Some(StaticFile { length: metadata.len(), content_type: content_type(&relative), file })
}

/// The real path of an open file, symlinks resolved.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn descriptor_path(file: &File) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()
}

/// The real path of an open file, symlinks resolved.
#[cfg(target_vendor = "apple")]
fn descriptor_path(file: &File) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut buffer = vec![0u8; libc::PATH_MAX as usize];
    // SAFETY: F_GETPATH writes a NUL-terminated path into a PATH_MAX buffer.
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETPATH, buffer.as_mut_ptr()) } != 0 {
        return None;
    }
    let length = buffer.iter().position(|byte| *byte == 0)?;
    buffer.truncate(length);
    Some(std::ffi::OsString::from_vec(buffer).into())
}

/// The `Content-Type` `php -S` sends for this file name, if it knows the extension.
fn content_type(relative: &Path) -> Option<String> {
    let extension = relative.extension()?.to_str()?.to_ascii_lowercase();
    let mime = MIME_TYPES.lines().find_map(|line| {
        line.split_once(' ').filter(|(known, _)| *known == extension).map(|(_, mime)| mime)
    })?;
    Some(if mime.starts_with("text/") {
        format!("{mime}; charset=UTF-8")
    } else {
        mime.to_string()
    })
}

#[cfg(test)]
#[path = "static_files_tests.rs"]
mod tests;
