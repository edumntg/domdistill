#!/usr/bin/env bash
set -euo pipefail

# Real-world benchmark against public live websites
BIN="${1:-./target/release/domdistill}"
if [ ! -x "$BIN" ]; then
  cargo build --release --quiet
fi

URLS=(
  "https://www.rust-lang.org/"
  "https://docs.rs/tokio/latest/tokio/"
  "https://news.ycombinator.com/"
)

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
  printf "%-44s | %6d ms | %8d bytes | ~%7d tokens\n" "$label" "$elapsed_ms" "$bytes" "$tokens"
}

echo "=== domdistill Real-World Public Websites Benchmark ==="
echo "Metric                                       | Latency   | Output Size    | Est. Tokens (~4B/tok)"
echo "---------------------------------------------|-----------|----------------|----------------------"

for url in "${URLS[@]}"; do
  host=$(echo "$url" | awk -F/ '{print $3}')
  measure "Before: curl raw HTML ($host)"            curl -sL --max-time 15 "$url"
  measure "After:  domdistill read ($host)"          "$BIN" read "$url" --max-tokens 1500
  measure "After:  domdistill interactive ($host)"   "$BIN" interactive "$url" --max-elements 40
done
