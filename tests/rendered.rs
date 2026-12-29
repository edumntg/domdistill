use assert_cmd::Command;
use predicates::str::contains;
use serde_json::Value;
use std::fs;

fn cli() -> Command {
    Command::cargo_bin("domdistill").unwrap()
}

const PAGE: &str = r#"
<html><head><base href="https://shop.example.test/cart/">
<style>.gone { display: none } .pending { opacity: 0 }</style></head>
<body><main><p>Loading</p><button class="pending" id="pay">Pending</button></main>
<script>
setTimeout(() => {
  document.querySelector("main").innerHTML =
    '<h1>Checkout</h1><aside class="gone"><button>Delete</button></aside>' +
    '<div class="gone"><p>Private</p></div>' +
    '<label for="email">Email</label><input id="email">' +
    '<input type="password" value="secret">' +
    '<button id="pay">Pay now</button><a href="receipt">Receipt</a>';
  document.querySelector('#email').value = "agent@example.test";
  document.querySelector('#pay').disabled = true;
  const consent = document.createElement("input");
  consent.type = "checkbox";
  consent.checked = true;
  document.querySelector("main").append(consent);
}, 120);
</script></body></html>
"#;

#[test]
fn static_mode_never_launches_python_or_silently_ignores_render_options() {
    cli()
        .env("DOMDISTILL_PYTHON", "missing-python")
        .args(["read", "-"])
        .write_stdin(PAGE)
        .assert()
        .success()
        .stdout(contains("Loading"));
    cli()
        .args(["read", "-", "--wait-for", "#pay"])
        .assert()
        .failure()
        .stderr(contains("--render"));
    cli()
        .env("DOMDISTILL_PYTHON", "missing-python")
        .args(["read", "-", "--render"])
        .write_stdin(PAGE)
        .assert()
        .failure()
        .stderr(contains("DOMDISTILL_PYTHON"));
}

fn rendered(args: &[&str]) -> Value {
    let data = cli()
        .args(args)
        .args(["--render", "--json", "--wait-for", "#pay"])
        .write_stdin(PAGE)
        .assert()
        .success();
    serde_json::from_slice(&data.get_output().stdout).unwrap()
}

#[test]
#[ignore = "requires Playwright and Chromium"]
fn delayed_hydration_computed_styles_and_base_urls() {
    let tree = rendered(&["interactive", "-"]);
    assert_eq!(tree["element_count"], 5);
    assert_eq!(tree["elements"][0]["value"], "agent@example.test");
    assert_eq!(tree["elements"][2]["disabled"], true);
    assert_eq!(tree["elements"][4]["checked"], true);
    assert_eq!(tree["elements"][0]["label"], "Email");
    assert_eq!(tree["elements"][2]["label"], "Pay now");
    assert!(!tree.to_string().contains("secret"));
    let md = rendered(&["read", "-"]);
    let text = md["markdown"].as_str().unwrap();
    assert!(text.contains("Checkout") && !text.contains("Private"));
    let links = rendered(&["links", "-"]);
    assert_eq!(links[0]["href"], "https://shop.example.test/cart/receipt");
}

#[test]
#[ignore = "requires Playwright and Chromium"]
fn local_files_load_relative_scripts_and_report_missing_selectors() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("my page.html");
    fs::write(&file, "<main></main><script src='app.js'></script>").unwrap();
    fs::write(
        dir.path().join("app.js"),
        "document.querySelector('main').innerHTML='<h2 id=done>Loaded</h2>'",
    )
    .unwrap();
    cli()
        .arg("--render")
        .arg("outline")
        .arg(&file)
        .args(["--wait-for", "#done", "--json"])
        .assert()
        .success()
        .stdout(contains("Loaded"));
    cli()
        .arg("read")
        .arg(&file)
        .args(["--render", "--wait-for", "#missing", "--timeout", "2"])
        .assert()
        .failure()
        .stdout("")
        .stderr(contains("Render timeout"));
}

#[test]
#[ignore = "requires Playwright and Chromium"]
fn browser_navigation_updates_source_and_late_content() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", server.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut client, _) = server.accept().unwrap();
        let mut buf = [0; 4096];
        assert!(client.read(&mut buf).unwrap() > 0);
        let body = r#"<main id="ready">Loading</main>
        <script>history.pushState({}, '', '/items/42');
        setTimeout(() => document.querySelector('main').textContent='Loaded order', 50)</script>"#;
        write!(client,"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",body.len(),body).unwrap();
    });
    let out = cli()
        .args([
            "read",
            &origin,
            "--render",
            "--json",
            "--wait-for",
            "#ready",
            "--settle-ms",
            "300",
        ])
        .assert()
        .success();
    worker.join().unwrap();
    let json: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(json["source"], format!("{origin}/items/42"));
    assert!(json["markdown"].as_str().unwrap().contains("Loaded order"));
}

