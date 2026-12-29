use domdistill::distill::{distill_markdown, distill_markdown_scoped};

#[test]
fn title_is_only_suppressed_for_a_matching_first_heading() {
    let html="<title>API &amp; CLI</title><main><h1>API &amp; <span>CLI</span></h1><p>x</p><h1>API &amp; CLI</h1></main>";
    let p = distill_markdown("t", None, html, 300);
    assert_eq!(p.title, "API & CLI");
    assert_eq!(p.markdown.matches("# API & CLI").count(), 2);
    assert_eq!(
        distill_markdown_scoped("t", None, html, 300, Some("h1"), None)
            .unwrap()
            .markdown
            .matches("# API & CLI")
            .count(),
        2
    );
    let html = "<title>Guide</title><main><h1>Guidelines</h1></main>";
    assert_eq!(
        distill_markdown("t", None, html, 100).markdown,
        "# Guide\n\n# Guidelines"
    );
}

#[test]
fn late_failures_survive_a_long_preamble_and_a_noisy_tail() {
    let html=format!("<title>Report</title><main><pre>{}Traceback (most recent call last):\n  File foo.py\nValueError: café 🌈\n{}</pre></main>", "item\n".repeat(500), "version 2\n".repeat(100));
    let page = distill_markdown("t", None, &html, 66);
    assert!(page.truncated && page.markdown.starts_with("# Report"));
    assert!(
        page.markdown.contains("ValueError: café 🌈"),
        "{}",
        page.markdown
    );
    assert!(page.markdown.contains("Traceback"));
    assert_eq!(page.markdown.matches("```").count(), 2);
    for n in 0..100 {
        let page = distill_markdown("t", None, &html, n);
        assert!(page.markdown.len() <= 4 * n);
    }
}

#[test]
fn preserves_the_reproducer_after_a_long_trace() {
    let html=format!("<main><h1>Issue</h1><pre>{}AttributeError: missing field</pre><p>Reproduce with</p><pre>run_example()</pre><pre>{}</pre></main>", "frame\n".repeat(500), "packages\n".repeat(200));
    let page = distill_markdown("t", None, &html, 120);
    assert!(page.markdown.contains("run_example()"));
    assert!(page.markdown.contains("AttributeError"));
    assert_eq!(page.markdown.matches("```").count() % 2, 0);
    assert!(page.markdown.len() <= 480 && page.truncated);
}
