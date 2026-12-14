//! The design canvas. It paints the display list from `omarki-layout` and nothing else, so what the
//! canvas shows, what `get_layout` reports and what exports produce come from one layout pass.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, Font, FontStyle, FontWeight, Hsla, Pixels,
    Point, Rgba, SharedString, StrikethroughStyle, TextRun, TextSystem, UnderlineStyle, Window,
    WindowTextSystem, fill, font, linear_color_stop, linear_gradient, point, px, quad, size,
};
use omarki_core::NodeId;
use omarki_core::css::TextAlign;
use omarki_layout::paint::{Fill, Paint};
use omarki_layout::{Face, LayoutBox, LayoutResult, TextMeasurer};

use crate::ds::fonts::SANS;

/// Measures with the same shaper and the same face the canvas paints with, kerning included, so
/// wraps match Chrome's. Runs off the UI thread. Words are shaped whole and cached per face and
/// size for the life of the studio; lines are joined with the shaped space advance.
pub struct GpuiText {
    inner: Mutex<Shaper>,
}

struct Shaper {
    sys: Arc<TextSystem>,
    ts: WindowTextSystem,
    font: Font,
    /// Families the platform can shape, read on first need. A design's family outside it
    /// measures in Matter, which is also what the canvas paints it in.
    names: Option<std::collections::HashSet<String>>,
    words: HashMap<(SharedString, u16, bool, u32, String), f32>,
}

impl Shaper {
    /// The face the canvas will paint: the design's family when loaded, else Matter.
    fn font(&mut self, face: Face<'_>) -> Font {
        let family = match face.family {
            Some(f) => {
                let sys = &self.sys;
                let names = self
                    .names
                    .get_or_insert_with(|| sys.all_font_names().into_iter().collect());
                if names.contains(f) {
                    SharedString::from(f.to_string())
                } else {
                    self.font.family.clone()
                }
            }
            None => self.font.family.clone(),
        };
        Font {
            family,
            weight: FontWeight(face.weight as f32),
            style: if face.italic {
                FontStyle::Italic
            } else {
                FontStyle::Normal
            },
            ..self.font.clone()
        }
    }

    fn word(&mut self, word: &str, size: f32, font: &Font) -> f32 {
        if word.is_empty() {
            return 0.0;
        }
        let key = (
            font.family.clone(),
            font.weight.0 as u16,
            font.style == FontStyle::Italic,
            size.to_bits(),
            word.to_string(),
        );
        if let Some(w) = self.words.get(&key) {
            return *w;
        }
        let run = TextRun {
            len: word.len(),
            font: font.clone(),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let w = f32::from(
            self.ts
                .layout_line(SharedString::from(word.to_string()), px(size), &[run], None)
                .width,
        );
        self.words.insert(key, w);
        w
    }

    fn wrap(
        &mut self,
        text: &str,
        size: f32,
        face: Face<'_>,
        spacing: f32,
        max: Option<f32>,
    ) -> omarki_layout::Wrapped {
        let font = self.font(face);
        let space = self.word(" ", size, &font) + spacing;
        omarki_layout::wrap(text, max, space, &mut |w| {
            self.word(w, size, &font) + spacing * w.chars().count() as f32
        })
    }
}

impl GpuiText {
    pub fn new(ts: Arc<TextSystem>) -> Self {
        GpuiText {
            inner: Mutex::new(Shaper {
                sys: ts.clone(),
                ts: WindowTextSystem::new(ts),
                font: font(SANS),
                names: None,
                words: HashMap::new(),
            }),
        }
    }

    fn shaper(&self) -> std::sync::MutexGuard<'_, Shaper> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl TextMeasurer for GpuiText {
    /// Blink's rule: ascent and descent each rounded to whole pixels, then summed. Blink also
    /// adds the rounded line gap, which GPUI does not expose; Matter and Season Mix both set it to 0.
    fn normal_line_height(&self, font_size: f32) -> f32 {
        let sh = self.shaper();
        let id = sh.ts.resolve_font(&sh.font);
        let size = px(font_size);
        let m = |v: Pixels| f32::from(v).abs().round();
        m(sh.ts.ascent(id, size)) + m(sh.ts.descent(id, size))
    }

