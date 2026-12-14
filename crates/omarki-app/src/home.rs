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
    root: PathBuf,
    /// Families the workspace's files ask for, with how many files use each.
    used: Vec<(String, usize)>,
    /// Font files added to this workspace.
    added: Vec<PathBuf>,
    /// Every family this machine can draw, bundled and added fonts included.
    installed: Vec<String>,
    _fonts: Option<Task<()>>,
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
                        meta: format!("Edited {} · {} layers", ago(secs), doc.len()).into(),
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
            (recent, templates, used)
        });
        let load = cx.spawn(async move |this, cx| {
            let (recent, templates, used) = job.await;
            let _ = this.update(cx, |s, cx| {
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
            items,
            loading: true,
            added: crate::ds::fonts::font_files(
                &crate::ds::fonts::workspace_dir(&workspace_root()),
            ),
            installed: installed(cx),
            root: workspace_root(),
            used: Vec::new(),
            _fonts: None,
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
                s.installed = installed(cx);
                cx.notify();
            });
        }));
    }

    /// Takes a font file out of the workspace. GPUI keeps a loaded face until the app restarts.
    fn remove_font(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if std::fs::remove_file(&path).is_ok() {
            self.added.retain(|p| *p != path);
            cx.notify();
        }
    }

    fn font_row(
        &self,
        name: &str,
        meta: String,
        status: Option<(&'static str, &'static str)>,
        preview: bool,
    ) -> gpui::Div {
        let th = &self.th;
        div()
            .flex()
            .items_center()
            .gap(th.space("4"))
            .h(th.size("control-xl"))
            .px(th.space("3"))
            .border_b(th.border_width("thin"))
            .border_color(th.color("border-subtle"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .t(th, "body-lg")
                    .text_color(th.color("text-primary"))
                    // Previews at heading size: at body size a typeface's details (serifs,
                    // terminals) fall under a pixel and every family reads as the same sans.
                    .when(preview, |d| {
                        let h = th.text("h2");
                        d.font_family(SharedString::from(name.to_string()))
                            .text_size(gpui::px(h.size))
                            .line_height(gpui::px(h.line))
                    })
                    .child(name.to_string()),
            )
            .child(
                div()
                    .t(th, "caption")
                    .text_color(th.color("text-tertiary"))
                    .child(meta),
            )
            .when_some(status, |d, (label, tone)| {
                d.child(
                    div()
                        .h(th.comp_px("tag", "height"))
                        .px(th.comp_px("tag", "padding-x"))
                        .flex()
                        .items_center()
                        .rounded(th.comp_px("tag", "radius"))
                        .border(th.border_width("thin"))
                        .border_color(th.color("border-subtle"))
                        .t(th, "caption")
                        .text_color(th.color(tone))
                        .child(label),
                )
            })
    }

    fn fonts(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let th = &self.th;
        let has = |f: &str| self.installed.iter().any(|i| i.eq_ignore_ascii_case(f));
        let missing = self
            .used
            .iter()
            .filter(|(f, _)| !crate::ds::fonts::is_generic(f) && !has(f))
            .count();
        let mut out = vec![self.heading(
            "Used in this workspace",
            Some(match missing {
                0 => format!("{} families", self.used.len()),
                n => format!("{} families · {n} missing", self.used.len()),
            }),
        )];
        if self.used.is_empty() {
            out.push(self.empty(
                "file-text",
                "No text yet",
                "Families your files ask for show here, with a warning when this computer cannot draw one.",
            ));
        } else {
            out.push(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap_x(th.space("6"))
                    .children(self.used.iter().map(|(f, n)| {
                        let generic = crate::ds::fonts::is_generic(f);
                        let ok = generic || has(f);
                        let files = if *n == 1 {
                            "1 file".to_string()
                        } else {
                            format!("{n} files")
                        };
                        self.font_row(
                            f,
                            files,
                            Some(match (generic, ok) {
                                (true, _) => ("Generic", "text-tertiary"),
                                (_, true) => ("Installed", "success"),
                                _ => ("Missing", "danger"),
                            }),
                            ok,
                        )
                    }))
                    .into_any_element(),
            );
        }
        out.push(div().h(th.space("4")).into_any_element());
        out.push(self.heading(
            "Added to this workspace",
            Some(match self.added.len() {
                1 => "1 file · kept in .omarki/fonts".to_string(),
                n => format!("{n} files · kept in .omarki/fonts"),
            }),
        ));
        if self.added.is_empty() {
            out.push(self.empty(
                "upload",
                "No fonts added",
                "Add .ttf or .otf files and they load for every file in this workspace, on any machine that opens it.",
            ));
        } else {
            out.push(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap_x(th.space("6"))
                    .children(self.added.iter().enumerate().map(|(i, p)| {
                        let path = p.clone();
                        let file = p
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                        let this = cx.entity().downgrade();
                        self.font_row(&file, format!("{} KB", size.div_ceil(1024)), None, false)
                            .child(ui::icon_button(
                                th,
                                &self.motion,
                                format!("font-remove-{i}"),
                                "trash",
                                false,
                                move |_, _, cx| {
                                    let path = path.clone();
                                    let _ = this.update(cx, |s, cx| s.remove_font(path, cx));
                                },
                            ))
                    }))
                    .into_any_element(),
            );
        }
        out.push(div().h(th.space("4")).into_any_element());
        out.push(self.heading(
            "On this computer",
            Some(format!("{} families", self.installed.len())),
        ));
        out.push(
            div()
                .grid()
                .grid_cols(2)
                .gap_x(th.space("6"))
                .children(self.installed.iter().map(|f| {
                    let used = self
                        .used
                        .iter()
                        .find(|(u, _)| u.eq_ignore_ascii_case(f))
                        .map(|(_, n)| *n);
                    self.font_row(
                        f,
                        match used {
                            Some(1) => "used in 1 file".into(),
                            Some(n) => format!("used in {n} files"),
                            None => String::new(),
                        },
                        None,
                        true,
                    )
                }))
                .into_any_element(),
        );
        out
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
            1 => ("Library", self.library()),
            _ => ("Fonts", self.fonts(cx)),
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
                                    .child(
                                        div()
                                            .flex()
                                            .gap(th.space("2"))
                                            .when(self.section == 2, |d| {
                                                let el = ui::button(
                                                    &th,
                                                    &self.motion,
                                                    "home-add-fonts",
                                                    "Add fonts",
                                                    Some("upload"),
                                                    Variant::Secondary,
                                                );
                                                d.child(
                                                    div()
                                                        .id("home-add-fonts-wrap")
                                                        .on_click(cx.listener(|s, _, _, cx| {
                                                            s.add_fonts(cx)
                                                        }))
                                                        .child(el),
                                                )
                                            })
                                            .child({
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
                                            }),
                                    ),
                            )
                            .children(body),
                    ),
            )
    }
}

/// Every family the text system can draw, sorted, without GPUI's private ".SystemUIFont" style names.
fn installed(cx: &gpui::App) -> Vec<String> {
    let mut v: Vec<String> = cx
        .text_system()
        .all_font_names()
        .into_iter()
        .filter(|n| !n.starts_with('.'))
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v.dedup();
    v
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
