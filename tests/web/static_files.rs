//! Purpose:
//! End-to-end tests for the opt-in public directory (`--web-static`, `[web] static`) across
//! the worker, pool, and request isolation models.
//!
//! Called from:
//! - `tests/web_tests.rs` through Rust's integration test harness.
//!
//! Key details:
//! - Statuses, types and lengths are those `php -n -S -t public` (8.5.10) answers for the
//!   same files; the requests elephc deliberately hands to the application echo
//!   `APP <method> <path>`.

use super::*;

/// The application: names what reached it.
const APP: &str = r#"<?php
echo 'APP ', $_SERVER['REQUEST_METHOD'], ' ', $_SERVER['REQUEST_URI'];
"#;

/// Builds the echo app with a public directory beside it, plus one file outside to escape to.
fn compile_static_app(flags: &[&str], manifest: Option<&str>) -> (PathBuf, PathBuf) {
    let fixture = make_test_dir("web_static");
    let public = fixture.join("public");
    fs::create_dir_all(public.join("css")).unwrap();
    fs::write(fixture.join("secret.txt"), "secret").unwrap();
    fs::write(public.join("a.txt"), "hello static\n").unwrap();
    fs::write(public.join("css/site.css"), "body{}").unwrap();
    fs::write(public.join("index.php"), "<?php echo 'source';").unwrap();
    fs::write(public.join(".env"), "SECRET=1").unwrap();
    std::os::unix::fs::symlink(fixture.join("secret.txt"), public.join("leak.txt")).unwrap();
    if let Some(manifest) = manifest {
        fs::write(fixture.join("elephc.toml"), manifest).unwrap();
    }
    let binary = compile_web_with_flags(&fixture, APP, "app", flags);
    (fixture, binary)
}

/// Serves the built app and asserts what is answered from the directory and what is not.
fn assert_static_contract(binary: &Path) {
    let addr = format!("127.0.0.1:{}", free_port());
    let server = spawn_server_with_args(binary, &addr, "1", &[]);
    let get = |method: &str, path: &str| http_request(&addr, method, path, &[], "");
    let file = get("GET", "/a.txt?v=1");
    assert!(file.starts_with("HTTP/1.1 200"), "{file}");
    assert!(file.contains("content-type: text/plain; charset=UTF-8\r\n"), "{file}");
    assert!(file.contains("content-length: 13\r\n"), "{file}");
    assert!(!file.to_ascii_lowercase().contains("x-powered-by"), "{file}");
    assert_eq!(raw_response_body(&file), "hello static\n");
    let head = get("HEAD", "/css/site.css");
    assert!(head.contains("content-type: text/css; charset=UTF-8\r\n"), "{head}");
    assert!(head.contains("content-length: 6\r\n"), "{head}");
    assert_eq!(raw_response_body(&head), "");
    for (method, path) in [
        ("POST", "/a.txt"),
        ("DELETE", "/a.txt"),
        ("GET", "/missing.txt"),
        ("GET", "/css"),
        ("GET", "/index.php"),
        ("GET", "/.env"),
        ("GET", "/leak.txt"),
        ("GET", "/%2e%2e/secret.txt"),
        ("GET", "/css%2fsite.css"),
        ("GET", "/a.txt%00"),
        ("GET", "/a%252etxt"),
    ] {
        let answer = get(method, path);
        assert_eq!(raw_response_body(&answer), format!("APP {method} {path}"), "{method} {path}");
    }
    drop(server);
}

/// `--web-static` serves the directory in the default worker model.
#[test]
fn static_files_worker_serves_the_public_directory() {
    let fixture_public = "--web-static=public";
    let (fixture, binary) = compile_static_app(&[fixture_public], None);
    assert_static_contract(&binary);
    let _ = fs::remove_dir_all(fixture);
}

/// `[web] static` in `elephc.toml` does the same, for the handler pool.
#[test]
fn static_files_pool_reads_the_manifest() {
    let (fixture, binary) =
        compile_static_app(&["--web-isolation=pool"], Some("[web]\nstatic = \"public\"\n"));
    assert_static_contract(&binary);
    let _ = fs::remove_dir_all(fixture);
}

/// The disposable-request model serves the directory too.
#[test]
fn static_files_request_isolation_serves_the_public_directory() {
    let (fixture, binary) = compile_static_app(&["--web-isolation=request", "--web-static=public"], None);
    assert_static_contract(&binary);
    let _ = fs::remove_dir_all(fixture);
}

/// Without the option the same files reach the application.
#[test]
fn static_files_are_off_by_default() {
    let (fixture, binary) = compile_static_app(&[], None);
    let addr = format!("127.0.0.1:{}", free_port());
    let server = spawn_server_with_args(&binary, &addr, "1", &[]);
    let answer = http_request(&addr, "GET", "/a.txt", &[], "");
    assert_eq!(raw_response_body(&answer), "APP GET /a.txt");
    drop(server);
    let _ = fs::remove_dir_all(fixture);
}
