//! Purpose:
//! Pins php's collector timing for persistent application workers: no collection per request.
//!
//! Called from:
//! - Persistent application HTTP integration tests (`application.rs`).
//!
//! Key details:
//! - php runs its cycle collector when the possible-root buffer fills (10,000 roots), never at
//!   a request boundary of a long-running worker; elephc's request end shares the automatic
//!   safe-point budget instead of forcing a pass.
//! - Destructors of deferred cyclic garbage may run during a later request, and must not leak
//!   request state (superglobals) into the request that happens to be running.

use super::*;

/// Cyclic garbage survives request boundaries below the threshold and an explicit collection
/// in a later request still runs its destructors.
#[test]
fn web_application_request_end_does_not_collect_below_the_threshold() {
    let fixture = Fixture(make_test_dir("web_application_gc_no_request_collect"));
    let binary = application(&fixture, r#"<?php
class DeferredCycle {
    public static int $destroyed = 0;
    public ?DeferredCycle $self = null;
    public function __destruct() { self::$destroyed++; $_SERVER['deferred_destructor'] = 'yes'; }
}
class Application implements Elephc\Web\WorkerApplication {
    private int $count = 0;
    public function handle(Elephc\Web\Request $request): void {
        $this->count++;
        $leaked = isset($_SERVER['deferred_destructor']) ? 'leaked' : 'clean';
        if ($request->path === '/collect') { gc_collect_cycles(); }
        $cycle = new DeferredCycle();
        $cycle->self = $cycle;
        echo $this->count, ':', DeferredCycle::$destroyed, ':', $leaked;
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new Application());
"#);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    for count in 1..=6 {
        // php -n keeps every cycle until its root buffer fills: nothing is destroyed yet.
        assert_eq!(body(&addr, "/"), format!("{count}:0:clean"));
    }
    // The six earlier cycles are still collectible; an explicit pass in a later request runs
    // their destructors, which write the superglobals of that request only.
    assert_eq!(body(&addr, "/collect"), "7:6:clean");
    assert_eq!(body(&addr, "/"), "8:6:clean");
}

/// Once enough possible roots accumulate across requests the collector runs on its own, runs the
/// destructors of earlier requests' cycles, and nothing is destroyed twice or lost.
#[test]
fn web_application_deferred_cycles_collect_when_the_threshold_is_crossed() {
    let fixture = Fixture(make_test_dir("web_application_gc_threshold"));
    let binary = application(&fixture, r#"<?php
class ThresholdCycle {
    public static int $destroyed = 0;
    public ?ThresholdCycle $self = null;
    public function __destruct() { self::$destroyed++; $_GET['threshold_destructor'] = 'yes'; }
}
class Application implements Elephc\Web\WorkerApplication {
    private int $count = 0;
    public function handle(Elephc\Web\Request $request): void {
        $this->count++;
        $leaked = isset($_GET['threshold_destructor']) ? 'leaked' : 'clean';
        for ($i = 0; $i < 4000; $i++) {
            $cycle = new ThresholdCycle();
            $cycle->self = $cycle;
            unset($cycle);
        }
        echo $this->count, ':', ThresholdCycle::$destroyed, ':', $leaked;
    }
    public function shutdown(): void {}
}
Elephc\Web\Worker::register(new Application());
"#);
    let addr = format!("127.0.0.1:{}", free_port());
    let _server = spawn_server(&binary, &addr, "1");
    let mut previous = 0usize;
    let mut first_collect = None;
    for count in 1..=8usize {
        let response = body(&addr, "/");
        let parts: Vec<_> = response.split(':').collect();
        assert_eq!(parts[0], count.to_string(), "{response}");
        assert_eq!(parts[2], "clean", "a deferred destructor leaked into the next request: {response}");
        let destroyed = parts[1].parse::<usize>().unwrap();
        assert!(destroyed >= previous, "destroyed count went backwards: {response}");
        assert!(destroyed <= count * 4000, "more destructors than cycles: {response}");
        if count <= 2 {
            // 8,000 possible roots plus two request ends stay under php's 10,000: no pass yet.
            assert_eq!(destroyed, 0, "a request end collected below the threshold: {response}");
        }
        if destroyed > 0 && first_collect.is_none() { first_collect = Some(count); }
        previous = destroyed;
    }
    let first = first_collect.expect("the collector never ran although 32000 possible roots passed");
    assert!(first >= 3, "the first requests (4000 roots each) must stay under php's 10,000 root threshold, first pass at request {first}");
}
