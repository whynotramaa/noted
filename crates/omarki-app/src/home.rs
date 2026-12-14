//! The start screen: recent files in the workspace with live thumbnails, templates, the library.
//! Thumbnails are the real layout, painted small by the same painter as the canvas.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::SystemTime;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, EventEmitter, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Task, Window, canvas,
    div,
};
use omarki_layout::LayoutResult;
use omarki_store::{LibraryItem, Workspace};

use crate::canvas::{self as paint, Chrome, GpuiText, Overlay, View};
use crate::ds::avatar::{Shape, avatar, local_user_id};
use crate::ds::icons::{glass, icon};
use crate::ds::motion::Motion;
use crate::ds::tokens::{Mode, Theme};
use crate::ds::ui::{self, TextStyled, Variant};

/// What the start screen asks the shell to open.
#[derive(Clone)]
pub enum Source {
    File(PathBuf),
    Sample,
    Blank,
}

pub struct Open(pub Source);

#[derive(Clone)]
struct Card {
    title: SharedString,
    meta: SharedString,
    source: Source,
    thumb: Option<Arc<LayoutResult>>,
}

pub struct Home {
    th: Rc<Theme>,
    chrome: Chrome,
    motion: Motion,
    me: String,
    workspace: Option<(String, SharedString)>,
    section: usize,
    recent: Vec<Card>,
    templates: Vec<Card>,
    items: Vec<LibraryItem>,
    loading: bool,
    _load: Option<Task<()>>,
}

impl EventEmitter<Open> for Home {}

/// "just now", "4 min ago", "3 h ago", "2 days ago".
pub fn ago(secs: u64) -> String {
    match secs {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..86400 => format!("{} h ago", secs / 3600),
        86400..172800 => "yesterday".into(),
        _ => format!("{} days ago", secs / 86400),
    }
}

/// The folder the start screen lists: `OMARKI_WORKSPACE`, else `~/Omarki`.
fn workspace_root() -> PathBuf {
    std::env::var_os("OMARKI_WORKSPACE")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Omarki")))
        .unwrap_or_else(|| std::env::temp_dir().join("Omarki"))
}

fn thumb_of(
    doc: &omarki_core::Doc,
    page: omarki_core::NodeId,
    m: &GpuiText,
) -> Option<Arc<LayoutResult>> {
    omarki_layout::layout_for_paint(doc, page, 1280.0, None, &[], m).map(Arc::new)
}

