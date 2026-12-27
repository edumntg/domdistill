#!/usr/bin/env bash
set -euo pipefail

BIN="${1:-./target/release/domdistill}"
if [ ! -x "$BIN" ]; then
  cargo build --release --quiet
fi

TMP_HTML=$(mktemp /tmp/domdistill-bench-XXXXXX.html)
trap 'rm -f "$TMP_HTML"' EXIT

# Generate a realistic 40KB SPA/docs HTML page with scripts, styles, SVGs, nav, footer, and content
python3 - "$TMP_HTML" <<'PY'
import sys
out = sys.argv[1]
scripts = "\n".join(f"window.__chunk_{i} = {{ id: {i}, data: '{'x'*80}' }};" for i in range(250))
styles = "\n".join(f".cls-{i} {{ margin: {i%10}px; padding: {i%8}px; display: flex; }}" for i in range(200))
nav_links = "".join(f'<a href="/nav/{i}">Nav Item {i}</a>' for i in range(30))
html = f"""<!DOCTYPE html><html><head><title>Rust Async Runtime Docs</title>
<style>{styles}</style><script>{scripts}</script></head><body>
<nav>{nav_links}</nav>
<div class="cookie-banner">Accept cookies to continue browsing.</div>
<main>
  <h1>Async Runtime Architecture</h1>
  <p>The runtime schedules lightweight tasks across a work-stealing thread pool.</p>
  <h2>Getting Started</h2>
  <pre><code>tokio::runtime::Runtime::new().unwrap().block_on(async {{ println!("ready"); }});</code></pre>
  <form action="/search">
    <input id="q" type="search" name="q" placeholder="Search API docs" />
    <button id="go" type="submit">Search</button>
  </form>
  <p>See <a href="/api/spawn">spawn documentation</a> for details.</p>
</main>
<footer>Copyright 2026 Docs Inc. All rights reserved.</footer>
</body></html>"""
with open(out, "w") as f:
    f.write(html)
PY

measure() {
  local label="$1"
  shift
  local start end elapsed_ms bytes tokens
  start=$(date +%s%3N)
  local out
  out=$("$@" 2>&1 || true)
  end=$(date +%s%3N)
  elapsed_ms=$((end - start))
  bytes=${#out}
  tokens=$(( (bytes + 3) / 4 ))
  printf "%-36s | %6d ms | %7d bytes | ~%6d tokens\n" "$label" "$elapsed_ms" "$bytes" "$tokens"
}

echo "=== domdistill Before/After Benchmark ==="
echo "Metric                               | Latency   | Output Size   | Est. Tokens (~4B/tok)"
echo "-------------------------------------|-----------|---------------|----------------------"
measure "Before: raw HTML (cat/curl)"        cat "$TMP_HTML"
measure "After:  domdistill read"            "$BIN" read "$TMP_HTML"
measure "After:  domdistill interactive"     "$BIN" interactive "$TMP_HTML"