    fn measure(
        &self,
        text: &str,
        font_size: f32,
        face: Face<'_>,
        line_height: f32,
        letter_spacing: f32,
        max_width: Option<f32>,
    ) -> (f32, f32) {
        let w = self
            .shaper()
            .wrap(text, font_size, face, letter_spacing, max_width);
        (w.widest.ceil(), w.lines.max(1) as f32 * line_height)
    }

    fn breaks(
        &self,
        text: &str,
        font_size: f32,
        face: Face<'_>,
        letter_spacing: f32,
        max_width: f32,
    ) -> Vec<usize> {
        self.shaper()
            .wrap(text, font_size, face, letter_spacing, Some(max_width))
            .breaks
    }
}

/// The design's own family when it is loaded, else Matter. Only the first family of a stack counts.
fn family(want: Option<&str>, window: &Window) -> SharedString {
    thread_local! {
        static LOADED: std::cell::RefCell<Option<std::collections::HashSet<String>>> = const { std::cell::RefCell::new(None) };
    }
    let Some(first) = want
        .and_then(|f| f.split(',').next())
        .map(|f| f.trim().trim_matches(['"', '\'']).to_string())
    else {
        return SANS.into();
    };
    LOADED.with(|l| {
        let mut l = l.borrow_mut();
        let names =
            l.get_or_insert_with(|| window.text_system().all_font_names().into_iter().collect());
        if names.contains(&first) {
            first.into()
        } else {
            SANS.into()
        }
    })
}

pub fn hsla(c: omarki_core::Color) -> Hsla {
    Rgba {
        r: c.r as f32 / 255.0,
        g: c.g as f32 / 255.0,
        b: c.b as f32 / 255.0,
        a: c.a as f32 / 255.0,
    }
    .into()
}

/// Canvas chrome colours, resolved from the theme once per frame.
#[derive(Clone, Copy)]
pub struct Chrome {
    pub select: Hsla,
    pub text_sel: Hsla,
    pub marquee: Hsla,
    pub guide: Hsla,
    pub guide_w: Pixels,
    pub guide_tick: Pixels,
    pub snap: Pixels,
    pub caret_w: Pixels,
    pub select_fg: Hsla,
    pub handle: Hsla,
    pub placeholder: Hsla,
    pub page: Hsla,
    pub page_edge: Hsla,
    pub select_w: Pixels,
    pub hover_w: Pixels,
    pub handle_size: Pixels,
    pub handle_radius: Pixels,
    pub label_h: Pixels,
    pub label_radius: Pixels,
    pub label_px: Pixels,
    pub label_offset: Pixels,
    pub label_font: Pixels,
}

impl Chrome {
    pub fn new(th: &crate::ds::tokens::Theme) -> Self {
        let c = |k| th.comp_color("canvas", k);
        let l = |k| th.comp_px("canvas", k);
        Chrome {
            select: c("selection"),
            text_sel: c("text-selection"),
            marquee: c("marquee"),
            guide: c("guide"),
            guide_w: l("guide-width"),
            guide_tick: l("guide-tick"),
            snap: l("snap-distance"),
            caret_w: l("caret-width"),
            select_fg: c("selection-fg"),
            handle: c("handle-bg"),
            placeholder: c("image-placeholder"),
            page: gpui::white(),
            page_edge: c("page-edge"),
            select_w: l("selection-width"),
            hover_w: l("hover-width"),
            handle_size: l("handle-size"),
            handle_radius: l("handle-radius"),
            label_h: l("label-height"),
            label_radius: l("label-radius"),
            label_px: l("label-padding-x"),
            label_offset: l("label-offset"),
            label_font: l("label-font-size"),
        }
    }
}

/// Where the design sits on screen: `screen = origin + design * zoom`.
#[derive(Clone, Copy)]
pub struct View {
    pub origin: Point<Pixels>,
    pub zoom: f32,
}

impl View {
    pub fn rect(self, b: &LayoutBox) -> Bounds<Pixels> {
        Bounds {
            origin: point(
                self.origin.x + px(b.x * self.zoom),
                self.origin.y + px(b.y * self.zoom),
            ),
            size: size(px(b.w * self.zoom), px(b.h * self.zoom)),
        }
    }

