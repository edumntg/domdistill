# domdistill

**A semantic, token-first web extractor and interactive DOM distiller built exclusively for AI agents, written in Rust.**

> **For AI Agents:** See [`SKILL.md`](./SKILL.md) for compact, zero-fluff usage instructions.

---

## Why This Exists

Current web reading and browser automation for AI agents suffers from severe inefficiencies:

1. **Massive DOM & Token Bloat:** Raw HTML pages contain tens of kilobytes of `<script>`, `<style>`, `<svg>`, tracking payloads, navbars, cookie banners, and nested layout `<div>`s that flood LLM context windows.
2. **Brittle Selectors:** Agents guessing CSS selectors or XPaths break constantly on dynamic classes and hidden inputs.

## The Solution

`domdistill` parses HTML natively with `html5ever`/`scraper` and emits only high-signal content or a compact short-ID interaction tree:

- **Clean Markdown Extraction (`read`):** Strips scripts, styles, nav/footer/cookie boilerplate, prioritizes `<main>`/`<article>`, preserves headings/links/code blocks, and enforces strict `--max-tokens` budgets.
- **Compact Interactive Tree (`interactive`):** Emits visible interactive elements (`input`, `button`, `a`, `textarea`, `select`, ARIA roles) with deterministic short IDs (`[1]`, `[2]`, ...) and exact CSS selectors while skipping hidden inputs.
- **Deduplicated Links (`links`):** Resolves relative URLs against the page's base URL and supports substring filtering.

## Benchmarks (Before vs. After)

### 1. Real-World Public Websites Benchmark

Measured live using [`bench/benchmark_real.sh`](./bench/benchmark_real.sh) against public websites (raw `curl -sL` HTML vs `domdistill`):

| Website | Before (`curl` raw HTML) | After (`domdistill read`) | After (`domdistill interactive`) | Token Savings (`read` / `interactive`) |
| --- | --- | --- | --- | --- |
| `https://www.rust-lang.org/` | 163 ms, ~4,613 tokens | ~859 tokens | 171 ms, ~639 tokens | **81.4% / 86.1% fewer tokens** |
| `https://docs.rs/tokio/latest/tokio/` | 224 ms, ~10,995 tokens | **88 ms**, ~1,493 tokens | **87 ms**, ~552 tokens | **86.4% / 95.0% fewer tokens** |
| `https://news.ycombinator.com/` | 695 ms, ~8,233 tokens | **502 ms**, ~988 tokens | **568 ms**, ~735 tokens | **88.0% / 91.1% fewer tokens** |

### 2. Local 43 KB SPA/Docs Page Benchmark

Measured using [`bench/benchmark.sh`](./bench/benchmark.sh) on a realistic 43 KB SPA/docs HTML page (with embedded JS chunks, CSS rules, navbar, cookie banner, and footer):

| Mode | Latency | Output Size | Est. Tokens (~4B/tok) | Savings |
| --- | --- | --- | --- | --- |
| Before: raw HTML (`cat`/`curl`) | 9 ms | 43,411 bytes | ~10,853 tokens | baseline |
| After: `domdistill read` | **6 ms** | **299 bytes** | **~75 tokens** | **99.3% fewer tokens (144.7x)** |
| After: `domdistill interactive` | **7 ms** | **1,046 bytes** | **~262 tokens** | **97.6% fewer tokens (41.4x)** |

Live HTTPS verification on `https://example.com/`: 577 bytes -> 174 bytes (**69.8% reduction**).

## Installation

Requires Rust (`rustc` / `cargo` 1.75+).

```bash
git clone https://github.com/edumntg/domdistill.git
cd domdistill

# Option A: install directly into Cargo's bin directory (~/.cargo/bin)
cargo install --path .

# Option B: build release binary and copy into PATH
cargo build --release
install -m 755 target/release/domdistill ~/.local/bin/domdistill

# Verify installation
domdistill --version
```

## Usage

```bash
# Extract clean Markdown from a live URL or local HTML file
domdistill read "https://example.com" --max-tokens 2000 --json

# Extract compact short-ID interactive elements
domdistill interactive ./login.html --json

# Extract deduplicated links (optionally filtered)
domdistill links "https://www.rust-lang.org/" --filter docs --json
```

## Testing & Verification

```bash
# Run integration tests (Markdown distillation, boilerplate stripping, interactive tree)
cargo test

# Quick live smoke test against a public URL
domdistill read "https://example.com" --json

# Run reproducible benchmarks (local 43 KB SPA + live public websites)
./bench/benchmark.sh
./bench/benchmark_real.sh
```

## Integrating with AI Agents & Harnesses

### 1. Skills-Compatible Agents (Antigravity, Claude Code, Codex CLI)

Install [`SKILL.md`](./SKILL.md) into your agent's skills directory once `domdistill` is on `PATH`:

```bash
# Antigravity
mkdir -p ~/.gemini/antigravity/skills/domdistill && cp SKILL.md ~/.gemini/antigravity/skills/domdistill/

# Claude Code
mkdir -p ~/.claude/skills/domdistill && cp SKILL.md ~/.claude/skills/domdistill/

# Codex CLI
mkdir -p ~/.codex/skills/domdistill && cp SKILL.md ~/.codex/skills/domdistill/
```

### 2. Instruction-File Harnesses (`AGENTS.md`, `CLAUDE.md`, Cursor, Windsurf, Cline)

```markdown
- Use `domdistill read <url> --max-tokens 2000 --json` instead of `curl` when reading web pages or docs.
- Use `domdistill interactive <url> --json` to discover forms, inputs, and CSS selectors cheaply.
```

### 3. Custom Agent Harnesses (Web Reader Tool)

```python
import json, subprocess

def read_webpage(url: str, max_tokens: int = 2000) -> dict:
    res = subprocess.run(
        ["domdistill", "read", url, "--max-tokens", str(max_tokens), "--json"],
        capture_output=True, text=True, check=True,
    )
    return json.loads(res.stdout)
```

> If `"truncated": true`, your harness or agent can re-fetch with a higher `--max-tokens` value.
