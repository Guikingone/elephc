//! Purpose:
//! The self-contained HTML projection of the scan report: one page, no external assets,
//! the same payload the `--json` sidecar writes, rendered with the monitor/call-graph
//! page conventions (Material 3 roles over elephc's colours, app bar with the brand
//! hairline, severity containers, light/dark, hash deep links).
//!
//! Called from:
//! - `crate::scanner::finish` when `--html` names an output file.
//!
//! Key details:
//! - The data is embedded as one JSON script block with every `<` escaped, so a PHP
//!   string in a finding message can never close the script element.
//! - Filtering hides what does not match: a tier chip, a picked file, or the search box
//!   hides non-matching panels and rows, and an empty result shows one quiet card.
//! - Written only when asked: the template lives in the scanner binary, not in every
//!   compiled program.

use super::Outcome;

/// Writes the self-contained HTML report for one scan outcome.
pub(crate) fn write_html(outcome: &Outcome, path: &str) -> std::io::Result<()> {
    let data = serde_json::to_string(&super::report::report_json(outcome))?;
    // `<` escape keeps a `</script>` inside a PHP identifier harmless in the payload.
    let data = data.replace('<', "\\u003c");
    let title = outcome.entry.replace('&', "&amp;").replace('<', "&lt;");
    let page = TEMPLATE
        .replace("__TITLE__", &title)
        .replace("__SCAN_DATA__", &data);
    std::fs::write(path, page)
}

/// The page template: styles and script are inline, data arrives in `__SCAN_DATA__`.
const TEMPLATE: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Scan __TITLE__ — elephc scan report</title>
<style>
:root {
  --bg: #faf9f7; --panel: #ffffff; --ink: #1c1b1a; --muted: #5f5a54;
  --line: #e5e2de; --edge: #a8a29b; --border: #e7e3de; --accent: #d6005e;
  --on-accent: #ffffff; --accent-container: #ffe3ee; --on-accent-container: #5c0026;
  --pass: #1b6d3a; --pass-container: #c8f2d2; --on-pass-container: #00210c;
  --fail: #ba1a1a; --fail-container: #ffdad6; --on-fail-container: #410002;
  --brand: linear-gradient(90deg, #ff0070 0%, #ff5252 38%, #ff8f2c 68%, #ffb800 100%);
  --sidebar-w: 20rem; --sel: rgba(214,0,94,.08); --hover: rgba(28,27,26,.05);
  --footer-h: 2.6rem;
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    --bg: #151413; --panel: #1f1e1c; --ink: #ece9e5; --muted: #b9b3ab;
    --line: #3a3733; --edge: #6e6862; --border: #33302c; --accent: #ff5c99;
    --on-accent: #3e0018; --accent-container: #5a1530; --on-accent-container: #ffd9e5;
    --pass: #8bd69b; --pass-container: #00522a; --on-pass-container: #c8f2d2;
    --fail: #ffb4ab; --fail-container: #93000a; --on-fail-container: #ffdad6;
    --sel: rgba(255,92,153,.16); --hover: rgba(255,255,255,.06);
  }
}
:root[data-theme="dark"] {
  --bg: #151413; --panel: #1f1e1c; --ink: #ece9e5; --muted: #b9b3ab;
  --line: #3a3733; --edge: #6e6862; --border: #33302c; --accent: #ff5c99;
  --on-accent: #3e0018; --accent-container: #5a1530; --on-accent-container: #ffd9e5;
  --pass: #8bd69b; --pass-container: #00522a; --on-pass-container: #c8f2d2;
  --fail: #ffb4ab; --fail-container: #93000a; --on-fail-container: #ffdad6;
  --sel: rgba(255,92,153,.16); --hover: rgba(255,255,255,.06);
}
* { box-sizing: border-box; }
html, body { margin: 0; height: 100%; background: var(--bg); color: var(--ink);
  font-family: Roboto, system-ui, -apple-system, Segoe UI, sans-serif; }
header { position: relative; display: flex; gap: .75rem; align-items: center; padding: 0 1rem 2px;
  height: 3.1rem; flex-wrap: nowrap; overflow: hidden; background: var(--panel); }