impl Home {
    pub fn new(mode: Mode, cx: &mut Context<Self>) -> Self {
        let th = Rc::new(Theme::new(mode));
        let weak = cx.entity().downgrade();
        let motion = Motion::new(&th, move |cx| {
            let _ = weak.update(cx, |_, cx| cx.notify());
        });
        let ws = Workspace::open(&workspace_root()).ok();
        let workspace = ws.as_ref().map(|w| (w.id(), w.name().into()));
        let items = ws.as_ref().map(Workspace::items).unwrap_or_default();
        let text = Arc::new(GpuiText::new(cx.text_system().clone()));
        let job = cx.background_spawn(async move {
            let now = SystemTime::now();
            let mut files: Vec<(PathBuf, SystemTime)> = ws
                .map(|w| w.files())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|p| {
                    let t = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
                    Some((p, t))
                })
                .collect();
            files.sort_by_key(|f| std::cmp::Reverse(f.1));
            files.truncate(12);
            let recent: Vec<Card> = files
                .into_iter()
                .filter_map(|(path, t)| {
                    let (doc, page, title) = crate::open(&path)?;
                    let secs = now.duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
                    Some(Card {
                        title: title.into(),
                        meta: format!("Edited {} · {} layers", ago(secs), doc.len()).into(),
                        thumb: thumb_of(&doc, page, &text),
                        source: Source::File(path),
                    })
                })
                .collect();
            let (doc, page, title) = crate::sample();
            let templates = vec![
                Card {
                    title: "Blank".into(),
                    meta: "One empty page".into(),
                    source: Source::Blank,
                    thumb: None,
                },
                Card {
                    title: title.into(),
                    meta: format!("Landing page · {} layers", doc.len()).into(),
                    thumb: thumb_of(&doc, page, &text),
                    source: Source::Sample,
                },
            ];
            (recent, templates)
        });
        let load = cx.spawn(async move |this, cx| {
            let (recent, templates) = job.await;
            let _ = this.update(cx, |s, cx| {
                s.recent = recent;
                s.templates = templates;
                s.loading = false;
                cx.notify();
            });
        });
        Home {
            chrome: Chrome::new(&th),
            th,
            motion,
            me: local_user_id(),
            workspace,
            section: 0,
            recent: Vec::new(),
            templates: Vec::new(),
            items,
            loading: true,
            _load: Some(load),
        }
    }

    pub fn mode(&self) -> Mode {
        self.th.mode
    }

    fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let mode = match self.th.mode {
            Mode::Dark => Mode::Light,
            Mode::Light => Mode::Dark,
        };
        self.th = Rc::new(Theme::new(mode));
        self.chrome = Chrome::new(&self.th);
        cx.notify();
    }

    fn nav_item(
        &self,
        i: usize,
        name: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = &self.th;
        let on = self.section == i;
        let key: SharedString = format!("home-nav-{i}").into();
        let hot = self.motion.is_hot(&key);
        let el = div()
            .id(("home-nav", i))
            .flex()
            .items_center()
            .gap(th.comp_px("nav", "item-gap"))
            .h(th.comp_px("nav", "item-height"))
            .px(th.space("2-5"))
            .rounded(th.comp_px("nav", "item-radius"))
            .border(th.border_width("thin"))
            .border_color(if on {
                th.comp_color("nav", "indicator-border")
            } else {
                gpui::transparent_black()
            })
            .t(th, "label")
            .cursor_pointer()
            .on_click(cx.listener(move |s, _, _, cx| {
                s.section = i;
                cx.notify();
            }))
            .child(icon(
                name,
                th.size("icon-sm"),
                if on {
                    th.color("accent")
                } else {
                    th.color("icon-secondary")
                },
                th.tone_mix(),
            ))
            .child(label);
        let (bg, fg) = if on {
            (
                th.comp_color("nav", "indicator-bg"),
                th.color("text-primary"),
            )
        } else if hot {
            (th.color("bg-hover"), th.color("text-primary"))
        } else {
            (gpui::transparent_black(), th.color("text-secondary"))
        };
        self.motion
            .style(self.motion.hoverable(el, key.clone()), key, bg, Some(fg))
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let th = &self.th;
        let this = cx.entity().downgrade();
        let files = self.recent.len();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(th.layout("sidebar-width"))
            .h_full()
            .p(th.space("3"))
            .gap(th.space("1"))
            .border_r(th.border_width("thin"))
            .border_color(th.color("border-subtle"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(th.space("2-5"))
                    .px(th.space("1"))
                    .pb(th.space("4"))
                    .when_some(self.workspace.clone(), |d, (id, name)| {
                        d.child(avatar(th, &id, th.size("avatar-md"), Shape::Rounded))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .t(th, "label")
                                            .text_color(th.color("text-primary"))
                                            .child(name),
                                    )
                                    .child(
                                        div()
                                            .t(th, "caption")
                                            .text_color(th.color("text-tertiary"))
                                            .child(match files {
                                                1 => "1 file".to_string(),
                                                n => format!("{n} files"),
                                            }),
                                    ),
                            )
                    }),
            )
            .child(self.nav_item(0, "home", "Home", cx))
            .child(self.nav_item(1, "library", "Library", cx))
            .child(div().flex_1())
            .child(ui::divider(th))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(th.space("2-5"))
                    .pt(th.space("3"))
                    .px(th.space("1"))
                    .child(avatar(th, &self.me, th.size("avatar-sm"), Shape::Circle))
                    .child(
                        div()
                            .flex_1()
                            .t(th, "body-sm")
                            .text_color(th.color("text-secondary"))
                            .child("This computer"),
                    )
                    .child(ui::icon_button(
                        th,
                        &self.motion,
                        "home-theme",
                        if th.mode == Mode::Dark { "moon" } else { "sun" },
                        false,
                        move |_, _, cx| {
                            let _ = this.update(cx, |s, cx| s.toggle_theme(cx));
                        },
                    )),
            )
    }

    fn card(
        &self,
        key: &str,
        card: &Card,
        width: gpui::Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = &self.th;
        let key: SharedString = key.to_string().into();
        let hot = self.motion.is_hot(&key);
        // The card is a third of the content width, less the gaps and its own padding.
        let thumb_h = (width - th.space("2") * 2.) * 0.625;
        let chrome = self.chrome;
        let thumb = card.thumb.clone();
        let source = card.source.clone();
        let el = div()
            .id(gpui::ElementId::Name(key.clone()))
            .flex()
            .flex_col()
            .w_full()
            .p(th.space("2"))
            .gap(th.space("3"))
            .rounded(th.comp_px("card", "radius"))
            .border(th.border_width("thin"))
            .border_color(if hot {
                th.comp_color("card", "border-hover")
            } else {
                th.comp_color("card", "border")
            })
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Open(source.clone()))))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(thumb_h)
                    .rounded(th.radius("xl"))
                    .overflow_hidden()
                    .bg(th.color("bg-canvas"))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match thumb {
                        Some(l) => d.child(
                            canvas(
                                |_, _, _| {},
                                move |b, _, window, cx| {
                                    let (page_w, page_h) =
                                        l.boxes.iter().fold((1.0, 1.0), |(w, h), b| {
                                            (f32::max(w, b.x + b.w), f32::max(h, b.y + b.h))
                                        });
                                    let zoom = f32::from(b.size.width) / page_w;
                                    // A short page sits in the middle; a tall one shows its top.
                                    let spare = (f32::from(b.size.height) - page_h * zoom).max(0.0);
                                    let view = View {
                                        origin: b.origin
                                            + gpui::point(gpui::px(0.), gpui::px(spare / 2.)),
                                        zoom,
                                    };
                                    paint::paint(
                                        &l,
                                        view,
                                        b,
                                        Overlay::default(),
                                        chrome,
                                        window,
                                        cx,
                                    );
                                },
                            )
                            .size_full(),
                        ),
                        None => d.child(icon(
                            "file-plus",
                            th.size("icon-2xl"),
                            th.color("icon-secondary"),
                            th.tone_mix(),
                        )),
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(th.space("0-5"))
                    .px(th.space("2"))
                    .pb(th.space("2"))
                    .child(
                        div()
                            .t(th, "label")
                            .text_color(th.color("text-primary"))
                            .child(card.title.clone()),
                    )
                    .child(
                        div()
                            .t(th, "caption")
                            .text_color(th.color("text-tertiary"))
                            .child(card.meta.clone()),
                    ),
            );
        self.motion.bg(
            self.motion.hoverable(el, key.clone()),
            key,
            if hot {
                th.color("bg-hover")
            } else {
                th.comp_color("card", "bg")
            },
        )
    }

    fn empty(&self, art: &str, title: &'static str, body: &'static str) -> AnyElement {
        let th = &self.th;
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(th.space("3"))
            .py(th.space("12"))
            .rounded(th.comp_px("card", "radius"))
            .border(th.border_width("thin"))
            .border_color(th.color("border-subtle"))
            .child(glass(art, th.size("icon-2xl") * 2.))
            .child(
                div()
                    .t(th, "label")
                    .text_color(th.color("text-primary"))
                    .child(title),
            )
            .child(
                div()
                    .max_w(th.layout("reading-width") / 2.)
                    .t(th, "body-sm")
                    .text_center()
                    .text_color(th.color("text-tertiary"))
                    .child(body),
            )
            .into_any_element()
    }

    fn heading(&self, title: &'static str, note: Option<String>) -> AnyElement {
        let th = &self.th;
        div()
            .flex()
            .items_baseline()
            .gap(th.space("2"))
            .child(
                div()
                    .t(th, "h4")
                    .text_color(th.color("text-primary"))
                    .child(title),
            )
            .when_some(note, |d, n| {
                d.child(
                    div()
                        .t(th, "caption")
                        .text_color(th.color("text-tertiary"))
                        .child(n),
                )
            })
            .into_any_element()
    }

    fn grid(&self, prefix: &str, cards: &[Card], cx: &mut Context<Self>) -> AnyElement {
        let th = &self.th;
        let gap = th.space("4");
        let width = (th.layout("content-max") - gap * 2.) / 3.;
        div()
            .grid()
            .grid_cols(3)
            .gap(gap)
            .children(
                cards
                    .iter()
                    .enumerate()
                    .map(|(i, c)| self.card(&format!("{prefix}-{i}"), c, width, cx)),
            )
            .into_any_element()
    }

    fn home(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let th = &self.th;
        let recent = if self.loading {
            div()
                .t(th, "body-sm")
                .text_color(th.color("text-tertiary"))
                .child("Reading the workspace…")
                .into_any_element()
        } else if self.recent.is_empty() {
            self.empty(
                "file-plus",
                "No files here yet",
                "Start from a template below, or save a file into this workspace and it shows up here.",
            )
        } else {
            self.grid("recent", &self.recent.clone(), cx)
        };
        vec![
            self.heading("Recent", None),
            recent,
            div().h(th.space("4")).into_any_element(),
            self.heading("Start from", None),
            self.grid("template", &self.templates.clone(), cx),
        ]
    }

    fn library(&self) -> Vec<AnyElement> {
        let th = &self.th;
        if self.items.is_empty() {
            return vec![self.empty(
                "bookmark",
                "Nothing saved yet",
                "Components and snippets you save from any file land here, ready to reuse across the workspace.",
            )];
        }
        let rows = self.items.iter().map(|it| {
            div()
                .flex()
                .items_center()
                .gap(th.space("3"))
                .h(th.size("control-xl"))
                .px(th.space("3"))
                .border_b(th.border_width("thin"))
                .border_color(th.color("border-subtle"))
                .child(icon(
                    "component",
                    th.size("icon-sm"),
                    th.color("accent"),
                    th.tone_mix(),
                ))
                .child(
                    div()
                        .flex_1()
                        .t(th, "label")
                        .text_color(th.color("text-primary"))
                        .child(it.name.clone()),
                )
                .child(
                    div()
                        .t(th, "caption")
                        .text_color(th.color("text-tertiary"))
                        .child(it.tags.join(", ")),
                )
                .into_any_element()
        });
        vec![
            self.heading("Saved", Some(format!("{} items", self.items.len()))),
            div().flex().flex_col().children(rows).into_any_element(),
        ]
    }
}

