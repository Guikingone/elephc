//! Purpose:
//! Tests of the static file rules: what the server answers itself and what it refuses.
//!
//! Called from:
//! - `cargo test -p elephc-web`.
//!
//! Key details:
//! - Each test builds its own public directory with a file outside it to escape to.

use std::os::unix::fs::symlink;

use super::*;

/// A public directory, `public`, beside a `secret.txt` no request may reach.
fn fixture(name: &str) -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("elephc-static-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let public = base.join("public");
    std::fs::create_dir_all(public.join("css")).unwrap();
    std::fs::create_dir_all(public.join(".hidden")).unwrap();
    std::fs::write(base.join("secret.txt"), "secret").unwrap();
    std::fs::write(public.join("a.txt"), "hello static\n").unwrap();
    std::fs::write(public.join("css/site.CSS"), "body{}").unwrap();
    std::fs::write(public.join("sp ace.bin"), "x").unwrap();
    std::fs::write(public.join("noext"), "x").unwrap();
    std::fs::write(public.join("index.php"), "<?php echo 1;").unwrap();
    std::fs::write(public.join("upper.PHP"), "<?php echo 1;").unwrap();
    std::fs::write(public.join(".env"), "SECRET=1").unwrap();
    std::fs::write(public.join(".hidden/f.txt"), "x").unwrap();
    (base, public)
}

/// The served body and content type of a request, or `None` when the application answers.
fn get(public: &Path, path: &str) -> Option<(Vec<u8>, Option<String>)> {
    let mut hit = open_inside(public, path)?;
    let mut body = Vec::new();
    hit.file.read_to_end(&mut body).unwrap();
    assert_eq!(body.len() as u64, hit.length);
    Some((body, hit.content_type))
}

/// Existing files are served with the types `php -S` sends.
#[test]
fn serves_regular_files_with_php_content_types() {
    let (base, public) = fixture("serve");
    let text = Some("text/plain; charset=UTF-8".to_string());
    assert_eq!(get(&public, "/a.txt"), Some((b"hello static\n".to_vec(), text.clone())));
    assert_eq!(get(&public, "/a%2Etxt"), get(&public, "/a.txt"));
    assert_eq!(get(&public, "//a.txt"), get(&public, "/a.txt"));
    assert_eq!(get(&public, "/css/site.CSS").unwrap().1.as_deref(), Some("text/css; charset=UTF-8"));
    assert_eq!(get(&public, "/sp%20ace.bin").unwrap().1.as_deref(), Some("application/octet-stream"));
    assert_eq!(get(&public, "/noext").unwrap().1, None);
    std::fs::remove_dir_all(base).unwrap();
}

/// Traversal, encoded separators, NUL bytes and double encoding are never answered.
#[test]
fn refuses_traversal_and_encoding_tricks() {
    let (base, public) = fixture("traversal");
    for path in [
        "/../secret.txt",
        "/css/../../secret.txt",
        "/%2e%2e/secret.txt",
        "/%2E%2E%2Fsecret.txt",
        "/..%2fsecret.txt",
        "/css%2Fsite.CSS",
        "/css%5csite.CSS",
        "/css\\site.CSS",
        "/a.txt%00",
        "/a%00.txt",
        "/a%252etxt",
        "/%252e%252e/secret.txt",
        "/./a.txt",
        "a.txt",
    ] {
        assert_eq!(get(&public, path), None, "{path}");
    }
    std::fs::remove_dir_all(base).unwrap();
}

/// PHP source and anything behind a dot component go to the application.
#[test]
fn never_sends_php_source_or_dotfiles() {
    let (base, public) = fixture("source");
    symlink(public.join("index.php"), public.join("source.txt")).unwrap();
    symlink(public.join(".env"), public.join("env.txt")).unwrap();
    for path in [
        "/index.php",
        "/index%2ephp",
        "/upper.PHP",
        "/INDEX.PHP",
        "/index.php/",
        "/source.txt",
        "/.env",
        "/%2eenv",
        "/env.txt",
        "/.hidden/f.txt",
    ] {
        assert_eq!(get(&public, path), None, "{path}");
    }
    std::fs::remove_dir_all(base).unwrap();
}

/// A link that leaves the directory is not followed; one that stays inside is.
#[test]
fn follows_links_only_inside_the_directory() {
    let (base, public) = fixture("links");
    symlink(base.join("secret.txt"), public.join("leak.txt")).unwrap();
    symlink(&base, public.join("up")).unwrap();
    symlink(public.join("a.txt"), public.join("alias.txt")).unwrap();
    assert_eq!(get(&public, "/leak.txt"), None);
    assert_eq!(get(&public, "/up/secret.txt"), None);
    assert_eq!(get(&public, "/alias.txt"), get(&public, "/a.txt"));
    std::fs::remove_dir_all(base).unwrap();
}

/// Directories, FIFOs, devices and missing files are not answered, and a FIFO does not block.
#[test]
fn serves_regular_files_only() {
    let (base, public) = fixture("kinds");
    let fifo = std::ffi::CString::new(public.join("pipe.txt").as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: a NUL-terminated path inside the fixture.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    symlink("/dev/null", public.join("device.txt")).unwrap();
    for path in ["/", "/css", "/css/", "/pipe.txt", "/device.txt", "/missing.txt", "/a.txt/x", "/a.txt/"] {
        assert_eq!(get(&public, path), None, "{path}");
    }
    std::fs::remove_dir_all(base).unwrap();
}

/// A large file arrives whole in bounded chunks.
#[test]
fn streams_a_large_file_in_chunks() {
    let (base, public) = fixture("large");
    let content: Vec<u8> = (0..CHUNK * 3 + 17).map(|at| (at % 251) as u8).collect();
    std::fs::write(public.join("big.bin"), &content).unwrap();
    let hit = open_inside(&public, "/big.bin").unwrap();
    let mut body = Box::pin(hit.into_response().into_body());
    let mut context = Context::from_waker(std::task::Waker::noop());
    let mut received = Vec::new();
    while let Poll::Ready(Some(frame)) = body.as_mut().poll_frame(&mut context) {
        let data = frame.unwrap().into_data().unwrap();
        assert!(data.len() <= CHUNK);
        received.extend_from_slice(&data);
    }
    assert!(body.is_end_stream());
    assert_eq!(received, content);
    std::fs::remove_dir_all(base).unwrap();
}
