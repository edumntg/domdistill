use crate::fetch::resolve_href;
use scraper::{ElementRef, Html, Node, Selector};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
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

const SKIP_TAGS: &[&str] = &[
    "script", "style", "noscript", "svg", "canvas", "iframe", "template", "head",
];

const BOILERPLATE_TAGS: &[&str] = &["nav", "footer", "aside"];

pub fn estimate_tokens(bytes: usize) -> usize {
    bytes.div_ceil(4)
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_title(doc: &Html) -> String {
    let sel = Selector::parse("title").unwrap();
    doc.select(&sel)
        .next()
        .map(|el| collapse_ws(&el.text().collect::<String>()))
        .unwrap_or_default()
}

pub fn distill_markdown(
    source: &str,
    base_url: Option<&Url>,
    html: &str,
    max_tokens: usize,
) -> DistilledPage {
    let doc = Html::parse_document(html);
    let title = extract_title(&doc);

    // Prefer <main> or <article>, else <body>, else root
    let root = ["main", "article", "body"]
        .iter()
        .find_map(|s| Selector::parse(s).ok().and_then(|sel| doc.select(&sel).next()))
        .unwrap_or_else(|| doc.root_element());

    let mut out = String::new();
    if !title.is_empty() {
        out.push_str("# ");
        out.push_str(&title);
        out.push_str("\n\n");
    }

    render_element(root, base_url, &mut out, 0);

    // Normalize excessive blank lines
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
    let cleaned = cleaned.trim().to_string();

    let max_bytes = max_tokens.saturating_mul(4).max(64);
    let mut truncated = false;
    let final_md = if cleaned.len() > max_bytes {
        truncated = true;
        let mut cut = max_bytes;
        while cut > 0 && !cleaned.is_char_boundary(cut) {
            cut -= 1;
        }
        // Prefer cutting cleanly at a newline or word boundary so words/links aren't sliced in half
        let slice = &cleaned[..cut];
        let clean_cut = slice
            .rfind('\n')
            .filter(|&pos| pos > max_bytes / 2)
            .or_else(|| slice.rfind(' ').filter(|&pos| pos > max_bytes / 2))
            .unwrap_or(cut);
        format!("{}\n...[truncated]", cleaned[..clean_cut].trim_end())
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

    DistilledPage {
        source: source.to_string(),
        title,
        raw_html_bytes: raw_bytes,
        raw_tokens_est: estimate_tokens(raw_bytes),
        distilled_bytes,
        distilled_tokens_est: estimate_tokens(distilled_bytes),
        savings_pct: (savings_pct * 10.0).round() / 10.0,
        truncated,
        markdown: final_md,
    }
}

fn is_boilerplate_element(el: ElementRef) -> bool {
    let tag = el.value().name();
    if SKIP_TAGS.contains(&tag) || BOILERPLATE_TAGS.contains(&tag) {
        return true;
    }
    if let Some(aria) = el.value().attr("aria-hidden") {
        if aria == "true" {
            return true;
        }
    }
    if let Some(style) = el.value().attr("style") {
        let s = style.to_ascii_lowercase().replace(' ', "");
        if s.contains("display:none") || s.contains("visibility:hidden") {
            return true;
        }
    }
    if let Some(class) = el.value().attr("class") {
        let c = class.to_ascii_lowercase();
        if c.contains("cookie") || c.contains("advertisement") || c.contains("sidebar") {
            return true;
        }
    }
    false
}

fn render_element(el: ElementRef, base_url: Option<&Url>, out: &mut String, depth: usize) {
    if is_boilerplate_element(el) {
        return;
    }

    let tag = el.value().name();
    match tag {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = tag[1..].parse::<usize>().unwrap_or(2);
            let text = collapse_ws(&el.text().collect::<String>());
            if !text.is_empty() {
                out.push('\n');
                out.push_str(&"#".repeat(level));
                out.push(' ');
                out.push_str(&text);
                out.push_str("\n\n");
            }
            return;
        }
        "pre" => {
            let code = el.text().collect::<String>();
            let trimmed = code.trim();
            if !trimmed.is_empty() {
                out.push_str("\n```\n");
                out.push_str(trimmed);
                out.push_str("\n```\n\n");
            }
            return;
        }
        "code" => {
            let code = collapse_ws(&el.text().collect::<String>());
            if !code.is_empty() {
                out.push('`');
                out.push_str(&code);
                out.push('`');
            }
            return;
        }
        "a" => {
            let text = collapse_ws(&el.text().collect::<String>());
            if text.is_empty() {
                return;
            }
            if let Some(href) = el.value().attr("href") {
                let resolved = resolve_href(base_url, href);
                if !resolved.is_empty() && !resolved.starts_with("javascript:") {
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
            out.push_str(&"  ".repeat(depth.saturating_sub(1)));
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
            let text = collapse_ws(&el.text().collect::<String>());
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
            Node::Text(t) => {
                let txt = collapse_ws(t);
                if !txt.is_empty() {
                    if !out.is_empty() && !out.ends_with([' ', '\n', '(', '[', '`', '>']) {
                        out.push(' ');
                    }
                    out.push_str(&txt);
                }
            }
            Node::Element(_) => {
                if let Some(child_el) = ElementRef::wrap(child) {
                    render_element(child_el, base_url, out, depth);
                }
            }
            _ => {}
        }
    }
}

pub fn extract_interactive(
    source: &str,
    base_url: Option<&Url>,
    html: &str,
    max_elements: usize,
) -> InteractiveTree {
    let doc = Html::parse_document(html);
    let title = extract_title(&doc);
    let sel = Selector::parse(
        "a[href], button, input, textarea, select, [role='button'], [role='link'], [role='textbox']",
    )
    .unwrap();

    let mut elements = Vec::new();
    for el in doc.select(&sel) {
        if elements.len() >= max_elements {
            break;
        }
        let tag = el.value().name().to_string();
        let input_type = el.value().attr("type").map(|s| s.to_string());
        if tag == "input" && input_type.as_deref() == Some("hidden") {
            continue;
        }
        if el.value().attr("aria-hidden") == Some("true") {
            continue;
        }

        let label = el
            .value()
            .attr("aria-label")
            .or_else(|| el.value().attr("placeholder"))
            .or_else(|| el.value().attr("title"))
            .map(collapse_ws)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| collapse_ws(&el.text().collect::<String>()));

        let href = el
            .value()
            .attr("href")
            .map(|h| resolve_href(base_url, h))
            .filter(|h| !h.is_empty() && !h.starts_with("javascript:"));

        if tag == "a" && label.is_empty() && href.is_none() {
            continue;
        }

        let id = elements.len() + 1;
        let selector = build_selector(el);
        elements.push(InteractiveElement {
            id,
            tag,
            role: el.value().attr("role").map(|s| s.to_string()),
            label,
            name: el.value().attr("name").map(|s| s.to_string()),
            input_type,
            value: el.value().attr("value").map(|s| s.to_string()),
            href,
            selector,
        });
    }

    InteractiveTree {
        source: source.to_string(),
        title,
        raw_tokens_est: estimate_tokens(html.len()),
        element_count: elements.len(),
        elements,
    }
}

fn build_selector(el: ElementRef) -> String {
    let tag = el.value().name();
    if let Some(id) = el.value().attr("id") {
        if !id.is_empty() {
            return format!("#{}", id);
        }
    }
    if let Some(name) = el.value().attr("name") {
        if !name.is_empty() {
            return format!("{}[name=\"{}\"]", tag, name);
        }
    }
    if let Some(t) = el.value().attr("type") {
        return format!("{}[type=\"{}\"]", tag, t);
    }
    tag.to_string()
}

pub fn extract_links(
    base_url: Option<&Url>,
    html: &str,
    filter: Option<&str>,
) -> Vec<LinkItem> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("a[href]").unwrap();
    let mut seen = HashSet::new();
    let mut links = Vec::new();
    let filter_lc = filter.map(|f| f.to_ascii_lowercase());

    for el in doc.select(&sel) {
        let Some(href) = el.value().attr("href") else {
            continue;
        };
        let resolved = resolve_href(base_url, href);
        if resolved.is_empty() || resolved.starts_with('#') || resolved.starts_with("javascript:") {
            continue;
        }
        let text = collapse_ws(&el.text().collect::<String>());
        if let Some(ref f) = filter_lc {
            if !resolved.to_ascii_lowercase().contains(f) && !text.to_ascii_lowercase().contains(f) {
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
