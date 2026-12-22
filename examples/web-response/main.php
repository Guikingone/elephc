<?php
// elephc-web Phase 3: response control (status + headers).
// Compile: cargo run -- build --web examples/web-response/main.php
// Run:     ./examples/web-response/main --listen 127.0.0.1:8080
// Try:     curl -i 'http://127.0.0.1:8080/?name=ada'    (200 + greeting, X-Served-By header)
//          curl -i 'http://127.0.0.1:8080/'             (400)

header('Content-Type: text/plain; charset=utf-8');

// Runs once, right before the response headers are sent: the last chance to edit them.
header_register_callback(function () {
    header('X-Served-By: elephc');
});

if (!isset($_GET['name'])) {
    http_response_code(400);
    echo "missing 'name' query parameter\n";
} else {
    http_response_code(200);
    header('X-Powered-By: elephc');
    echo "Hello, " . $_GET['name'] . "!\n";
}
