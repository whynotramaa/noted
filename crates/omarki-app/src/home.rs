//! The start screen: recent files in the workspace with live thumbnails, templates, the library.
//! Thumbnails are the real layout, painted small by the same painter as the canvas.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::SystemTime;

use gpui::AnimationExt as _;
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
use crate::ds::fonts::{Family, weight_name};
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

/// A library item, ready to list: what it is, what's in it, a preview, and its HTML for copying.
#[derive(Clone)]
struct Saved {
    name: String,
    kind: Kind,
    contents: String,
    from: String,
    ago: String,
    preview: Preview,
    html: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Component,
    Snippet,
    System,
}

#[derive(Clone)]
enum Preview {
    /// The item's own layout, and its box within it, `[x, y, w, h]`.
    Layout(Arc<LayoutResult>, [f32; 4]),
    /// A design system's first colours.
    Swatches(Vec<gpui::Hsla>),
    None,
}

/// Lays an item out in a scratch file to preview it, and exports its HTML so a click can copy it.
fn saved(item: &LibraryItem, now_ms: u64, text: &GpuiText) -> Saved {
    use omarki_core::css::CssValue as _;
    use omarki_store::library::LibraryPayload as P;
    let (kind, contents) = match &item.payload {
        P::Snippet { nodes, .. } => (Kind::Snippet, plural(nodes.len(), "layer")),
        P::Component { set, .. } => (Kind::Component, plural(set.variants.len(), "variant")),
        P::System { tokens, .. } => (
            Kind::System,
            plural(
                tokens.collections.values().map(|c| c.tokens.len()).sum(),
                "token",
            ),
        ),
    };
    let (mut preview, mut html) = (Preview::None, None);
    if let P::System { tokens, .. } = &item.payload {
        let colours = tokens
            .collections
            .values()
            .flat_map(|c| {
                c.tokens
                    .values()
                    .filter_map(|t| t.values.get(&c.default_mode).or(t.values.values().next()))
            })
            .filter_map(|v| omarki_core::Color::parse_css(v, &omarki_core::Braces).ok())
            .take(5)
            .map(paint::hsla)
            .collect();
        preview = Preview::Swatches(colours);
    } else {
        let (mut doc, page, _) = crate::blank();
        if let Ok((ops, Some(root))) = omarki_store::library::insert_ops(&doc, item, page, None)
            && ops.iter().all(|op| doc.apply(op).is_ok())
        {
            // Lay it out at the width it had where it was saved, so it fills as it did there.
            let width = item.size.map_or(1280.0, |s| s[0]);
            if let Some(l) = omarki_layout::layout_for_paint(&doc, page, width, None, &[], text)
                && let Some(b) = l.by_source(root)
            {
                let r = [b.x, b.y, b.w, b.h];
                preview = Preview::Layout(Arc::new(l), r);
            }
            let opts = omarki_html::ExportOptions {
                keep_ids: true,
                ..Default::default()
            };
            html = omarki_html::to_html(&doc, root, &opts).map(|b| b.html);
        }
    }
    Saved {
        name: item.name.clone(),
        kind,
        contents,
        from: item.description.clone(),
        ago: ago(now_ms.saturating_sub(item.saved_ms) / 1000),
        preview,
        html,
    }
}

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
    items: Vec<Saved>,
    /// The library row whose HTML was just copied.
    copied: Option<usize>,
    loading: bool,
    _load: Option<Task<()>>,
    root: PathBuf,
    /// Families the workspace's files ask for, with how many files use each.
    used: Vec<(String, usize)>,
    /// Font files added to this workspace.
    added: Vec<PathBuf>,
    /// Every family this machine can draw, with the weights each one really has.
    catalog: Vec<Family>,
    /// The weight every specimen on the Fonts page is drawn at.
    weight: u16,
    /// A drag on the weight control: where it started and the weight it started from.
    scrub: Option<(gpui::Pixels, u16)>,
    /// The font card under the pointer, where the pointer is, and what the card's pill says.
    follow: Option<(SharedString, gpui::Point<gpui::Pixels>, String)>,
    _fonts: Option<Task<()>>,
    _catalog: Option<Task<()>>,
}

