use anyhow::{Context, Result};
use std::fs;
use std::io::{self, Read};
use std::time::Duration;
use url::Url;

pub struct FetchedDoc {
    pub source: String,
    pub base_url: Option<Url>,
    pub html: String,
}

pub fn load_html(target: &str, timeout_secs: u64) -> Result<FetchedDoc> {
    if target == "-" {
        let mut html = String::new();
        io::stdin().read_to_string(&mut html)?;
        return Ok(FetchedDoc {
            source: "stdin".to_string(),
            base_url: None,
            html,
        });
    }

    if target.starts_with("http://") || target.starts_with("https://") {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(timeout_secs))
            .user_agent("domdistill/0.1 (AI-Agent-Reader)")
            .build();
        let resp = agent
            .get(target)
            .call()
            .with_context(|| format!("HTTP request failed for '{}'", target))?;
        let final_url = resp.get_url().to_string();
        let base_url = Url::parse(&final_url).ok();
        let html = resp
            .into_string()
            .with_context(|| format!("Failed to read HTTP body from '{}'", target))?;
        return Ok(FetchedDoc {
            source: final_url,
            base_url,
            html,
        });
    }

    let html = fs::read_to_string(target)
        .with_context(|| format!("Failed to read HTML file '{}'", target))?;
    Ok(FetchedDoc {
        source: target.to_string(),
        base_url: None,
        html,
    })
}

pub fn resolve_href(base: Option<&Url>, href: &str) -> String {
    let trimmed = href.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("javascript:") {
        return trimmed.to_string();
    }
    if let Some(b) = base {
        if let Ok(joined) = b.join(trimmed) {
            return joined.to_string();
        }
    }
    trimmed.to_string()
}
