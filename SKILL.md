---
name: domdistill
description: Token-first HTML/web distiller for AI agents. Strips scripts, styles, nav/footer boilerplate, and emits clean Markdown or a compact short-ID interactive element tree. Use instead of raw curl/HTML dumps.
---

# domdistill

Extract clean readable Markdown or a compact interactive element tree from URLs or local HTML files with strict token budgets.

## Commands

1. **Read page content as clean Markdown**:
   ```bash
   domdistill read <url-or-html-file> --max-tokens 2000 --json
   ```
   Returns: `source`, `title`, `raw_tokens_est`, `distilled_tokens_est`, `savings_pct`, `truncated`, `markdown`.

2. **Extract compact interactive element tree (short IDs for forms/buttons/links)**:
   ```bash
   domdistill interactive <url-or-html-file> --max-elements 100 --json
   ```
   Returns elements with deterministic short `id`, `tag`, `role`, `label`, `name`, `input_type`, `value`, `href`, and `selector`.

3. **Extract deduplicated links**:
   ```bash
   domdistill links <url-or-html-file> [--filter <substring>] --json
   ```

Pass `-` as the input path to read HTML from stdin.