/// Reads the font catalogue off the UI thread and hands it to the page.
fn load_catalog(root: PathBuf, cx: &mut Context<Home>) -> Task<()> {
    let job = cx.background_spawn(async move { crate::ds::fonts::catalog(&root) });
    cx.spawn(async move |this, cx| {
        let cat = job.await;
        let _ = this.update(cx, |s, cx| {
            s.catalog = cat;
            cx.notify();
        });
    })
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
pub fn workspace_root() -> PathBuf {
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
        let raw = ws.as_ref().map(Workspace::items).unwrap_or_default();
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
            let mut used: std::collections::BTreeMap<String, usize> = Default::default();
            let opened: Vec<_> = files
                .into_iter()
                .filter_map(|(path, t)| {
                    let file = crate::open(&path)?;
                    for f in families(&file.0) {
                        *used.entry(f).or_default() += 1;
                    }
                    Some((path, t, file))
                })
                .collect();
            let recent: Vec<Card> = opened
                .into_iter()
                .take(12)
                .map(|(path, t, (doc, page, title))| {
                    let secs = now.duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
                    Card {
                        title: title.into(),
                        meta: ago(secs).into(),
                        thumb: thumb_of(&doc, page, &text),
                        source: Source::File(path),
                    }
                })
                .collect();
            let mut used: Vec<(String, usize)> = used.into_iter().collect();
            used.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let (doc, page, title) = crate::sample();
            let templates = vec![
                Card {
                    title: "Blank".into(),
                    meta: "Empty page".into(),
                    source: Source::Blank,
                    thumb: None,
                },
                Card {
                    title: title.into(),
                    meta: "Template".into(),
                    thumb: thumb_of(&doc, page, &text),
                    source: Source::Sample,
                },
            ];
            let now_ms = now
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let mut items: Vec<Saved> = raw.iter().map(|it| saved(it, now_ms, &text)).collect();
            items.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.name.cmp(&b.name)));
            (recent, templates, used, items)
        });
        let load = cx.spawn(async move |this, cx| {
            let (recent, templates, used, items) = job.await;
            let _ = this.update(cx, |s, cx| {
                s.items = items;
                s.recent = recent;
                s.templates = templates;
                s.loading = false;
                s.used = used;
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
            items: Vec::new(),
            copied: None,
            loading: true,
            added: crate::ds::fonts::font_files(
                &crate::ds::fonts::workspace_dir(&workspace_root()),
            ),
            catalog: Vec::new(),
            weight: 400,
            scrub: None,
            follow: None,
            root: workspace_root(),
            used: Vec::new(),
            _fonts: None,
            _catalog: Some(load_catalog(workspace_root(), cx)),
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
            .child(self.nav_item(2, "fonts", "Fonts", cx))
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

    /// The radius of anything inset `inset` inside a card, so its corners run parallel to the
    /// card's: outer radius, less the border, less the inset.
    fn inner_radius(&self, inset: gpui::Pixels) -> gpui::Pixels {
        let th = &self.th;
        (th.comp_px("card", "radius") - th.border_width("thin") - inset).max(gpui::px(0.))
    }

    /// A card that opens `source`: its background eases on hover, and the same colour is handed
    /// to `body` so a thumbnail's corner mask always matches what is behind it.
    fn opener(
        &self,
        key: SharedString,
        source: Source,
        cx: &mut Context<Self>,
        body: impl Fn(gpui::Hsla) -> gpui::Div + 'static,
    ) -> AnyElement {
        self.clickable(key, cx, move |_, cx| cx.emit(Open(source.clone())), body)
    }

    /// A card that does `act` when clicked, with the same hover and corner handling as `opener`.
    fn clickable(
        &self,
        key: SharedString,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Home, &mut Context<Home>) + 'static,
        body: impl Fn(gpui::Hsla) -> gpui::Div + 'static,
    ) -> AnyElement {
        let th = &self.th;
        let hot = self.motion.is_hot(&key);
        let ground = if hot {
            solid_hover(th)
        } else {
            th.comp_color("card", "bg")
        };
        let border = if hot {
            th.comp_color("card", "border-hover")
        } else {
            th.comp_color("card", "border")
        };
        let (radius, width) = (th.comp_px("card", "radius"), th.border_width("thin"));
        let open = Rc::new(cx.listener(move |s, _: &gpui::ClickEvent, _, cx| act(s, cx)));
        let m = self.motion.clone();
        let k = key.clone();
        self.motion.tint(key, ground, move |c| {
            let open = open.clone();
            m.hoverable(
                body(c)
                    .id(gpui::ElementId::Name(k.clone()))
                    .rounded(radius)
                    .border(width)
                    .border_color(border)
                    .bg(c)
                    .cursor_pointer()
                    .on_click(move |e, w, cx| open(e, w, cx)),
                k.clone(),
            )
        })
    }

    /// A recent file: thumbnail, name, when it was last edited. Nothing else to read.
    fn card(
        &self,
        key: &str,
        card: &Card,
        width: gpui::Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.th.clone();
        let inset = th.space("1-5");
        let radius = self.inner_radius(inset);
        let thumb_h = (width - inset * 2.) * 0.625;
        let chrome = self.chrome;
        let card = card.clone();
        self.opener(
            key.to_string().into(),
            card.source.clone(),
            cx,
            move |ground| {
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p(inset)
                    .child(div().w_full().h(thumb_h).child(thumb(
                        &th,
                        chrome,
                        card.thumb.clone(),
                        "file-plus",
                        radius,
                        ground,
                    )))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .justify_between()
                            .gap(th.space("2"))
                            .px(th.space("1-5"))
                            .pt(th.space("2-5"))
                            .pb(th.space("1-5"))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .t(&th, "label")
                                    .text_color(th.color("text-primary"))
                                    .child(card.title.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .t(&th, "caption")
                                    .text_color(th.color("text-tertiary"))
                                    .child(card.meta.clone()),
                            ),
                    )
            },
        )
    }

    /// A small "start from" tile: a mini thumbnail and a name, one click to open.
    fn tile(&self, i: usize, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        let th = self.th.clone();
        let inset = th.space("1-5");
        let radius = self.inner_radius(inset);
        let chrome = self.chrome;
        let card = card.clone();
        self.opener(
            format!("start-{i}").into(),
            card.source.clone(),
            cx,
            move |ground| {
                div()
                    .flex()
                    .items_center()
                    .gap(th.space("3"))
                    .p(inset)
                    .pr(th.space("5"))
                    .child(
                        div()
                            .flex_none()
                            .w(th.space("16"))
                            .h(th.space("10"))
                            .child(thumb(
                                &th,
                                chrome,
                                card.thumb.clone(),
                                "plus",
                                radius,
                                ground,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .t(&th, "label")
                                    .text_color(th.color("text-primary"))
                                    .child(card.title.clone()),
                            )
                            .child(
                                div()
                                    .t(&th, "caption")
                                    .text_color(th.color("text-tertiary"))
                                    .child(card.meta.clone()),
                            ),
                    )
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

    /// A titled block: a small heading, then its content right under it.
    fn section(&self, title: &'static str, note: Option<String>, body: AnyElement) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(self.th.space("3"))
            .child(self.heading(title, note))
            .child(body)
            .into_any_element()
    }

    fn grid(&self, prefix: &str, cards: &[Card], cx: &mut Context<Self>) -> AnyElement {
        let th = &self.th;
        let gap = th.space("3");
        let width = (th.layout("content-max") - gap * 3.) / 4.;
        let mut out = Vec::new();
        for (i, c) in cards.iter().enumerate() {
            out.push(self.card(&format!("{prefix}-{i}"), c, width, cx));
        }
        div()
            .grid()
            .grid_cols(4)
            .gap(gap)
            .children(out)
            .into_any_element()
    }

    fn home(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let th = &self.th;
        let mut tiles = Vec::new();
        for (i, c) in self.templates.clone().iter().enumerate() {
            tiles.push(self.tile(i, c, cx));
        }
        let start = div()
            .grid()
            .grid_cols(4)
            .gap(th.space("3"))
            .children(tiles)
            .into_any_element();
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
                "Start from a blank page or a template above.",
            )
        } else {
            self.grid("recent", &self.recent.clone(), cx)
        };
        vec![
            self.section("New", None, start),
            self.section("Recent", None, recent),
        ]
    }

    /// Copies the chosen font files into the workspace and loads them, so every file here can use them.
    fn add_fonts(&mut self, cx: &mut Context<Self>) {
        let pick = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add fonts".into()),
        });
        let dir = crate::ds::fonts::workspace_dir(&self.root);
        self._fonts = Some(cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = pick.await else {
                return;
            };
            let _ = std::fs::create_dir_all(&dir);
            let copied: Vec<PathBuf> = paths
                .into_iter()
                .filter(|p| crate::ds::fonts::is_font(p))
                .filter_map(|p| {
                    let to = dir.join(p.file_name()?);
                    std::fs::copy(&p, &to).ok().map(|_| to)
                })
                .collect();
            let _ = this.update(cx, |s, cx| {
                crate::ds::fonts::load_files(cx, &copied);
                s.added = crate::ds::fonts::font_files(&dir);
                s._catalog = Some(load_catalog(s.root.clone(), cx));
                cx.notify();
            });
        }));
    }

    /// Takes a font file out of the workspace. GPUI keeps a loaded face until the app restarts.
    fn remove_font(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if std::fs::remove_file(&path).is_ok() {
            self.added.retain(|p| *p != path);
            self._catalog = Some(load_catalog(self.root.clone(), cx));
            cx.notify();
        }
    }

    /// Running text for the font index: every letter, figures and the punctuation that shows a face's
    /// character first.
    const SPECIMEN: &str = "Sphinx of black quartz, judge my vow. 0123456789 & ?!";

    /// The index's column widths, from tokens: number, specimen cell, weights, notes, source,
    /// and a slot for the remove button so every row lines up whether it has one or not.
    fn columns(&self) -> [gpui::Pixels; 5] {
        let th = &self.th;
        let unit = th.space("24");
        [
            th.space("12"),
            unit * 1.25,
            unit * 2.,
            unit,
            th.size("control-sm"),
        ]
    }

    /// The row of small column labels over the index.
    fn index_header(&self) -> AnyElement {
        let th = &self.th;
        let [num, weights, notes, source, slot] = self.columns();
        let cap = |w: Option<gpui::Pixels>, text: &'static str| {
            div()
                .when_some(w, |d, w| d.w(w).flex_none())
                .when(w.is_none(), |d| d.flex_1())
                .t(th, "caption")
                .text_color(th.color("text-tertiary"))
                .child(text)
        };
        div()
            .flex()
            .items_center()
            .gap(th.space("4"))
            .pb(th.space("2"))
            .child(cap(Some(num), "No."))
            .child(cap(None, "Family"))
            .child(cap(Some(weights), "Weights"))
            .child(cap(Some(notes), "Notes"))
            .child(cap(Some(source), "Source"))
            .child(div().w(slot).flex_none())
            .into_any_element()
    }

    /// A group's title on a solid band, as an index's section break.
    fn band(&self, title: &'static str, count: usize, first: bool) -> AnyElement {
        let th = &self.th;
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(th.size("control-sm"))
            .px(th.space("3"))
            .when(!first, |d| d.mt(th.space("6")))
            .bg(th.color("bg-band"))
            .text_color(th.color("text-on-band"))
            .child(div().t(th, "label").child(title))
            .child(div().t(th, "caption").child(count.to_string()))
            .into_any_element()
    }

    /// One family as an index row: its number, a specimen cell, its name set in itself at the
    /// page's weight, a pip per CSS weight (filled where it has one; click to switch), a note
    /// and where it comes from. Every row is the same height, ruled off from the next.
    fn font_row(
        &self,
        i: usize,
        name: &str,
        fam: Option<&Family>,
        used: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = &self.th;
        let [num, wcol, ncol, scol, slot] = self.columns();
        let key: SharedString = format!("font-{i}").into();
        let hot = self.motion.is_hot(&key);
        let weights: Vec<u16> = fam
            .map(|f| f.weights.iter().copied().collect())
            .unwrap_or_default();
        // The face the text system will draw: the family's nearest weight to the page's.
        let shown = weights
            .iter()
            .copied()
            .min_by_key(|w| w.abs_diff(self.weight))
            .unwrap_or(self.weight);
        let missing = fam.is_none();
        let (note, tone) = match (fam, used) {
            (None, n) => (format!("Missing · used in {}", files(n)), "danger"),
            (Some(_), n) if n > 0 => (format!("Used in {}", files(n)), "text-secondary"),
            (Some(f), _) if !f.added.is_empty() => ("Added here".to_string(), "text-secondary"),
            (Some(f), _) => {
                let mut v = vec![plural(f.weights.len(), "weight")];
                if f.italic {
                    v.push("italic".into());
                }
                if f.mono {
                    v.push("mono".into());
                }
                (v.join(" · "), "text-tertiary")
            }
        };
        let note = if !missing && shown != self.weight {
            format!("{note} · {} instead", weight_name(shown))
        } else {
            note
        };
        let source = match fam {
            None => "—",
            Some(f) if !f.added.is_empty() => "Workspace",
            Some(f) if f.bundled => "Omarki",
            Some(_) => "System",
        };
        let mut pips = Vec::new();
        for w in (100..=900).step_by(100) {
            let has = weights.contains(&w);
            let on = has && w == shown;
            pips.push(
                div()
                    .id(("pip", i * 1000 + w as usize))
                    .size(th.space("2"))
                    .rounded(th.radius("pill"))
                    .border(th.border_width("thin"))
                    .border_color(if has {
                        gpui::transparent_black()
                    } else {
                        th.color("border-default")
                    })
                    .bg(if on {
                        th.color("accent")
                    } else if has {
                        th.color("text-tertiary")
                    } else {
                        gpui::transparent_black()
                    })
                    .when(has, |d| {
                        d.cursor_pointer().on_click(cx.listener(move |s, _, _, cx| {
                            s.weight = w;
                            cx.notify();
                        }))
                    }),
            );
        }
        let trash = fam.filter(|f| !f.added.is_empty()).map(|f| {
            let paths = f.added.clone();
            let this = cx.entity().downgrade();
            ui::icon_button(
                th,
                &self.motion,
                format!("font-remove-{i}"),
                "trash",
                false,
                move |_, _, cx| {
                    let paths = paths.clone();
                    let _ = this.update(cx, |s, cx| {
                        for p in paths {
                            s.remove_font(p, cx);
                        }
                    });
                },
            )
        });
        let family = |d: gpui::Div| {
            d.font_weight(gpui::FontWeight(shown as f32))
                .when(!missing, |d| {
                    d.font_family(SharedString::from(name.to_string()))
                })
                .text_color(if missing {
                    th.color("text-tertiary")
                } else {
                    th.color("text-primary")
                })
        };
        let (big, line) = (th.text("h1"), th.text("body-lg"));
        let label = fam.map(offer);
        let el = div()
            .id(gpui::ElementId::Name(key.clone()))
            .flex()
            .items_center()
            .gap(th.space("4"))
            .h(th.space("20"))
            .border_b(th.border_width("thin"))
            .border_color(th.color("border-default"))
            .on_mouse_move({
                let key = key.clone();
                cx.listener(move |s, e: &gpui::MouseMoveEvent, _, cx| {
                    s.follow = label.clone().map(|l| (key.clone(), e.position, l));
                    cx.notify();
                })
            })
            .child(
                div()
                    .w(num)
                    .flex_none()
                    .pl(th.space("3"))
                    .t(th, "label")
                    .font_features(th.features("numeric"))
                    .text_color(th.color("text-secondary"))
                    .child(format!("{:02}", i + 1)),
            )
            .child(
                // The name as the headline and a line of running text under it, both set in the
                // family itself: the name shows the display cut, the line how it reads.
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        family(
                            div()
                                .truncate()
                                .text_size(gpui::px(big.size))
                                .line_height(gpui::px(big.line)),
                        )
                        .child(name.to_string()),
                    )
                    .child(
                        family(
                            div()
                                .truncate()
                                .text_size(gpui::px(line.size))
                                .line_height(gpui::px(line.line)),
                        )
                        .text_color(th.color("text-tertiary"))
                        .child(Self::SPECIMEN),
                    ),
            )
            .child(
                div()
                    .w(wcol)
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(th.space("1"))
                    .children(pips),
            )
            .child(
                div()
                    .w(ncol)
                    .flex_none()
                    .truncate()
                    .t(th, "caption")
                    .text_color(th.color(tone))
                    .child(note),
            )
            .child(
                div()
                    .w(scol)
                    .flex_none()
                    .t(th, "caption")
                    .text_color(th.color("text-secondary"))
                    .child(source),
            )
            .child(div().w(slot).flex_none().children(trash));
        self.motion.bg(
            self.motion.hoverable(el, key.clone()),
            key,
            if hot {
                th.color("bg-hover")
            } else {
                gpui::transparent_black()
            },
        )
    }

    /// The pill that rides beside the pointer over a font card. It starts as a dot and unrolls
    /// into the label: GPUI can't hide or draw the system cursor, so it follows instead.
    fn follower(&self, view: gpui::Size<gpui::Pixels>) -> Option<AnyElement> {
        let (key, at, label) = self.follow.clone()?;
        if !self.motion.is_hot(&key) {
            return None;
        }
        let th = &self.th;
        let (dot, h) = (th.space("2"), th.size("control-xs"));
        let wide = th.space("24") * 2.;
        let pad = th.space("2-5");
        let off = th.space("4");
        let ease = crate::ds::motion::ease(th, "out");
        let dur = if self.motion.reduced {
            std::time::Duration::from_millis(1)
        } else {
            std::time::Duration::from_secs_f32(th.duration_ms("moderate") / 1000.0)
        };
        let (bg, fg) = (th.color("accent"), th.color("text-on-accent"));
        let size = th.text("caption");
        Some(
            div()
                .id(gpui::ElementId::Name(format!("follow-{key}").into()))
                .absolute()
                .map(|d| {
                    // Near the window's right edge it hangs off the pointer's other side.
                    if at.x + off + wide > view.width - off {
                        d.right(view.width - at.x + off)
                    } else {
                        d.left(at.x + off)
                    }
                })
                .top(at.y + off)
                .flex()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .rounded(th.radius("pill"))
                .bg(bg)
                .text_color(fg)
                .text_size(gpui::px(size.size))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(label)
                .with_animation(
                    SharedString::from(format!("morph-{key}")),
                    gpui::Animation::new(dur).with_easing(ease),
                    move |d, t| {
                        let lerp = |a: gpui::Pixels, b: gpui::Pixels| a + (b - a) * t;
                        d.h(lerp(dot, h))
                            .max_w(lerp(dot, wide))
                            .min_w(dot)
                            .px(lerp(gpui::px(0.), pad))
                            .text_color(fg.opacity(t))
                    },
                )
                .into_any_element(),
        )
    }

    /// The weight every specimen is drawn at: step it with the arrows or drag the number.
    fn weight_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = &self.th;
        let step = |d: i32| {
            cx.listener(move |s: &mut Home, _: &gpui::ClickEvent, _, cx| {
                s.weight = (s.weight as i32 + d * 100).clamp(100, 900) as u16;
                cx.notify();
            })
        };
        let (down, up) = (step(-1), step(1));
        div()
            .flex()
            .items_center()
            .h(th.size("control-sm"))
            .rounded(th.radius("pill"))
            .border(th.border_width("thin"))
            .border_color(th.color("border-default"))
            .child(ui::icon_button(
                th,
                &self.motion,
                "weight-down",
                "chevron-left",
                false,
                down,
            ))
            .child(
                div()
                    .id("weight-scrub")
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(th.space("1-5"))
                    .min_w(th.space("24"))
                    .cursor(gpui::CursorStyle::ResizeLeftRight)
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|s, e: &gpui::MouseDownEvent, _, cx| {
                            s.scrub = Some((e.position.x, s.weight));
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .t(th, "label")
                            .text_color(th.color("text-primary"))
                            .child(self.weight.to_string()),
                    )
                    .child(
                        div()
                            .t(th, "caption")
                            .text_color(th.color("text-tertiary"))
                            .child(weight_name(self.weight)),
                    ),
            )
            .child(ui::icon_button(
                th,
                &self.motion,
                "weight-up",
                "chevron-right",
                false,
                up,
            ))
            .into_any_element()
    }

    fn fonts(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let find = |n: &str| self.catalog.iter().find(|f| f.name.eq_ignore_ascii_case(n));
        // In use first (most used first, missing included), then added here, then the rest
        // of this computer A to Z. Numbers run on across the groups, as in a printed index.
        let used: Vec<(String, Option<&Family>, usize)> = self
            .used
            .iter()
            .filter(|(f, _)| !crate::ds::fonts::is_generic(f))
            .map(|(f, n)| (f.clone(), find(f), *n))
            .collect();
        let taken = |c: &Family| used.iter().any(|(n, _, _)| c.name.eq_ignore_ascii_case(n));
        let added: Vec<(String, Option<&Family>, usize)> = self
            .catalog
            .iter()
            .filter(|c| !c.added.is_empty() && !taken(c))
            .map(|f| (f.name.clone(), Some(f), 0))
            .collect();
        let rest: Vec<(String, Option<&Family>, usize)> = self
            .catalog
            .iter()
            .filter(|c| c.added.is_empty() && !taken(c))
            .map(|f| (f.name.clone(), Some(f), 0))
            .collect();
        if self.catalog.is_empty() {
            return vec![self.empty(
                "file-text",
                "Reading fonts…",
                "Looking through this computer's fonts.",
            )];
        }
        let mut out = vec![self.index_header()];
        let mut i = 0;
        for (title, group) in [
            ("In use", used),
            ("Added to this workspace", added),
            ("On this computer", rest),
        ] {
            if group.is_empty() {
                continue;
            }
            out.push(self.band(title, group.len(), i == 0));
            for (name, fam, n) in group {
                out.push(self.font_row(i, &name, fam, n, cx));
                i += 1;
            }
        }
        vec![div().flex().flex_col().children(out).into_any_element()]
    }

    /// One saved item as a card: its own layout as the preview, its name, what it holds and
    /// where it came from. A click copies its HTML; paste it into any file.
    fn library_card(
        &self,
        i: usize,
        it: &Saved,
        width: gpui::Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.th.clone();
        let inset = th.space("1-5");
        let radius = self.inner_radius(inset);
        let preview_h = (width - inset * 2.) * 0.625;
        let chrome = self.chrome;
        let key: SharedString = format!("lib-{i}").into();
        let label = match (self.copied == Some(i), it.html.is_some()) {
            (true, _) => "Copied, paste into any file".to_string(),
            (_, true) => "Click to copy".to_string(),
            _ => it.contents.clone(),
        };
        let html = it.html.clone();
        let it = it.clone();
        let follow = cx.listener({
            let key = key.clone();
            move |s: &mut Home, e: &gpui::MouseMoveEvent, _, cx| {
                s.follow = Some((key.clone(), e.position, label.clone()));
                cx.notify();
            }
        });
        let follow = Rc::new(follow);
        self.clickable(
            key,
            cx,
            move |s, cx| {
                if let Some(h) = &html {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(h.clone()));
                    s.copied = Some(i);
                    if let Some(f) = &mut s.follow {
                        f.2 = "Copied, paste into any file".into();
                    }
                    cx.notify();
                }
            },
            move |ground| {
                let follow = follow.clone();
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p(inset)
                    .on_mouse_move(move |e, w, cx| follow(e, w, cx))
                    .child(div().w_full().h(preview_h).child(preview(
                        &th,
                        chrome,
                        it.preview.clone(),
                        radius,
                        ground,
                    )))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .px(th.space("1-5"))
                            .pt(th.space("2-5"))
                            .pb(th.space("1-5"))
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .justify_between()
                                    .gap(th.space("2"))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .t(&th, "label")
                                            .text_color(th.color("text-primary"))
                                            .child(it.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .t(&th, "caption")
                                            .text_color(th.color("text-tertiary"))
                                            .child(it.contents.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .t(&th, "caption")
                                    .text_color(th.color("text-tertiary"))
                                    .child(if it.from.is_empty() {
                                        it.ago.clone()
                                    } else {
                                        format!("{} · {}", it.from, it.ago)
                                    }),
                            ),
                    )
            },
        )
    }

    fn library(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let th = &self.th;
        if self.items.is_empty() {
            return vec![self.empty(
                "bookmark",
                "Nothing saved yet",
                "Select a layer in any file and press Ctrl Alt K. It lands here, ready to copy into another file.",
            )];
        }
        let gap = th.space("3");
        let width = (th.layout("content-max") - gap * 3.) / 4.;
        let mut out = Vec::new();
        for (kind, title) in [
            (Kind::Component, "Components"),
            (Kind::Snippet, "Snippets"),
            (Kind::System, "Design systems"),
        ] {
            let cards: Vec<AnyElement> = self
                .items
                .iter()
                .enumerate()
                .filter(|(_, it)| it.kind == kind)
                .map(|(i, it)| self.library_card(i, it, width, cx))
                .collect();
            if cards.is_empty() {
                continue;
            }
            let n = cards.len();
            let grid = div()
                .grid()
                .grid_cols(4)
                .gap(gap)
                .children(cards)
                .into_any_element();
            out.push(self.section(title, Some(n.to_string()), grid));
        }
        out
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let th = self.th.clone();
        let (title, body) = match self.section {
            0 => ("Home", self.home(cx)),
            1 => ("Library", self.library(cx)),
            _ => ("Fonts", self.fonts(cx)),
        };
        let mut actions: Vec<AnyElement> = Vec::new();
        if self.section == 2 {
            actions.push(self.weight_control(cx));
            let add = ui::button(
                &th,
                &self.motion,
                "home-add-fonts",
                "Add fonts",
                Some("upload"),
                Variant::Secondary,
            );
            actions.push(
                div()
                    .id("home-add-fonts-wrap")
                    .on_click(cx.listener(|s, _, _, cx| s.add_fonts(cx)))
                    .child(add)
                    .into_any_element(),
            );
        }
        let gap = th.space("6");
        let follower = self.follower(window.viewport_size());
        div()
            .relative()
            .flex()
            .size_full()
            .bg(th.color("bg-app"))
            .text_color(th.color("text-primary"))
            .on_mouse_move(cx.listener(move |s, e: &gpui::MouseMoveEvent, _, cx| {
                if let Some((x0, w0)) = s.scrub {
                    let steps = (f32::from(e.position.x - x0) / f32::from(gap)).round() as i32;
                    let w = (w0 as i32 + steps * 100).clamp(100, 900) as u16;
                    if w != s.weight {
                        s.weight = w;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if s.scrub.take().is_some() {
                        cx.notify();
                    }
                }),
            )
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
                            .gap(th.space("8"))
                            .w_full()
                            .max_w(th.layout("content-max"))
                            .mx_auto()
                            .pt(th.space("8"))
                            .pb(th.space("12"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(th.space("4"))
                                    .min_h(th.size("control-md"))
                                    .child(
                                        div()
                                            .t(&th, "h2")
                                            .text_color(th.color("text-primary"))
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(th.space("3"))
                                            .children(actions),
                                    ),
                            )
                            .children(body),
                    ),
            )
            .children(follower)
    }
}