    /// A design-space rectangle `[x, y, w, h]` on screen.
    pub fn design_rect(self, r: [f32; 4]) -> Bounds<Pixels> {
        Bounds {
            origin: point(
                self.origin.x + px(r[0] * self.zoom),
                self.origin.y + px(r[1] * self.zoom),
            ),
            size: size(px(r[2] * self.zoom), px(r[3] * self.zoom)),
        }
    }

    pub fn to_design(self, p: Point<Pixels>) -> (f32, f32) {
        (
            f32::from(p.x - self.origin.x) / self.zoom,
            f32::from(p.y - self.origin.y) / self.zoom,
        )
    }
}

/// The deepest box under a design-space point.
pub fn hit(layout: &LayoutResult, x: f32, y: f32) -> Option<NodeId> {
    layout
        .boxes
        .iter()
        .filter(|b| x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h)
        .max_by_key(|b| b.depth)
        .map(|b| b.source)
}

fn intersect(a: Bounds<Pixels>, b: Bounds<Pixels>) -> Bounds<Pixels> {
    let x0 = a.origin.x.max(b.origin.x);
    let y0 = a.origin.y.max(b.origin.y);
    let x1 = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
    let y1 = (a.origin.y + a.size.height).min(b.origin.y + b.size.height);
    Bounds {
        origin: point(x0, y0),
        size: size((x1 - x0).max(px(0.)), (y1 - y0).max(px(0.))),
    }
}

/// Everything drawn over the design: selection, hover, a move's drop target, a text caret.
#[derive(Clone, Default)]
pub struct Overlay {
    pub selected: Option<NodeId>,
    /// The rest of a multi-selection: outlined, without handles.
    pub also: std::rc::Rc<[NodeId]>,
    /// A rubber band being dragged, corners in design units.
    pub marquee: Option<([f32; 2], [f32; 2])>,
    /// Snapping guides for the resize in progress, in design units.
    pub guides: std::rc::Rc<[crate::snap::Guide]>,
    /// Measured distances: gaps to neighbours while resizing, or Alt redlines.
    pub gaps: std::rc::Rc<[crate::snap::Gap]>,
    pub hovered: Option<NodeId>,
    pub drop: Option<(NodeId, [f32; 4])>,
    /// Node being typed into, the caret's byte offset, and whether all of it is selected.
    pub caret: Option<(NodeId, usize, bool)>,
}

/// Distances as a hairline across the gap with end ticks and the value in a pill at its middle.
fn paint_gaps(
    gaps: &[crate::snap::Gap],
    view: View,
    chrome: Chrome,
    window: &mut Window,
    cx: &mut App,
) {
    let w = chrome.guide_w;
    for g in gaps {
        let a = view.design_rect([g.a[0], g.a[1], 0.0, 0.0]).origin;
        let b = view.design_rect([g.b[0], g.b[1], 0.0, 0.0]).origin;
        let flat = a.y == b.y;
        let t = chrome.guide_tick / 2.;
        let r = if flat {
            Bounds::from_corners(point(a.x.min(b.x), a.y), point(a.x.max(b.x), a.y + w))
        } else {
            Bounds::from_corners(point(a.x, a.y.min(b.y)), point(a.x + w, a.y.max(b.y)))
        };
        window.paint_quad(fill(r, chrome.guide));
        for p in [a, b] {
            let tick = if flat {
                Bounds::from_corners(point(p.x, p.y - t), point(p.x + w, p.y + t))
            } else {
                Bounds::from_corners(point(p.x - t, p.y), point(p.x + t, p.y + w))
            };
            window.paint_quad(fill(tick, chrome.guide));
        }
        let v = (g.value * 10.0).round() / 10.0;
        let label: SharedString = if v.fract() == 0.0 {
            format!("{v:.0}").into()
        } else {
            format!("{v:.1}").into()
        };
        let mid = point((a.x + b.x) / 2., (a.y + b.y) / 2.);
        let room = if flat {
            (b.x - a.x).abs()
        } else {
            (b.y - a.y).abs()
        };
        // A label wider than its gap would cover what it measures: set it above the boxes for a
        // horizontal gap, to their right for a vertical one.
        let need = chrome.label_h * 3.;
        let at = if room >= need {
            mid
        } else if flat {
            let top = view.design_rect([0.0, g.span[0], 0.0, 0.0]).origin.y;
            point(mid.x, top - chrome.label_offset - chrome.label_h)
        } else {
            let right = view.design_rect([g.span[1], 0.0, 0.0, 0.0]).origin.x;
            point(right + chrome.label_offset + chrome.label_h, mid.y)
        };
        pill(label, at, chrome.guide, chrome, window, cx);
    }
}

/// Snapping guides: hairlines through aligned edges and centres, and for equal sizes a bracket
/// set off beside each box so it never hides the box's own edge.
fn paint_guides(guides: &[crate::snap::Guide], view: View, chrome: Chrome, window: &mut Window) {
    let w = chrome.guide_w;
    let line = |window: &mut Window, a: Point<Pixels>, b: Point<Pixels>| {
        let r = Bounds::from_corners(
            point(a.x.min(b.x), a.y.min(b.y)),
            point(
                a.x.max(b.x).max(a.x.min(b.x) + w),
                a.y.max(b.y).max(a.y.min(b.y) + w),
            ),
        );
        window.paint_quad(fill(r, chrome.guide));
    };
    for g in guides {
        let r = view.design_rect([g.a[0], g.a[1], 0.0, 0.0]).origin;
        let s = view.design_rect([g.b[0], g.b[1], 0.0, 0.0]).origin;
        if !g.size {
            line(window, r, s);
            continue;
        }
        let t = chrome.guide_tick;
        let across = if r.y == s.y {
            point(px(0.), t)
        } else {
            point(t, px(0.))
        };
        let (r, s) = (r - across, s - across);
        line(window, r, s);
        for p in [r, s] {
            line(window, p - across * 0.5, p + across * 0.5);
        }
    }
}

pub fn paint(
    layout: &LayoutResult,
    view: View,
    clip: Bounds<Pixels>,
    o: Overlay,
    chrome: Chrome,
    window: &mut Window,
    cx: &mut App,
) {
    let Overlay {
        selected,
        also,
        marquee,
        guides,
        gaps,
        hovered,
        drop,
        caret,
    } = o;
    let mut clips: Vec<(usize, Bounds<Pixels>)> = Vec::new();
    for (i, b) in layout.boxes.iter().enumerate() {
        while clips.last().is_some_and(|(d, _)| *d >= b.depth) {
            clips.pop();
        }
        let mask = clips.last().map(|(_, c)| *c).unwrap_or(clip);
        let rect = view.rect(b);
        if intersect(rect, mask).size.width <= px(0.) && b.paint.as_ref().is_none_or(|p| !p.clip) {
            continue;
        }
        window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
            if i == 0 {
                // A document's canvas is white unless it says otherwise, as in a browser.
                window.paint_quad(quad(
                    rect,
                    px(0.),
                    chrome.page,
                    px(0.),
                    gpui::transparent_black(),
                    BorderStyle::Solid,
                ));
            }
            if let Some(p) = &b.paint {
                let caret = caret.filter(|c| c.0 == b.source).map(|c| (c.1, c.2));
                paint_box(p, rect, view.zoom, chrome, caret, window, cx);
                let empty = p
                    .text
                    .as_ref()
                    .is_none_or(|t| t.runs.iter().all(|r| r.text.is_empty()));
                if caret.is_some() && empty {
                    let [it, _, ib, il] = p.inset.map(|v| px(v * view.zoom));
                    window.paint_quad(quad(
                        Bounds {
                            origin: point(rect.origin.x + il, rect.origin.y + it),
                            size: size(chrome.caret_w, (rect.size.height - it - ib).max(px(1.))),
                        },
                        px(0.),
                        chrome.select,
                        px(0.),
                        gpui::transparent_black(),
                        BorderStyle::Solid,
                    ));
                }
            }
        });
        if i == 0 {
            // The page's edge, so a light page still reads against a light canvas.
            window.paint_quad(quad(
                rect,
                px(0.),
                gpui::transparent_black(),
                chrome.hover_w,
                chrome.page_edge,
                BorderStyle::Solid,
            ));
        }
        if b.paint.as_ref().is_some_and(|p| p.clip) {
            clips.push((b.depth, intersect(rect, mask)));
        }
    }

    window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
        if let Some(b) = hovered
            .filter(|h| Some(*h) != selected && !also.contains(h))
            .and_then(|h| layout.by_source(h))
        {
            window.paint_quad(quad(
                view.rect(b),
                px(0.),
                gpui::transparent_black(),
                chrome.hover_w,
                chrome.select,
                BorderStyle::Solid,
            ));
        }
        if let Some((a, b)) = marquee {
            let r = view.design_rect([
                a[0].min(b[0]),
                a[1].min(b[1]),
                (a[0] - b[0]).abs(),
                (a[1] - b[1]).abs(),
            ]);
            window.paint_quad(quad(
                r,
                px(0.),
                chrome.marquee,
                chrome.hover_w,
                chrome.select,
                BorderStyle::Solid,
            ));
        }
        paint_guides(&guides, view, chrome, window);
        paint_gaps(&gaps, view, chrome, window, cx);
        for b in also.iter().filter_map(|s| layout.by_source(*s)) {
            window.paint_quad(quad(
                view.rect(b),
                px(0.),
                gpui::transparent_black(),
                chrome.select_w,
                chrome.select,
                BorderStyle::Solid,
            ));
        }
        if let Some(b) = selected.and_then(|s| layout.by_source(s)) {
            selection(b, view, chrome, window, cx);
        }
        // While moving: the receiving frame's outline and a bar where the layer will land.
        if let Some((parent, bar)) = drop {
            if let Some(b) = layout.by_source(parent) {
                window.paint_quad(quad(
                    view.rect(b),
                    px(0.),
                    gpui::transparent_black(),
                    chrome.hover_w,
                    chrome.select,
                    BorderStyle::Solid,
                ));
            }
            let mut r = view.design_rect(bar);
            let t = chrome.select_w * 2.;
            if r.size.width < r.size.height {
                r.origin.x -= t / 2.;
                r.size.width = t;
            } else {
                r.origin.y -= t / 2.;
                r.size.height = t;
            }
            window.paint_quad(quad(
                r,
                t / 2.,
                chrome.select,
                px(0.),
                gpui::transparent_black(),
                BorderStyle::Solid,
            ));
        }
    });
}

