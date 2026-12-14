//! `dump_layout <file.omarki> [names...]`: y and height of named boxes on the first page with content.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (_, editor) = omarki_store::FileStore::open(std::path::Path::new(&args[1])).unwrap();
    let doc = editor.doc;
    let page = doc
        .pages()
        .into_iter()
        .find(|p| !doc.children(Some(*p)).is_empty())
        .unwrap();
    let r = omarki_layout::layout(
        &doc,
        page,
        1280.0,
        None,
        &[],
        &omarki_layout::ApproxText::default(),
    )
    .unwrap();
    for b in &r.boxes {
        if args.len() < 3 || args[2..].contains(&b.name) {
            println!("{} {:.2} {:.2}", b.name, b.y, b.h);
        }
    }
}
