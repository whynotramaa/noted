mod canvas;
mod ds;
mod home;
mod props;
mod snap;
mod studio;

use gpui::{
    AnyView, App, Bounds, Context, Entity, Window, WindowBounds, WindowOptions, prelude::*, px,
    size,
};
use gpui_platform::application;
use omarki_core::{Doc, Node, NodeId, NodeKind, build};

/// The bundled sample page, imported through the same HTML importer agents and users use.
pub fn sample() -> (Doc, NodeId, String) {
    let mut doc = Doc::new("Fieldnote");
    let page = Node::new(NodeKind::Page, "Home");
    let pid = page.id;
    let op = build::insert(&doc, None, None, vec![page]);
    doc.apply(&op).expect("page");
    let html = include_str!("../assets/sample.html");
    let r = omarki_html::from_html(html, &doc);
    for op in r.setup_ops(&doc) {
        doc.apply(&op).expect("sample tokens apply");
    }
    let op = r.into_op(&doc, Some(pid), None);
    doc.apply(&op).expect("sample imports");
    (doc, pid, "Fieldnote landing".into())
}

pub fn blank() -> (Doc, NodeId, String) {
    let mut doc = Doc::new("Untitled");
    let page = Node::new(NodeKind::Page, "Page 1");
    let pid = page.id;
    let op = build::insert(&doc, None, None, vec![page]);
    doc.apply(&op).expect("page");
    (doc, pid, "Untitled".into())
}

pub fn open(path: &std::path::Path) -> Option<(Doc, NodeId, String)> {
    let (_, editor) = omarki_store::FileStore::open(path).ok()?;
    let doc = editor.doc;
    let page = doc
        .pages()
        .into_iter()
        .find(|p| !doc.children(Some(*p)).is_empty())
        .or_else(|| doc.pages().first().copied())?;
    let name = path.file_stem()?.to_string_lossy().into_owned();
    Some((doc, page, name))
}

/// Holds whichever screen is up: the start screen, or a file in the studio.
struct Shell {
    view: AnyView,
}

impl Shell {
    fn home(&mut self, mode: ds::tokens::Mode, window: &mut Window, cx: &mut Context<Self>) {
        let home = cx.new(|cx| home::Home::new(mode, cx));
        cx.subscribe_in(
            &home,
            window,
            |s, h: &Entity<home::Home>, e: &home::Open, w, cx| {
                let mode = h.read(cx).mode();
                let file = match &e.0 {
                    home::Source::File(p) => open(p),
                    home::Source::Sample => Some(sample()),
                    home::Source::Blank => Some(blank()),
                };
                if let Some(file) = file {
                    s.studio(file, mode, w, cx);
                }
            },
        )
        .detach();
        self.view = home.into();
        cx.notify();
    }

    fn studio(
        &mut self,
        (doc, page, title): (Doc, NodeId, String),
        mode: ds::tokens::Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let studio = cx.new(|cx| studio::Studio::new(doc, page, &title, mode, window, cx));
        cx.subscribe_in(&studio, window, |s, _, e: &studio::GoHome, w, cx| {
            s.home(e.0, w, cx)
        })
        .detach();
        self.view = studio.into();
        cx.notify();
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.view.clone()
    }
}

fn main() {
    env_logger::init();
    let file = std::env::args().nth(1).map(|p| match p.as_str() {
        "--sample" => sample(),
        _ => open(std::path::Path::new(&p)).unwrap_or_else(sample),
    });
    application()
        .with_assets(ds::icons::Assets)
        .run(move |cx: &mut App| {
            let fonts = ds::fonts::load(cx)
                + ds::fonts::load_files(
                    cx,
                    &ds::fonts::font_files(&ds::fonts::workspace_dir(&home::workspace_root())),
                );
            log::info!("loaded {fonts} font files");
            studio::bind_keys(cx);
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
                move |window, cx| {
                    cx.new(|cx| {
                        let mut shell = Shell {
                            view: cx.new(|_| gpui::Empty).into(),
                        };
                        let mode = ds::tokens::Mode::Dark;
                        match file {
                            Some(f) => shell.studio(f, mode, window, cx),
                            None => shell.home(mode, window, cx),
                        }
                        shell
                    })
                },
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
