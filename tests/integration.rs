use assert_cmd::Command;
use std::fs;
use tempfile::TempDir;

fn domdistill_cmd() -> Command {
    Command::cargo_bin("domdistill").unwrap()
}

fn sample_bloated_html() -> String {
    let mut script_junk = String::new();
    for i in 0..100 {
        script_junk.push_str(&format!("window.__tracker_{} = 'analytics_payload_abcdef0123456789';\n", i));
    }
    format!(
        r#"<!DOCTYPE html>
<html>
<head>
  <title>Acme Auth Portal</title>
  <style>.btn {{ color: red; font-size: 16px; }} .nav {{ display: flex; }}</style>
  <script>{}</script>
</head>
<body>
  <nav><a href="/home">Home</a><a href="/pricing">Pricing</a></nav>
  <div class="cookie-banner">We use cookies! Accept all!</div>
  <main>
    <h1>Sign In to Acme</h1>
    <p>Enter your workspace credentials below to access the API dashboard.</p>
    <form action="/login" method="POST">
      <input type="hidden" name="csrf" value="secret123" />
      <input id="email" type="email" name="email" placeholder="Work email" />
      <input id="pw" type="password" name="password" placeholder="Password" />
      <button id="submit-btn" type="submit">Sign in</button>
    </form>
    <p>Need help? Read the <a href="/docs/auth">Auth Docs</a>.</p>
  </main>
  <footer>Copyright 2026 Acme Corp. Privacy Terms Sitemap</footer>
</body>
</html>"#,
        script_junk
    )
}

#[test]
fn distills_markdown_and_strips_boilerplate() {
    let dir = TempDir::new().unwrap();
    let html_path = dir.path().join("page.html");
    fs::write(&html_path, sample_bloated_html()).unwrap();

    let out = domdistill_cmd()
        .args(["read", html_path.to_str().unwrap(), "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    let md = v["markdown"].as_str().unwrap();
    assert!(md.contains("# Acme Auth Portal"));
    assert!(md.contains("Enter your workspace credentials"));
    assert!(md.contains("[Auth Docs](/docs/auth)"));
    assert!(!md.contains("__tracker_"));
    assert!(!md.contains("We use cookies"));
    assert!(!md.contains("Copyright 2026"));
    assert!(v["savings_pct"].as_f64().unwrap() > 80.0);
}

#[test]
fn extracts_compact_interactive_tree_without_hidden_inputs() {
    let dir = TempDir::new().unwrap();
    let html_path = dir.path().join("page.html");
    fs::write(&html_path, sample_bloated_html()).unwrap();

    let out = domdistill_cmd()
        .args(["interactive", html_path.to_str().unwrap(), "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    let els = v["elements"].as_array().unwrap();
    // Should skip hidden csrf input
    assert!(!els.iter().any(|e| e["name"] == "csrf"));
    assert!(els.iter().any(|e| e["selector"] == "#email" && e["input_type"] == "email"));
    assert!(els.iter().any(|e| e["selector"] == "#submit-btn" && e["label"] == "Sign in"));
}
