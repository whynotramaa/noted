mod canvas;
mod ds;
mod props;
mod studio;

use gpui::{App, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;
use omarki_core::{Doc, Node, NodeId, NodeKind, build};

/// The bundled sample page, imported through the same HTML importer agents and users use.
fn sample() -> (Doc, NodeId, String) {
    let mut doc = Doc::new("Fieldnote");
    let page = Node::new(NodeKind::Page, "Home");
    let pid = page.id;
    let op = build::insert(&doc, None, None, vec![page]);
    doc.apply(&op).expect("page");
    let html = include_str!("../assets/sample.html");
    let op = omarki_html::from_html(html, &doc).into_op(&doc, Some(pid), None);
    doc.apply(&op).expect("sample imports");
    (doc, pid, "Fieldnote landing".into())
}

fn open(path: &str) -> Option<(Doc, NodeId, String)> {
    let (_, editor) = omarki_store::FileStore::open(std::path::Path::new(path)).ok()?;
    let doc = editor.doc;
    let page = doc
        .pages()
        .into_iter()
        .find(|p| !doc.children(Some(*p)).is_empty())
        .or_else(|| doc.pages().first().copied())?;
    let name = std::path::Path::new(path)
        .file_stem()?
        .to_string_lossy()
        .into_owned();
    Some((doc, page, name))
}

fn main() {
    env_logger::init();
    let (doc, page, title) = std::env::args()
        .nth(1)
        .and_then(|p| open(&p))
        .unwrap_or_else(sample);
    application()
        .with_assets(ds::icons::Assets)
        .run(move |cx: &mut App| {
            let fonts = ds::fonts::load(cx);
            log::info!("loaded {fonts} font files");
            studio::bind_keys(cx);
            // OMARKI_WINDOW=2200x1400 sizes the window, for screenshots at 100% zoom.
            let (w, h) = std::env::var("OMARKI_WINDOW")
                .ok()
                .and_then(|v| {
                    let (w, h) = v.split_once('x')?;
                    Some((w.parse().ok()?, h.parse().ok()?))
                })
                .unwrap_or((1440., 900.));
            let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                move |window, cx| cx.new(|cx| studio::Studio::new(doc, page, &title, window, cx)),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn sample_imports_and_paints_its_fills() {
        let (doc, page, _) = super::sample();
        let m = omarki_layout::ApproxText::default();
        let l = omarki_layout::layout_for_paint(&doc, page, 1280.0, None, &[], &m).unwrap();
        let cta = l.boxes.iter().find(|b| b.name == "cta").unwrap();
        let p = cta.paint.as_ref().unwrap();
        assert_eq!(p.fills.len(), 1, "the call to action has its dark pill");
        assert!(
            p.inset[0] > 0.0 && p.inset[3] > 0.0,
            "text starts inside the padding"
        );
    }
}
