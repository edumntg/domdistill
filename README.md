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

- **Page Structural Map (`outline`):** Map headings (`h1`..`h6`) and semantic landmarks (`main`, `form`, `table`, `nav`) with CSS selectors before reading details.
- **Clean Markdown Extraction (`read`):** Extract full pages, a specific heading section (`--section "Getting Started"`), or a CSS selector (`--selector "article"`) with estimated `--max-tokens` budgets and UTF-8 safe truncation.
- **Specific Component Extraction & Search (`component`, `find`):** Pull one or `--all` UI components by CSS selector (`#pricing-card`, `[data-testid="hero"]`), or search components by visible text, placeholder, `aria-label`, `id`, `--tag`, or `--role`.
- **Compact Interactive Tree (`interactive`):** Emits visible interactive controls (`input`, `button`, `a`, `textarea`, `select`, ARIA roles) with short IDs (`[1]`, `[2]`), optionally scoped to a specific form/modal (`--selector "#login-form"`).
- **Deduplicated Links (`links`):** Resolves relative URLs and filters out `javascript:` anchors.

## Current behavior

Extraction checks the element and its ancestors for `hidden`, `aria-hidden` and inline visibility rules before applying result limits. Interactive results omit password values and use structural selectors when a simple ID is unavailable.

The input is a static HTML snapshot. External stylesheets, JavaScript and later DOM mutations can change visibility. Confirm the target in the live browser before acting. Short IDs apply only to one extraction.

**Verification** · 8 tests passed on macOS and Linux. [Regression cases](tests/reliability.rs) · [CI runs](https://github.com/edumntg/domdistill/actions/workflows/test.yml)

## Measuring output

The fixture contained 43,411 HTML bytes. Markdown produced 300 bytes and the control tree produced 1,047. Raw HTML, Markdown and a control tree answer different questions. Network timings also vary with the site.

These are sample output sizes from a macOS release build. The scripts use Python 3 to measure elapsed time and bytes, check exit codes and estimate tokens at four bytes each. Measure full tasks separately to evaluate cost or success rates. [Earlier measurements](https://github.com/edumntg/domdistill/blob/d84653866f41e8f96d5382cb1a908727b94b19ab/README.md#benchmarks-before-vs-after)

## Installation

Requires a current stable Rust toolchain.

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
# Map page headings and landmarks first
domdistill outline "https://www.rust-lang.org/" --json

# Extract clean Markdown (full page, specific heading section, or CSS selector)
domdistill read "https://example.com" --max-tokens 2000 --json
domdistill read ./docs.html --section "Enterprise Pricing" --json

# Extract a specific UI component or search for components
domdistill component ./page.html --selector "[data-testid='tier-enterprise']" --json
domdistill find ./page.html --query "Sign in" --role button --json

# Extract compact short-ID interactive elements (full page or scoped to a form)
domdistill interactive ./login.html --selector "#login-form" --json

# Read from stdin. Only Pay should be listed.
printf '%s' '<form><div hidden><button>Delete</button></div><button>Pay</button></form>' | domdistill interactive - --json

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