header::after { content: ""; position: absolute; left: 0; right: 0; bottom: 0; height: 2px; background: var(--brand); }
header > * { flex: none; }
header h1 { font-size: 1.05rem; margin: 0; font-weight: 500; flex: 0 1 auto; min-width: 3rem;
  white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
header .meta { color: var(--muted); font-size: .82rem; white-space: nowrap;
  flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
header .spacer { flex: 1 1 auto; min-width: .25rem; }
header input { padding: .35rem .6rem; border: 1px solid var(--border); border-radius: 999px;
  background: var(--bg); color: var(--ink); font-size: .85rem; width: 13rem; }
header .theme { border: 1px solid var(--border); background: var(--bg); color: var(--muted);
  border-radius: 999px; height: 1.9rem; padding: 0 .7rem; cursor: pointer; font-size: .85rem; }
#files { position: absolute; top: 3.1rem; left: 0; bottom: var(--footer-h); width: var(--sidebar-w);
  overflow: auto; background: var(--panel); border-right: 1px solid var(--line); padding: .9rem .5rem 1.5rem; }
#files .fshead { font-size: .72rem; letter-spacing: .04em; text-transform: uppercase; color: var(--muted);
  padding: .4rem .6rem .25rem; }
#files button { display: flex; align-items: center; gap: .5rem; width: 100%; border: 0; cursor: pointer;
  background: transparent; color: var(--ink); font: inherit; font-size: .85rem; padding: .3rem .6rem;
  border-radius: 8px; text-align: left; }
#files button:hover:not(.on) { background: var(--hover); }
#files button.on { background: var(--sel); font-weight: 600; }
#files .pathwrap { flex: 1 1 auto; min-width: 0; display: flex; flex-direction: column; }
#files .pfile { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; line-height: 1.25; }
#files .pdir { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; direction: rtl;
  text-align: left; color: var(--muted); font-size: .68rem; line-height: 1.3; }
#files .n { flex: none; color: var(--muted); font-size: .75rem; font-variant-numeric: tabular-nums; }
.dot { flex: none; width: 8px; height: 8px; border-radius: 50%; background: var(--pass); }
.dot.blocking { background: var(--fail); } .dot.unscannable { background: var(--edge); }
.dot.stub { background: #d6005e; } .dot.clean { background: var(--pass); }
#scan { position: absolute; top: 3.1rem; left: var(--sidebar-w); right: 0; bottom: var(--footer-h);
  overflow: auto; padding: 1rem 1.25rem 2rem; }
#chips { display: flex; flex-wrap: wrap; gap: .4rem; margin: 0 0 1.1rem; max-width: 1100px; }
#chips button { display: inline-flex; align-items: center; gap: .45rem; height: 1.7rem; padding: 0 .8rem;
  border: 1px solid var(--border); border-radius: 999px; background: var(--panel); color: var(--muted);
  font-size: .78rem; cursor: pointer; }
#chips button b { color: var(--ink); font-weight: 600; }
#chips button.fail { border-color: transparent; background: var(--fail-container); color: var(--on-fail-container); }
#chips button.accent { border-color: transparent; background: var(--accent-container); color: var(--on-accent-container); }
#chips button.pass { border-color: transparent; background: var(--pass-container); color: var(--on-pass-container); }
#chips button.on { outline: 2px solid var(--accent); outline-offset: -2px; }
.phead { display: flex; flex-wrap: wrap; align-items: center; gap: .5rem .6rem; margin: 0 0 .75rem; max-width: 1100px; }
.phead .pt { font-size: 1rem; font-weight: 500; }
.phead .pnote { font-size: .78rem; color: var(--muted); }
.phead .pchip { display: inline-flex; align-items: center; height: 1.6rem; padding: 0 .65rem;
  border: 1px solid var(--border); border-radius: 8px; font-size: .76rem; color: var(--muted); background: var(--panel); }
.phead .pchip.fail { border-color: transparent; background: var(--fail-container); color: var(--on-fail-container); }
.phead .pchip.accent { border-color: transparent; background: var(--accent-container); color: var(--on-accent-container); }
.phead .pchip.pass { border-color: transparent; background: var(--pass-container); color: var(--on-pass-container); }
.pcard { background: var(--panel); border: 1px solid var(--border); border-radius: 16px; overflow: hidden;
  max-width: 1100px; margin: 0 0 1.4rem; }
.pcard.pempty { padding: 1rem 1.25rem; color: var(--muted); font-size: .85rem; }
table { border-collapse: collapse; width: 100%; }
th { text-align: left; font-size: .75rem; color: var(--muted); font-weight: 500;
  padding: .65rem 1rem; border-bottom: 1px solid var(--border); white-space: nowrap; }
