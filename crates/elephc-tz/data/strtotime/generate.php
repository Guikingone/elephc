<?php
// Generates crates/elephc-tz/src/timelib/cases.rs from php -n (fixed zones, fixed bases).
// Regenerate with: php -n crates/elephc-tz/data/strtotime/generate.php   (php 8.5)
$lines = file(__DIR__ . '/corpus.txt', FILE_IGNORE_NEW_LINES);

// Combinatorial corpus (fixed seed) on top of corpus.txt.
mt_srand(20261221);
$units = ['sec','min','hour','day','week','fortnight','month','year','weekday','weekdays','monday','friday','sun'];
$nums = ['-3','-1','0','1','2','5','13','+4'];
$ords = ['first','second','third','fourth','last','next','previous','this'];
$days = ['monday','tuesday','wednesday','thursday','friday','saturday','sunday','sat','wed'];
$months = ['january','february','march','april','may','june','july','august','september','october','november','december','feb','sept'];
$pick = function ($a) { return $a[mt_rand(0, count($a) - 1)]; };
$combo = [];
for ($i = 0; $i < 700; $i++) {
  switch (mt_rand(0, 14)) {
    case 0: $combo[] = $pick($nums) . ' ' . $pick($units); break;
    case 1: $combo[] = $pick($nums) . ' ' . $pick($units) . ' ago'; break;
    case 2: $combo[] = $pick($ords) . ' ' . $pick($units); break;
    case 3: $combo[] = $pick($ords) . ' ' . $pick($days) . ' of ' . $pick($months) . ' ' . mt_rand(1999, 2031); break;
    case 4: $combo[] = $pick($ords) . ' ' . $pick($days) . ' of ' . $pick($ords) . ' month'; break;
    case 5: $combo[] = $pick($days) . ' ' . $pick($ords) . ' week'; break;
    case 6: $combo[] = $pick(['first','last']) . ' day of ' . $pick($ords) . ' ' . $pick(['month','year']); break;
    case 7: $combo[] = $pick(['first','last']) . ' day of ' . $pick($months) . ' ' . mt_rand(1999, 2031); break;
    case 8: $combo[] = $pick($months) . ' ' . mt_rand(1, 31) . ' ' . mt_rand(1999, 2031) . ' ' . mt_rand(0, 23) . ':' . sprintf('%02d', mt_rand(0, 59)); break;
    case 9: $combo[] = mt_rand(1, 31) . ' ' . $pick($months) . ' ' . mt_rand(1970, 2040); break;
    case 10: $combo[] = mt_rand(1990, 2035) . '-' . sprintf('%02d-%02d', mt_rand(1, 12), mt_rand(1, 31)) . ' ' . sprintf('%02d:%02d:%02d', mt_rand(0, 23), mt_rand(0, 59), mt_rand(0, 59)); break;
    case 11: $combo[] = $pick($nums) . ' ' . $pick($units) . ' ' . $pick($nums) . ' ' . $pick($units); break;
    case 12: $combo[] = $pick($days) . ' ' . mt_rand(1, 12) . $pick(['am','pm']); break;
    case 13: $combo[] = $pick(['tomorrow','yesterday','midnight','noon','today']) . ' ' . $pick($nums) . ' ' . $pick($units); break;
    case 14: $combo[] = mt_rand(1, 28) . '/' . mt_rand(1, 12) . '/' . mt_rand(1990, 2035) . ' ' . $pick(['', 'UTC', 'EST', '+0300', 'Europe/Paris']); break;
  }
}
// Daylight-saving boundary strings (Paris 2024-03-31 gap / 2024-10-27 overlap; New York 2024-03-10 / 2024-11-03).
$dst = ['2024-03-31 01:59:59','2024-03-31 02:00:00','2024-03-31 02:30:00','2024-03-31 03:00:00','2024-10-27 01:59:59','2024-10-27 02:00:00','2024-10-27 02:30:00','2024-10-27 03:00:00','2024-03-10 01:59:59','2024-03-10 02:00:00','2024-03-10 02:30:00','2024-03-10 03:00:00','2024-11-03 00:59:59','2024-11-03 01:00:00','2024-11-03 01:30:00','2024-11-03 02:00:00','2024-03-30 12:00 +1 day','2024-03-30 12:00 +24 hours','2024-03-31 00:30 +1 hour','2024-03-31 00:30 +2 hours','2024-03-31 00:30 +3 hours','2024-10-26 12:00 +1 day','2024-10-27 00:30 +2 hours','2024-10-27 00:30 +3 hours','2024-03-09 02:30 +1 day','2024-11-02 01:30 +1 day','tomorrow','today 02:30','noon','+1 day','+1 hour','-1 hour','+2 hours','-30 minutes','+1 week','next month','last day of this month','first day of next month'];

$ctx = [['UTC', 1700000000], ['Europe/Paris', 1711800000], ['America/New_York', 1710054000]];
$dstctx = [['Europe/Paris', 1711846799], ['Europe/Paris', 1711846800], ['Europe/Paris', 1729990799], ['Europe/Paris', 1729990800], ['America/New_York', 1710054000], ['America/New_York', 1730613599]];

function rs($s) {
  $o = '';
  for ($i = 0; $i < strlen($s); $i++) {
    $c = $s[$i]; $n = ord($c);
    if ($c === '"' || $c === '\\') $o .= '\\' . $c;
    elseif ($n >= 32 && $n < 127) $o .= $c;
    else $o .= sprintf('\\x%02x', $n);
  }
  return '"' . $o . '"';
}

$out = "//! Generated from php -n by `crates/elephc-tz/data/strtotime/generate.php`; do not edit by hand.\n\n/// (input, base, zone, expected) rows captured from php.\npub(super) const CASES: &[(&str, i64, &str, Option<i64>)] = &[\n";
foreach (array_merge($ctx, $dstctx) as $n => [$tz, $base]) {
  date_default_timezone_set($tz);
  $set = $n < 3 ? array_merge($lines, $combo) : $dst;
  foreach ($set as $l) {
    $r = @strtotime($l, $base);
    $out .= '    (' . rs($l) . ', ' . $base . ', "' . $tz . '", ' . ($r === false ? 'None' : 'Some(' . $r . ')') . '),' . "\n";
  }
}
$out .= "];\n\n/// (input, php's DateTime::__construct failure message) rows.\npub(super) const ERRORS: &[(&str, &str)] = &[\n";
date_default_timezone_set('UTC');
foreach (array_merge($lines, $combo, $dst) as $l) {
  try { new DateTime($l); } catch (Throwable $e) { $out .= '    (' . rs($l) . ', ' . rs($e->getMessage()) . '),' . "\n"; }
}
$out .= "];\n";
file_put_contents(__DIR__ . '/../../src/timelib/cases.rs', $out);
echo substr_count($out, "\n"), " lines\n";
