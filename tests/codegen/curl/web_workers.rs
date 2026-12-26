//! Purpose:
//! Checks that a `--web` worker forked after the server started can use curl.
//!
//! Called from:
//! - `cargo test` through Rust's test harness.
//!
//! Key details:
//! - On macOS, `curl_global_init()` reaches Foundation, and the system kills a child forked from a
//!   threaded process when that child is the first to initialize an Objective-C class. The first
//!   workers are forked before the server has threads; a replacement is not.
//! - `--max-requests 2` retires the worker, so the third request is answered by a replacement.
//! - It compiles through the CLI, with the same manifest and skip rules as `monitoring.rs`.

use crate::support::*;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

/// Stops the server when the test ends, whatever its outcome.
struct Server(Child);

impl Drop for Server {
    /// Kills the supervisor and reaps it; its workers follow it.
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Sends one request and returns the raw response, empty when the worker died answering it.
fn get(port: u16) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect to the web fixture");
    stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .expect("send the request");
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    response
}

/// Six requests over three workers all reach libcurl.
#[test]
fn curl_works_in_a_worker_forked_after_the_server_started() {
    if skip_without_curl_native("curl_works_in_a_worker_forked_after_the_server_started") {
        return;
    }
    ensure_cli_bridge_staticlibs(&["elephc_curl", "elephc_web"]);
    let dir = make_cli_test_dir("elephc_curl_web_workers");
    fs::write(dir.join("elephc.toml"), include_str!("../../../examples/curl-get/elephc.toml")).unwrap();
    fs::write(dir.join("elephc.lock"), include_str!("../../../examples/curl-get/elephc.lock")).unwrap();
    fs::write(
        dir.join("main.php"),
        "<?php echo 'pid=', getmypid(), ';', strlen(curl_version()['version']) > 0 ? 'curl' : 'none', ';';",
    )
    .unwrap();
    let cache = managed_native_cache_root().expect("the skip gate found the managed native cache");
    let compile = elephc_cli_command(&dir)
        .args(["--web", "main.php"])
        .env("ELEPHC_NATIVE_CACHE", &cache)
        .output()
        .expect("run the compiler");
    if !compile.status.success() {
        let text = cli_failure_text(&compile);
        // Artifacts are keyed by the toolchain fingerprint, which the skip gate cannot see.
        if text.contains("native integrity error") || text.contains("requires managed native package") {
            eprintln!("{SKIP_GATE_MARKER} skipping curl_works_in_a_worker_forked_after_the_server_started: {text}");
            return;
        }
        panic!("compile failed: {text}");
    }

    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let _server = Server(
        std::process::Command::new(dir.join("main"))
            .args(["--listen", &format!("127.0.0.1:{port}"), "--workers", "1", "--max-requests", "2"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start the web fixture"),
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(Instant::now() < deadline, "the web fixture never listened");
        std::thread::sleep(Duration::from_millis(50));
    }

    let mut workers = std::collections::BTreeSet::new();
    for request in 1..=6 {
        let response = get(port);
        assert!(response.contains(";curl;"), "request {request}: {response:?}");
        let pid = response.split("pid=").nth(1).and_then(|rest| rest.split(';').next());
        workers.insert(pid.expect("the body names its worker").to_string());
    }
    assert!(workers.len() > 1, "one worker answered everything: {workers:?}");
}