td { padding: .6rem 1rem; border-bottom: 1px solid var(--border); vertical-align: middle; font-size: .85rem; }
tbody tr:last-child td { border-bottom: 0; }
td.site { font-variant-numeric: tabular-nums; white-space: nowrap; color: var(--muted); max-width: 20rem; }
td.site code { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: .8rem;
  display: inline-flex; align-items: baseline; max-width: 20rem; min-width: 0; overflow: hidden; }
td.site .dir { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; }
td.site .base { flex: none; color: var(--ink); }
td.sym code { display: inline-block; padding: .14rem .5rem; border-radius: 8px;
  background: var(--bg); border: 1px solid var(--border); white-space: nowrap;
  max-width: 26ch; overflow: hidden; text-overflow: ellipsis; vertical-align: middle;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: .8rem; }
td.msg { color: var(--muted); }
tr.row:hover { background: var(--hover); cursor: pointer; }
tr.detail { display: none; }
tr.detail.open { display: table-row; }
tr.detail td { background: var(--bg); border-top: 0; padding: .6rem 1rem .9rem 2.4rem; }
tr.detail .dsrc code { display: block; white-space: pre; overflow: auto; font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: .8rem; color: var(--ink); background: var(--panel); border: 1px solid var(--border);
  border-radius: 8px; padding: .5rem .75rem; margin-bottom: .5rem; }
tr.detail .dhelp { font-size: .8rem; color: var(--muted); }
tr.detail .dhelp b { color: var(--ink); font-weight: 600; }
.chev { display: inline-block; width: 1.1rem; color: var(--muted); font-size: .75rem; }
tr.open-row .chev { transform: rotate(90deg); }
.flagchip, .pkgchip { display: inline-flex; align-items: center; height: 1.5rem; padding: 0 .55rem;
  border-radius: 999px; font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: .72rem; font-weight: 600; margin-right: .3rem; }
.flagchip { background: var(--accent-container); color: var(--on-accent-container); }
.pkgchip { border: 1px dashed var(--edge); color: var(--muted); }
footer { position: fixed; left: 0; right: 0; bottom: 0; height: var(--footer-h); z-index: 5;
  display: flex; align-items: center; gap: 1rem; padding: 0 1.25rem; background: var(--panel);
  border-top: 1px solid var(--line); font-size: .8rem; color: var(--muted); }
footer .ex { margin-left: auto; white-space: nowrap; }
</style>
</head>
<body>
<header>
  <img class="logo" src="data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='20' height='21' viewBox='0 0 20 21'><defs><linearGradient id='g' x1='0' y1='0' x2='1' y2='0'><stop offset='0' stop-color='%23ff0070'/><stop offset='0.38' stop-color='%23ff5252'/><stop offset='0.68' stop-color='%23ff8f2c'/><stop offset='1' stop-color='%23ffb800'/></linearGradient></defs><rect width='20' height='21' rx='5' fill='url(%23g)'/><text x='10' y='15' text-anchor='middle' font-family='Roboto,system-ui,sans-serif' font-size='11' font-weight='700' fill='white'>e</text></svg>" alt="" width="20" height="21" style="padding:4px;background:#fff;border:1px solid var(--border);border-radius:10px">
  <h1 id="title"></h1>
  <span class="meta" id="meta"></span>
  <span class="spacer"></span>
  <input id="q" type="search" placeholder="filter findings…" aria-label="filter findings">
  <button class="theme" id="theme" title="theme: auto">🌓 auto</button>
</header>
<nav id="files" aria-label="files"></nav>
<main id="scan">
  <div id="chips"></div>
  <div id="sections"></div>
</main>
<footer>
  <span id="footnote"></span>
  <span class="ex" id="excode"></span>