#[test]
fn technical_identifiers_survive_inline_boundaries_in_text_and_controls() {
    let html = "<main><h1>HTTP<wbr>Server</h1><p>See <code>pkg.<span>api</span>::<wbr>run</code>, now.</p><button><span>GET</span><div><a>/api<wbr>/v1<wbr>/namespaces</a></div><span>list</span></button><p>hello <em>world</em>!</p><p>x<span hidden>wrong</span>y</p></main>";
    let m = cli()
        .args(["read", "-"])
        .write_stdin(html)
        .assert()
        .success();
    let text = String::from_utf8_lossy(&m.get_output().stdout);
    for s in [
        "HTTPServer",
        "See `pkg.api::run`, now.",
        "GET /api/v1/namespaces list",
        "hello world!",
        "xy",
    ] {
        assert!(text.contains(s), "{text}");
    }
    cli()
        .args(["interactive", "-", "--json"])
        .write_stdin(html)
        .assert()
        .success()
        .stdout(contains("GET /api/v1/namespaces list"));
}

#[test]
#[ignore = "requires Playwright and Chromium"]
fn flex_layout_preserves_paths_even_when_markup_uses_adjacent_spans() {
    let html = r#"<style>button{display:flex}</style>
    <button><span>PATCH</span><span>/groups<wbr>/<b>{id}</b><wbr>/items</span><span>editGroup</span></button>"#;
    cli()
        .args(["read", "-", "--render", "--wait-for", "button"])
        .write_stdin(html)
        .assert()
        .success()
        .stdout(contains("PATCH /groups/{id}/items editGroup"));
}

#[test]
fn text_waits_require_render_and_fit_the_budget() {
    for args in [vec!["--wait-for-text", "done"], vec!["--stable-ms", "100"]] {
        cli()
            .args(["read", "-"])
            .args(args)
            .assert()
            .failure()
            .stderr(contains("--render"));
    }
    cli()
        .args(["read", "-", "--render", "--wait-for-text", "  "])
        .assert()
        .failure()
        .stderr(contains("nonempty"));
    cli()
        .args([
            "read",
            "-",
            "--render",
            "--stable-ms",
            "800",
            "--settle-ms",
            "200",
            "--timeout",
            "1",
        ])
        .assert()
        .failure()
        .stderr(contains("--stable-ms"));
}

#[test]
#[ignore = "requires Playwright and Chromium"]
fn scoped_text_wait_ignores_other_matches_busy_state_and_unrelated_changes() {
    let html = r#"<aside>Ready now</aside><main aria-busy=true>Ready now</main><footer></footer>
    <script>
    const m = document.querySelector('main');
    setInterval(()=>document.querySelector('footer').textContent=Date.now(),20);
    setTimeout(()=>{m.textContent='Loading';m.removeAttribute('aria-busy')},150);
    setTimeout(()=>{m.innerHTML='<h2>Ready   now</h2><p>Part one</p>'},300);
    setTimeout(()=>{m.innerHTML+='<p>Final content</p>'},400);
    </script>"#;
    cli()
        .args([
            "read",
            "-",
            "--render",
            "--wait-for",
            "main",
            "--wait-for-text",
            "Ready now",
            "--stable-ms",
            "180",
        ])
        .write_stdin(html)
        .assert()
        .success()
        .stdout(contains("Final content"));
}

#[test]
#[ignore = "requires Playwright and Chromium"]
fn text_wait_is_literal_and_times_out_on_hidden_content() {
    cli()
        .args([
            "read",
            "-",
            "--render",
            "--wait-for-text",
            "abc.*",
            "--timeout",
            "2",
        ])
        .write_stdin("<main>abc123<span style='display:none'>abc.*</span></main>")
        .assert()
        .failure()
        .stdout("")
        .stderr(contains("Render timeout"));
}

#[test]
#[ignore = "requires Playwright and Chromium"]
fn stability_restarts_when_a_placeholder_is_replaced() {
    let html = r#"<main>First</main><script>
      setTimeout(()=>document.querySelector('main').outerHTML='<main>First</main>',160);
      setTimeout(()=>document.querySelector('main').textContent='Updated',320);
    </script>"#;
    cli()
        .args([
            "read",
            "-",
            "--render",
            "--wait-for",
            "main",
            "--stable-ms",
            "250",
        ])
        .write_stdin(html)
        .assert()
        .success()
        .stdout(contains("Updated"));
}
