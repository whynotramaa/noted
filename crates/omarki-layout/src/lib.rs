pub mod paint;
use omarki_core::css::{self, Dim, LineHeight, Track, Value};
use omarki_core::{ActiveModes, Doc, NodeId, NodeKind, RNode, Resolver, Style};
use serde::Serialize;
use taffy::prelude::*;

pub mod text;

pub use text::{ApproxText, Face, TextMeasurer, Wrapped, wrap};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LayoutBox {
    pub key: String,
    pub source: NodeId,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub depth: usize,
    /// Only filled by [`layout_for_paint`].
    #[serde(skip)]
    pub paint: Option<Box<paint::Paint>>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct LayoutResult {
    pub boxes: Vec<LayoutBox>,
    pub modes: Vec<String>,
}

impl LayoutResult {
    pub fn get(&self, key: &str) -> Option<&LayoutBox> {
        self.boxes.iter().find(|b| b.key == key)
    }

    pub fn by_source(&self, id: NodeId) -> Option<&LayoutBox> {
        self.boxes.iter().find(|b| b.source == id)
    }

    /// Children that spill past their parent's box, the usual cause of a broken responsive layout.
    pub fn overflows(&self, tolerance: f32) -> Vec<(&LayoutBox, &LayoutBox)> {
        let mut out = Vec::new();
        let mut stack: Vec<&LayoutBox> = Vec::new();
        for b in &self.boxes {
            while stack.last().is_some_and(|p| p.depth >= b.depth) {
                stack.pop();
            }
            if let Some(p) = stack.last()
                && (b.x + b.w > p.x + p.w + tolerance
                    || b.y + b.h > p.y + p.h + tolerance
                    || b.x < p.x - tolerance)
            {
                out.push((*p, b));
            }
            stack.push(b);
        }
        out
    }
}

/// Breakpoint modes active at `width`, widest first so narrower ones win, like max-width media queries.
pub fn breakpoint_modes(doc: &Doc, width: f32) -> Vec<String> {
    let mut bps: Vec<(&String, &f32)> = doc
        .breakpoints
        .iter()
        .filter(|(_, max)| width <= **max)
        .collect();
    bps.sort_by(|a, b| b.1.total_cmp(a.1));
    bps.into_iter()
        .map(|(n, _)| format!("breakpoint:{n}"))
        .collect()
}

pub fn token_modes(modes: &[String]) -> ActiveModes {
    modes
        .iter()
        .filter_map(|m| m.split_once(':'))
        .map(|(c, v)| (c.to_string(), v.to_string()))
        .collect()
}

struct Ctx<'a> {
    doc: &'a Doc,
    measurer: &'a dyn TextMeasurer,
    modes: Vec<String>,
    tmodes: ActiveModes,
    paint: bool,
}

impl Ctx<'_> {
    fn px(&self, v: &Value<Dim>) -> Option<Dim> {
        match v {
            Value::Literal(d) => Some(*d),
            Value::Token(t) => {
                let raw = self.doc.tokens.resolve(t, &self.tmodes).ok()?;
                <Dim as css::CssValue>::parse_css(&raw, &css::Braces).ok()
            }
        }
    }
}

fn dim<T: FromLength + FromPercent + TaffyAuto>(d: Option<Dim>) -> T {
    match d {
        Some(Dim::Px(v)) => T::from_length(v),
        Some(Dim::Rem(v)) => T::from_length(v * 16.0),
        Some(Dim::Percent(p)) => T::from_percent(p / 100.0),
        _ => T::AUTO,
    }
}

fn lp(d: Option<Dim>) -> LengthPercentage {
    match d {
        Some(Dim::Percent(p)) => LengthPercentage::percent(p / 100.0),
        Some(d) => LengthPercentage::length(d.px().unwrap_or(0.0)),
        None => LengthPercentage::length(0.0),
    }
}

fn align(a: css::Align) -> AlignItems {
    match a {
        css::Align::Stretch => AlignItems::STRETCH,
        css::Align::Start => AlignItems::FLEX_START,
        css::Align::Center => AlignItems::CENTER,
        css::Align::End => AlignItems::FLEX_END,
        css::Align::Baseline => AlignItems::BASELINE,
    }
}