/// Radii clamped to half the box, as CSS does: a 999px pill radius on a 40px box is 20px.
fn corners(r: [f32; 4], zoom: f32, rect: Bounds<Pixels>) -> Corners<Pixels> {
    let max = f32::from(rect.size.width.min(rect.size.height)) / 2.0;
    let c = |v: f32| px((v * zoom).min(max));
    Corners {
        top_left: c(r[0]),
        top_right: c(r[1]),
        bottom_right: c(r[2]),
        bottom_left: c(r[3]),
    }
}

fn paint_box(
    p: &Paint,
    rect: Bounds<Pixels>,
    zoom: f32,
    chrome: Chrome,
    caret: Option<(usize, bool)>,
    window: &mut Window,
    cx: &mut App,
) {
    let radius = corners(p.radius, zoom, rect);
    let fade = |c: Hsla| c.opacity(p.opacity);
    for f in &p.fills {
        let bg = match f {
            Fill::Solid(c) => fade(hsla(*c)).into(),
            Fill::Linear {
                angle,
                from,
                to,
                at,
            } => linear_gradient(
                *angle,
                linear_color_stop(fade(hsla(*from)), at[0]),
                linear_color_stop(fade(hsla(*to)), at[1]),
            ),
        };
        window.paint_quad(quad(
            rect,
            radius,
            bg,
            px(0.),
            gpui::transparent_black(),
            BorderStyle::Solid,
        ));
    }
    if p.image.is_some() {
        window.paint_quad(quad(
            rect,
            radius,
            fade(chrome.placeholder),
            px(0.),
            gpui::transparent_black(),
            BorderStyle::Solid,
        ));
    }
    if let Some(b) = p.border {
        // GPUI strokes a quad in one colour, so each distinct colour gets a quad carrying only
        // its own sides' widths. One quad in the common case of a uniform border.
        let mut done = [false; 4];
        for i in 0..4 {
            if done[i] || b.widths[i] <= 0.0 {
                continue;
            }
            let c = b.colors[i];
            let mut w = [px(0.); 4];
            for j in i..4 {
                if b.colors[j] == c && b.widths[j] > 0.0 {
                    w[j] = px(b.widths[j] * zoom);
                    done[j] = true;
                }
            }
            window.paint_quad(quad(
                rect,
                radius,
                gpui::transparent_black(),
                gpui::Edges {
                    top: w[0],
                    right: w[1],
                    bottom: w[2],
                    left: w[3],
                },
                fade(hsla(c)),
                BorderStyle::Solid,
            ));
        }
    }
    if let Some(t) = &p.text {
        let mut text = String::new();
        let mut runs = Vec::with_capacity(t.runs.len());
        for r in &t.runs {
            text.push_str(&r.text);
            runs.push(TextRun {
                len: r.text.len(),
                font: Font {
                    weight: FontWeight(r.weight as f32),
                    style: if r.italic {
                        FontStyle::Italic
                    } else {
                        FontStyle::Normal
                    },
                    ..font(family(r.family.as_deref(), window))
                },
                color: fade(hsla(r.color)),
                background_color: None,
                underline: r.underline.then(|| UnderlineStyle {
                    thickness: px(zoom.max(1.)),
                    ..Default::default()
                }),
                strikethrough: r.strike.then(|| StrikethroughStyle {
                    thickness: px(zoom.max(1.)),
                    ..Default::default()
                }),
            });
        }
        let Some(first) = t.runs.first() else { return };
        let [it, ir, ib, il] = p.inset.map(|v| px(v * zoom));
        let rect = Bounds {
            origin: point(rect.origin.x + il, rect.origin.y + it),
            size: size(
                (rect.size.width - il - ir).max(px(0.)),
                (rect.size.height - it - ib).max(px(0.)),
            ),
        };
        let line_h = px(t.line_height * zoom);
        let align = match t.align {
            TextAlign::Center => gpui::TextAlign::Center,
            TextAlign::Right | TextAlign::End => gpui::TextAlign::Right,
            _ => gpui::TextAlign::Left,
        };
        let font_px = px(first.font_size * zoom);
        let mut starts = vec![0];
        starts.extend(
            t.lines
                .iter()
                .copied()
                .filter(|b| *b > 0 && *b <= text.len()),
        );
        starts.push(text.len() + 1);
        let mut y = rect.origin.y;
        for pair in starts.windows(2) {
            let (a, b) = (pair[0], (pair[1] - 1).min(text.len()));
            let line_text = text[a..b].trim_end_matches(['\n', ' ']);
            let line_runs = slice_runs(&runs, a, a + line_text.len());
            let shape = |t: &str, r: &[TextRun], window: &mut Window| {
                window
                    .text_system()
                    .shape_line(SharedString::from(t.to_string()), font_px, r, None)
            };
            let line = (!line_text.is_empty()).then(|| shape(line_text, &line_runs, window));
            let width = line.as_ref().map_or(px(0.), |l| l.width());
            let left = rect.origin.x
                + match align {
                    gpui::TextAlign::Center => (rect.size.width - width) / 2.,
                    gpui::TextAlign::Right => rect.size.width - width,
                    _ => px(0.),
                };
            if let Some((at, all)) = caret {
                if all {
                    window.paint_quad(quad(
                        Bounds {
                            origin: point(left, y),
                            size: size(width.max(chrome.caret_w), line_h),
                        },
                        px(0.),
                        chrome.text_sel,
                        px(0.),
                        gpui::transparent_black(),
                        BorderStyle::Solid,
                    ));
                } else if at >= a && (at <= a + line_text.len() || pair[1] > text.len()) {
                    let end = at.min(a + line_text.len());
                    let before = &text[a..end];
                    let x = if before.is_empty() {
                        px(0.)
                    } else {
                        shape(before, &slice_runs(&runs, a, end), window).width()
                    };
                    window.paint_quad(quad(
                        Bounds {
                            origin: point(left + x - chrome.caret_w / 2., y),
                            size: size(chrome.caret_w, line_h),
                        },
                        px(0.),
                        chrome.select,
                        px(0.),
                        gpui::transparent_black(),
                        BorderStyle::Solid,
                    ));
                }
            }
            if let Some(line) = line {
                let _ = line.paint(
                    point(rect.origin.x, y),
                    line_h,
                    align,
                    Some(rect.size.width),
                    window,
                    cx,
                );
            }
            y += line_h;
        }
    }
}

