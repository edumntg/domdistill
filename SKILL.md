---
name: domdistill
description: Token-first HTML/web distiller, component extractor, and component finder for AI agents. Emits clean Markdown, page outlines, specific CSS components, or short-ID interactive trees.
---

# domdistill

Extract clean Markdown, page outlines, specific UI components, or interactive element trees from URLs, local HTML files, or stdin (`-`).

Start with static extraction. For trusted dynamic pages, use e.g. `domdistill interactive URL --render --wait-for '#pay' --timeout 20 --json`. This executes scripts in fresh Chromium via Python Playwright. Choose a visible CSS match indicating readiness. For placeholders add `--wait-for-text "Expected heading" --stable-ms 200` and scope the wait to a specific region. Rendering failures return an error. Verify controls in the live browser before acting.

## Commands

1. **Map page structure first (headings + forms/tables/landmarks)**:
   ```bash
   domdistill outline <url-or-file> --json
   ```
2. **Read full page, specific heading section, or CSS selector as Markdown**:
   ```bash
   domdistill read <url-or-file> --max-tokens 2000 --json
   domdistill read <url-or-file> --section "Getting Started" --json
   domdistill read <url-or-file> --selector "article.post" --json
   ```
3. **Extract a specific component (with attributes + Markdown)**:
   ```bash
   domdistill component <url-or-file> --selector "#pricing-card" [--all] --json
   ```
4. **Search for a specific component by text, label, placeholder, id, or role**:
   ```bash
   domdistill find <url-or-file> --query "Sign in" [--tag button|input|a] [--role button] --json
   ```
5. **Extract short-ID interactive controls (optionally scoped to a form/modal)**:
   ```bash
   domdistill interactive <url-or-file> [--selector "#login-form"] --max-elements 100 --json
   ```
6. **Extract deduplicated resolved links**:
   ```bash
   domdistill links <url-or-file> [--filter <substring>] --json
   ```
