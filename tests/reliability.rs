use domdistill::distill::*;
use scraper::{Html, Selector};

#[test]
fn visibility_applies_before_limits_and_in_scoped_queries() {
    let html = r#"<main><form><div hidden><button>Delete</button></div>
        <div style="DISPLAY: none !important"><button>Reload</button></div>
        <div aria-hidden="TRUE"><button>Ignore</button></div>
        <button style="visibility:hidden">Gone</button>
        <button>Pay<span hidden> secret</span></button></form></main>"#;
    for scope in [None, Some("form")] {
        let t = extract_interactive_scoped("test", None, html, 1, scope).unwrap();
        assert_eq!(t.element_count, 1);
        assert_eq!(t.elements[0].label, "Pay");
    }
    let md = distill_markdown("test", None, html, 200).markdown;
    assert!(md.contains("Pay"));
    for s in ["Delete", "Reload", "Ignore", "Gone", "secret"] {
        assert!(!md.contains(s), "{md}");
    }
}

#[test]
fn repeated_controls_get_distinct_selectors_and_passwords_are_omitted() {
    let html = r#"<main><form><input type="password" value="private"><button class="action">Pay</button><button class="action">Cancel</button><button id="x:y">Save</button></form></main>"#;
    let doc = Html::parse_document(html);
    let t = extract_interactive("test", None, html, 10);
    assert_eq!(t.element_count, 4);
    assert!(t.elements[0].value.is_none());
    for el in &t.elements {
        let selector = Selector::parse(&el.selector).unwrap();
        let mut matches = doc.select(&selector);
        assert_eq!(matches.next().unwrap().text().collect::<String>(), el.label);
        assert!(matches.next().is_none(), "{}", el.selector);
    }
}

#[test]
fn tiny_budgets_include_truncation_markers_and_preserve_utf8() {
    for n in 0..20 {
        let html = format!("<main>{}</main>", "☀".repeat(100));
        let page = distill_markdown("test", None, &html, n);
        assert!(page.truncated);
        assert!(page.markdown.len() <= n * 4);
    }
}