/// The runs covering bytes `a..b` of the joined text, cut to fit.
fn slice_runs(runs: &[TextRun], a: usize, b: usize) -> Vec<TextRun> {
    let mut out = Vec::new();
    let mut at = 0;
    for r in runs {
        let (s, e) = (at.max(a), (at + r.len).min(b));
        if s < e {
            out.push(TextRun {
                len: e - s,
                ..r.clone()
            });
        }
        at += r.len;
    }
    out
}

fn selection(b: &LayoutBox, view: View, chrome: Chrome, window: &mut Window, cx: &mut App) {
    let r = view.rect(b);
    window.paint_quad(quad(
        r,
        px(0.),
        gpui::transparent_black(),
        chrome.select_w,
        chrome.select,
        BorderStyle::Solid,
    ));
    let h = chrome.handle_size;
    for (x, y) in [
        (r.origin.x, r.origin.y),
        (r.origin.x + r.size.width, r.origin.y),
        (r.origin.x, r.origin.y + r.size.height),
        (r.origin.x + r.size.width, r.origin.y + r.size.height),
    ] {
        window.paint_quad(quad(
            Bounds {
                origin: point(x - h / 2., y - h / 2.),
                size: size(h, h),
            },
            chrome.handle_radius,
            chrome.handle,
            chrome.hover_w,
            chrome.select,
            BorderStyle::Solid,
        ));
    }
    // Size pill under the selection, as in every design tool.
    let label: SharedString = format!("{} × {}", b.w.round(), b.h.round()).into();
    let below = point(
        r.origin.x + r.size.width / 2.,
        r.origin.y + r.size.height + chrome.label_offset + chrome.label_h / 2.,
    );
    pill(label, below, chrome.select, chrome, window, cx);
}

/// A label pill centred on `at`, in the selection's text colour on `bg`.
fn pill(
    label: SharedString,
    at: Point<Pixels>,
    bg: Hsla,
    chrome: Chrome,
    window: &mut Window,
    cx: &mut App,
) {
    let fs = chrome.label_font;
    let run = TextRun {
        len: label.len(),
        font: Font {
            weight: FontWeight::MEDIUM,
            ..font(SANS)
        },
        color: chrome.select_fg,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(label, fs, &[run], None);
    let pad = chrome.label_px;
    let w = line.width + pad * 2.;
    let pill = Bounds {
        origin: point(at.x - w / 2., at.y - chrome.label_h / 2.),
        size: size(w, chrome.label_h),
    };
    window.paint_quad(quad(
        pill,
        chrome.label_radius,
        bg,
        px(0.),
        gpui::transparent_black(),
        BorderStyle::Solid,
    ));
    let _ = line.paint(
        point(pill.origin.x + pad, pill.origin.y),
        chrome.label_h,
        gpui::TextAlign::Left,
        None,
        window,
        cx,
    );
}
