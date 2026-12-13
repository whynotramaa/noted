fn main() {
    let doc = omarki_core::Doc::new("w");
    let path = std::env::args().nth(1);
    let html = match path {
        Some(p) => std::fs::read_to_string(p).unwrap(),
        None => omarki_bench::page_html(),
    };
    for w in omarki_html::from_html(&html, &doc).warnings {
        println!("{w}");
    }
}
