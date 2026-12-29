"""Bundled optional renderer. JSON crosses stdin/stdout, never shell interpolation."""
import asyncio
import json
import os
import sys

try:
    from playwright.async_api import async_playwright, TimeoutError as BrowserTimeout
except ImportError:
    sys.exit("Rendering requires Playwright. Install it in the DOMDISTILL_PYTHON environment "
             "and run python -m playwright install chromium.")


# Preserve structure (including hidden siblings) for selectors. Operate on a
# detached clone so observers on the page cannot react to our annotations.
SNAPSHOT = r"""() => {
    const root = document.documentElement;
    const copy = root.cloneNode(true);
    const originals = [root, ...root.querySelectorAll('*')];
    const clones = [copy, ...copy.querySelectorAll('*')];
    for (let i = 0; i < originals.length; i++) {
        const el = originals[i], dst = clones[i];
        if (el === document.head || document.head?.contains(el)) continue;
        const style = getComputedStyle(el);
        if (style.display === 'none' || style.visibility === 'hidden' ||
            style.visibility === 'collapse' || style.contentVisibility === 'hidden' ||
            style.opacity === '0' || (el.matches('dialog') && !el.open)) {
            dst.setAttribute('hidden', '');
        }
        // Flex and grid children can be blockified even when the original
        // markup uses adjacent spans without literal whitespace.
        if (['block', 'flex', 'grid', 'list-item', 'table-cell'].includes(style.display)) {
            dst.setAttribute('data-domdistill-layout', 'block');
        } else if (style.display === 'inline' && el.matches('div,section,p,button')) {
            dst.setAttribute('data-domdistill-layout', 'inline');
        }
        // cloneNode / outerHTML omit live form properties changed by scripts.
        if (el.matches('input[type=password],input[type=hidden],input[type=file]')) {
            dst.removeAttribute('value');
        } else if (el.matches('input,textarea,select')) {
            if (el.value || el.hasAttribute('value')) dst.setAttribute('value', el.value);
            if (el.matches('textarea')) dst.textContent = el.value;
        }
        if (el.matches('input[type=checkbox],input[type=radio]')) {
            dst.toggleAttribute('checked', el.checked);
        }
        if (el.matches(':disabled')) dst.setAttribute('disabled', '');
        if (el.matches('option')) dst.toggleAttribute('selected', el.selected);
        if (el.matches('input,button,textarea,select') && !el.hasAttribute('aria-label')) {
            const label = Array.from(el.labels || [], l => l.innerText.trim()).join(' ').trim();
            if (label) dst.setAttribute('aria-label', label);
        }
    }
    return {html: copy.outerHTML, base: document.baseURI, url: location.href};
}"""


# Poll only the selected text. A spinner elsewhere must not keep this wait alive.
# Retain the identity and last change time of each matching element separately.
WAIT_CONTENT = r"""async ({selector, text, stableMs}) => {
    const normalize = s => s.replace(/\s+/g, ' ').trim();
    const needle = normalize(text || '');
    let previous = new Map();
    while (true) {
        const next = new Map();
        for (const el of document.querySelectorAll(selector || 'body')) {
            if (!el.checkVisibility({opacityProperty:true, visibilityProperty:true}) ||
                el.closest('[hidden], [aria-hidden="true" i], [aria-busy="true" i]')) continue;
            const current = normalize(el.innerText || '');
            if (!current || !current.includes(needle)) continue;
            const last = previous.get(el);
            const now = performance.now();
            const since = last?.current === current ? last.since : now;
            if (now - since >= stableMs) return;
            next.set(el, {current, since});
        }
        previous = next;
        await new Promise(resolve => setTimeout(resolve, 40));
    }
}"""


async def snapshot(options):
    async with async_playwright() as pw:
        browser = await pw.chromium.launch(
            headless=True, chromium_sandbox=True,
            executable_path=os.environ.get("DOMDISTILL_CHROME") or None,
        )
        try:
            page = await browser.new_page(accept_downloads=False)
            page.set_default_timeout(options["timeout"] * 1000)
            if options["url"]:
                response = await page.goto(options["url"], wait_until="domcontentloaded")
                if response and response.status >= 400:
                    raise ValueError(f"HTTP {response.status} loading page")
            else:
                await page.set_content(options["html"], wait_until="domcontentloaded")
            selector = options["selector"]
            if options["text"] or options["stable_ms"]:
                await page.evaluate(WAIT_CONTENT, {
                    "selector": selector, "text": options["text"], "stableMs": options["stable_ms"],
                })
            elif selector:
                # CSS only. Keep selector data out of the JavaScript source.
                await page.wait_for_function(
                    """selector => Array.from(document.querySelectorAll(selector)).some(el =>
                        el.checkVisibility({opacityProperty:true, visibilityProperty:true}) &&
                        !el.closest('[hidden], [aria-hidden="true" i]'))""",
                    arg=selector,
                )
            if options["settle_ms"]:
                await page.wait_for_timeout(options["settle_ms"])
            return await page.evaluate(SNAPSHOT)
        finally:
            await browser.close()


async def main():
    options = json.load(sys.stdin)
    try:
        result = await asyncio.wait_for(snapshot(options), timeout=options["timeout"])
    except (asyncio.TimeoutError, BrowserTimeout):
        target = options["selector"] or "page"
        if options["text"] or options["stable_ms"]:
            target += " (rendered text)"
        sys.exit(f"Render timeout after {options['timeout']}s waiting for {target!r}")
    except Exception as error:
        sys.exit(f"Render failed: {error}")
    json.dump(result, sys.stdout, ensure_ascii=False)


asyncio.run(main())
