use anyhow::Result;
use clap::{Parser, Subcommand};
use domdistill::distill::{distill_markdown, extract_interactive, extract_links};
use domdistill::fetch::load_html;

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

    /// HTTP timeout in seconds
    #[arg(long, global = true, default_value_t = 15)]
    timeout: u64,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Extract clean readable Markdown with strict token budget
    Read {
        /// URL, local HTML file path, or '-' for stdin
        target: String,
        #[arg(long, default_value_t = 2000)]
        max_tokens: usize,
    },
    /// Extract compact short-ID interactive element tree
    Interactive {
        /// URL, local HTML file path, or '-' for stdin
        target: String,
        #[arg(long, default_value_t = 100)]
        max_elements: usize,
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
    let json = cli.json;

    match cli.command {
        Commands::Read { target, max_tokens } => {
            let doc = load_html(&target, cli.timeout)?;
            let page = distill_markdown(&doc.source, doc.base_url.as_ref(), &doc.html, max_tokens);
            if json {
                println!("{}", serde_json::to_string(&page)?);
            } else {
                println!("{}", page.markdown);
            }
        }
        Commands::Interactive {
            target,
            max_elements,
        } => {
            let doc = load_html(&target, cli.timeout)?;
            let tree = extract_interactive(
                &doc.source,
                doc.base_url.as_ref(),
                &doc.html,
                max_elements,
            );
            if json {
                println!("{}", serde_json::to_string(&tree)?);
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
                    println!("[{}] {} \"{}\"{}{}", el.id, kind, el.label, name_part, href_part);
                }
            }
        }
        Commands::Links { target, filter } => {
            let doc = load_html(&target, cli.timeout)?;
            let links = extract_links(doc.base_url.as_ref(), &doc.html, filter.as_deref());
            if json {
                println!("{}", serde_json::to_string(&links)?);
            } else {
                for l in &links {
                    println!("{} -> {}", l.text, l.href);
                }
            }
        }
    }

    Ok(())
}