fn justify(j: css::Justify) -> JustifyContent {
    match j {
        css::Justify::Start => JustifyContent::FLEX_START,
        css::Justify::Center => JustifyContent::CENTER,
        css::Justify::End => JustifyContent::FLEX_END,
        css::Justify::SpaceBetween => JustifyContent::SPACE_BETWEEN,
        css::Justify::SpaceAround => JustifyContent::SPACE_AROUND,
        css::Justify::SpaceEvenly => JustifyContent::SPACE_EVENLY,
        css::Justify::Stretch => JustifyContent::STRETCH,
    }
}

fn tracks(t: &css::Tracks) -> Vec<GridTemplateComponent<String>> {
    t.0.iter()
        .map(|tr| match tr {
            Track::Fr(f) => fr(*f),
            Track::Len(Dim::Px(v)) => length(*v),
            Track::Len(Dim::Rem(v)) => length(v * 16.0),
            Track::Len(Dim::Percent(p)) => percent(p / 100.0),
            Track::Len(Dim::MinContent) => min_content(),
            Track::Len(Dim::MaxContent) => max_content(),
            Track::Len(_) => auto(),
        })
        .collect()
}

fn placement(p: &css::GridPlacement) -> taffy::geometry::Line<taffy::style::GridPlacement<String>> {
    let one = |l: &css::Line| match l {
        css::Line::Auto => taffy::style::GridPlacement::Auto,
        css::Line::Index(i) => line(*i),
        css::Line::Span(s) => span(*s),
    };
    taffy::geometry::Line {
        start: one(&p.start),
        end: one(&p.end),
    }
}

fn to_taffy(s: &Style, kind: &NodeKind, cx: &Ctx) -> taffy::Style<String> {
    let mut t = taffy::Style::<String> {
        display: Display::Block,
        ..Default::default()
    };
    if let Some(d) = s.display {
        t.display = match d {
            css::Display::Block => Display::Block,
            css::Display::Flex => Display::Flex,
            css::Display::Grid => Display::Grid,
            css::Display::None => Display::None,
        };
    }
    if matches!(
        s.position,
        Some(css::Position::Absolute | css::Position::Fixed)
    ) {
        t.position = Position::Absolute;
    }
    let side = |v: &Option<Value<Dim>>| v.as_ref().and_then(|v| cx.px(v));
    t.inset = Rect {
        top: dim(side(&s.top)),
        right: dim(side(&s.right)),
        bottom: dim(side(&s.bottom)),
        left: dim(side(&s.left)),
    };
    t.size = Size {
        width: dim(side(&s.width)),
        height: dim(side(&s.height)),
    };
    t.min_size = Size {
        width: dim(side(&s.min_width)),
        height: dim(side(&s.min_height)),
    };
    t.max_size = Size {
        width: dim(side(&s.max_width)),
        height: dim(side(&s.max_height)),
    };
    t.aspect_ratio = s.aspect_ratio;
    if let Some(p) = &s.padding {
        t.padding = Rect {
            top: lp(cx.px(&p.top)),
            right: lp(cx.px(&p.right)),
            bottom: lp(cx.px(&p.bottom)),
            left: lp(cx.px(&p.left)),
        };
    }
    if let Some(m) = &s.margin {
        t.margin = Rect {
            top: dim(cx.px(&m.top)),
            right: dim(cx.px(&m.right)),
            bottom: dim(cx.px(&m.bottom)),
            left: dim(cx.px(&m.left)),
        };
    }
    let [top, right, bottom, left] = s
        .side_strokes()
        .map(|b| b.map_or(lp(None), |b| lp(cx.px(&b.width))));
    t.border = Rect {
        top,
        right,
        bottom,
        left,
    };
    t.gap = Size {
        width: lp(side(&s.column_gap)),
        height: lp(side(&s.row_gap)),
    };
    if let Some(d) = s.flex_direction {
        t.flex_direction = match d {
            css::FlexDirection::Row => FlexDirection::Row,
            css::FlexDirection::Column => FlexDirection::Column,
            css::FlexDirection::RowReverse => FlexDirection::RowReverse,
            css::FlexDirection::ColumnReverse => FlexDirection::ColumnReverse,
        };
    }
    if let Some(w) = s.flex_wrap {
        t.flex_wrap = match w {
            css::FlexWrap::NoWrap => FlexWrap::NoWrap,
            css::FlexWrap::Wrap => FlexWrap::Wrap,
            css::FlexWrap::WrapReverse => FlexWrap::WrapReverse,
        };
    }
    if let Some(j) = s.justify_content {
        t.justify_content = justify(j);
    }
    if let Some(a) = s.align_items {
        t.align_items = align(a);
    }
    t.align_self = s.align_self.map(align);
    if let Some(g) = s.flex_grow {
        t.flex_grow = g;
    }
    if let Some(sh) = s.flex_shrink {
        t.flex_shrink = sh;
    }
    if let Some(b) = &s.flex_basis {
        t.flex_basis = dim(cx.px(b));
    }
    if let Some(c) = &s.grid_template_columns {
        t.grid_template_columns = tracks(c);
    }
    if let Some(r) = &s.grid_template_rows {
        t.grid_template_rows = tracks(r);
    }
    if let Some(c) = &s.grid_column {
        t.grid_column = placement(c);
    }
    if let Some(r) = &s.grid_row {
        t.grid_row = placement(r);
    }
    if matches!(kind, NodeKind::Image { .. } | NodeKind::Vector { .. })
        && s.width.is_none()
        && s.height.is_none()
    {
        t.size = Size {
            width: length(24.0),
            height: length(24.0),
        };
    }
    t
}

