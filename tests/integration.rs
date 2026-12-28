use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::TempDir;

fn domdistill_cmd() -> Command {
    Command::cargo_bin("domdistill").unwrap()
}

fn sample_bloated_html() -> String {
    let mut script_junk = String::new();
    for i in 0..100 {
        script_junk.push_str(&format!(
            "window.__tracker_{} = 'analytics_payload_abcdef0123456789';\n",
            i
        ));
    }
    format!(
        r#"<!DOCTYPE html>
<html>
<head>
  <title>Acme Auth &amp; Pricing Portal</title>
  <style>.btn {{ color: red; font-size: 16px; }} .nav {{ display: flex; }}</style>
  <script>{}</script>
</head>
<body>
  <!-- hidden tracking comment -->
  <svg width="100" height="100"><path d="M10 10 H 90 V 90 H 10 Z"/></svg>
  <nav id="top-nav"><a href="/home">Home</a><a href="/pricing">Pricing</a></nav>
  <div class="cookie-banner">We use cookies! Accept all!</div>
  <main>
    <h1>Sign In to Acme</h1>
    <p>Enter your workspace credentials below to access the API dashboard.</p>
    <form id="login-form" action="/login" method="POST">
      <input type="hidden" name="csrf" value="secret123" />
      <input id="email" type="email" name="email" placeholder="Work email" />
      <input id="pw" type="password" name="password" placeholder="Password" />
      <button id="submit-btn" type="submit">Sign in</button>
    </form>
    <h2>Enterprise Pricing</h2>
    <div id="pricing-card" data-testid="tier-enterprise" class="card">
      <h3>Pro Plan</h3>
      <p>$49 per seat / month with dedicated SSO and audit logs.</p>
      <a href="/signup/pro" role="button">Start Free Trial</a>
    </div>
    <h2>Support</h2>
    <p>Need help? Read the <a href="/docs/auth">Auth Docs</a>.</p>
  </main>
  <footer>Copyright 2026 Acme Corp. Privacy Terms Sitemap</footer>
</body>
</html>"#,
        script_junk
    )
}

