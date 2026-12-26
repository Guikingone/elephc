<?php
// The gz* builtins compress and decompress strings with the system zlib
// library. Compression shrinks repetitive data substantially.

$original = str_repeat("elephc compiles PHP to native code. ", 8);
echo "original size:   " . strlen($original) . "\n";

// gzcompress() / gzuncompress() use the zlib-wrapped format (header + Adler32).
$compressed = gzcompress($original);
echo "compressed size: " . strlen($compressed) . "\n";

$restored = gzuncompress($compressed);
echo "restored matches original: " . ($restored === $original ? "yes" : "no") . "\n";

// gzdeflate() / gzinflate() use raw DEFLATE — no header or trailer, so the
// output is a few bytes smaller. This is also what the zlib.deflate stream
// filter produces.
$deflated = gzdeflate($original);
echo "raw deflated size: " . strlen($deflated) . "\n";

$inflated = gzinflate($deflated);
echo "inflated matches original: " . ($inflated === $original ? "yes" : "no") . "\n";

// inflate_init() / inflate_add() decompress a stream piece by piece, the way an
// HTTP client reads a gzip response without waiting for its end.
$deflate = deflate_init(ZLIB_ENCODING_GZIP);
$stream = deflate_add($deflate, $original, ZLIB_NO_FLUSH) . deflate_add($deflate, "", ZLIB_FINISH);

$inflate = inflate_init(ZLIB_ENCODING_GZIP);
$body = "";
foreach (str_split($stream, 16) as $chunk) {
    $body .= inflate_add($inflate, $chunk);
}
echo "streamed matches original: " . ($body === $original ? "yes" : "no") . "\n";
echo "stream finished: " . (inflate_get_status($inflate) === ZLIB_STREAM_END ? "yes" : "no") . "\n";