pub struct TextCtx {
    text: String,
    font_size: f32,
    weight: u16,
    family: Option<String>,
    italic: bool,
    line_height: f32,
    letter_spacing: f32,
}

impl TextCtx {
    fn face(&self) -> Face<'_> {
        Face {
            family: self
                .family
                .as_deref()
                .and_then(|f| f.split(',').next())
                .map(|f| f.trim().trim_matches(['"', '\'']))
                .filter(|f| !f.is_empty()),
            weight: self.weight,
            italic: self.italic,
        }
    }
}

fn text_ctx(n: &RNode, style: &Style, inherited: &Inherit, cx: &Ctx) -> Option<TextCtx> {
    let NodeKind::Text { runs } = &*n.kind else {
        return None;
    };
    // Each run carries its own transform and may override family and slant; the face of the
    // first run sets the face the paragraph is measured in, as the weight already does.
    let r = paint::Resolve {
        doc: cx.doc,
        tmodes: &cx.tmodes,
    };
    let mut first: Option<paint::TextInherit> = None;
    let mut text = String::new();
    for run in runs {
        let t = r.inherit(&run.style, &inherited.text);
        text.push_str(&paint::transform(&run.text, t.transform));
        first.get_or_insert(t);
    }
    let first = first.unwrap_or_else(|| inherited.text.clone());
    let font_size = style
        .font_size
        .as_ref()
        .and_then(|v| cx.px(v))
        .and_then(|d| d.px())
        .unwrap_or(inherited.font_size);
    let line_height = match style.line_height.as_ref() {
        Some(Value::Literal(LineHeight::Number(m))) => font_size * m,
        Some(Value::Literal(LineHeight::Length(d))) => d.px().unwrap_or(font_size * 1.2),
        Some(Value::Literal(LineHeight::Normal)) | None => match inherited.line_height {
            Some(m) => m * font_size,
            None => cx.measurer.normal_line_height(font_size),
        },
        Some(Value::Token(t)) => {
            cx.doc
                .tokens
                .resolve(t, &cx.tmodes)
                .ok()
                .and_then(|r| r.parse::<f32>().ok())
                .unwrap_or(1.2)
                * font_size
        }
    };
    let letter_spacing = style
        .letter_spacing
        .as_ref()
        .and_then(|v| cx.px(v))
        .and_then(|d| d.px())
        .unwrap_or(0.0);
    let weight = match &*n.kind {
        NodeKind::Text { runs } => runs.first().and_then(|r| match &r.style.font_weight {
            Some(Value::Literal(w)) => Some(w.0),
            _ => None,
        }),
        _ => None,
    }
    .or(match &style.font_weight {
        Some(Value::Literal(w)) => Some(w.0),
        _ => None,
    })
    .unwrap_or(inherited.weight);
    Some(TextCtx {
        text,
        font_size,
        weight,
        family: first.family,
        italic: first.italic,
        line_height,
        letter_spacing,
    })
}

