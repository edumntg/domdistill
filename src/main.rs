use anyhow::Result;
use clap::{Parser, Subcommand};
use domdistill::distill::{
    distill_markdown_scoped, extract_components, extract_interactive_scoped, extract_links,
    extract_outline, find_components,
};
use domdistill::fetch::load_html;
use std::io::{self, BufWriter, Write};

#[derive(Parser)]
#[command(
    name = "domdistill",
    version,
    about = "Semantic, token-first web extractor and interactive DOM distiller for AI agents"
)]
struct Cli {
    /// Emit machine-readable compact JSON
    #[arg(long, global = true)]
    json: bool,

    /// Execute JavaScript in a fresh Chromium context before extracting the DOM
    #[arg(long, global = true)]
    render: bool,

    /// Wait for a visible CSS match, within the render timeout
    #[arg(long, global = true)]
    wait_for: Option<String>,

    /// Wait for literal rendered text inside --wait-for (default body)
    #[arg(long, global = true)]
    wait_for_text: Option<String>,

    /// Require nonempty rendered text to stay unchanged this many milliseconds
    #[arg(long, global = true)]
    stable_ms: Option<u64>,

    /// Additional delay after DOMContentLoaded or --wait-for (default 0)
    #[arg(long, global = true)]
    settle_ms: Option<u64>,

    /// HTTP or render timeout in seconds
    #[arg(long, global = true, default_value_t = 15)]
    timeout: u64,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Extract clean readable Markdown with strict token budget (full page, CSS selector, or heading section)
    Read {
        /// URL, local HTML file path, or '-' for stdin
        target: String,
        #[arg(long, default_value_t = 2000)]
        max_tokens: usize,
        /// Optional CSS selector to scope extraction to a specific component
        #[arg(long)]
        selector: Option<String>,
        /// Optional heading query to extract only a specific section
        #[arg(long)]
        section: Option<String>,
    },
    /// Extract a specific component (or --all matching components) by CSS selector
    Component {
        target: String,
        #[arg(long)]
        selector: String,
        #[arg(long)]
        all: bool,
        #[arg(long, default_value_t = 1500)]
        max_tokens: usize,
    },
    /// Search for specific components/elements by text, label, id, class, or attribute
    Find {
        target: String,
        #[arg(long)]
        query: String,
        #[arg(long)]
        tag: Option<String>,
        #[arg(long)]
        role: Option<String>,
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
    /// Extract compact heading and landmark outline of a page
    Outline { target: String },
    /// Extract compact short-ID interactive element tree
    Interactive {
        /// URL, local HTML file path, or '-' for stdin
        target: String,
        #[arg(long, default_value_t = 100)]
        max_elements: usize,
        /// Optional CSS selector to scope interactive controls (e.g. a specific form or modal)
        #[arg(long)]
        selector: Option<String>,
    },
    /// Extract deduplicated resolved links
    Links {
        /// URL, local HTML file path, or '-' for stdin
        target: String,
        #[arg(long)]
        filter: Option<String>,
    },
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {:#}", err);
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    if !cli.render
        && (cli.wait_for.is_some()
            || cli.settle_ms.is_some()
            || cli.wait_for_text.is_some()
            || cli.stable_ms.is_some())
    {
        anyhow::bail!("--wait-for, --wait-for-text, --stable-ms and --settle-ms require --render");
    }
    let json = cli.json;
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());

    let load = |target: &str| {
        if cli.render {
            domdistill::render::render_when(
                target,
                cli.timeout,
                cli.wait_for.as_deref(),
                cli.settle_ms.unwrap_or(0),
                cli.wait_for_text.as_deref(),
                cli.stable_ms.unwrap_or(0),
            )
        } else {
            load_html(target, cli.timeout)
        }
    };

    match cli.command {
        Commands::Read {
            target,
            max_tokens,
            selector,
            section,
        } => {
            let doc = load(&target)?;
            let page = distill_markdown_scoped(
                &doc.source,
                doc.base_url.as_ref(),
                &doc.html,
                max_tokens,
                selector.as_deref(),
                section.as_deref(),
            )?;
            if json {
                serde_json::to_writer(&mut out, &page)?;
                writeln!(out)?;
            } else {
                writeln!(out, "{}", page.markdown)?;
            }
        }
        Commands::Component {
            target,
            selector,
            all,
            max_tokens,
        } => {
            let doc = load(&target)?;
            let report = extract_components(
                &doc.source,
                doc.base_url.as_ref(),
                &doc.html,
                &selector,
                all,
                max_tokens,
            )?;
            if json {
                serde_json::to_writer(&mut out, &report)?;
                writeln!(out)?;
            } else {
                for c in &report.components {
                    writeln!(out, "== [{}] {} ({}) ==", c.index, c.tag, c.selector)?;
                    writeln!(out, "{}", c.markdown)?;
                }
            }
        }
        Commands::Find {
            target,
            query,
            tag,
            role,
            limit,
        } => {
            let doc = load(&target)?;
            let report = find_components(
                &doc.source,
                doc.base_url.as_ref(),
                &doc.html,
                &query,
                tag.as_deref(),
                role.as_deref(),
                limit,
            );
            if json {
                serde_json::to_writer(&mut out, &report)?;
                writeln!(out)?;
            } else {
                for m in &report.matches {
                    writeln!(
                        out,
                        "[{}] <{}> {} | \"{}\" | {}",
                        m.id, m.tag, m.selector, m.label, m.snippet
                    )?;
                }
            }
        }
        Commands::Outline { target } => {
            let doc = load(&target)?;
            let outline = extract_outline(&doc.source, &doc.html);
            if json {
                serde_json::to_writer(&mut out, &outline)?;
                writeln!(out)?;
            } else {
                if !outline.title.is_empty() {
                    writeln!(out, "title: {}", outline.title)?;
                }
                for item in &outline.items {
                    writeln!(out, "[{}] {} ({})", item.kind, item.label, item.selector)?;
                }
            }
        }
        Commands::Interactive {
            target,
            max_elements,
            selector,
        } => {
            let doc = load(&target)?;
            let tree = extract_interactive_scoped(
                &doc.source,
                doc.base_url.as_ref(),
                &doc.html,
                max_elements,
                selector.as_deref(),
            )?;
            if json {
                serde_json::to_writer(&mut out, &tree)?;
                writeln!(out)?;
            } else {
                for el in &tree.elements {
                    let kind = match &el.input_type {
                        Some(t) => format!("{}[{}]", el.tag, t),
                        None => el.tag.clone(),
                    };
                    let href_part = el
                        .href
                        .as_deref()
                        .map(|h| format!(" -> {}", h))
                        .unwrap_or_default();
                    let name_part = el
                        .name
                        .as_deref()
                        .map(|n| format!(" name={}", n))
                        .unwrap_or_default();
                    writeln!(
                        out,
                        "[{}] {} \"{}\"{}{}",
                        el.id, kind, el.label, name_part, href_part
                    )?;
                }
            }
        }
        Commands::Links { target, filter } => {
            let doc = load(&target)?;
            let links = extract_links(doc.base_url.as_ref(), &doc.html, filter.as_deref());
            if json {
                serde_json::to_writer(&mut out, &links)?;
                writeln!(out)?;
            } else {
                for l in &links {
                    writeln!(out, "{} -> {}", l.text, l.href)?;
                }
            }
        }
    }

    out.flush()?;
    Ok(())
}
