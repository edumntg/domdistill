# domdistill

**A semantic, token-first headless browser and web extractor built exclusively for AI agents, written in Rust.**

---

## Why This Exists

Current browser automation for AI agents (Playwright, Puppeteer, Selenium, or screenshot-based vision loops) suffers from severe inefficiencies:

1. **Massive DOM & Token Bloat:** Raw HTML pages contain megabytes of `<script>`, `<style>`, SVG paths, tracking pixels, and nested layout `<div>`s that overwhelm LLM context windows.
2. **Expensive Vision Loops:** Taking full-page screenshots and sending images to multimodal models is slow, costly, and imprecise for small UI targets.
3. **Brittle Selectors:** Agents guessing CSS selectors or XPaths break constantly on dynamic class names and hydrated SPAs.

## The Solution

`domdistill` strips away visual presentation and exposes the web purely as a **compact semantic interaction tree and clean Markdown**:

- **Compact Action Tree:** Connects over Chrome DevTools Protocol (CDP) and emits only visible, interactive, and meaningful elements with short deterministic IDs:
  ```text
  [1] input[email] "Email address" (value="")
  [2] input[password] "Password"
  [3] button "Sign in"
  ```
- **Short-ID Interactions:** Agents act via `click #3`, `type #1 "user@example.com"`, or `select #5 "option"` without writing fragile CSS/XPath selectors.
- **Clean Content Extraction:** Converts documentation, articles, and search results into minimal Markdown, removing navbars, cookie banners, ads, and boilerplate.
- **Deterministic Network/DOM Settling:** Built-in idle detection so agents never have to guess arbitrary `sleep` durations.

## Planned Interface

```bash
# Open a URL and return the compact interactive tree + clean markdown
domdistill open "https://example.com/login" --mode interactive --json

# Interact using short element IDs from the distilled tree
domdistill act --session s1 --click 3 --wait-idle --json

# Extract pure readable content as Markdown
domdistill read "https://docs.rs/tokio" --max-tokens 3000
```

## Why Rust

- **High-Speed HTML/DOM Processing:** Fast streaming HTML parsing and readability distillation with minimal memory footprint.
- **Async CDP Control:** `tokio`-based WebSocket/CDP orchestration handles multiple headless tabs concurrently with low latency and zero Node.js runtime overhead.

## Roadmap

- [ ] **Phase 1 (MVP):** Static HTTP fetcher + readability-to-Markdown distiller with strict token budgeting.
- [ ] **Phase 2:** Headless Chromium CDP driver with compact accessibility/action tree generation and short-ID `click`/`type`/`navigate` commands.
- [ ] **Phase 3:** Persistent browser session daemon and MCP tool server.