#[derive(Clone)]
struct Inherit {
    font_size: f32,
    weight: u16,
    line_height: Option<f32>,
    text: paint::TextInherit,
}

fn build(
    tree: &mut TaffyTree<TextCtx>,
    n: &RNode,
    cx: &Ctx,
    inh: &Inherit,
    map: &mut Vec<(taffy::NodeId, usize, usize)>,
    flat: &mut Vec<Flat>,
    depth: usize,
) -> taffy::NodeId {
    let style = n.effective_style(&cx.modes);
    let mut ts = to_taffy(&style, &n.kind, cx);
    if matches!(*n.kind, NodeKind::Page) {
        ts.display = if style.display.is_some() {
            ts.display
        } else {
            Display::Block
        };
    }
    let mut next = inh.clone();
    if let Some(fs) = style
        .font_size
        .as_ref()
        .and_then(|v| cx.px(v))
        .and_then(|d| d.px())
    {
        next.font_size = fs;
    }
    if let Some(Value::Literal(LineHeight::Number(m))) = style.line_height {
        next.line_height = Some(m);
    }
    if let Some(Value::Literal(w)) = &style.font_weight {
        next.weight = w.0;
    }
    let index = flat.len();
    let r = paint::Resolve {
        doc: cx.doc,
        tmodes: &cx.tmodes,
    };
    // Family, slant and transform shape what layout measures, so they flow with or without paint.
    next.text = r.inherit(&style, &inh.text);
    let tc = text_ctx(n, &style, &next, cx);
    let paint = cx.paint.then(|| {
        let (fs, lh, ls) = tc
            .as_ref()
            .map(|t| (t.font_size, t.line_height, t.letter_spacing))
            .unwrap_or((next.font_size, next.font_size * 1.2, 0.0));
        Box::new(r.paint(&n.kind, &style, &inh.text, fs, lh, ls))
    });
    flat.push((n.key.clone(), n.source, n.name.to_string(), paint));
    let id = if let Some(tc) = tc {
        tree.new_leaf_with_context(ts, tc).expect("taffy leaf")
    } else {
        let kids: Vec<taffy::NodeId> = n
            .children
            .iter()
            .map(|c| build(tree, c, cx, &next, map, flat, depth + 1))
            .collect();
        tree.new_with_children(ts, &kids).expect("taffy node")
    };
    map.push((id, index, depth));
    id
}

type Flat = (String, NodeId, String, Option<Box<paint::Paint>>);

/// Lays out `root` (usually a page or a top-level frame) at the given viewport size.
pub fn layout(
    doc: &Doc,
    root: NodeId,
    width: f32,
    height: Option<f32>,
    modes: &[String],
    measurer: &dyn TextMeasurer,
) -> Option<LayoutResult> {
    layout_inner(doc, root, width, height, modes, measurer, false)
}

/// [`layout`] plus a resolved display list on every box, which is what the canvas paints.
pub fn layout_for_paint(
    doc: &Doc,
    root: NodeId,
    width: f32,
    height: Option<f32>,
    modes: &[String],
    measurer: &dyn TextMeasurer,
) -> Option<LayoutResult> {
    layout_inner(doc, root, width, height, modes, measurer, true)
}