</footer>
<script>
'use strict';
const DATA = __SCAN_DATA__;
const $ = s => document.querySelector(s);
const esc = s => String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
const TIERS = [
  { key: 'blocking', title: 'Compile blockers', head: 'fail',
    blurb: 'a full build is proven to fail here', kind: 'blockers' },
  { key: 'unscannable', title: 'Unscannable', head: '',
    blurb: 'analysis withheld behind a broken file', kind: 'unscannable' },
  { key: 'stub', title: 'Compiles, throws at run time', head: 'accent',
    blurb: 'these call sites compile and throw when reached', kind: 'stubs' },
  { key: 'package', title: 'Requires packages', head: 'pass',
    blurb: 'declare the managed package to build', kind: 'packages' },
];
const tierOf = k => TIERS.find(t => t.key === k);
function pathParts(p) {
  const i = p.lastIndexOf('/');
  return i < 0 ? ['', p] : [p.slice(0, i + 1), p.slice(i + 1)];
}
function pathHtml(p) {
  const [dir, base] = pathParts(p);
  return `<span class="dir"><bdi>${esc(dir)}</bdi></span><span class="base">${esc(base)}</span>`;
}
function fileOf(f) {
  if (f.site && f.site.file) return f.site.file;
  return f.tier === 'unscannable' ? f.symbol : null;
}
function worst(a, b) {
  const order = ['clean', 'package', 'stub', 'unscannable', 'blocking'];
  return order.indexOf(b) > order.indexOf(a) ? b : a;
}
function renderFiles(filter) {
  const byFile = {};
  for (const f of DATA.findings) {
    const file = fileOf(f);
    if (!file) continue;
    byFile[file] = byFile[file] || { n: 0, status: 'clean' };
    byFile[file].n += 1;
    byFile[file].status = worst(byFile[file].status, f.tier);
  }
  if (!byFile[DATA.entry]) byFile[DATA.entry] = { n: 0, status: 'clean' };
  const rank = s => ['blocking', 'unscannable', 'stub', 'package', 'clean'].indexOf(s);
  const files = Object.keys(byFile).sort((a, b) =>
    rank(byFile[a].status) - rank(byFile[b].status) || a.localeCompare(b));
  $('#files').innerHTML = `<div class="fshead">Files (${files.length})</div>` + files.map(file => {
    const info = byFile[file];
    const [dir] = pathParts(file);
    const [_, base] = pathParts(file);
    return `<button class="${filter.file === file ? 'on' : ''}" data-file="${esc(file)}">
      <span class="dot ${info.status}"></span>
      <span class="pathwrap" title="${esc(file)}"><span class="pfile">${esc(base)}</span>${
        dir ? `<span class="pdir">${esc(dir)}</span>` : ''}</span>
      <span class="n">${info.n || ''}</span></button>`;
  }).join('');
}
function renderChips(activeTier) {
  const total = DATA.findings.length;
  const chip = (key, label, cls, count) =>
    `<button class="${activeTier === key ? 'on ' : ''}${cls}" data-tier="${key}">${label} <b>${count}</b></button>`;
  $('#chips').innerHTML =
    `<button class="${activeTier ? '' : 'on'}" data-tier="">All findings <b>${total}</b></button>` +
    chip('blocking', 'blockers', 'fail', DATA.summary.blockers) +
    chip('unscannable', 'unscannable files', '', DATA.summary.unscannable) +
    chip('stub', 'stubs', 'accent', DATA.summary.stubs) +
    chip('package', 'packages', 'pass', DATA.summary.packages);
}
function renderSections(filter) {
  const q = filter.q.toLowerCase();
  const filtered = !!filter.tier || !!filter.file || !!q;
  const parts = [];
  for (const tier of TIERS) {
    if (filter.tier && tier.key !== filter.tier) continue;
    const rows = DATA.findings.filter(f => f.tier === tier.key)
      .filter(f => !filter.file || fileOf(f) === filter.file)
      .filter(f => !q || (f.symbol + ' ' + f.message).toLowerCase().includes(q));
    if (filtered && !rows.length) continue;
    const unit = tier.key === 'unscannable' ? 'files' : 'sites';
    const headChip = tier.head
      ? `<span class="pchip ${tier.head}"><b>${rows.length}</b> ${unit}</span>` : '';
    const body = rows.length ? `<table><thead><tr><th></th><th>Site</th><th>Symbol</th><th>Message</th><th>Remediation</th></tr></thead><tbody>` +
      rows.map(f => {
        const site = f.site
          ? `<code title="${esc(f.site.file)}:${f.site.line}:${f.site.col}">${pathHtml(f.site.file)}<span style="color:var(--muted)">&nbsp;:${f.site.line}:${f.site.col}</span></code>`
          : esc(f.label || fileOf(f) || '');
        const chips = (f.remediation.flags || []).map(flag => `<span class="flagchip">${esc(flag)}</span>`).join('') +
          (f.remediation.packages || []).map(pkg => `<span class="pkgchip">native:${esc(pkg)}</span>`).join('');
        const detail = [];
        if (f.source) detail.push(`<div class="dsrc"><code>${esc(f.source)}</code></div>`);
        if (f.help) detail.push(`<div class="dhelp"><b>help:</b> ${esc(f.help)}</div>`);
        const hasDetail = detail.length > 0;
        return `<tr class="${hasDetail ? 'row' : ''}"><td style="width:2.4rem">${hasDetail ? '<span class="chev">▸</span>' : ''}</td>
          <td class="site">${site}</td>
          <td class="sym"><code title="${esc(f.symbol)}">${esc(f.symbol)}</code></td>
          <td class="msg">${esc(f.message)}</td>
          <td>${chips}</td></tr>` +
          (hasDetail ? `<tr class="detail"><td colspan="5">${detail.join('')}</td></tr>` : '');
      }).join('') + '</tbody></table>'
      : `<div class="pempty">Nothing ${esc(tier.title.toLowerCase())} for ${esc(filter.file || 'these files')}.</div>`;
    parts.push(`<section><div class="phead"><span class="pt">${tier.title}</span>
      <span class="pnote">${tier.blurb}</span>${headChip}</div>
      <div class="pcard">${body}</div></section>`);
  }
  $('#sections').innerHTML = parts.length ? parts.join('')
    : `<div class="pcard pempty" style="max-width:1100px">No findings match the current filter — clear the chips, the file or the search box.</div>`;
  document.querySelectorAll('tr.row').forEach(tr => tr.addEventListener('click', () => {
    const next = tr.nextElementSibling;
    if (next && next.classList.contains('detail')) {
      next.classList.toggle('open');
      tr.classList.toggle('open-row');
    }
  }));
}
function readHash() {
  const get = k => {
    const m = location.hash.slice(1).match(new RegExp('(?:^|&)' + k + '=([^&]*)'));
    return m ? decodeURIComponent(m[1]) : '';
  };
  return { tier: get('tier'), file: get('file') };
}
function writeHash(params) {
  const merged = Object.assign(readHash(), params);
  const items = [];
  for (const [k, v] of Object.entries(merged)) if (v) items.push(k + '=' + encodeURIComponent(v).replace(/%2F/g, '/'));
  history.replaceState(null, '', items.length ? '#' + items.join('&') : '#');
}
function rerender() {
  const filter = readHash();
  filter.q = $('#q').value;
  renderFiles(filter);
  renderChips(filter.tier);
  renderSections(filter);
}
$('#chips').addEventListener('click', e => {
  const b = e.target.closest('button[data-tier]');
  if (!b) return;
  writeHash({ tier: b.dataset.tier }); rerender();
});
$('#files').addEventListener('click', e => {
  const b = e.target.closest('button[data-file]');
  if (!b) return;
  writeHash({ file: b.dataset.file === readHash().file ? '' : b.dataset.file }); rerender();
});
$('#q').addEventListener('input', rerender);
const THEMES = [['auto', '🌓 auto'], ['light', '☀️ light'], ['dark', '🌙 dark']];
let themeIx = 0;
$('#theme').addEventListener('click', () => {
  themeIx = (themeIx + 1) % THEMES.length;
  const [name, label] = THEMES[themeIx];
  if (name === 'auto') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', name);
  $('#theme').textContent = label;
});
$('#title').textContent = 'scan ' + DATA.entry;
$('#meta').textContent = `PHP ${DATA.profile.php} · ${DATA.profile.target} · strict_php ${DATA.profile.strict_php ? 'on' : 'off'} · ${DATA.files.scanned}/${DATA.files.total} files scanned · schema_version ${DATA.schema_version}`;
const flags = [...new Set(DATA.findings.flatMap(f => f.remediation.flags || []))];
const packages = [...new Set(DATA.findings.flatMap(f => f.remediation.packages || []))];
const parts = ['Compiles as: elephc build ' + DATA.entry + (flags.length ? ' ' + flags.join(' ') : '')];
if (packages.length) parts.push('Declare first: elephc native add ' + packages.join(' '));
$('#footnote').textContent = parts.join(' · ');
$('#excode').textContent = `exit ${DATA.exit} (--fail-on=${DATA.fail_on})`;
rerender();
</script>
</body>
</html>
"##;
