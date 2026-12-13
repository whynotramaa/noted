//! Writes the landing fixture as standalone HTML (import -> doc -> export) for visual checks.
fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "landing.html".into());
    let (doc, page) = omarki_bench::landing(1);
    let b = omarki_html::to_html(&doc, page, &Default::default()).expect("export");
    std::fs::write(&out, b.standalone("Landing")).expect("write");
    println!("{out}");
}