impl Render for Home {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = self.th.clone();
        let (title, body) = match self.section {
            0 => ("Home", self.home(cx)),
            _ => ("Library", self.library()),
        };
        div()
            .flex()
            .size_full()
            .bg(th.color("bg-app"))
            .text_color(th.color("text-primary"))
            .child(self.sidebar(cx))
            .child(
                div()
                    .id("home-main")
                    .flex_1()
                    .h_full()
                    .overflow_y_scroll()
                    .px(th.layout("margin-desktop"))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(th.space("4"))
                            .w_full()
                            .max_w(th.layout("content-max"))
                            .mx_auto()
                            .py(th.space("10"))
                            .child(
                                div()
                                    .flex()
                                    .items_end()
                                    .justify_between()
                                    .pb(th.space("4"))
                                    .child(
                                        div()
                                            .t(&th, "display")
                                            .text_color(th.color("text-primary"))
                                            .child(title),
                                    )
                                    .child(div().flex().gap(th.space("2")).child({
                                        let el = ui::button(
                                            &th,
                                            &self.motion,
                                            "home-new",
                                            "New file",
                                            Some("plus"),
                                            Variant::Primary,
                                        );
                                        div()
                                            .id("home-new-wrap")
                                            .on_click(cx.listener(|_, _, _, cx| {
                                                cx.emit(Open(Source::Blank))
                                            }))
                                            .child(el)
                                    })),
                            )
                            .children(body),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn ago_reads_like_a_person_wrote_it() {
        assert_eq!(super::ago(5), "just now");
        assert_eq!(super::ago(240), "4 min ago");
        assert_eq!(super::ago(3 * 3600), "3 h ago");
        assert_eq!(super::ago(90_000), "yesterday");
        assert_eq!(super::ago(3 * 86400), "3 days ago");
    }
}