/// A thumbnail of the real layout with rounded corners, centred when the page is shorter than
/// its frame. GPUI clips painting to rectangles, so the corners are cut by painting `ground`
/// (whatever sits behind the thumbnail) over them: a ring as thick as the radius, around the
/// frame, whose inner edge is the rounded corner, clipped to the frame.
fn thumb(
    th: &Theme,
    chrome: Chrome,
    thumb: Option<Arc<LayoutResult>>,
    empty_icon: &'static str,
    radius: gpui::Pixels,
    ground: gpui::Hsla,
) -> gpui::Div {
    div()
        .size_full()
        .overflow_hidden()
        .rounded(radius)
        .bg(th.color("bg-canvas"))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match thumb {
            Some(l) => d.child(
                canvas(
                    |_, _, _| {},
                    move |b, _, window, cx| {
                        let (page_w, page_h) = l.boxes.iter().fold((1.0, 1.0), |(w, h), b| {
                            (f32::max(w, b.x + b.w), f32::max(h, b.y + b.h))
                        });
                        let zoom = f32::from(b.size.width) / page_w;
                        let spare = (f32::from(b.size.height) - page_h * zoom).max(0.0);
                        let view = View {
                            origin: b.origin + gpui::point(gpui::px(0.), gpui::px(spare / 2.)),
                            zoom,
                        };
                        paint::paint(&l, view, b, Overlay::default(), chrome, window, cx);
                        round_corners(window, b, radius, ground);
                    },
                )
                .size_full(),
            ),
            None => d.child(icon(
                empty_icon,
                th.size("icon-lg"),
                th.color("icon-secondary"),
                th.tone_mix(),
            )),
        })
}

