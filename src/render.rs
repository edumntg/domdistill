//! Optional, isolated Chromium snapshot. Static extraction has no Python dependency.
use crate::fetch::FetchedDoc;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use url::Url;

#[derive(Deserialize)]
struct Snapshot {
    html: String,
    base: String,
    url: String,
}

pub fn render(
    target: &str,
    timeout: u64,
    selector: Option<&str>,
    settle_ms: u64,
) -> Result<FetchedDoc> {
    render_when(target, timeout, selector, settle_ms, None, 0)
}

pub fn render_when(
    target: &str,
    timeout: u64,
    selector: Option<&str>,
    settle_ms: u64,
    wait_text: Option<&str>,
    stable_ms: u64,
) -> Result<FetchedDoc> {
    if wait_text.is_some_and(|s| s.trim().is_empty()) {
        bail!("--wait-for-text requires nonempty text");
    }
    if stable_ms > 0 && stable_ms.saturating_add(settle_ms) >= timeout.saturating_mul(1000) {
        bail!("--stable-ms and --settle-ms together must fit within the render timeout");
    }
    if timeout == 0 || settle_ms >= timeout.saturating_mul(1000) {
        bail!("Rendering requires a positive timeout longer than --settle-ms");
    }
    if selector.is_some_and(|s| s.trim().is_empty()) {
        bail!("--wait-for requires a nonempty CSS selector");
    }
    let mut html = String::new();
    let url = if target == "-" {
        io::stdin().read_to_string(&mut html)?;
        String::new()
    } else if target.starts_with("http://") || target.starts_with("https://") {
        Url::parse(target)?.to_string()
    } else {
        let file = Path::new(target)
            .canonicalize()
            .context("Cannot open HTML file")?;
        if !file.is_file() {
            bail!("Expected an HTML file");
        }
        Url::from_file_path(file)
            .map_err(|_| anyhow::anyhow!("Invalid file path"))?
            .to_string()
    };
    let python = std::env::var_os("DOMDISTILL_PYTHON").unwrap_or_else(|| "python3".into());
    let mut child = Command::new(python)
        .args(["-I", "-c", include_str!("render.py")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context(
            "Cannot start renderer. Set DOMDISTILL_PYTHON to a Python interpreter with Playwright",
        )?;
    let options = serde_json::json!({ "url":url, "html":html, "timeout":timeout,
                                     "selector":selector, "settle_ms":settle_ms, "text":wait_text, "stable_ms":stable_ms });
    let write = child
        .stdin
        .take()
        .unwrap()
        .write_all(options.to_string().as_bytes());
    let output = child.wait_with_output()?;
    if !output.status.success() {
        bail!(
            "Chromium renderer: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    write?;
    let page: Snapshot =
        serde_json::from_slice(&output.stdout).context("Invalid browser snapshot")?;
    Ok(FetchedDoc {
        source: if target == "-" {
            "stdin".into()
        } else if url.starts_with("file:") {
            target.to_owned()
        } else {
            page.url
        },
        base_url: Url::parse(&page.base)
            .ok()
            .filter(|u| !u.cannot_be_a_base()),
        html: page.html,
    })
}
