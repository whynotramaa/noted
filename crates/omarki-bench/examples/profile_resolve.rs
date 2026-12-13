//! `profile_resolve [resolve|layout|export|tree]`: a hot loop for callgrind.
fn main() {
    let what = std::env::args().nth(1).unwrap_or_else(|| "resolve".into());
    let (doc, page) = omarki_bench::landing(10);
    let mut n = 0usize;
    let mut sess = omarki_agent::Session::new(doc.clone(), omarki_core::Author::agent("p", None));
    let msg = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "get_tree", "arguments": {"depth": 20}}});
    for _ in 0..50 {
        n += match what.as_str() {
            "layout" => omarki_layout::layout(
                &doc,
                page,
                1280.0,
                None,
                &[],
                &omarki_layout::ApproxText::default(),
            )
            .unwrap()
            .boxes
            .len(),
            "export" => omarki_html::to_html(&doc, page, &Default::default())
                .unwrap()
                .html
                .len(),
            "tree" => omarki_agent::handle_message(&mut sess, &msg)
                .unwrap()
                .to_string()
                .len(),
            _ => omarki_core::Resolver::new(&doc)
                .resolve(page)
                .unwrap()
                .count(),
        };
    }
    println!("{n}");
}
