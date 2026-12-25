<?php
// A page whose stylesheet the server answers itself, without running PHP.
//
//   cargo run -- build --web --web-static=examples/web-static/public examples/web-static/main.php
//   examples/web-static/main --listen 127.0.0.1:8080
//   curl -i http://127.0.0.1:8080/style.css
//
// Every path that names no file of public/ reaches this program.

echo '<!DOCTYPE html><link rel="stylesheet" href="/style.css">';
echo '<p>You asked for ', htmlspecialchars($_SERVER['REQUEST_URI']), '.</p>', "\n";
