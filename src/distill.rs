use crate::fetch::resolve_href;
use anyhow::{anyhow, Result};
use scraper::{ElementRef, Html, Node, Selector};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistilledPage {
    pub source: String,
    pub title: String,
    pub raw_html_bytes: usize,
    pub raw_tokens_est: usize,
    pub distilled_bytes: usize,
    pub distilled_tokens_est: usize,
    pub savings_pct: f64,
    pub truncated: bool,
    pub markdown: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractiveElement {
    pub id: usize,
    pub tag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    pub selector: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractiveTree {
    pub source: String,
    pub title: String,
    pub raw_tokens_est: usize,
    pub element_count: usize,
    pub elements: Vec<InteractiveElement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkItem {
    pub text: String,
    pub href: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedComponent {
    pub index: usize,
    pub tag: String,
    pub selector: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, String>,
    pub markdown: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentReport {
    pub source: String,
    pub query_selector: String,
    pub matched_count: usize,
    pub components: Vec<ExtractedComponent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FoundComponent {
    pub id: usize,
    pub tag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    pub selector: String,
    pub label: String,
    pub snippet: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FindReport {
    pub source: String,
    pub query: String,
    pub count: usize,
    pub matches: Vec<FoundComponent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutlineItem {
    pub kind: String, // "h1".."h6", "main", "nav", "form", "table", "article", "section"
    pub label: String,
    pub selector: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageOutline {
    pub source: String,
    pub title: String,
    pub items: Vec<OutlineItem>,
}

const SKIP_TAGS: &[&str] = &[
    "script", "style", "noscript", "svg", "canvas", "iframe", "template", "head",
];

const BOILERPLATE_TAGS: &[&str] = &["nav", "footer", "aside"];

static SEL_TITLE: OnceLock<Selector> = OnceLock::new();
static SEL_MAIN: OnceLock<Selector> = OnceLock::new();
static SEL_ARTICLE: OnceLock<Selector> = OnceLock::new();
static SEL_BODY: OnceLock<Selector> = OnceLock::new();
static SEL_INTERACTIVE: OnceLock<Selector> = OnceLock::new();
static SEL_LINKS: OnceLock<Selector> = OnceLock::new();
static SEL_OUTLINE: OnceLock<Selector> = OnceLock::new();
static SEL_HEADINGS: OnceLock<Selector> = OnceLock::new();

#[inline]
pub fn estimate_tokens(bytes: usize) -> usize {
    bytes.div_ceil(4)
}

/// Fast single-pass SIMD byte pre-filter that removes `<script>...</script>`, `<style>...</style>`,
/// `<svg>...</svg>`, `<noscript>...</noscript>`, and `<!--...-->` comments BEFORE `html5ever`
/// constructs DOM nodes — shrinking typical web page parse work by 70%-90%.
/// When `strip_layout_boilerplate` is true (for `read` without an explicit selector), also strips
/// `<nav>...</nav>`, `<footer>...</footer>`, `<aside>...</aside>`, and `<head>...</head>`.
pub fn prestrip_heavy_html_opts(html: &str, strip_layout_boilerplate: bool) -> String {
    let bytes = html.as_bytes();
    let len = bytes.len();
    let mut out = Vec::with_capacity(len / 3 + 64);
    let mut pos = 0usize;

    while pos < len {
        let Some(lt_off) = memchr::memchr(b'<', &bytes[pos..]) else {
            out.extend_from_slice(&bytes[pos..]);
            break;
        };
        let lt = pos + lt_off;
        out.extend_from_slice(&bytes[pos..lt]);

        let rem = &bytes[lt..];
        // 1. HTML comment <!-- ... -->
        if rem.starts_with(b"<!--") {
            if let Some(end_off) = memchr::memmem::find(&rem[4..], b"-->") {
                pos = lt + 4 + end_off + 3;
                continue;
            } else {
                break;
            }
        }

        // 2. Heavy non-content tags (+ optional layout boilerplate tags)
        if let Some((close_needle, min_open_len)) =
            match_heavy_open_tag(rem, strip_layout_boilerplate)
        {
            if let Some(gt_off) = memchr::memchr(b'>', &rem[min_open_len..]) {
                let after_gt = lt + min_open_len + gt_off + 1;
                if bytes[after_gt - 2] == b'/' && close_needle == b"</svg" {
                    pos = after_gt;
                    continue;
                }
                if let Some(close_end) = find_closing_tag_icase(&bytes[after_gt..], close_needle) {
                    pos = after_gt + close_end;
                    continue;
                }
            }
        }

        out.push(b'<');
        pos = lt + 1;
    }

    String::from_utf8(out).unwrap_or_else(|_| html.to_string())
}

pub fn prestrip_heavy_html(html: &str) -> String {
    prestrip_heavy_html_opts(html, false)
}

#[inline]
fn match_heavy_open_tag(
    rem: &[u8],
    strip_layout_boilerplate: bool,
) -> Option<(&'static [u8], usize)> {
    let check_boundary = |n: usize| -> bool {
        rem.len() > n && matches!(rem[n], b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/')
    };
    if rem.len() > 7 && rem[1..7].eq_ignore_ascii_case(b"script") && check_boundary(7) {
        Some((b"</script", 7))
    } else if rem.len() > 6 && rem[1..6].eq_ignore_ascii_case(b"style") && check_boundary(6) {
        Some((b"</style", 6))
    } else if rem.len() > 4 && rem[1..4].eq_ignore_ascii_case(b"svg") && check_boundary(4) {
        Some((b"</svg", 4))
    } else if rem.len() > 9 && rem[1..9].eq_ignore_ascii_case(b"noscript") && check_boundary(9) {
        Some((b"</noscript", 9))
    } else if strip_layout_boilerplate
        && rem.len() > 4
        && rem[1..4].eq_ignore_ascii_case(b"nav")
        && check_boundary(4)
    {
        Some((b"</nav", 4))
    } else if strip_layout_boilerplate
        && rem.len() > 7
        && rem[1..7].eq_ignore_ascii_case(b"footer")
        && check_boundary(7)
    {
        Some((b"</footer", 7))
    } else if strip_layout_boilerplate
        && rem.len() > 6
        && rem[1..6].eq_ignore_ascii_case(b"aside")
        && check_boundary(6)
    {
        Some((b"</aside", 6))
    } else {
        None
    }
}

#[inline]
fn find_closing_tag_icase(haystack: &[u8], close_prefix_lower: &[u8]) -> Option<usize> {
    // close_prefix_lower starts with b"</", e.g. b"</script"
    let tag_len = close_prefix_lower.len();
    let mut pos = 0usize;
    while pos + tag_len < haystack.len() {
        let off = memchr::memmem::find(&haystack[pos..], b"</")?;
        let idx = pos + off;
        if idx + tag_len < haystack.len()
            && haystack[idx..idx + tag_len].eq_ignore_ascii_case(close_prefix_lower)
        {
            let next_b = haystack[idx + tag_len];
            if matches!(next_b, b'>' | b' ' | b'\t' | b'\n' | b'\r') {
                let gt_off = memchr::memchr(b'>', &haystack[idx + tag_len..])?;
                return Some(idx + tag_len + gt_off + 1);
            }
        }
        pos = idx + 2;
    }
    None
}

fn parse_fast_doc(raw_html: &str) -> Html {
    let stripped = prestrip_heavy_html(raw_html);
    Html::parse_document(&stripped)
}

#[inline]
fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for w in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

// Inline DOM boundaries (including <wbr>) are not word boundaries.
// Keep whitespace that actually exists and separate layout boxes explicitly.
fn separate(out: &mut String) {
    if !out.is_empty() && !out.ends_with(char::is_whitespace) {
        out.push(' ');
    }
}

fn append_text(out: &mut String, text: &str) {
    if text.starts_with(char::is_whitespace) {
        separate(out);
    }
    for (i, word) in text.split_whitespace().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(word);
    }
    if text.ends_with(char::is_whitespace) {
        separate(out);
    }
}

fn boundary(el: ElementRef) -> bool {
    match el.value().attr("data-domdistill-layout") {
        Some("block") => true,
        Some("inline") => false,
        _ => matches!(
            el.value().name(),
            "div"
                | "section"
                | "article"
                | "header"
                | "footer"
                | "main"
                | "p"
                | "li"
                | "ul"
                | "ol"
                | "dl"
                | "dd"
                | "dt"
                | "tr"
                | "td"
                | "th"
                | "br"
                | "button"
                | "fieldset"
                | "form"
                | "address"
        ),
    }
}

fn collect_text_collapsed(el: ElementRef) -> String {
    fn append(el: ElementRef, out: &mut String) {
        for child in el.children() {
            if let Node::Text(t) = child.value() {
                append_text(out, t);
            } else if let Some(inner) = ElementRef::wrap(child) {
                if hidden_here(inner) || SKIP_TAGS.contains(&inner.value().name()) {
                    continue;
                }
                let split = boundary(inner);
                if split {
                    separate(out);
                }
                append(inner, out);
                if split {
                    separate(out);
                }
            }
        }
    }
    let mut out = String::new();
    append(el, &mut out);
    out.truncate(out.trim_end().len());
    out
}

fn extract_title(doc: &Html) -> String {
    let sel = SEL_TITLE.get_or_init(|| Selector::parse("title").unwrap());
    doc.select(sel)
        .next()
        .map(collect_text_collapsed)
        .unwrap_or_default()
}

pub fn distill_markdown(
    source: &str,
    base_url: Option<&Url>,
    html: &str,
    max_tokens: usize,
) -> DistilledPage {
    distill_markdown_scoped(source, base_url, html, max_tokens, None, None).unwrap_or_else(|_| {
        DistilledPage {
            source: source.to_string(),
            title: String::new(),
            raw_html_bytes: html.len(),
            raw_tokens_est: estimate_tokens(html.len()),
            distilled_bytes: 0,
            distilled_tokens_est: 0,
            savings_pct: 100.0,
            truncated: false,
            markdown: String::new(),
        }
    })
}

pub fn distill_markdown_scoped(
    source: &str,
    base_url: Option<&Url>,
    html: &str,
    max_tokens: usize,
    css_selector: Option<&str>,
    section_query: Option<&str>,
) -> Result<DistilledPage> {
    let stripped = prestrip_heavy_html_opts(html, css_selector.is_none());
    // Keep ancestors of main, since any of them can hide the entire subtree.
    let doc = Html::parse_document(&stripped);
    let title = extract_title(&doc);

    let mut out = String::with_capacity(2048);

    if let Some(sel_str) = css_selector {
        let sel = Selector::parse(sel_str)
            .map_err(|e| anyhow!("Invalid CSS selector '{}': {:?}", sel_str, e))?;
        let mut found = false;
        for el in doc.select(&sel).filter(|el| !hidden(*el)) {
            found = true;
            render_element(el, base_url, &mut out, 0, true);
            out.push_str("\n\n");
        }
        if !found {
            anyhow::bail!("No element matched selector '{}'", sel_str);
        }
    } else {
        let root = doc
            .select(SEL_MAIN.get_or_init(|| Selector::parse("main").unwrap()))
            .next()
            .or_else(|| {
                doc.select(SEL_ARTICLE.get_or_init(|| Selector::parse("article").unwrap()))
                    .next()
            })
            .or_else(|| {
                doc.select(SEL_BODY.get_or_init(|| Selector::parse("body").unwrap()))
                    .next()
            })
            .unwrap_or_else(|| doc.root_element());

        if !hidden(root) {
            render_element(root, base_url, &mut out, 0, false);
        }
    }

    let mut cleaned = normalize_blank_lines(&out);

    if !title.is_empty() && css_selector.is_none() && section_query.is_none() {
        let heading=format!("# {title}");
        if cleaned.lines().next()!=Some(heading.as_str()) {
            cleaned=if cleaned.is_empty(){heading}else{format!("{heading}\n\n{cleaned}")};
        }
    }
    if let Some(sec_q) = section_query {
        cleaned = slice_markdown_section(&cleaned, sec_q)?;
    }

    let max_bytes = max_tokens.saturating_mul(4);
    let mut truncated = false;
    let final_md = if cleaned.len() > max_bytes {
        truncated = true;
        truncate_cleanly(&cleaned, max_bytes)
    } else {
        cleaned
    };

    let raw_bytes = html.len();
    let distilled_bytes = final_md.len();
    let savings_pct = if raw_bytes > 0 {
        ((1.0 - (distilled_bytes as f64 / raw_bytes as f64)) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    Ok(DistilledPage {
        source: source.to_string(),
        title,
        raw_html_bytes: raw_bytes,
        raw_tokens_est: estimate_tokens(raw_bytes),
        distilled_bytes,
        distilled_tokens_est: estimate_tokens(distilled_bytes),
        savings_pct: (savings_pct * 10.0).round() / 10.0,
        truncated,
        markdown: final_md,
    })
}

fn normalize_blank_lines(out: &str) -> String {
    let mut cleaned = String::with_capacity(out.len());
    let mut blank_run = 0usize;
    for line in out.lines() {
        let t = line.trim_end();
        if t.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !cleaned.is_empty() {
                cleaned.push('\n');
            }
        } else {
            blank_run = 0;
            cleaned.push_str(t);
            cleaned.push('\n');
        }
    }
    cleaned.trim().to_string()
}

fn truncate_cleanly(cleaned: &str, max_bytes: usize) -> String {
    if let Some(excerpt)=crate::budget::diagnostic_excerpt(cleaned,max_bytes){return excerpt}
    let marker = "\n...[truncated]";
    let marker = if marker.len() <= max_bytes {
        marker
    } else {
        ""
    };
    let max_bytes = max_bytes - marker.len();
    let mut cut = max_bytes.min(cleaned.len());
    while cut > 0 && !cleaned.is_char_boundary(cut) {
        cut -= 1;
    }
    let slice = &cleaned[..cut];
    let clean_cut = slice
        .rfind('\n')
        .filter(|&pos| pos > max_bytes / 2)
        .or_else(|| slice.rfind(' ').filter(|&pos| pos > max_bytes / 2))
        .unwrap_or(cut);
    format!("{}{marker}", cleaned[..clean_cut].trim_end())
}

fn slice_markdown_section(md: &str, query: &str) -> Result<String> {
    let q_lc = query.to_ascii_lowercase();
    let lines: Vec<&str> = md.lines().collect();
    let mut start_idx: Option<(usize, usize)> = None;

    for (idx, &line) in lines.iter().enumerate() {
        if let Some(level) = heading_level(line) {
            let heading_text = line[level..].trim();
            if heading_text.to_ascii_lowercase().contains(&q_lc) {
                start_idx = Some((idx, level));
                break;
            }
        }
    }

    let Some((s_idx, s_level)) = start_idx else {
        let available: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|l| heading_level(l).is_some())
            .take(15)
            .collect();
        anyhow::bail!(
            "Section '{}' not found. Available headings: {:?}",
            query,
            available
        );
    };

    let mut end_idx = lines.len();
    for (idx, &line) in lines.iter().enumerate().skip(s_idx + 1) {
        if let Some(level) = heading_level(line) {
            if level <= s_level {
                end_idx = idx;
                break;
            }
        }
    }

    Ok(lines[s_idx..end_idx].join("\n").trim().to_string())
}

fn heading_level(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut hashes = 0usize;
    while hashes < bytes.len() && bytes[hashes] == b'#' {
        hashes += 1;
    }
    if (1..=6).contains(&hashes) && bytes.get(hashes) == Some(&b' ') {
        Some(hashes)
    } else {
        None
    }
}

#[inline]
fn contains_ascii_icase(haystack: &str, needle_lower: &[u8]) -> bool {
    let hb = haystack.as_bytes();
    if hb.len() < needle_lower.len() {
        return false;
    }
    let first_lo = needle_lower[0];
    let first_hi = first_lo.to_ascii_uppercase();
    let rest = &needle_lower[1..];
    let last = hb.len() - needle_lower.len();
    let mut pos = 0;
    while pos <= last {
        let Some(off) = memchr::memchr2(first_lo, first_hi, &hb[pos..=last]) else {
            return false;
        };
        let idx = pos + off;
        if hb[idx + 1..idx + 1 + rest.len()].eq_ignore_ascii_case(rest) {
            return true;
        }
        pos = idx + 1;
    }
    false
}

#[inline]
fn hidden_here(el: ElementRef) -> bool {
    let val = el.value();
    if val.attr("hidden").is_some()
        || val
            .attr("aria-hidden")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
        || val.name() == "template"
        || (val.name() == "input"
            && val
                .attr("type")
                .is_some_and(|v| v.eq_ignore_ascii_case("hidden")))
    {
        return true;
    }
    val.attr("style").is_some_and(|style| {
        style.split(';').any(|decl| {
            let Some((key, value)) = decl.split_once(':') else {
                return false;
            };
            let value = value.split('!').next().unwrap_or("").trim();
            (key.trim().eq_ignore_ascii_case("display") && value.eq_ignore_ascii_case("none"))
                || (key.trim().eq_ignore_ascii_case("visibility")
                    && value.eq_ignore_ascii_case("hidden"))
        })
    })
}

fn hidden(el: ElementRef) -> bool {
    hidden_here(el) || el.ancestors().filter_map(ElementRef::wrap).any(hidden_here)
}

fn visible_text(el: ElementRef<'_>) -> impl Iterator<Item = &str> {
    el.descendants().filter_map(|node| {
        let Node::Text(text) = node.value() else {
            return None;
        };
        if node
            .ancestors()
            .filter_map(ElementRef::wrap)
            .any(hidden_here)
        {
            return None;
        }
        Some(text.text.as_ref())
    })
}

#[inline]
fn is_boilerplate_element(el: ElementRef, allow_root_boilerplate: bool) -> bool {
    let val = el.value();
    let tag = val.name();
    if SKIP_TAGS.contains(&tag) {
        return true;
    }
    if !allow_root_boilerplate && BOILERPLATE_TAGS.contains(&tag) {
        return true;
    }
    if hidden_here(el) {
        return true;
    }
    if !allow_root_boilerplate {
        if let Some(class) = val.attr("class") {
            if contains_ascii_icase(class, b"cookie")
                || contains_ascii_icase(class, b"advertisement")
                || contains_ascii_icase(class, b"sidebar")
            {
                return true;
            }
        }
    }
    false
}

fn render_element(
    el: ElementRef,
    base_url: Option<&Url>,
    out: &mut String,
    depth: usize,
    allow_root_boilerplate: bool,
) {
    if is_boilerplate_element(el, allow_root_boilerplate) {
        return;
    }

    let tag = el.value().name();
    match tag {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = (tag.as_bytes()[1] - b'0') as usize;
            let text = collect_text_collapsed(el);
            if !text.is_empty() {
                out.push('\n');
                for _ in 0..level {
                    out.push('#');
                }
                out.push(' ');
                out.push_str(&text);
                out.push_str("\n\n");
            }
            return;
        }
        "pre" => {
            let code: String = visible_text(el).collect();
            let trimmed = code.trim();
            if !trimmed.is_empty() {
                out.push_str("\n```\n");
                out.push_str(trimmed);
                out.push_str("\n```\n\n");
            }
            return;
        }
        "code" => {
            let code = collect_text_collapsed(el);
            if !code.is_empty() {
                out.push('`');
                out.push_str(&code);
                out.push('`');
            }
            return;
        }
        "a" => {
            let text = collect_text_collapsed(el);
            if text.is_empty() {
                return;
            }
            if let Some(href) = el.value().attr("href") {
                let resolved = resolve_href(base_url, href);
                if !resolved.is_empty()
                    && !(resolved.len() >= 11
                        && resolved.as_bytes()[..11].eq_ignore_ascii_case(b"javascript:"))
                {
                    out.push('[');
                    out.push_str(&text);
                    out.push_str("](");
                    out.push_str(&resolved);
                    out.push(')');
                    return;
                }
            }
            out.push_str(&text);
            return;
        }
        "li" => {
            for _ in 0..depth.saturating_sub(1) {
                out.push_str("  ");
            }
            out.push_str("- ");
            render_children(el, base_url, out, depth + 1);
            out.push('\n');
            return;
        }
        "p" | "blockquote" | "tr" => {
            if tag == "blockquote" {
                out.push_str("> ");
            }
            render_children(el, base_url, out, depth);
            out.push_str("\n\n");
            return;
        }
        "td" | "th" => {
            let text = collect_text_collapsed(el);
            out.push_str("| ");
            out.push_str(&text);
            out.push(' ');
            return;
        }
        "br" => {
            out.push('\n');
            return;
        }
        _ => {}
    }

    render_children(el, base_url, out, depth);
}

fn render_children(el: ElementRef, base_url: Option<&Url>, out: &mut String, depth: usize) {
    for child in el.children() {
        match child.value() {
            Node::Text(t) => append_text(out, t),
            Node::Element(_) => {
                if let Some(child_el) = ElementRef::wrap(child) {
                    if is_boilerplate_element(child_el, false) {
                        continue;
                    }
                    let split = boundary(child_el);
                    if split {
                        separate(out);
                    }
                    render_element(child_el, base_url, out, depth, false);
                    if split {
                        separate(out);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Extract one or all specific components matching a CSS selector.
pub fn extract_components(
    source: &str,
    base_url: Option<&Url>,
    html: &str,
    selector_str: &str,
    all: bool,
    max_tokens: usize,
) -> Result<ComponentReport> {
    let doc = parse_fast_doc(html);
    let sel = Selector::parse(selector_str)
        .map_err(|e| anyhow!("Invalid CSS selector '{}': {:?}", selector_str, e))?;

    let mut components = Vec::new();
    let max_bytes = max_tokens.saturating_mul(4);

    for (idx, el) in doc.select(&sel).filter(|el| !hidden(*el)).enumerate() {
        if !all && idx > 0 {
            break;
        }
        let mut attrs = BTreeMap::new();
        for (k, v) in el.value().attrs() {
            if matches!(
                k,
                "id" | "class" | "name" | "role" | "type" | "href" | "action" | "method"
                    | "aria-label" | "placeholder" | "data-testid"
            ) {
                attrs.insert(k.to_string(), v.to_string());
            }
        }
        let mut md = String::new();
        render_element(el, base_url, &mut md, 0, true);
        let cleaned = normalize_blank_lines(&md);
        let final_md = if cleaned.len() > max_bytes {
            truncate_cleanly(&cleaned, max_bytes)
        } else {
            cleaned
        };

        components.push(ExtractedComponent {
            index: idx + 1,
            tag: el.value().name().to_string(),
            selector: build_unique_selector(el),
            attributes: attrs,
            markdown: final_md,
        });
    }

    if components.is_empty() {
        anyhow::bail!("No component matched selector '{}'", selector_str);
    }

    Ok(ComponentReport {
        source: source.to_string(),
        query_selector: selector_str.to_string(),
        matched_count: components.len(),
        components,
    })
}

/// Search for specific components/elements matching a text/attribute query (with optional tag/role filters).
pub fn find_components(
    source: &str,
    base_url: Option<&Url>,
    html: &str,
    query: &str,
    tag_filter: Option<&str>,
    role_filter: Option<&str>,
    limit: usize,
) -> FindReport {
    let doc = parse_fast_doc(html);
    let q_lc = query.to_ascii_lowercase();
    let q_bytes = q_lc.as_bytes();

    let mut matches = Vec::new();

    for node in doc.tree.nodes() {
        if matches.len() >= limit {
            break;
        }
        let Some(el) = ElementRef::wrap(node) else {
            continue;
        };
        let val = el.value();
        let tag = val.name();
        if matches!(tag, "html" | "body" | "head" | "script" | "style" | "noscript" | "svg") {
            continue;
        }
        if hidden(el) {
            continue;
        }
        if let Some(tf) = tag_filter {
            if !tag.eq_ignore_ascii_case(tf) {
                continue;
            }
        }
        let role = val.attr("role");
        if let Some(rf) = role_filter {
            let role_ok = role.map(|r| r.eq_ignore_ascii_case(rf)).unwrap_or(false)
                || (rf.eq_ignore_ascii_case("button") && tag == "button")
                || (rf.eq_ignore_ascii_case("link") && tag == "a");
            if !role_ok {
                continue;
            }
        }

        // Check direct attributes first (id, name, aria-label, placeholder, title, class, data-testid, href)
        let attr_hit = [
            "id",
            "name",
            "aria-label",
            "placeholder",
            "title",
            "class",
            "data-testid",
            "href",
        ]
        .iter()
        .filter_map(|k| val.attr(k))
        .any(|v| contains_ascii_icase(v, q_bytes));

        // Direct own text (avoid matching huge outer wrapper <div>s unless they carry the matching attribute!)
        let direct_text = collect_direct_text(el);
        let text_hit = !direct_text.is_empty() && contains_ascii_icase(&direct_text, q_bytes);

        if !attr_hit && !text_hit {
            continue;
        }

        let full_text = if !direct_text.is_empty() {
            direct_text
        } else {
            collect_text_collapsed(el)
        };

        let label = val
            .attr("aria-label")
            .or_else(|| val.attr("placeholder"))
            .or_else(|| val.attr("title"))
            .map(collapse_ws)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| truncate_chars(&full_text, 80));

        let snippet = truncate_chars(&full_text, 140);
        let href = val
            .attr("href")
            .map(|h| resolve_href(base_url, h))
            .filter(|h| !h.is_empty());

        matches.push(FoundComponent {
            id: matches.len() + 1,
            tag: tag.to_string(),
            role: role.map(|s| s.to_string()),
            selector: build_unique_selector(el),
            label,
            snippet,
            href,
        });
    }

    FindReport {
        source: source.to_string(),
        query: query.to_string(),
        count: matches.len(),
        matches,
    }
}

/// Extract structural page outline (headings + major semantic landmarks & forms/tables).
pub fn extract_outline(source: &str, html: &str) -> PageOutline {
    let doc = parse_fast_doc(html);
    let title = extract_title(&doc);
    let sel = SEL_OUTLINE.get_or_init(|| {
        Selector::parse("h1, h2, h3, h4, h5, h6, main, nav, article, section[id], form, table")
            .unwrap()
    });
    let _ = &SEL_HEADINGS;

    let mut items = Vec::new();
    for el in doc.select(sel) {
        if hidden(el) {
            continue;
        }
        let tag = el.value().name().to_string();
        let label = if tag.starts_with('h') && tag.len() == 2 {
            collect_text_collapsed(el)
        } else {
            el.value()
                .attr("aria-label")
                .or_else(|| el.value().attr("id"))
                .or_else(|| el.value().attr("name"))
                .or_else(|| el.value().attr("action"))
                .map(collapse_ws)
                .unwrap_or_else(|| truncate_chars(&collect_text_collapsed(el), 60))
        };
        if label.is_empty() && tag.starts_with('h') {
            continue;
        }
        items.push(OutlineItem {
            kind: tag,
            label,
            selector: build_unique_selector(el),
        });
    }

    PageOutline {
        source: source.to_string(),
        title,
        items,
    }
}

fn collect_direct_text(el: ElementRef) -> String {
    let mut out = String::new();
    for child in el.children() {
        if let Node::Text(t) = child.value() {
            for w in t.split_whitespace() {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(w);
            }
        }
    }
    out
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.len() <= max_chars {
        return s.to_string();
    }
    let mut out = String::with_capacity(max_chars + 3);
    for (idx, ch) in s.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

pub fn extract_interactive(
    source: &str,
    base_url: Option<&Url>,
    html: &str,
    max_elements: usize,
) -> InteractiveTree {
    extract_interactive_scoped(source, base_url, html, max_elements, None).unwrap_or_else(|_| {
        InteractiveTree {
            source: source.to_string(),
            title: String::new(),
            raw_tokens_est: estimate_tokens(html.len()),
            element_count: 0,
            elements: Vec::new(),
        }
    })
}

pub fn extract_interactive_scoped(
    source: &str,
    base_url: Option<&Url>,
    html: &str,
    max_elements: usize,
    scope_selector: Option<&str>,
) -> Result<InteractiveTree> {
    let doc = parse_fast_doc(html);
    let title = extract_title(&doc);
    let mut elements = Vec::new();

    if let Some(scope_str) = scope_selector {
        let scope_sel = Selector::parse(scope_str)
            .map_err(|e| anyhow!("Invalid CSS selector '{}': {:?}", scope_str, e))?;
        let sel = SEL_INTERACTIVE.get_or_init(|| {
            Selector::parse(
                "a[href], button, input, textarea, select, [role='button'], [role='link'], [role='textbox']",
            )
            .unwrap()
        });
        for root in doc.select(&scope_sel) {
            for el in root.select(sel) {
                if elements.len() >= max_elements {
                    break;
                }
                push_interactive_el(el, base_url, &mut elements);
            }
        }
    } else {
        // Direct single-pass tree traversal avoids CSS selector engine overhead (8 selectors x N nodes)!
        for node in doc.tree.nodes() {
            if elements.len() >= max_elements {
                break;
            }
            let Some(el) = ElementRef::wrap(node) else {
                continue;
            };
            let val = el.value();
            let is_match = match val.name() {
                "a" => val.attr("href").is_some(),
                "button" | "input" | "textarea" | "select" => true,
                _ => matches!(val.attr("role"), Some("button" | "link" | "textbox")),
            };
            if is_match {
                push_interactive_el(el, base_url, &mut elements);
            }
        }
    }

    Ok(InteractiveTree {
        source: source.to_string(),
        title,
        raw_tokens_est: estimate_tokens(html.len()),
        element_count: elements.len(),
        elements,
    })
}

fn push_interactive_el(
    el: ElementRef,
    base_url: Option<&Url>,
    elements: &mut Vec<InteractiveElement>,
) {
    let val = el.value();
    let tag = val.name();
    let input_type = val.attr("type");
    if hidden(el)
        || el
            .ancestors()
            .filter_map(ElementRef::wrap)
            .chain(std::iter::once(el))
            .any(|e| e.value().attr("inert").is_some())
    {
        return;
    }

    let label = val
        .attr("aria-label")
        .or_else(|| val.attr("placeholder"))
        .or_else(|| val.attr("title"))
        .map(collapse_ws)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| collect_text_collapsed(el));

    let href = val
        .attr("href")
        .map(|h| resolve_href(base_url, h))
        .filter(|h| {
            !h.is_empty()
                && !(h.len() >= 11 && h.as_bytes()[..11].eq_ignore_ascii_case(b"javascript:"))
        });

    if tag == "a" && label.is_empty() && href.is_none() {
        return;
    }

    let id = elements.len() + 1;
    let selector = build_unique_selector(el);
    elements.push(InteractiveElement {
        id,
        tag: tag.to_string(),
        role: val.attr("role").map(|s| s.to_string()),
        label,
        name: val.attr("name").map(|s| s.to_string()),
        input_type: input_type.map(|s| s.to_string()),
        value: val
            .attr("value")
            .filter(|_| !input_type.is_some_and(|t| t.eq_ignore_ascii_case("password")))
            .map(str::to_owned),
        checked: input_type
            .filter(|t| t.eq_ignore_ascii_case("checkbox") || t.eq_ignore_ascii_case("radio"))
            .map(|_| val.attr("checked").is_some()),
        disabled: (val.attr("disabled").is_some()
            || val.attr("aria-disabled").is_some_and(|v| v.eq_ignore_ascii_case("true")))
        .then_some(true),
        href,
        selector,
    });
}

// Use compact, CSS-safe IDs where available. Structural fallback avoids
// accidentally selecting a sibling with the same class, name or input type.
fn build_unique_selector(el: ElementRef) -> String {
    let mut path = Vec::new();
    for node in std::iter::once(el).chain(el.ancestors().filter_map(ElementRef::wrap)) {
        let tag = node.value().name();
        if let Some(id) = node.value().attr("id") {
            if id.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                path.push(format!("#{id}"));
                break;
            }
        }
        let index = 1 + node
            .prev_siblings()
            .filter_map(ElementRef::wrap)
            .filter(|s| s.value().name() == tag)
            .count();
        path.push(format!("{tag}:nth-of-type({index})"));
    }
    path.reverse();
    path.join(" > ")
}

pub fn extract_links(base_url: Option<&Url>, html: &str, filter: Option<&str>) -> Vec<LinkItem> {
    let doc = parse_fast_doc(html);
    let _ = &SEL_LINKS;
    let mut seen = HashSet::with_capacity(64);
    let mut links = Vec::new();
    let filter_lc = filter.map(|f| f.to_ascii_lowercase());
    let filter_bytes = filter_lc.as_deref().map(|s| s.as_bytes());

    for node in doc.tree.nodes() {
        let Some(el) = ElementRef::wrap(node) else {
            continue;
        };
        if el.value().name() != "a" || hidden(el) {
            continue;
        }
        let Some(href) = el.value().attr("href") else {
            continue;
        };
        let resolved = resolve_href(base_url, href);
        if resolved.is_empty()
            || resolved.starts_with('#')
            || (resolved.len() >= 11
                && resolved.as_bytes()[..11].eq_ignore_ascii_case(b"javascript:"))
        {
            continue;
        }
        let text = collect_text_collapsed(el);
        if let Some(fb) = filter_bytes {
            if !contains_ascii_icase(&resolved, fb) && !contains_ascii_icase(&text, fb) {
                continue;
            }
        }
        if seen.insert(resolved.clone()) {
            links.push(LinkItem {
                text,
                href: resolved,
            });
        }
    }

    links
}