#[test]
fn distills_markdown_sections_and_strips_boilerplate() {
    let dir = TempDir::new().unwrap();
    let html_path = dir.path().join("page.html");
    fs::write(&html_path, sample_bloated_html()).unwrap();

    // 1. Full page read
    let out = domdistill_cmd()
        .args(["read", html_path.to_str().unwrap(), "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    let md = v["markdown"].as_str().unwrap();
    assert!(md.contains("# Acme Auth & Pricing Portal"));
    assert!(md.contains("Enter your workspace credentials"));
    assert!(md.contains("[Auth Docs](/docs/auth)"));
    assert!(!md.contains("__tracker_"));
    assert!(!md.contains("We use cookies"));
    assert!(!md.contains("Copyright 2026"));
    assert!(v["savings_pct"].as_f64().unwrap() > 80.0);

    // 2. Section-scoped read (`--section "Enterprise Pricing"`) stops before `## Support`
    let sec_out = domdistill_cmd()
        .args([
            "read",
            html_path.to_str().unwrap(),
            "--section",
            "Enterprise Pricing",
            "--json",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let sv: serde_json::Value = serde_json::from_slice(&sec_out).unwrap();
    let sec_md = sv["markdown"].as_str().unwrap();
    assert!(sec_md.contains("## Enterprise Pricing"));
    assert!(sec_md.contains("$49 per seat"));
    assert!(!sec_md.contains("## Support"));

    // 3. Stdin support (`-`)
    domdistill_cmd()
        .args(["read", "-", "--max-tokens", "200"])
        .write_stdin("<html><body><main><h1>From Stdin</h1><p>Clean body</p></main></body></html>")
        .assert()
        .success()
        .stdout(predicate::str::contains("# From Stdin"));
}

#[test]
fn extracts_specific_component_and_searches_components() {
    let dir = TempDir::new().unwrap();
    let html_path = dir.path().join("page.html");
    fs::write(&html_path, sample_bloated_html()).unwrap();

    // 1. Specific component by CSS selector (`#pricing-card` and `[data-testid='tier-enterprise']`)
    let comp_out = domdistill_cmd()
        .args([
            "component",
            html_path.to_str().unwrap(),
            "--selector",
            "[data-testid='tier-enterprise']",
            "--json",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let cv: serde_json::Value = serde_json::from_slice(&comp_out).unwrap();
    assert_eq!(cv["matched_count"], 1);
    assert_eq!(cv["components"][0]["selector"], "#pricing-card");
    assert!(cv["components"][0]["markdown"]
        .as_str()
        .unwrap()
        .contains("Pro Plan"));

    // 2. Search for specific component via `find --query`
    let find_out = domdistill_cmd()
        .args([
            "find",
            html_path.to_str().unwrap(),
            "--query",
            "Free Trial",
            "--role",
            "button",
            "--json",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let fv: serde_json::Value = serde_json::from_slice(&find_out).unwrap();
    assert_eq!(fv["count"], 1);
    assert_eq!(fv["matches"][0]["href"], "/signup/pro");

    // 3. Search input component by placeholder
    let find_input = domdistill_cmd()
        .args([
            "find",
            html_path.to_str().unwrap(),
            "--query",
            "Work email",
            "--tag",
            "input",
            "--json",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let fiv: serde_json::Value = serde_json::from_slice(&find_input).unwrap();
    assert_eq!(fiv["count"], 1);
    assert_eq!(fiv["matches"][0]["selector"], "#email");
}

#[test]
fn outline_scoped_interactive_tree_and_links() {
    let dir = TempDir::new().unwrap();
    let html_path = dir.path().join("page.html");
    fs::write(&html_path, sample_bloated_html()).unwrap();

    // 1. Page outline
    let outline_out = domdistill_cmd()
        .args(["outline", html_path.to_str().unwrap(), "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let ov: serde_json::Value = serde_json::from_slice(&outline_out).unwrap();
    let items = ov["items"].as_array().unwrap();
    assert!(items.iter().any(|i| i["kind"] == "h1" && i["label"] == "Sign In to Acme"));
    assert!(items.iter().any(|i| i["kind"] == "form" && i["selector"] == "#login-form"));

    // 2. Scoped interactive tree (`--selector "#login-form"`) excludes nav & pricing links and skips hidden csrf
    let inter_out = domdistill_cmd()
        .args([
            "interactive",
            html_path.to_str().unwrap(),
            "--selector",
            "#login-form",
            "--json",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let iv: serde_json::Value = serde_json::from_slice(&inter_out).unwrap();
    let els = iv["elements"].as_array().unwrap();
    assert_eq!(els.len(), 3); // email, pw, submit-btn (no csrf, no nav links)
    assert!(!els.iter().any(|e| e["name"] == "csrf"));
    assert!(els.iter().any(|e| e["selector"] == "#email"));
    assert!(els.iter().any(|e| e["selector"] == "#submit-btn"));

    // 3. Links extraction with filter
    let links_out = domdistill_cmd()
        .args([
            "links",
            html_path.to_str().unwrap(),
            "--filter",
            "docs",
            "--json",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let lv: serde_json::Value = serde_json::from_slice(&links_out).unwrap();
    let links = lv.as_array().unwrap();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0]["href"], "/docs/auth");
}

#[test]
fn table_codeblock_blockquote_and_clean_truncation() {
    let dir = TempDir::new().unwrap();
    let p = dir.path().join("docs.html");
    let mut paragraphs = String::new();
    for i in 0..40 {
        paragraphs.push_str(&format!("<p>Paragraph number {} with complete words inside.</p>\n", i));
    }
    fs::write(
        &p,
        format!(
            r#"<html><body><main>
<h1>Reference</h1>
<blockquote>Important security note.</blockquote>
<pre><code>cargo install domdistill</code></pre>
<table><tr><th>Flag</th><th>Default</th></tr><tr><td>--max-tokens</td><td>2000</td></tr></table>
{}
</main></body></html>"#,
            paragraphs
        ),
    )
    .unwrap();

    let out = domdistill_cmd()
        .args(["read", p.to_str().unwrap(), "--max-tokens", "80", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["truncated"], true);
    let md = v["markdown"].as_str().unwrap();
    assert!(md.contains("> Important security note."));
    assert!(md.contains("cargo install domdistill"));
    assert!(md.ends_with("...[truncated]"));
    // Verify clean boundary before `\n...[truncated]` (ends with `.` from full sentence!)
    let before_tag = md.trim_end_matches("...[truncated]").trim_end();
    assert!(before_tag.ends_with('.'));
}

#[test]
fn component_all_flag_missing_selector_and_js_link_filtering() {
    let dir = TempDir::new().unwrap();
    let p = dir.path().join("cards.html");
    fs::write(
        &p,
        r#"<html><body>
<div class="feature-card"><h3>Fast</h3><a href="javascript:void(0)">Ignore</a></div>
<div class="feature-card"><h3>Safe</h3><a href="/safe">Learn more</a></div>
</body></html>"#,
    )
    .unwrap();

    // --all returns both cards
    let out = domdistill_cmd()
        .args([
            "component",
            p.to_str().unwrap(),
            "--selector",
            ".feature-card",
            "--all",
            "--json",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["matched_count"], 2);

    // Missing selector fails with exit code 1
    domdistill_cmd()
        .args(["component", p.to_str().unwrap(), "--selector", "#nonexistent"])
        .assert()
        .code(1);

    // javascript: links are filtered out of `links`
    let links_out = domdistill_cmd()
        .args(["links", p.to_str().unwrap(), "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let lv: serde_json::Value = serde_json::from_slice(&links_out).unwrap();
    let arr = lv.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["href"], "/safe");
}