/// Paints `ground` over the corners of `b` outside a `radius` curve: a ring as thick as the
/// radius around the frame, clipped to it. GPUI only clips to rectangles.
fn round_corners(
    window: &mut Window,
    b: gpui::Bounds<gpui::Pixels>,
    radius: gpui::Pixels,
    ground: gpui::Hsla,
) {
    let ring = gpui::Bounds {
        origin: b.origin - gpui::point(radius, radius),
        size: b.size + gpui::size(radius * 2., radius * 2.),
    };
    window.with_content_mask(Some(gpui::ContentMask { bounds: b }), |w| {
        w.paint_quad(gpui::quad(
            ring,
            radius * 2.,
            gpui::transparent_black(),
            radius,
            ground,
            gpui::BorderStyle::Solid,
        ));
    });
}

/// A library item's preview: its layout contained and centred on its page (never more
/// than twice its size, so a button stays a button), or a design system's colours side by side.
fn preview(
    th: &Theme,
    chrome: Chrome,
    p: Preview,
    radius: gpui::Pixels,
    ground: gpui::Hsla,
) -> gpui::Div {
    let edge = th.border_width("thin");
    let frame = div()
        .relative()
        .size_full()
        .flex()
        .overflow_hidden()
        .rounded(radius);
    let body = match p {
        // On the page colour it was designed on, so dark text on a transparent row still reads,
        // with a hairline so a white page keeps its edge on a white card.
        Preview::Layout(l, r) => frame
            .bg(chrome.page)
            .border(edge)
            .border_color(th.color("border-subtle"))
            .child(
                canvas(
                    |_, _, _| {},
                    move |b, _, window, cx| {
                        // The frame is the page; the scratch page's own edge would box the item in.
                        let chrome = Chrome {
                            page_edge: gpui::transparent_black(),
                            ..chrome
                        };
                        let zoom = (f32::from(b.size.width) * 0.7 / r[2].max(1.0))
                            .min(f32::from(b.size.height) * 0.7 / r[3].max(1.0))
                            .min(2.0);
                        let c = b.center();
                        let view = View {
                            origin: gpui::point(
                                c.x - gpui::px((r[0] + r[2] / 2.0) * zoom),
                                c.y - gpui::px((r[1] + r[3] / 2.0) * zoom),
                            ),
                            zoom,
                        };
                        paint::paint(&l, view, b, Overlay::default(), chrome, window, cx);
                    },
                )
                .size_full(),
            ),
        Preview::Swatches(cs) => {
            frame.children(cs.into_iter().map(|c| div().flex_1().h_full().bg(c)))
        }
        Preview::None => frame
            .bg(th.color("bg-canvas"))
            .items_center()
            .justify_center()
            .child(icon(
                "component",
                th.size("icon-lg"),
                th.color("icon-secondary"),
                th.tone_mix(),
            )),
    };
    body.child(
        canvas(
            |_, _, _| {},
            move |b, _, window, _| round_corners(window, b, radius, ground),
        )
        // Out over the hairline, whose corner would otherwise show past the curve.
        .absolute()
        .top(-edge)
        .left(-edge)
        .right(-edge)
        .bottom(-edge),
    )
}