fn layout_inner(
    doc: &Doc,
    root: NodeId,
    width: f32,
    height: Option<f32>,
    modes: &[String],
    measurer: &dyn TextMeasurer,
    paint: bool,
) -> Option<LayoutResult> {
    let r = Resolver::new(doc).resolve(root)?;
    let mut all = breakpoint_modes(doc, width);
    all.extend(modes.iter().cloned());
    let cx = Ctx {
        doc,
        measurer,
        tmodes: token_modes(&all),
        modes: all,
        paint,
    };
    let mut tree: TaffyTree<TextCtx> = TaffyTree::new();
    let mut map = Vec::new();
    let mut flat = Vec::new();
    let root_id = build(
        &mut tree,
        &r,
        &cx,
        &Inherit {
            font_size: 16.0,
            weight: 400,
            line_height: None,
            text: paint::TextInherit::default(),
        },
        &mut map,
        &mut flat,
        0,
    );
    let avail = Size {
        width: AvailableSpace::Definite(width),
        height: height
            .map(AvailableSpace::Definite)
            .unwrap_or(AvailableSpace::MaxContent),
    };
    if r.style.width.is_none() {
        let mut s = tree.style(root_id).ok()?.clone();
        s.size.width = length(width);
        tree.set_style(root_id, s).ok()?;
    }
    tree.compute_layout_with_measure(root_id, avail, |inputs, _id, ctx, style| {
        taffy::compute_leaf_layout(
            inputs,
            style,
            |_, _| 0.0,
            |known, avail| match ctx {
                Some(tc) => {
                    let max_w = known.width.or(match avail.width {
                        AvailableSpace::Definite(w) => Some(w),
                        AvailableSpace::MinContent => Some(0.0),
                        AvailableSpace::MaxContent => None,
                    });
                    let (w, h) = measurer.measure(
                        &tc.text,
                        tc.font_size,
                        tc.face(),
                        tc.line_height,
                        tc.letter_spacing,
                        max_w,
                    );
                    Size {
                        width: known.width.unwrap_or(w),
                        height: known.height.unwrap_or(h),
                    }
                }
                None => Size::ZERO,
            },
        )
    })
    .ok()?;

    let mut boxes = vec![None; flat.len()];
    map.sort_by_key(|(_, idx, _)| *idx);
    let mut stack: Vec<(usize, f32, f32)> = Vec::new();
    for (tid, idx, depth) in &map {
        let l = tree.layout(*tid).ok()?;
        while stack.last().is_some_and(|(d, _, _)| *d >= *depth) {
            stack.pop();
        }
        let (ox, oy) = stack.last().map(|(_, x, y)| (*x, *y)).unwrap_or((0.0, 0.0));
        let (x, y) = (ox + l.location.x, oy + l.location.y);
        stack.push((*depth, x, y));
        let (key, source, name, mut paint) = std::mem::take(&mut flat[*idx]);
        if let (Some(p), Some(tc)) = (paint.as_deref_mut(), tree.get_node_context(*tid))
            && let Some(t) = p.text.as_mut()
        {
            let inner =
                l.size.width - l.padding.left - l.padding.right - l.border.left - l.border.right;
            t.lines = measurer.breaks(&tc.text, tc.font_size, tc.face(), tc.letter_spacing, inner);
        }
        boxes[*idx] = Some(LayoutBox {
            key,
            source,
            name,
            x,
            y,
            w: l.size.width,
            h: l.size.height,
            depth: *depth,
            paint,
        });
    }
    Some(LayoutResult {
        boxes: boxes.into_iter().flatten().collect(),
        modes: cx.modes,
    })
}

/// Lays out at each width and reports overflowing children per width.
pub fn responsive_sweep(
    doc: &Doc,
    root: NodeId,
    widths: &[f32],
    measurer: &dyn TextMeasurer,
) -> Vec<(f32, Vec<(String, String)>)> {
    widths
        .iter()
        .filter_map(|w| {
            let r = layout(doc, root, *w, None, &[], measurer)?;
            let issues = r
                .overflows(0.5)
                .into_iter()
                .map(|(p, c)| (p.name.clone(), c.name.clone()))
                .collect();
            Some((*w, issues))
        })
        .collect()
}
