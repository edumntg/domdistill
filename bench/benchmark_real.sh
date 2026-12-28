#!/usr/bin/env bash
set -euo pipefail

# Real-world benchmark against public live websites
BIN="${1:-${CARGO_TARGET_DIR:-./target}/release/domdistill}"
if [ ! -x "$BIN" ]; then
  cargo build --release --quiet
fi

URLS=(
  "https://www.rust-lang.org/"
  "https://docs.rs/tokio/latest/tokio/"
  "https://news.ycombinator.com/"
)

measure() {
  python3 "$(dirname "$0")/measure.py" "$@"
}

echo "=== domdistill Real-World Public Websites Benchmark ==="
echo "Metric                                       | Latency   | Output Size    | Est. Tokens (~4B/tok)"
echo "---------------------------------------------|-----------|----------------|----------------------"

for url in "${URLS[@]}"; do
  host=$(echo "$url" | awk -F/ '{print $3}')
  measure "Before: curl raw HTML ($host)"            curl -fsSL --max-time 15 "$url"
  measure "After:  domdistill read ($host)"          "$BIN" read "$url" --max-tokens 1500
  measure "After:  domdistill interactive ($host)"   "$BIN" interactive "$url" --max-elements 40
done