/// The hover colour laid over the card's, as one opaque colour. The token is translucent, and a
/// translucent colour can't hide anything painted under it, such as a thumbnail's corners.
fn solid_hover(th: &Theme) -> gpui::Hsla {
    let hover: gpui::Rgba = th.color("bg-hover").into();
    let top = gpui::Rgba { a: 1.0, ..hover };
    crate::ds::motion::mix(th.comp_color("card", "bg"), top.into(), hover.a)
}

/// What a family offers, for the pill that follows the pointer: "4 weights · italic".
fn offer(f: &Family) -> String {
    let w = plural(f.weights.len(), "weight");
    if f.italic {
        format!("{w} · italic")
    } else {
        w
    }
}

fn plural(n: usize, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}

fn files(n: usize) -> String {
    plural(n, "file")
}

/// The first family of every `font-family` a document sets, on nodes and on text runs.
fn families(doc: &omarki_core::Doc) -> std::collections::BTreeSet<String> {
    let key = omarki_core::StyleKey::FontFamily;
    let mut out = std::collections::BTreeSet::new();
    let mut take = |st: &omarki_core::Style| {
        if let Some(f) = st
            .get_css(key, &omarki_core::Braces)
            .and_then(|v| crate::ds::fonts::first_family(&v))
        {
            out.insert(f);
        }
    };
    for n in doc.nodes() {
        take(&n.style);
        if let omarki_core::NodeKind::Text { runs } = &n.kind {
            runs.iter().for_each(|r| take(&r.style));
        }
    }
    out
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

    #[test]
    fn finds_the_families_a_file_asks_for() {
        let (doc, _, _) = crate::sample();
        assert!(super::families(&doc).contains("Matter"));
    }
}
