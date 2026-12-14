//! The studio window: toolbar, layers, canvas, inspector. It holds no document logic: every change
//! is an `Op` through the `Editor`, and layout runs on a background thread.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext, Bounds, ClickEvent, Context, CursorStyle, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, KeyBinding, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render, ScrollDelta, ScrollEvent,
    ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, Task,
    UniformListScrollHandle, Window, actions, canvas, div, point, px, uniform_list,
};
use omarki_core::{
    Author, Braces, Doc, Editor, Node, NodeId, NodeKind, Op, Style, StyleKey, StylePatch, TxnId,
    build,
};
use omarki_layout::{LayoutBox, LayoutResult};

use crate::canvas::{self, Chrome, GpuiText, View};
use crate::ds::color::Hsva;
use crate::ds::icons::icon;
use crate::ds::input::{LineEdit, Outcome};
use crate::ds::motion::Motion;
use crate::ds::tokens::{Mode, Theme};
use crate::ds::ui::{self, TextStyled, Variant};
use crate::props;
use crate::snap;

actions!(
    studio,
    [
        Undo,
        Redo,
        Delete,
        SelectParent,
        SelectPrev,
        SelectNext,
        Collapse,
        Expand,
        Rename,
        ZoomIn,
        ZoomOut,
        ZoomFit,
        ZoomReset,
        ToggleTheme,
        ToolSelect,
        ToolFrame,
        ToolText,
        ToolHand,
        Copy,
        Cut,
        Paste,
        Duplicate,
        SelectAll,
        SaveToLibrary,
    ]
);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-z", Undo, Some("Studio")),
        KeyBinding::new("ctrl-shift-z", Redo, Some("Studio")),
        KeyBinding::new("ctrl-y", Redo, Some("Studio")),
        KeyBinding::new("backspace", Delete, Some("Studio")),
        KeyBinding::new("delete", Delete, Some("Studio")),
        KeyBinding::new("escape", SelectParent, Some("Studio")),
        KeyBinding::new("ctrl-=", ZoomIn, Some("Studio")),
        KeyBinding::new("ctrl--", ZoomOut, Some("Studio")),
        KeyBinding::new("shift-1", ZoomFit, Some("Studio")),
        KeyBinding::new("ctrl-0", ZoomReset, Some("Studio")),
        KeyBinding::new("ctrl-shift-l", ToggleTheme, Some("Studio")),
        KeyBinding::new("up", SelectPrev, Some("Studio")),
        KeyBinding::new("down", SelectNext, Some("Studio")),
        KeyBinding::new("left", Collapse, Some("Studio")),
        KeyBinding::new("right", Expand, Some("Studio")),
        KeyBinding::new("enter", Rename, Some("Studio")),
        KeyBinding::new("f2", Rename, Some("Studio")),
        KeyBinding::new("v", ToolSelect, Some("Studio")),
        KeyBinding::new("f", ToolFrame, Some("Studio")),
        KeyBinding::new("t", ToolText, Some("Studio")),
        KeyBinding::new("h", ToolHand, Some("Studio")),
        KeyBinding::new("ctrl-c", Copy, Some("Studio")),
        KeyBinding::new("ctrl-x", Cut, Some("Studio")),
        KeyBinding::new("ctrl-v", Paste, Some("Studio")),
        KeyBinding::new("ctrl-d", Duplicate, Some("Studio")),
        KeyBinding::new("ctrl-a", SelectAll, Some("Studio")),
        KeyBinding::new("ctrl-alt-k", SaveToLibrary, Some("Studio")),
    ]);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Select,
    Frame,
    Text,
    Hand,
}

const TOOLS: [(Tool, &str, &str); 4] = [
    (Tool::Select, "pointer", "V"),
    (Tool::Frame, "frame", "F"),
    (Tool::Text, "text", "T"),
    (Tool::Hand, "hand", "H"),
];

/// A drag on an inspector label, Figma-style: horizontal motion changes every length in the value.
struct Scrub {
    node: NodeId,
    key: &'static str,
    start_x: Pixels,
    start: String,
    step: f32,
    txn: TxnId,
}

/// A corner drag. `sx`/`sy` are -1 for the left/top edge and 1 for the right/bottom edge.
struct Resize {
    node: NodeId,
    sx: f32,
    sy: f32,
    start: Point<Pixels>,
    x: snap::Axis,
    y: snap::Axis,
    /// The parent's box when the drag started. On an axis where it has since changed size it
    /// hugs this box, its edges ride along, and it stops being a target.
    parent0: Option<[f32; 4]>,
    /// Snapping is on unless Ctrl is held, as in other design tools.
    snap: bool,
    txn: TxnId,
}

/// Typing into a text layer on the canvas. Every keystroke lands in the doc inside one open
/// transaction, so the real layout engine shows the result; the whole session is one undo step.
struct TextEdit {
    node: NodeId,
    line: LineEdit,
    style: Style,
    txn: TxnId,
}

/// A press on a layer that becomes a move once the pointer travels a few pixels.
struct Drag {
    node: NodeId,
    start: Point<Pixels>,
    active: bool,
    target: Option<(NodeId, usize, [f32; 4])>,
}

#[derive(Default)]
struct SnapTargets {
    xs: Vec<f32>,
    ys: Vec<f32>,
    ws: Vec<f32>,
    hs: Vec<f32>,
}

struct Row {
    id: NodeId,
    depth: usize,
    name: SharedString,
    icon: &'static str,
    parent: bool,
}

pub struct Studio {
    th: Rc<Theme>,
    motion: Motion,
    chrome: Chrome,
    editor: Editor,
    me: Author,
    page: NodeId,
    title: SharedString,
    layout: Option<Arc<LayoutResult>>,
    _relayout: Option<Task<()>>,
    layout_ms: f32,
    selected: Option<NodeId>,
    /// The rest of a multi-selection, in the order it was picked. `selected` is the primary.
    also: Vec<NodeId>,
    /// Rubber-band selection: where it started and where the pointer is, in design units.
    marquee: Option<([f32; 2], [f32; 2])>,
    /// Alt is held: show redlines from the selection to the hovered layer.
    alt: bool,
    /// A short message in the status bar, such as a library save.
    notice: Option<SharedString>,
    _notice: Option<Task<()>>,
    picker: Option<Picker>,
    picker_bounds: Rc<PickerBounds>,
    hovered: Option<NodeId>,
    zoom: f32,
    pan: Point<Pixels>,
    fitted: bool,
    canvas_bounds: Rc<Cell<Bounds<Pixels>>>,
    drag_pan: Option<Point<Pixels>>,
    tool: Tool,
    left_tab: usize,
    collapsed: HashSet<NodeId>,
    rows: Rc<Vec<Row>>,
    focus: FocusHandle,
    scrub: Option<Scrub>,
    edit: Option<FieldEdit>,
    edit_focus: FocusHandle,
    resize: Option<Resize>,
    over_handle: Option<(f32, f32)>,
    rename: Option<(NodeId, LineEdit)>,
    drag: Option<Drag>,
    text_edit: Option<TextEdit>,
    layers_scroll: UniformListScrollHandle,
    text: Arc<GpuiText>,
}

/// A field being typed into. `error` holds the last rejected value's message until the next key.
#[derive(Clone, Copy, PartialEq)]
enum PickPart {
    Square,
    Hue,
    Alpha,
    /// A gradient stop being dragged along the bar.
    Stop(usize),
}

/// A two-stop linear gradient under edit: what the canvas can paint. The square, hue and alpha
/// edit the selected stop.
#[derive(Clone, Copy)]
struct Grad {
    angle: f32,
    stops: [(Hsva, f32); 2],
    sel: usize,
}

impl Grad {
    fn css(&self) -> String {
        let [(a, pa), (b, pb)] = self.stops;
        format!(
            "linear-gradient({}deg, {} {}%, {} {}%)",
            self.angle.round(),
            a.css(),
            (pa * 100.0).round(),
            b.css(),
            (pb * 100.0).round()
        )
    }
}

/// The colour picker open under a Fill or Colour field. A drag is one transaction.
struct Picker {
    key: &'static str,
    hsva: Hsva,
    grad: Option<Grad>,
    drag: Option<PickPart>,
    txn: Option<TxnId>,
}

/// Where the picker's square and bars were painted last frame, to map the pointer onto them.
#[derive(Default)]
struct PickerBounds {
    square: Cell<Bounds<Pixels>>,
    hue: Cell<Bounds<Pixels>>,
    alpha: Cell<Bounds<Pixels>>,
    stops: Cell<Bounds<Pixels>>,
}

struct FieldEdit {
    key: &'static str,
    step: f32,
    line: LineEdit,
    error: bool,
    /// Arrow-key nudges share one open transaction and the value they reached, so a held key is
    /// one undo step.
    nudge: Option<(TxnId, String)>,
}

/// How a frame lays out its children, as the layers panel shows it.
fn arrangement(n: &Node) -> &'static str {
    let get = |k: &str| {
        StyleKey::from_css_name(k)
            .and_then(|k| n.style.get_css(k, &Braces))
            .unwrap_or_default()
    };
    match (get("display").as_str(), get("flex-direction").as_str()) {
        ("grid" | "inline-grid", _) => "grid",
        ("flex" | "inline-flex", d) if d.starts_with("column") => "rows",
        ("flex" | "inline-flex", _) => "columns",
        _ => "frame",
    }
}

/// One icon per kind of layer, never shared with another meaning.
fn kind_icon(n: &Node) -> &'static str {
    match n.kind {
        NodeKind::Page => "file",
        NodeKind::Text { .. } => "text",
        NodeKind::Image { .. } => "image",
        NodeKind::Instance { .. } => "component",
        NodeKind::Vector { .. } => "vector",
        _ => arrangement(n),
    }
}

/// Between copied layers on the clipboard, so several paste back as siblings.
const CLIP_SEPARATOR: &str = "\n<!-- omarki:next -->\n";

/// Clipboard text as groups of nodes to insert: one per copied layer, an imported HTML fragment,
/// or a text layer for plain text.
fn clipboard_groups(doc: &Doc, text: &str) -> (Vec<Op>, Vec<Vec<Node>>) {
    let text = text.trim();
    if text.is_empty() {
        return (Vec::new(), Vec::new());
    }
    if !text.starts_with('<') {
        let line: String = text.chars().take(2000).collect();
        return (
            Vec::new(),
            vec![vec![Node::new(
                NodeKind::Text {
                    runs: vec![omarki_core::TextRun::plain(line)],
                },
                "Text",
            )]],
        );
    }
    let mut setup: Vec<Op> = Vec::new();
    let mut groups = Vec::new();
    for part in text.split(CLIP_SEPARATOR.trim()) {
        let r = omarki_html::from_html(part, doc);
        // Tokens a pasted page defines come with it, once, unless the doc already has them.
        for op in r.setup_ops(doc) {
            if !setup.contains(&op) {
                setup.push(op);
            }
        }
        groups.push(r.nodes);
    }
    (setup, groups)
}

/// A width or height as the designer means it: a set size, the content's size, or the room the
/// parent gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sizing {
    Fixed,
    Hug,
    Fill,
}

impl Sizing {
    fn label(self) -> &'static str {
        match self {
            Sizing::Fixed => "Fixed",
            Sizing::Hug => "Hug",
            Sizing::Fill => "Fill",
        }
    }
}

fn style_of(n: &Node, k: &str) -> String {
    StyleKey::from_css_name(k)
        .and_then(|k| n.style.get_css(k, &Braces))
        .unwrap_or_default()
}

/// How the parent lays `n` out: `Some(true)` in a row, `Some(false)` in a column, `None` in
/// block flow.
fn parent_flow(doc: &Doc, n: &Node) -> Option<bool> {
    let p = doc.node(n.parent?)?;
    if !style_of(p, "display").contains("flex") {
        return None;
    }
    Some(!style_of(p, "flex-direction").starts_with("column"))
}

/// The sizing modes the layout engine can draw for this axis. Block flow has no hug width
/// (`fit-content` lays out as auto there) and no fill height.
fn sizings(doc: &Doc, n: &Node, width: bool) -> &'static [Sizing] {
    match (parent_flow(doc, n), width) {
        (Some(_), _) => &[Sizing::Fixed, Sizing::Hug, Sizing::Fill],
        (None, true) => &[Sizing::Fixed, Sizing::Fill],
        (None, false) => &[Sizing::Fixed, Sizing::Hug],
    }
}

/// What the node's CSS means for this axis, read the way the browser would.
fn sizing(doc: &Doc, n: &Node, width: bool) -> Sizing {
    let size = style_of(n, if width { "width" } else { "height" });
    if !size.is_empty() && size != "auto" {
        return if size == "100%" {
            Sizing::Fill
        } else {
            Sizing::Fixed
        };
    }
    let flow = parent_flow(doc, n);
    match flow {
        Some(row) if row == width => {
            if style_of(n, "flex-grow").parse::<f32>().unwrap_or(0.0) > 0.0 {
                Sizing::Fill
            } else {
                Sizing::Hug
            }
        }
        Some(_) => {
            let own = style_of(n, "align-self");
            let from_parent = n
                .parent
                .and_then(|p| doc.node(p))
                .map(|p| style_of(p, "align-items"))
                .unwrap_or_default();
            let effective = if own.is_empty() || own == "auto" {
                from_parent
            } else {
                own
            };
            if matches!(effective.as_str(), "" | "stretch") {
                Sizing::Fill
            } else {
                Sizing::Hug
            }
        }
        None if width => Sizing::Fill,
        None => Sizing::Hug,
    }
}

fn kind_label(n: &Node) -> &'static str {
    match n.kind {
        NodeKind::Page => "Page",
        NodeKind::Text { .. } => "Text",
        NodeKind::Image { .. } => "Image",
        NodeKind::Instance { .. } => "Instance",
        NodeKind::Vector { .. } => "Vector",
        _ => match arrangement(n) {
            "grid" => "Grid",
            "rows" => "Stack, vertical",
            "columns" => "Stack, horizontal",
            _ => "Frame",
        },
    }
}

/// Adds `delta` to every number in a CSS value, keeping units, never below zero.
fn nudge_css(value: &str, delta: f32) -> String {
    let mut out = String::new();
    let mut num = String::new();
    let flush = |num: &mut String, out: &mut String| {
        if let Ok(v) = num.parse::<f32>() {
            let n = (v + delta).max(0.0);
            let s = format!("{:.2}", n);
            out.push_str(s.trim_end_matches('0').trim_end_matches('.'));
        } else {
            out.push_str(num);
        }
        num.clear();
    };
    for c in value.chars() {
        if c.is_ascii_digit() || c == '.' || (c == '-' && num.is_empty()) {
            num.push(c);
        } else {
            flush(&mut num, &mut out);
            out.push(c);
        }
    }
    flush(&mut num, &mut out);
    out
}

/// Asks the shell for the start screen, carrying the theme across.
pub struct GoHome(pub Mode);

impl gpui::EventEmitter<GoHome> for Studio {}

impl Studio {
    pub fn new(
        doc: Doc,
        page: NodeId,
        title: &str,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let th = Rc::new(Theme::new(mode));
        let weak = cx.entity().downgrade();
        let motion = Motion::new(&th, move |cx| {
            let _ = weak.update(cx, |_, cx| cx.notify());
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut s = Studio {
            chrome: Chrome::new(&th),
            th,
            motion,
            editor: Editor::new(doc),
            me: Author::Human {
                id: crate::ds::avatar::local_user_id(),
            },
            page,
            title: title.to_string().into(),
            layout: None,
            _relayout: None,
            layout_ms: 0.0,
            selected: None,
            also: Vec::new(),
            marquee: None,
            alt: false,
            notice: None,
            _notice: None,
            picker: None,
            picker_bounds: Rc::new(PickerBounds::default()),
            hovered: None,
            zoom: 1.0,
            pan: point(px(0.), px(0.)),
            fitted: false,
            canvas_bounds: Rc::new(Cell::new(Bounds::default())),
            drag_pan: None,
            tool: Tool::Select,
            left_tab: 0,
            collapsed: HashSet::new(),
            rows: Rc::new(Vec::new()),
            focus,
            scrub: None,
            edit: None,
            edit_focus: cx.focus_handle(),
            resize: None,
            over_handle: None,
            rename: None,
            drag: None,
            text_edit: None,
            layers_scroll: UniformListScrollHandle::new(),
            text: Arc::new(GpuiText::new(cx.text_system().clone())),
        };
        s.changed(cx);
        s
    }

    fn doc(&self) -> &Doc {
        &self.editor.doc
    }

    /// After any change: rebuild the layer rows now, lay out on a background thread.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.rebuild_rows();
        let doc = self.editor.doc.clone();
        let page = self.page;
        let m = self.text.clone();
        let job = cx.background_spawn(async move {
            let t = std::time::Instant::now();
            let r = omarki_layout::layout_for_paint(&doc, page, 1280.0, None, &[], &*m);
            (r, t.elapsed().as_secs_f32() * 1000.0)
        });
        self._relayout = Some(cx.spawn(async move |this, cx| {
            let (r, ms) = job.await;
            let _ = this.update(cx, |s, cx| {
                s.layout = r.map(Arc::new);
                s.layout_ms = ms;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn rebuild_rows(&mut self) {
        let mut rows = Vec::new();
        let doc = &self.editor.doc;
        let mut stack: Vec<(NodeId, usize)> = doc
            .children(Some(self.page))
            .into_iter()
            .rev()
            .map(|c| (c, 0))
            .collect();
        while let Some((id, depth)) = stack.pop() {
            let Some(n) = doc.node(id) else { continue };
            let kids = doc.children(Some(id));
            rows.push(Row {
                id,
                depth,
                name: n.name.clone().into(),
                icon: kind_icon(n),
                parent: !kids.is_empty(),
            });
            if !self.collapsed.contains(&id) {
                stack.extend(kids.into_iter().rev().map(|c| (c, depth + 1)));
            }
        }
        self.rows = Rc::new(rows);
    }

    fn edit(&mut self, label: &str, ops: Vec<Op>, cx: &mut Context<Self>) {
        if ops.is_empty() {
            return;
        }
        if self.editor.transact(self.me.clone(), label, ops).is_ok() {
            self.changed(cx);
        }
    }

    fn select(&mut self, id: Option<NodeId>, cx: &mut Context<Self>) {
        if self.selected != id {
            self.picker_close(cx);
        }
        if !self.also.is_empty() {
            self.also.clear();
            cx.notify();
        }
        if self.selected != id {
            self.selected = id;
            if let Some(id) = id {
                let mut changed = false;
                for a in self.editor.doc.ancestors(id) {
                    changed |= self.collapsed.remove(&a);
                }
                if changed {
                    self.rebuild_rows();
                }
                if let Some(i) = self.rows.iter().position(|r| r.id == id) {
                    self.layers_scroll.scroll_to_item(i, ScrollStrategy::Center);
                }
            }
            cx.notify();
        }
    }

    /// Shift-click: adds `id` to the selection as the new primary, or takes it out.
    fn toggle(&mut self, id: NodeId, cx: &mut Context<Self>) {
        if self.selected == Some(id) {
            let next = self.also.pop();
            let rest = std::mem::take(&mut self.also);
            self.select(next, cx);
            self.also = rest;
        } else if let Some(i) = self.also.iter().position(|a| *a == id) {
            self.also.remove(i);
        } else {
            let rest: Vec<NodeId> = self.also.iter().copied().chain(self.selected).collect();
            self.select(Some(id), cx);
            self.also = rest;
        }
        cx.notify();
    }

    /// Every selected layer that still exists, primary first, without any that sit inside another.
    fn selection(&self) -> Vec<NodeId> {
        let doc = self.doc();
        let all: Vec<NodeId> = self
            .selected
            .into_iter()
            .chain(self.also.iter().copied())
            .filter(|id| doc.node(*id).is_some())
            .collect();
        all.iter()
            .copied()
            .filter(|id| !doc.ancestors(*id).iter().any(|a| all.contains(a)))
            .collect()
    }

    /// Inserts each group of nodes as a sibling run under `parent` from `index`, in one undo step,
    /// and selects the new roots.
    fn insert_groups(
        &mut self,
        label: &str,
        setup: Vec<Op>,
        groups: Vec<Vec<Node>>,
        parent: NodeId,
        index: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let groups: Vec<Vec<Node>> = groups.into_iter().filter(|g| !g.is_empty()).collect();
        if groups.is_empty() {
            return;
        }
        let txn = self.editor.begin(self.me.clone(), label.to_string());
        for op in setup {
            let _ = self.editor.apply(txn, op);
        }
        let mut roots = Vec::new();
        for (i, nodes) in groups.into_iter().enumerate() {
            let root = nodes[0].id;
            let op = build::insert(&self.editor.doc, Some(parent), index.map(|x| x + i), nodes);
            if self.editor.apply(txn, op).is_ok() {
                roots.push(root);
            }
        }
        if roots.is_empty() || self.editor.commit(txn).is_err() {
            let _ = self.editor.rollback(txn);
            return;
        }
        self.changed(cx);
        let last = roots.pop();
        self.select(last, cx);
        self.also = roots;
    }

    /// Where pasted or duplicated layers go: right after the primary selection, else at the end of the page.
    fn insertion_point(&self) -> (NodeId, Option<usize>) {
        let doc = self.doc();
        self.selected
            .and_then(|id| {
                let parent = doc.node(id)?.parent?;
                let i = doc.children(Some(parent)).iter().position(|c| *c == id)?;
                Some((parent, Some(i + 1)))
            })
            .unwrap_or((self.page, None))
    }

    /// The selection as standalone HTML that re-imports losslessly here and reads in any browser.
    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let opts = omarki_html::ExportOptions {
            keep_ids: true,
            ..Default::default()
        };
        let parts: Vec<String> = self
            .selection()
            .into_iter()
            .filter_map(|id| omarki_html::to_html(self.doc(), id, &opts).map(|b| b.html))
            .collect();
        if !parts.is_empty() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(parts.join(CLIP_SEPARATOR)));
        }
    }

    fn cut(&mut self, _: &Cut, w: &mut Window, cx: &mut Context<Self>) {
        self.copy(&Copy, w, cx);
        self.delete(&Delete, w, cx);
    }

    /// HTML from anywhere (this app, a browser, an editor) imports as layers; plain text becomes a text layer.
    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return;
        };
        let (setup, groups) = clipboard_groups(self.doc(), &text);
        let (parent, index) = self.insertion_point();
        self.insert_groups("Paste", setup, groups, parent, index, cx);
    }

    fn duplicate(&mut self, _: &Duplicate, _: &mut Window, cx: &mut Context<Self>) {
        let sel = self.selection();
        let Some(&last) = sel.last() else { return };
        let groups = sel
            .iter()
            .map(|id| build::clone_subtree(self.doc(), *id))
            .collect();
        let doc = self.doc();
        let (parent, index) = doc
            .node(last)
            .and_then(|n| n.parent)
            .map(|p| {
                let i = doc.children(Some(p)).iter().position(|c| *c == last);
                (p, i.map(|i| i + 1))
            })
            .unwrap_or((self.page, None));
        self.insert_groups("Duplicate", Vec::new(), groups, parent, index, cx);
    }

    /// Saves the selected layer to the workspace library as a snippet, off the UI thread, and
    /// says so in the status bar.
    fn save_to_library(&mut self, _: &SaveToLibrary, _: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected else { return };
        let doc = self.doc();
        let Some(node) = doc.node(id) else { return };
        let Some(payload) = omarki_store::library::snippet_from(doc, id) else {
            return;
        };
        let name = node.name.clone();
        let tags = vec![kind_label(node).to_lowercase()];
        let from = self.title.to_string();
        let size = self
            .layout
            .as_ref()
            .and_then(|l| l.by_source(id))
            .map(|b| [b.w, b.h]);
        let root = crate::home::workspace_root();
        let job = cx.background_spawn(async move {
            let ws = omarki_store::Workspace::open(&root).map_err(|e| e.to_string())?;
            ws.save_item_sized(&name, tags, &from, payload, size)
                .map(|it| it.name)
                .map_err(|e| e.to_string())
        });
        self._notice = Some(cx.spawn(async move |this, cx| {
            let text = match job.await {
                Ok(name) => format!("Saved \u{201c}{name}\u{201d} to the library"),
                Err(e) => format!("Couldn't save to the library: {e}"),
            };
            let _ = this.update(cx, |s, cx| {
                s.notice = Some(text.into());
                cx.notify();
            });
            cx.background_executor()
                .timer(std::time::Duration::from_secs(4))
                .await;
            let _ = this.update(cx, |s, cx| {
                s.notice = None;
                cx.notify();
            });
        }));
    }

    /// Selects every sibling of the primary selection, or every top-level layer.
    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        let parent = self
            .selected
            .and_then(|id| self.doc().node(id))
            .and_then(|n| n.parent)
            .unwrap_or(self.page);
        let mut kids = self.doc().children(Some(parent));
        let Some(first) = (!kids.is_empty()).then(|| kids.remove(0)) else {
            return;
        };
        self.select(Some(first), cx);
        self.also = kids;
        cx.notify();
    }

    fn row_index(&self) -> Option<usize> {
        let id = self.selected?;
        self.rows.iter().position(|r| r.id == id)
    }

    fn select_step(&mut self, d: isize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let i = match self.row_index() {
            Some(i) => (i as isize + d).clamp(0, self.rows.len() as isize - 1) as usize,
            None => 0,
        };
        let id = self.rows[i].id;
        self.select(Some(id), cx);
    }

    /// Left collapses an open parent, else moves to the parent. Right opens, else steps into it.
    fn fold(&mut self, open: bool, cx: &mut Context<Self>) {
        let Some(i) = self.row_index() else { return };
        let r = &self.rows[i];
        let (id, parent, is_open) = (r.id, r.parent, !self.collapsed.contains(&r.id));
        match (open, parent, is_open) {
            (false, true, true) => {
                self.collapsed.insert(id);
                self.rebuild_rows();
                cx.notify();
            }
            (false, _, _) => {
                let up = self.doc().node(id).and_then(|n| n.parent);
                if up != Some(self.page) {
                    self.select(up, cx);
                }
            }
            (true, true, false) => {
                self.collapsed.remove(&id);
                self.rebuild_rows();
                cx.notify();
            }
            (true, true, true) => self.select_step(1, cx),
            (true, false, _) => {}
        }
    }

    fn rename_start(&mut self, id: NodeId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.doc().node(id).map(|n| n.name.clone()) else {
            return;
        };
        self.rename = Some((id, LineEdit::new(&name)));
        window.focus(&self.edit_focus, cx);
        cx.notify();
    }

    fn rename_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, line)) = &mut self.rename else {
            return;
        };
        let k = &e.keystroke;
        let out = line.key(
            &k.key,
            k.key_char.as_deref(),
            k.modifiers.shift,
            k.modifiers.control,
        );
        let (id, name) = (*id, line.text.trim().to_string());
        match out {
            Outcome::Commit => self.rename_end(Some((id, name)), window, cx),
            Outcome::Cancel => self.rename_end(None, window, cx),
            _ => cx.notify(),
        }
        cx.stop_propagation();
    }

    fn rename_end(
        &mut self,
        commit: Option<(NodeId, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rename = None;
        if let Some((id, name)) = commit
            && !name.is_empty()
            && self.doc().node(id).is_some_and(|n| n.name != name)
        {
            self.edit("Rename", vec![Op::SetName { id, name }], cx);
            self.rebuild_rows();
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn view(&self) -> View {
        let b = self.canvas_bounds.get();
        View {
            origin: b.origin + self.pan,
            zoom: self.zoom,
        }
    }

    fn fit(&mut self) {
        let b = self.canvas_bounds.get();
        let Some(root) = self.layout.as_ref().and_then(|l| l.boxes.first()) else {
            return;
        };
        if b.size.width <= px(0.) {
            return;
        }
        let margin = f32::from(self.th.comp_px("canvas", "margin"));
        let w = f32::from(b.size.width) - margin * 2.0;
        self.zoom = (w / root.w).clamp(self.zoom_limit("zoom-min"), 1.0);
        let x = (f32::from(b.size.width) - root.w * self.zoom) / 2.0;
        self.pan = point(px(x), px(margin * 0.75));
        self.fitted = true;
    }

    fn zoom_limit(&self, k: &str) -> f32 {
        match self.th.comp("canvas", k) {
            crate::ds::tokens::Tok::Number(v) => v,
            other => panic!("canvas.{k}: {other:?}"),
        }
    }

    fn zoom_by(&mut self, factor: f32, anchor: Point<Pixels>, cx: &mut Context<Self>) {
        let (lo, hi) = (self.zoom_limit("zoom-min"), self.zoom_limit("zoom-max"));
        let z = (self.zoom * factor).clamp(lo, hi);
        let origin = self.canvas_bounds.get().origin + self.pan;
        let (dx, dy) = (
            f32::from(anchor.x - origin.x) / self.zoom,
            f32::from(anchor.y - origin.y) / self.zoom,
        );
        self.pan.x = anchor.x - self.canvas_bounds.get().origin.x - px(dx * z);
        self.pan.y = anchor.y - self.canvas_bounds.get().origin.y - px(dy * z);
        self.zoom = z;
        cx.notify();
    }

    fn center(&self) -> Point<Pixels> {
        let b = self.canvas_bounds.get();
        b.origin + point(b.size.width / 2., b.size.height / 2.)
    }

    // ---- actions ----

    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        if self.editor.undo(&self.me).is_ok() {
            self.changed(cx);
        }
    }

    fn redo(&mut self, _: &Redo, _: &mut Window, cx: &mut Context<Self>) {
        if self.editor.redo(&self.me).is_ok() {
            self.changed(cx);
        }
    }

    fn delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        let sel = self.selection();
        let Some(&id) = sel.first() else { return };
        let parent = self.doc().node(id).and_then(|n| n.parent);
        let ops = sel.into_iter().map(|id| Op::Delete { id }).collect();
        self.edit("Delete", ops, cx);
        self.also.clear();
        self.selected = parent.filter(|p| *p != self.page);
    }

    fn select_parent(&mut self, _: &SelectParent, _: &mut Window, cx: &mut Context<Self>) {
        let parent = self
            .selected
            .and_then(|id| self.doc().node(id))
            .and_then(|n| n.parent)
            .filter(|p| *p != self.page);
        self.select(parent, cx);
    }

    fn zoom_in(&mut self, _: &ZoomIn, _: &mut Window, cx: &mut Context<Self>) {
        let step = self.zoom_limit("zoom-step");
        self.zoom_by(step, self.center(), cx);
    }

    fn zoom_out(&mut self, _: &ZoomOut, _: &mut Window, cx: &mut Context<Self>) {
        let step = self.zoom_limit("zoom-step");
        self.zoom_by(1.0 / step, self.center(), cx);
    }

    fn zoom_fit(&mut self, _: &ZoomFit, _: &mut Window, cx: &mut Context<Self>) {
        self.fit();
        cx.notify();
    }

    /// Actual size: 100%, the page's top-left corner one canvas margin in.
    fn zoom_reset(&mut self, _: &ZoomReset, _: &mut Window, cx: &mut Context<Self>) {
        let m = self.th.comp_px("canvas", "margin");
        self.zoom = 1.0;
        self.pan = point(m, m);
        cx.notify();
    }

    fn toggle_theme(&mut self, _: &ToggleTheme, _: &mut Window, cx: &mut Context<Self>) {
        let mode = match self.th.mode {
            Mode::Dark => Mode::Light,
            Mode::Light => Mode::Dark,
        };
        self.th = Rc::new(Theme::new(mode));
        self.chrome = Chrome::new(&self.th);
        cx.notify();
    }

    fn set_tool(&mut self, t: Tool, cx: &mut Context<Self>) {
        self.tool = t;
        cx.notify();
    }

    /// Frame and Text tools drop a new node into the deepest frame under the pointer, at the
    /// position among its children that the pointer is closest to.
    /// Where a layer dropped at `at` lands: the deepest frame under the point (never `moving` or
    /// anything inside it), the index among its other children, and the insertion bar in design
    /// space. Children flow along x in a flex row (the default direction), along y otherwise.
    fn drop_target(
        &self,
        at: (f32, f32),
        moving: Option<NodeId>,
    ) -> Option<(NodeId, usize, [f32; 4])> {
        let layout = self.layout.as_ref()?;
        let doc = self.doc();
        let inside_moving =
            |id: NodeId| moving.is_some_and(|m| id == m || doc.ancestors(id).contains(&m));
        let parent = layout
            .boxes
            .iter()
            .filter(|b| at.0 >= b.x && at.0 <= b.x + b.w && at.1 >= b.y && at.1 <= b.y + b.h)
            .filter(|b| matches!(doc.node(b.source).map(|n| &n.kind), Some(NodeKind::Frame)))
            .filter(|b| !inside_moving(b.source))
            .max_by_key(|b| b.depth)
            .map(|b| b.source)
            .or_else(|| doc.children(Some(self.page)).first().copied())?;
        let pb = layout.by_source(parent)?;
        let css = |k| doc.node(parent).and_then(|n| n.style.get_css(k, &Braces));
        let row = css(StyleKey::Display).is_some_and(|d| d.contains("flex"))
            && css(StyleKey::FlexDirection).is_none_or(|d| d.starts_with("row"));
        let kids: Vec<&LayoutBox> = doc
            .children(Some(parent))
            .into_iter()
            .filter(|c| Some(*c) != moving)
            .filter_map(|c| layout.by_source(c))
            .collect();
        let index = kids
            .iter()
            .filter(|b| {
                if row {
                    b.x + b.w / 2.0 < at.0
                } else {
                    b.y + b.h / 2.0 < at.1
                }
            })
            .count();
        let bar = match (kids.get(index.wrapping_sub(1)), kids.get(index), row) {
            (prev, next, true) => {
                let x = match (prev, next) {
                    (Some(p), Some(n)) => (p.x + p.w + n.x) / 2.0,
                    (Some(p), None) => p.x + p.w,
                    (None, Some(n)) => n.x,
                    (None, None) => pb.x + pb.w / 2.0,
                };
                [x, pb.y, 0.0, pb.h]
            }
            (prev, next, false) => {
                let y = match (prev, next) {
                    (Some(p), Some(n)) => (p.y + p.h + n.y) / 2.0,
                    (Some(p), None) => p.y + p.h,
                    (None, Some(n)) => n.y,
                    (None, None) => pb.y + pb.h / 2.0,
                };
                [pb.x, y, pb.w, 0.0]
            }
        };
        Some((parent, index, bar))
    }

    fn place(&mut self, at: (f32, f32), cx: &mut Context<Self>) {
        let Some((parent, index, _)) = self.drop_target(at, None) else {
            return;
        };
        let (parent, index) = (Some(parent), Some(index));
        let mut style = Style::default();
        let node = match self.tool {
            Tool::Frame => {
                for (k, v) in [
                    ("width", "160px"),
                    ("height", "120px"),
                    ("border-radius", "12px"),
                    ("background", "#d9d6ff"),
                ] {
                    let _ = style.apply_css(k, v, &Braces);
                }
                Node::new(NodeKind::Frame, "Frame")
            }
            Tool::Text => Node::new(
                NodeKind::Text {
                    runs: vec![omarki_core::TextRun {
                        text: "Text".into(),
                        style: Style::default(),
                    }],
                },
                "Text",
            ),
            _ => return,
        };
        let mut node = node;
        node.style = style;
        let id = node.id;
        let op = build::insert(self.doc(), parent, index, vec![node]);
        self.edit("Insert", vec![op], cx);
        self.selected = Some(id);
        self.tool = Tool::Select;
    }

    // ---- canvas input ----

    /// The selection corner under a screen point, with a little slop around the drawn handle.
    fn handle_at(&self, p: Point<Pixels>) -> Option<(f32, f32)> {
        let b = self.layout.as_ref()?.by_source(self.selected?)?;
        let r = self.view().rect(b);
        let slop = self.chrome.handle_size.max(px(10.));
        [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)]
            .into_iter()
            .find(|(sx, sy)| {
                let x = if *sx < 0. { r.origin.x } else { r.right() };
                let y = if *sy < 0. { r.origin.y } else { r.bottom() };
                (p.x - x).abs() <= slop && (p.y - y).abs() <= slop
            })
    }

    fn resize_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let targets = self.snap_targets();
        let tol = f32::from(self.chrome.snap) / self.zoom;
        let live = self
            .resize
            .as_ref()
            .and_then(|r| self.layout.as_ref()?.by_source(r.node))
            .map(|b| [b.x, b.y, b.w, b.h]);
        let Some(r) = &mut self.resize else { return };
        // Learn how this box grows in its parent from the last layout: which edge stays put.
        if let Some(b) = live {
            for (a, pos, size) in [(&mut r.x, b[0], b[2]), (&mut r.y, b[1], b[3])] {
                if (size - a.size0).abs() > 1.0 {
                    a.k = snap::anchor(-(pos - a.pos0) / (size - a.size0));
                }
            }
        }
        r.snap = !e.modifiers.control;
        let (w0, h0) = (r.x.size0, r.y.size0);
        let d = e.position - r.start;
        let mut w = (w0 + r.sx * f32::from(d.x) / self.zoom).max(1.);
        let mut h = (h0 + r.sy * f32::from(d.y) / self.zoom).max(1.);
        let snap_w = |w| snap::size(w, r.x, &targets.xs, &targets.ws, tol);
        let snap_h = |h| snap::size(h, r.y, &targets.ys, &targets.hs, tol);
        if e.modifiers.shift && w0 > 0. && h0 > 0. {
            // Keep the aspect: snap whichever side leads, the other follows.
            let k = (w / w0).max(h / h0);
            if w / w0 >= h / h0 {
                w = if r.snap { snap_w(w0 * k) } else { w0 * k };
                h = h0 * w / w0;
            } else {
                h = if r.snap { snap_h(h0 * k) } else { h0 * k };
                w = w0 * h / h0;
            }
        } else if r.snap {
            w = snap_w(w);
            h = snap_h(h);
        }
        let (w, h) = (w.round().max(1.), h.round().max(1.));
        let mut style = Style::default();
        let _ = style.apply_css("width", &format!("{w}px"), &Braces);
        let _ = style.apply_css("height", &format!("{h}px"), &Braces);
        let op = Op::SetStyle {
            id: r.node,
            mode: None,
            patch: StylePatch::set(style),
        };
        if self.editor.apply(r.txn, op).is_ok() {
            self.changed(cx);
        }
    }

    /// What the resizing box can snap to: the parent's and siblings' edges and centres, and the
    /// siblings' sizes. Boxes come from the start of the drag's layout, minus the box itself.
    fn snap_targets(&self) -> SnapTargets {
        let mut t = SnapTargets::default();
        let (Some(r), Some(l)) = (&self.resize, &self.layout) else {
            return t;
        };
        let fixed =
            |b: [f32; 4], i: usize| r.parent0.is_none_or(|p| (p[i + 2] - b[i + 2]).abs() < 0.5);
        for (b, sibling) in self.snap_boxes(r.node, l) {
            if sibling || fixed(b, 0) {
                t.xs.extend([b[0], b[0] + b[2] / 2.0, b[0] + b[2]]);
            }
            if sibling || fixed(b, 1) {
                t.ys.extend([b[1], b[1] + b[3] / 2.0, b[1] + b[3]]);
            }
            if sibling {
                t.ws.push(b[2]);
                t.hs.push(b[3]);
            }
        }
        t
    }

    /// The parent's box (`false`) and every sibling's (`true`), as `[x, y, w, h]`.
    fn snap_boxes(&self, node: NodeId, l: &LayoutResult) -> Vec<([f32; 4], bool)> {
        let doc = self.doc();
        let Some(parent) = doc.node(node).and_then(|n| n.parent) else {
            return Vec::new();
        };
        let rect = |id| l.by_source(id).map(|b| [b.x, b.y, b.w, b.h]);
        rect(parent)
            .map(|b| (b, false))
            .into_iter()
            .chain(
                doc.children(Some(parent))
                    .into_iter()
                    .filter(|c| *c != node)
                    .filter_map(|c| rect(c).map(|b| (b, true))),
            )
            .filter(|(b, _)| b[2] > 0.0 && b[3] > 0.0)
            .collect()
    }

    /// Guides for the resize in progress, from the live layout, so they show where the box
    /// really is, not where the snap predicted it would be.
    fn snap_guides(&self) -> Rc<[snap::Guide]> {
        let (Some(r), Some(l)) = (&self.resize, &self.layout) else {
            return Rc::new([]);
        };
        let Some(b) = l.by_source(r.node).filter(|_| r.snap) else {
            return Rc::new([]);
        };
        let eps = 0.5;
        let n = [b.x, b.y, b.w, b.h];
        let live = |a: snap::Axis, size: f32| {
            if (size - a.size0).abs() < eps {
                Vec::new()
            } else {
                snap::moving(a)
            }
        };
        let (mx, my) = (live(r.x, b.w), live(r.y, b.h));
        // A parent that grew with the box only hugs it; its edges would always "line up".
        let boxes: Vec<_> = self
            .snap_boxes(r.node, l)
            .into_iter()
            .filter(|(p, sibling)| {
                *sibling
                    || r.parent0
                        .is_none_or(|p0| (p0[2] - p[2]).abs() < eps && (p0[3] - p[3]).abs() < eps)
            })
            .collect();
        snap::guides(n, &boxes, [&mx, &my], eps).into()
    }

    /// Distances to show: while resizing, the gap to the nearest sibling on each side; with Alt
    /// held, redlines from the selection to the hovered layer, or to its parent's inner edges.
    fn measured_gaps(&self) -> Rc<[snap::Gap]> {
        let Some(l) = &self.layout else {
            return Rc::new([]);
        };
        let rect = |id| l.by_source(id).map(|b| [b.x, b.y, b.w, b.h]);
        if let Some(r) = self.resize.as_ref().filter(|r| r.snap) {
            let Some(n) = rect(r.node) else {
                return Rc::new([]);
            };
            let sibs: Vec<[f32; 4]> = self
                .snap_boxes(r.node, l)
                .into_iter()
                .filter_map(|(b, sibling)| sibling.then_some(b))
                .collect();
            return snap::gaps(n, &sibs).into();
        }
        if !self.alt {
            return Rc::new([]);
        }
        let Some(sel) = self.selected else {
            return Rc::new([]);
        };
        let target = self
            .hovered
            .filter(|h| *h != sel)
            .or_else(|| self.doc().node(sel).and_then(|n| n.parent));
        match (rect(sel), target.and_then(rect)) {
            (Some(n), Some(t)) => snap::measure(n, t).into(),
            _ => Rc::new([]),
        }
    }

    fn text_start(&mut self, id: NodeId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(NodeKind::Text { runs }) = self.doc().node(id).map(|n| n.kind.clone()) else {
            return;
        };
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        let style = runs.first().map(|r| r.style.clone()).unwrap_or_default();
        let txn = self.editor.begin(self.me.clone(), "Edit text".to_string());
        self.text_edit = Some(TextEdit {
            node: id,
            line: LineEdit::new(&text),
            style,
            txn,
        });
        self.drag = None;
        window.focus(&self.edit_focus, cx);
        cx.notify();
    }

    fn text_apply(&mut self, cx: &mut Context<Self>) {
        let Some(t) = &self.text_edit else { return };
        let op = Op::SetKind {
            id: t.node,
            kind: NodeKind::Text {
                runs: vec![omarki_core::TextRun {
                    text: t.line.text.clone(),
                    style: t.style.clone(),
                }],
            },
        };
        if self.editor.apply(t.txn, op).is_ok() {
            self.changed(cx);
        }
    }

    fn text_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = self.text_edit.take() {
            if t.line.text.trim().is_empty() {
                let _ = self.editor.rollback(t.txn);
            } else {
                let _ = self.editor.commit(t.txn);
            }
            self.changed(cx);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn text_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = &mut self.text_edit else { return };
        let k = &e.keystroke;
        cx.stop_propagation();
        if k.key == "enter" && k.modifiers.shift {
            t.line.insert("\n");
            self.text_apply(cx);
            return;
        }
        let before = t.line.text.clone();
        match t.line.key(
            &k.key,
            k.key_char.as_deref(),
            k.modifiers.shift,
            k.modifiers.control,
        ) {
            Outcome::Commit | Outcome::Cancel => self.text_end(window, cx),
            _ if t.line.text != before => self.text_apply(cx),
            _ => cx.notify(),
        }
    }

    fn drag_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(d) = &self.drag else { return };
        let moved = e.position - d.start;
        if !d.active && f32::from(moved.x.abs() + moved.y.abs()) < 4.0 {
            return;
        }
        let at = self.view().to_design(e.position);
        let target = self.drop_target(at, Some(d.node));
        if let Some(d) = &mut self.drag {
            d.active = true;
            d.target = target;
        }
        cx.notify();
    }

    /// Selects the layers the rubber band fully covers, outermost first: a frame wins over its children.
    fn marquee_select(&mut self, layout: &LayoutResult, cx: &mut Context<Self>) {
        let Some((a, b)) = self.marquee else { return };
        let (x0, x1) = (a[0].min(b[0]), a[0].max(b[0]));
        let (y0, y1) = (a[1].min(b[1]), a[1].max(b[1]));
        let root = layout.boxes.first().map(|b| b.source);
        let inside: Vec<NodeId> = layout
            .boxes
            .iter()
            .filter(|b| Some(b.source) != root && b.w > 0.0 && b.h > 0.0)
            .filter(|b| b.x >= x0 && b.y >= y0 && b.x + b.w <= x1 && b.y + b.h <= y1)
            .map(|b| b.source)
            .collect();
        let doc = self.doc();
        let mut picked: Vec<NodeId> = inside
            .iter()
            .copied()
            .filter(|id| !doc.ancestors(*id).iter().any(|p| inside.contains(p)))
            .collect();
        let first = (!picked.is_empty()).then(|| picked.remove(0));
        if first != self.selected || picked != self.also {
            self.selected = first;
            self.also = picked;
        }
        cx.notify();
    }

    fn drag_end(&mut self, cx: &mut Context<Self>) {
        if self.marquee.take().is_some() {
            cx.notify();
        }
        let Some(d) = self.drag.take() else { return };
        if let (true, Some((parent, index, _))) = (d.active, d.target) {
            let op = build::move_to(self.doc(), d.node, Some(parent), Some(index));
            let same = self.doc().node(d.node).is_some_and(|n| {
                matches!(&op, Op::Move { parent: p, order, .. } if *p == n.parent && *order == n.order)
            });
            if !same {
                self.edit("Move", vec![op], cx);
            }
        }
        cx.notify();
    }

    fn resize_end(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = self.resize.take() {
            let _ = self.editor.commit(r.txn);
            self.changed(cx);
        }
    }

    fn canvas_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = &self.text_edit {
            let (x, y) = self.view().to_design(e.position);
            let inside = self
                .layout
                .as_ref()
                .and_then(|l| l.by_source(t.node))
                .is_some_and(|b| x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h);
            if inside {
                cx.stop_propagation();
                return;
            }
            self.text_end(window, cx);
        }
        window.focus(&self.focus, cx);
        if self.tool == Tool::Select
            && e.button == MouseButton::Left
            && let Some((sx, sy)) = self.handle_at(e.position)
            && let Some(id) = self.selected
            && let Some(b) = self.layout.as_ref().and_then(|l| l.by_source(id))
        {
            let axis = |pos0, size0| snap::Axis {
                pos0,
                size0,
                k: 0.0,
            };
            let (x, y) = (axis(b.x, b.w), axis(b.y, b.h));
            let parent0 = self
                .doc()
                .node(id)
                .and_then(|n| n.parent)
                .and_then(|p| self.layout.as_ref()?.by_source(p))
                .map(|p| [p.x, p.y, p.w, p.h]);
            let txn = self.editor.begin(self.me.clone(), "Resize".to_string());
            self.resize = Some(Resize {
                node: id,
                sx,
                sy,
                start: e.position,
                x,
                y,
                parent0,
                snap: true,
                txn,
            });
            return;
        }
        if self.tool == Tool::Hand || e.button == MouseButton::Middle {
            self.drag_pan = Some(e.position);
            return;
        }
        let Some(layout) = self.layout.clone() else {
            return;
        };
        let (x, y) = self.view().to_design(e.position);
        match self.tool {
            Tool::Frame => self.place((x, y), cx),
            Tool::Text => {
                self.place((x, y), cx);
                if let Some(id) = self.selected {
                    self.text_start(id, window, cx);
                    cx.stop_propagation();
                }
            }
            _ => {
                let hit = canvas::hit(&layout, x, y)
                    .filter(|id| Some(*id) != layout.boxes.first().map(|b| b.source));
                if e.modifiers.shift
                    && let Some(id) = hit
                {
                    self.toggle(id, cx);
                    return;
                }
                if hit.is_none() {
                    self.select(None, cx);
                    self.marquee = Some(([x, y], [x, y]));
                    return;
                }
                self.select(hit, cx);
                if e.click_count >= 2
                    && let Some(id) = hit
                    && matches!(
                        self.doc().node(id).map(|n| &n.kind),
                        Some(NodeKind::Text { .. })
                    )
                {
                    self.text_start(id, window, cx);
                    cx.stop_propagation();
                    return;
                }
                self.drag = hit.map(|node| Drag {
                    node,
                    start: e.position,
                    active: false,
                    target: None,
                });
            }
        }
    }

    fn canvas_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.resize.is_some() {
            return;
        }
        let over = (self.tool == Tool::Select)
            .then(|| self.handle_at(e.position))
            .flatten();
        if over != self.over_handle {
            self.over_handle = over;
            cx.notify();
        }
        if let Some(last) = self.drag_pan {
            self.pan += e.position - last;
            self.drag_pan = Some(e.position);
            cx.notify();
            return;
        }
        let Some(layout) = self.layout.clone() else {
            return;
        };
        let (x, y) = self.view().to_design(e.position);
        if let Some((a, _)) = self.marquee {
            self.marquee = Some((a, [x, y]));
            self.marquee_select(&layout, cx);
            return;
        }
        let h = canvas::hit(&layout, x, y);
        if h != self.hovered {
            self.hovered = h;
            cx.notify();
        }
    }

    fn wheel(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let d = match e.delta {
            ScrollDelta::Pixels(p) => p,
            ScrollDelta::Lines(l) => point(px(l.x * 40.), px(l.y * 40.)),
        };
        if e.modifiers.control || e.modifiers.platform {
            let f = (1.0 + f32::from(d.y) / 400.0).clamp(0.5, 2.0);
            self.zoom_by(f, e.position, cx);
        } else {
            self.pan += d;
            cx.notify();
        }
    }

    // ---- inspector scrubbing ----

    fn scrub_start(&mut self, key: &'static str, step: f32, x: Pixels, fallback: &str) {
        if step <= 0.0 {
            return;
        }
        let Some(id) = self.selected else { return };
        let numeric = |v: &str| v.trim_end_matches("px").parse::<f32>().is_ok();
        let Some(start) = self
            .doc()
            .node(id)
            .and_then(|n| props::get(&n.style, key))
            .or_else(|| numeric(fallback).then(|| fallback.to_string()))
        else {
            return;
        };
        if start.contains('{') {
            return; // A token reference is edited by picking a token, never by dragging.
        }
        let txn = self.editor.begin(self.me.clone(), format!("Change {key}"));
        self.scrub = Some(Scrub {
            node: id,
            key,
            start_x: x,
            start,
            step,
            txn,
        });
    }

    fn scrub_move(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let Some(s) = &self.scrub else { return };
        let delta = (f32::from(x - s.start_x) / 2.0).round() * s.step;
        let value = nudge_css(&s.start, delta);
        let Some((k, v)) = self
            .doc()
            .node(s.node)
            .and_then(|n| props::set(&n.style, s.key, &value))
        else {
            return;
        };
        let mut style = Style::default();
        if style.apply_css(k, &v, &Braces).is_err() {
            return;
        }
        let op = Op::SetStyle {
            id: s.node,
            mode: None,
            patch: StylePatch::set(style),
        };
        if self.editor.apply(s.txn, op).is_ok() {
            self.changed(cx);
        }
    }

    /// Sets several properties on the selection as one undoable step.
    /// The op that sets `props` on the primary selection, or `None` if a value does not parse.
    fn style_op(&self, props: &[(&str, &str)]) -> Option<Op> {
        let id = self.selected?;
        let current = &self.doc().node(id)?.style;
        let mut style = Style::default();
        for (k, v) in props {
            let (k, v) = props::set(current, k, v)?;
            style.apply_css(k, &v, &Braces).ok()?;
        }
        Some(Op::SetStyle {
            id,
            mode: None,
            patch: StylePatch::set(style),
        })
    }

    /// One undo step that sets some properties and removes others, for editor gestures that
    /// touch more than one property (sizing modes, alignment).
    fn restyle(
        &mut self,
        label: &str,
        set: &[(&str, String)],
        unset: &[&str],
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = self.selected else {
            return false;
        };
        let Some(current) = self.doc().node(id).map(|n| n.style.clone()) else {
            return false;
        };
        let mut style = Style::default();
        for (k, v) in set {
            let Some((k, v)) = props::set(&current, k, v) else {
                return false;
            };
            if style.apply_css(k, &v, &Braces).is_err() {
                return false;
            }
        }
        let unset = unset
            .iter()
            .filter_map(|k| StyleKey::from_css_name(k))
            .filter(|k| current.get_css(*k, &Braces).is_some())
            .collect();
        let op = Op::SetStyle {
            id,
            mode: None,
            patch: StylePatch {
                set: Box::new(style),
                unset,
            },
        };
        let txn = self.editor.begin(self.me.clone(), label.to_string());
        let ok = self.editor.apply(txn, op).is_ok();
        if ok {
            let _ = self.editor.commit(txn);
        } else {
            let _ = self.editor.rollback(txn);
        }
        self.changed(cx);
        ok
    }

    /// Moves the selection's width or height to another sizing mode, writing only the CSS that
    /// mode means under its parent's layout, so the canvas, exports and the inspector agree.
    fn set_sizing(&mut self, width: bool, to: Sizing, cx: &mut Context<Self>) {
        let Some(n) = self.selected.and_then(|id| self.doc().node(id)).cloned() else {
            return;
        };
        let key = if width { "width" } else { "height" };
        let flow = parent_flow(self.doc(), &n);
        let main = flow == Some(width);
        let size = self
            .layout
            .as_ref()
            .and_then(|l| l.by_source(n.id))
            .map(|b| if width { b.w } else { b.h })
            .unwrap_or(0.0);
        let parent_align = n
            .parent
            .and_then(|p| self.doc().node(p))
            .map(|p| style_of(p, "align-items"))
            .unwrap_or_default();
        let mut set: Vec<(&str, String)> = Vec::new();
        let mut unset: Vec<&str> = Vec::new();
        match to {
            Sizing::Fixed => {
                set.push((key, format!("{}px", size.round())));
                if main {
                    unset.extend(["flex-grow", "flex-basis"]);
                }
            }
            Sizing::Hug => {
                unset.push(key);
                if main {
                    unset.extend(["flex-grow", "flex-basis"]);
                } else if flow.is_some() {
                    if matches!(parent_align.as_str(), "" | "stretch") {
                        set.push(("align-self", "flex-start".into()));
                    } else {
                        unset.push("align-self");
                    }
                }
            }
            Sizing::Fill => {
                unset.push(key);
                if main {
                    set.push(("flex-grow", "1".into()));
                    set.push(("flex-basis", "0%".into()));
                } else if flow.is_some() {
                    if matches!(parent_align.as_str(), "" | "stretch") {
                        unset.push("align-self");
                    } else {
                        set.push(("align-self", "stretch".into()));
                    }
                }
            }
        }
        let label = format!("{} {}", to.label(), key);
        self.restyle(&label, &set, &unset, cx);
    }

    fn set_styles(&mut self, label: &str, props: &[(&str, &str)], cx: &mut Context<Self>) -> bool {
        let Some(op) = self.style_op(props) else {
            return false;
        };
        let txn = self.editor.begin(self.me.clone(), label.to_string());
        let ok = self.editor.apply(txn, op).is_ok();
        if ok {
            let _ = self.editor.commit(txn);
        } else {
            let _ = self.editor.rollback(txn);
        }
        self.changed(cx);
        ok
    }

    fn edit_start(
        &mut self,
        key: &'static str,
        step: f32,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit = Some(FieldEdit {
            key,
            step,
            line: LineEdit::new(text),
            error: false,
            nudge: None,
        });
        window.focus(&self.edit_focus, cx);
        cx.notify();
    }

    fn close_nudge(&mut self, cx: &mut Context<Self>) {
        if let Some((txn, _)) = self.edit.as_mut().and_then(|e| e.nudge.take()) {
            let _ = self.editor.commit(txn);
            self.changed(cx);
        }
    }

    fn edit_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_nudge(cx);
        self.edit = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Commits the typed value. An empty value clears the property back to inherited.
    fn edit_commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = &self.edit else { return };
        let (key, text) = (e.key, e.line.text.trim().to_string());
        if e.nudge.as_ref().is_some_and(|(_, v)| *v == text) {
            return self.edit_end(window, cx);
        }
        self.close_nudge(cx);
        let ok = if text.is_empty() && StyleKey::from_css_name(key).is_none() {
            self.set_styles(&format!("Clear {key}"), &[(key, "0px")], cx)
        } else if text.is_empty() {
            self.clear_style(key, cx)
        } else {
            self.set_styles(&format!("Change {key}"), &[(key, &text)], cx)
        };
        if ok {
            self.edit_end(window, cx);
        } else if let Some(e) = &mut self.edit {
            e.error = true;
            cx.notify();
        }
    }

    fn clear_style(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let (Some(id), Some(k)) = (self.selected, StyleKey::from_css_name(key)) else {
            return false;
        };
        let txn = self.editor.begin(self.me.clone(), format!("Clear {key}"));
        let op = Op::SetStyle {
            id,
            mode: None,
            patch: StylePatch {
                set: Box::default(),
                unset: vec![k],
            },
        };
        let ok = self.editor.apply(txn, op).is_ok();
        if ok {
            let _ = self.editor.commit(txn);
        } else {
            let _ = self.editor.rollback(txn);
        }
        self.changed(cx);
        ok
    }

    fn edit_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &mut self.edit else { return };
        let k = &e.keystroke;
        edit.error = false;
        match edit.line.key(
            &k.key,
            k.key_char.as_deref(),
            k.modifiers.shift,
            k.modifiers.control,
        ) {
            Outcome::Edit => cx.notify(),
            Outcome::Commit => self.edit_commit(window, cx),
            Outcome::Cancel => self.edit_end(window, cx),
            Outcome::Nudge(n) if edit.step > 0.0 => {
                let next = nudge_css(&edit.line.text, n * edit.step);
                let key = edit.key;
                let open = edit.nudge.as_ref().map(|(t, _)| *t);
                if let Some(op) = self.style_op(&[(key, &next)]) {
                    let txn = open.unwrap_or_else(|| {
                        self.editor.begin(self.me.clone(), format!("Change {key}"))
                    });
                    if self.editor.apply(txn, op).is_ok() {
                        if let Some(edit) = &mut self.edit {
                            edit.line = LineEdit::new(&next);
                            edit.nudge = Some((txn, next));
                        }
                        self.changed(cx);
                    } else if open.is_none() {
                        let _ = self.editor.rollback(txn);
                    }
                }
                cx.notify();
            }
            Outcome::Nudge(_) => {}
        }
        cx.stop_propagation();
    }

    fn scrub_end(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.scrub.take() {
            let _ = self.editor.commit(s.txn);
            self.changed(cx);
        }
    }

    // ---- rendering ----

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let th = &self.th;
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(th.layout("toolbar-height"))
            .px(th.space("3"))
            .gap(th.space("4"))
            .bg(th.color("bg-app"))
            .border_b(th.border_width("thin"))
            .border_color(th.color("border-subtle"))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(th.space("1"))
                    .child(ui::icon_button(
                        th,
                        &self.motion,
                        "go-home",
                        "home",
                        false,
                        cx.listener(|s, _, _, cx| cx.emit(GoHome(s.th.mode))),
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .t(th, "label")
                            .text_color(th.color("text-primary"))
                            .child(self.title.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(th.space("0-5"))
                    .children(TOOLS.iter().map(|(t, name, _)| {
                        let t = *t;
                        ui::icon_button(
                            th,
                            &self.motion,
                            format!("tool-{name}"),
                            name,
                            self.tool == t,
                            cx.listener(move |s, _, _, cx| s.set_tool(t, cx)),
                        )
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .justify_end()
                    .items_center()
                    .gap(th.space("2"))
                    .child(self.zoom_control(cx))
                    .child(
                        div()
                            .w(th.border_width("thin"))
                            .h(th.size("icon-lg"))
                            .bg(th.color("border-default")),
                    )
                    .child(self.presence())
                    .child(ui::button(
                        th,
                        &self.motion,
                        "export",
                        "Export",
                        Some("download"),
                        Variant::Secondary,
                    ))
                    .child(ui::button(
                        th,
                        &self.motion,
                        "share",
                        "Share",
                        Some("share"),
                        Variant::Primary,
                    )),
            )
    }

    /// Zoom out, the zoom level, zoom in. The level is a button too: it fits the page.
    fn zoom_control(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = &self.th;
        let key: SharedString = "zoom-level".into();
        let hot = self.motion.is_hot(&key);
        let level = div()
            .id("zoom-level")
            .min_w(th.space("12"))
            .flex()
            .justify_center()
            .t(th, "caption")
            .font_features(th.features("numeric"))
            .cursor_pointer()
            .on_click(cx.listener(|s, _, w, cx| s.zoom_fit(&ZoomFit, w, cx)))
            .child(format!("{}%", (self.zoom * 100.0).round()));
        div()
            .flex()
            .items_center()
            .child(ui::icon_button(
                th,
                &self.motion,
                "zoom-out",
                "minus",
                false,
                cx.listener(|s, _, w, cx| s.zoom_out(&ZoomOut, w, cx)),
            ))
            .child(self.motion.style(
                self.motion.hoverable(level, key.clone()),
                key,
                gpui::transparent_black(),
                Some(if hot {
                    th.color("text-primary")
                } else {
                    th.color("text-secondary")
                }),
            ))
            .child(ui::icon_button(
                th,
                &self.motion,
                "zoom-in",
                "plus",
                false,
                cx.listener(|s, _, w, cx| s.zoom_in(&ZoomIn, w, cx)),
            ))
            .into_any_element()
    }

    /// Everyone who has edited this file in this session, as Inkfolk avatars seeded by their IDs:
    /// you, then any agent that wrote through the gateway.
    fn presence(&self) -> impl IntoElement + use<> {
        let th = &self.th;
        let mut ids: Vec<String> = Vec::new();
        let me = match &self.me {
            Author::Human { id } | Author::Agent { id, .. } => id.clone(),
            Author::System => String::new(),
        };
        ids.push(me);
        for e in self.editor.log() {
            if let Author::Agent { id, .. } | Author::Human { id } = &e.author
                && !ids.contains(id)
            {
                ids.push(id.clone());
            }
        }
        let size = th.size("avatar-sm");
        let overlap = match th.comp("avatar", "overlap") {
            crate::ds::tokens::Tok::Number(v) => size * v,
            _ => px(0.),
        };
        let ring = th.comp_px("avatar", "ring-width");
        div()
            .flex()
            .items_center()
            .mr(th.space("1"))
            .children(ids.iter().enumerate().map(|(i, id)| {
                div()
                    .when(i > 0, |d| d.ml(-overlap))
                    .rounded_full()
                    .border(ring)
                    .border_color(th.color("bg-app"))
                    .child(crate::ds::avatar::avatar(
                        th,
                        id,
                        size,
                        crate::ds::avatar::Shape::Circle,
                    ))
            }))
    }

    /// Components and token collections in this file, or a Glass empty state.
    fn assets(&self) -> AnyElement {
        let th = &self.th;
        let doc = self.doc();
        let comps: Vec<(String, usize)> = doc
            .components()
            .map(|c| (c.name.clone(), doc.component_usages(c.id).len()))
            .collect();
        let tokens: Vec<(String, usize, usize)> = doc
            .tokens
            .collections
            .iter()
            .map(|(k, c)| (k.clone(), c.tokens.len(), c.modes.len()))
            .collect();
        if comps.is_empty() && tokens.is_empty() {
            return div()
                .flex()
                .flex_col()
                .items_center()
                .gap(th.space("3"))
                .px(th.space("6"))
                .py(th.space("12"))
                .child(crate::ds::icons::glass("folder", th.size("icon-2xl") * 2.))
                .child(div().t(th, "label").text_color(th.color("text-primary")).child("No assets yet"))
                .child(
                    div()
                        .t(th, "body-sm")
                        .text_color(th.color("text-tertiary"))
                        .text_center()
                        .child("Components and tokens in this file appear here. The HTML importer and agents add them as they work."),
                )
                .into_any_element();
        }
        let row = |icon_name: &'static str, name: String, meta: String| {
            div()
                .mx(th.space("2"))
                .h(th.comp_px("nav", "item-height"))
                .px(th.space("2"))
                .flex()
                .items_center()
                .gap(th.space("2"))
                .rounded(th.comp_px("nav", "item-radius"))
                .child(icon(
                    icon_name,
                    th.size("icon-sm"),
                    th.color("icon-secondary"),
                    th.tone_mix(),
                ))
                .child(
                    div()
                        .flex_1()
                        .t(th, "body-sm")
                        .text_color(th.color("text-secondary"))
                        .truncate()
                        .child(name),
                )
                .child(
                    div()
                        .t(th, "caption")
                        .text_color(th.color("text-tertiary"))
                        .child(meta),
                )
        };
        div()
            .flex()
            .flex_col()
            .when(!comps.is_empty(), |d| {
                d.child(
                    div()
                        .px(th.space("4"))
                        .py(th.space("2"))
                        .t(th, "caption")
                        .text_color(th.color("text-tertiary"))
                        .child("Components"),
                )
                .children(
                    comps
                        .into_iter()
                        .map(|(n, uses)| row("component", n, format!("{uses} uses"))),
                )
            })
            .when(!tokens.is_empty(), |d| {
                d.child(
                    div()
                        .px(th.space("4"))
                        .py(th.space("2"))
                        .t(th, "caption")
                        .text_color(th.color("text-tertiary"))
                        .child("Tokens"),
                )
                .children(
                    tokens
                        .into_iter()
                        .map(|(n, count, modes)| row("tag", n, format!("{count} · {modes} modes"))),
                )
            })
            .into_any_element()
    }

    fn layers(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let th = &self.th;
        let tabs = ui::tabs(
            th,
            &self.motion,
            "left-tabs",
            &["Layers", "Assets"],
            self.left_tab,
            {
                let this = cx.entity().downgrade();
                move |i, _, cx| {
                    let _ = this.update(cx, |s, cx| {
                        s.left_tab = i;
                        cx.notify();
                    });
                }
            },
        );
        let on_layers = self.left_tab == 0;
        let assets = (!on_layers).then(|| self.assets());
        let rows = self.rows.clone();
        let count = rows.len();
        // Every layer on the page, folded or not.
        let total = self.doc().subtree(self.page).len().saturating_sub(1);
        let selected = self.selected;
        let also = self.also.clone();
        let hovered = self.hovered;
        let collapsed = self.collapsed.clone();
        let th2 = self.th.clone();
        let motion = self.motion.clone();
        let scroll = self.layers_scroll.clone();
        let page_name = self
            .doc()
            .node(self.page)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        // The selection's depth and its subtree: the guide at that depth runs through every row
        // inside it in the accent, so you can see what a container holds.
        let inside: HashSet<NodeId> = match selected {
            Some(id) => self
                .doc()
                .subtree(id)
                .into_iter()
                .filter(|n| *n != id)
                .collect(),
            None => HashSet::new(),
        };
        let sel_depth =
            selected.and_then(|id| self.rows.iter().find(|r| r.id == id).map(|r| r.depth));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(th.layout("sidebar-width"))
            .h_full()
            .bg(th.color("bg-app"))
            .border_r(th.border_width("thin"))
            .border_color(th.color("border-subtle"))
            .child(div().p(th.space("3")).child(tabs))
            .when_some(assets, |d, a| d.child(a))
            .when(on_layers, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(th.space("4"))
                        .pb(th.space("2"))
                        .child(
                            div()
                                .t(th, "caption")
                                .font_weight(FontWeight(th.text("label").weight))
                                .text_color(th.color("text-secondary"))
                                .truncate()
                                .child(page_name),
                        )
                        .child(
                            div()
                                .t(th, "caption")
                                .text_color(th.color("text-tertiary"))
                                .child(format!("{total} layers")),
                        ),
                )
                .child(
                    uniform_list(
                        "layers",
                        count,
                        cx.processor(move |s, range: std::ops::Range<usize>, _w, cx| {
                            let th = &th2;
                            let mix = th.tone_mix();
                            range
                                .map(|i| {
                                    let r = &rows[i];
                                    let on = selected == Some(r.id) || also.contains(&r.id);
                                    let hot = hovered == Some(r.id);
                                    let id = r.id;
                                    let open = !collapsed.contains(&r.id);
                                    let fg = if on {
                                        th.color("text-primary")
                                    } else {
                                        th.color("text-secondary")
                                    };
                                    let hover_bg = th.color("bg-hover");
                                    let key: SharedString = format!("row-{id}").into();
                                    let hot = hot || motion.is_hot(&key);
                                    let target = if on {
                                        th.comp_color("nav", "indicator-bg")
                                    } else if hot {
                                        hover_bg
                                    } else {
                                        gpui::transparent_black()
                                    };
                                    let el = div()
                                        .id(("row", i))
                                        .w_full()
                                        .h(th.comp_px("nav", "item-height") - th.space("1"))
                                        .flex()
                                        .items_center()
                                        .gap(th.space("1-5"))
                                        .pl(th.space("2") + th.space("4") * r.depth as f32)
                                        .pr(th.space("2"))
                                        .rounded(th.comp_px("nav", "item-radius"))
                                        .border(th.border_width("thin"))
                                        .border_color(if on {
                                            th.comp_color("nav", "indicator-border")
                                        } else {
                                            gpui::transparent_black()
                                        })
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                                            if e.modifiers().shift {
                                                s.toggle(id, cx);
                                                return;
                                            }
                                            s.select(Some(id), cx);
                                            if e.click_count() >= 2 {
                                                s.rename_start(id, w, cx);
                                            }
                                        }))
                                        .child(
                                            div()
                                                .id(("twist", i))
                                                .size(th.size("icon-xs"))
                                                .flex_none()
                                                .when(r.parent, |d| {
                                                    d.child(icon(
                                                        if open {
                                                            "chevron-down"
                                                        } else {
                                                            "chevron-right"
                                                        },
                                                        th.size("icon-xs"),
                                                        // Framer-quiet: the twist shows on hover,
                                                        // selection, or when it hides children.
                                                        if hot || on || !open {
                                                            th.color("text-tertiary")
                                                        } else {
                                                            gpui::transparent_black()
                                                        },
                                                        mix,
                                                    ))
                                                    .on_click(cx.listener(move |s, _, _, cx| {
                                                        if !s.collapsed.remove(&id) {
                                                            s.collapsed.insert(id);
                                                        }
                                                        s.rebuild_rows();
                                                        cx.notify();
                                                        cx.stop_propagation();
                                                    }))
                                                }),
                                        )
                                        .child(icon(
                                            r.icon,
                                            th.size("icon-sm"),
                                            if on || r.icon == "component" {
                                                th.color("accent")
                                            } else {
                                                th.color("icon-secondary")
                                            },
                                            mix,
                                        ))
                                        .child(
                                            match s.rename.as_ref().filter(|(rid, _)| *rid == id) {
                                                Some((_, line)) => {
                                                    let (before, after) = line.split();
                                                    div()
                                                        .id(("rename", i))
                                                        .flex_1()
                                                        .min_w_0()
                                                        .flex()
                                                        .items_center()
                                                        .px(th.space("1"))
                                                        .rounded(th.comp_px("input", "radius-sm"))
                                                        .bg(th.comp_color("input", "bg-focus"))
                                                        .border(th.border_width("thin"))
                                                        .border_color(
                                                            th.comp_color("input", "border-focus"),
                                                        )
                                                        .t(th, "body-sm")
                                                        .text_color(th.comp_color("input", "fg"))
                                                        .overflow_hidden()
                                                        .track_focus(&s.edit_focus)
                                                        .on_key_down(cx.listener(Self::rename_key))
                                                        .on_mouse_down_out(cx.listener(
                                                            |s, _, w, cx| {
                                                                let commit = s.rename.as_ref().map(
                                                                    |(id, l)| {
                                                                        (
                                                                            *id,
                                                                            l.text
                                                                                .trim()
                                                                                .to_string(),
                                                                        )
                                                                    },
                                                                );
                                                                s.rename_end(commit, w, cx);
                                                            },
                                                        ))
                                                        .when(line.all, |d| {
                                                            d.child(
                                                                div()
                                                                    .rounded(th.radius("xs"))
                                                                    .bg(th.color("accent-soft"))
                                                                    .child(line.text.clone()),
                                                            )
                                                        })
                                                        .when(!line.all, |d| {
                                                            d.child(before.to_string())
                                                                .child(
                                                                    div()
                                                                        .flex_none()
                                                                        .w(th.border_width("focus"))
                                                                        .h(px(th
                                                                            .text("body-sm")
                                                                            .line))
                                                                        .bg(th.comp_color(
                                                                            "input",
                                                                            "border-focus",
                                                                        )),
                                                                )
                                                                .child(after.to_string())
                                                        })
                                                        .into_any_element()
                                                }
                                                None => div()
                                                    .t(th, "body-sm")
                                                    .text_color(fg)
                                                    .when(on, |d| d.font_weight(FontWeight::MEDIUM))
                                                    .truncate()
                                                    .child(r.name.clone())
                                                    .into_any_element(),
                                            },
                                        );
                                    // One faint line under each ancestor's twist, so depth reads at a glance.
                                    let guide_x = |d: usize| {
                                        th.space("2")
                                            + th.space("2")
                                            + th.space("4") * d as f32
                                            + (th.size("icon-xs") - th.border_width("thin")) / 2.
                                    };
                                    let guides = (0..r.depth).map(|d| {
                                        let mine = inside.contains(&r.id) && sel_depth == Some(d);
                                        div()
                                            .absolute()
                                            .top_0()
                                            .bottom_0()
                                            .left(guide_x(d))
                                            .w(th.border_width("thin"))
                                            .bg(if mine {
                                                th.color("accent")
                                            } else {
                                                th.color("border-subtle")
                                            })
                                    });
                                    div()
                                        .relative()
                                        .w_full()
                                        .px(th.space("2"))
                                        .children(guides)
                                        .child(motion.bg(
                                            motion.hoverable(el, key.clone()),
                                            key,
                                            target,
                                        ))
                                        .into_any_element()
                                })
                                .collect()
                        }),
                    )
                    .track_scroll(&scroll)
                    .flex_1(),
                )
            })
    }

    fn field(
        &self,
        label: &'static str,
        key: &'static str,
        step: f32,
        value: String,
        computed: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.field_with(label, key, step, value, computed, None, None, cx)
    }

    /// W or H with its sizing mode at the end of the box. Click the mode to step through the
    /// ones this layer's parent can draw. A size the layout decides reads as a live value, not a
    /// placeholder: it is real, just not typed in.
    fn size_field(
        &self,
        n: &Node,
        width: bool,
        computed: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = &self.th;
        let (label, key) = if width {
            ("W", "width")
        } else {
            ("H", "height")
        };
        let now = sizing(self.doc(), n, width);
        let modes = sizings(self.doc(), n, width);
        let next = modes
            .iter()
            .position(|m| *m == now)
            .map(|i| modes[(i + 1) % modes.len()])
            .unwrap_or(modes[0]);
        let mkey: SharedString = format!("mode-{key}").into();
        let hot = self.motion.is_hot(&mkey);
        let chip = div()
            .id(gpui::ElementId::Name(mkey.clone()))
            .flex_none()
            .t(th, "caption")
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _: &MouseDownEvent, _, cx| {
                    s.set_sizing(width, next, cx);
                    cx.stop_propagation();
                }),
            )
            .child(now.label());
        let chip = self.motion.style(
            self.motion.hoverable(chip, mkey.clone()),
            mkey,
            gpui::transparent_black(),
            Some(if hot {
                th.color("text-primary")
            } else if now == Sizing::Fixed {
                th.color("text-tertiary")
            } else {
                th.color("accent")
            }),
        );
        let value = props::get(&n.style, key).unwrap_or_default();
        // A hugging or filling size isn't typed in, but it is the real size: show it as one.
        let shown = if value.is_empty() || value == "auto" {
            String::new()
        } else {
            value
        };
        self.field_with(label, key, 1.0, shown, computed, None, Some(chip), cx)
    }

    /// Nine spots for where a row's or column's children sit. Across is always horizontal on
    /// screen, whichever way the stack runs, so the grid reads like the canvas.
    fn align_grid(&self, n: &Node, cx: &mut Context<Self>) -> AnyElement {
        let th = &self.th;
        let row = !style_of(n, "flex-direction").starts_with("column");
        let pos = |v: &str| match v {
            "" | "flex-start" | "start" | "stretch" | "normal" => Some(0),
            "center" => Some(1),
            "flex-end" | "end" => Some(2),
            _ => None,
        };
        let justify = style_of(n, "justify-content");
        let align = style_of(n, "align-items");
        let (sx, sy) = if row {
            (pos(&justify), pos(&align))
        } else {
            (pos(&align), pos(&justify))
        };
        let stretch = matches!(align.as_str(), "" | "stretch");
        let side = th.size("control-sm") * 3. + th.space("2") * 2.;
        let mut cells = Vec::new();
        for y in 0..3usize {
            for x in 0..3usize {
                let on = sx == Some(x) && sy == Some(y);
                let key: SharedString = format!("align-{x}-{y}").into();
                let hot = self.motion.is_hot(&key);
                // The selected spot shows the children's edge: a bar across the stack's run.
                let (w, h) = if on {
                    if row {
                        (th.space("1"), th.size("icon-xs"))
                    } else {
                        (th.size("icon-xs"), th.space("1"))
                    }
                } else {
                    (th.space("1"), th.space("1"))
                };
                let mark = if on {
                    th.color("accent")
                } else if hot {
                    th.color("text-secondary")
                } else {
                    th.color("border-strong")
                };
                let cell = div()
                    .id(gpui::ElementId::Name(key.clone()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |s, _, _, cx| {
                        const AT: [&str; 3] = ["flex-start", "center", "flex-end"];
                        let (j, a) = if row { (x, y) } else { (y, x) };
                        let mut set = vec![("justify-content", AT[j].to_string())];
                        // Start across keeps stretch: children set to fill stay filled.
                        if !(a == 0 && stretch) {
                            set.push(("align-items", AT[a].to_string()));
                        }
                        s.restyle("Align children", &set, &[], cx);
                    }))
                    .child(div().w(w).h(h).rounded(th.radius("pill")).bg(mark));
                cells.push(self.motion.hoverable(cell, key));
            }
        }
        div()
            .flex_none()
            .size(side)
            .grid()
            .grid_cols(3)
            .grid_rows(3)
            .p(th.space("1"))
            .rounded(th.comp_px("input", "radius-sm"))
            .bg(th.comp_color("input", "bg"))
            .border(th.border_width("thin"))
            .border_color(th.comp_color("input", "border"))
            .children(cells)
            .into_any_element()
    }

    /// A field with a colour swatch after its label, for fills and colours.
    #[allow(clippy::too_many_arguments)]
    fn field_with(
        &self,
        label: &'static str,
        key: &'static str,
        step: f32,
        value: String,
        computed: String,
        swatch: Option<gpui::Hsla>,
        trail: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = &self.th;
        let scrubbing = self.scrub.as_ref().is_some_and(|s| s.key == key);
        let editing = self.edit.as_ref().filter(|e| e.key == key);
        let token = value.contains('{');
        let fallback = match key {
            "width" | "height" | "gap" | "padding-inline" | "padding-block" | "border-radius"
            | "font-size" | "letter-spacing" => {
                format!("{computed}px")
            }
            _ => computed.clone(),
        };
        let start_text = if value.is_empty() {
            fallback.clone()
        } else {
            value.clone()
        };
        let border = match editing {
            Some(e) if e.error => th.comp_color("input", "border-invalid"),
            Some(_) => th.comp_color("input", "border-focus"),
            None if scrubbing => th.comp_color("input", "border-focus"),
            None => th.comp_color("input", "border"),
        };
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .t(th, "body-sm")
            .font_features(th.features("numeric"));
        let text = match editing {
            Some(e) => {
                let (before, after) = e.line.split();
                let caret = div()
                    .flex_none()
                    .w(th.border_width("focus"))
                    .h(px(th.text("body-sm").line))
                    .bg(th.comp_color("input", "border-focus"));
                text.id(gpui::ElementId::Name(format!("edit-{key}").into()))
                    .track_focus(&self.edit_focus)
                    .on_key_down(cx.listener(Self::edit_key))
                    .on_mouse_down_out(cx.listener(|s, _, w, cx| s.edit_commit(w, cx)))
                    .text_color(th.comp_color("input", "fg"))
                    .overflow_hidden()
                    .when(e.line.all, |d| {
                        d.child(
                            div()
                                .rounded(th.radius("xs"))
                                .bg(th.color("accent-soft"))
                                .child(e.line.text.clone()),
                        )
                    })
                    .when(!e.line.all, |d| {
                        d.child(before.to_string())
                            .child(caret)
                            .child(after.to_string())
                    })
            }
            None => text
                .id(gpui::ElementId::Name(format!("value-{key}").into()))
                .cursor(CursorStyle::IBeam)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _: &MouseDownEvent, w, cx| {
                        s.edit_start(key, step, &start_text, w, cx);
                        cx.stop_propagation();
                    }),
                )
                .text_color(if token {
                    th.color("accent")
                } else if value.is_empty() && matches!(key, "width" | "height") {
                    th.color("text-secondary")
                } else if value.is_empty() {
                    th.comp_color("input", "placeholder")
                } else {
                    th.comp_color("input", "fg")
                })
                .child(
                    div()
                        .truncate()
                        .child(if value.is_empty() { computed } else { value }),
                ),
        };
        // One box per value: the label sits inside it and is the scrub handle, so paired
        // numbers fit two to a row instead of stretching across the panel.
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(th.space("1-5"))
            .h(th.size("control-sm"))
            .pl(th.space("2"))
            .pr(th.space("2-5"))
            .rounded(th.comp_px("input", "radius-sm"))
            .bg(if editing.is_some() {
                th.comp_color("input", "bg-focus")
            } else {
                th.comp_color("input", "bg")
            })
            .border(th.border_width("thin"))
            .border_color(border)
            .child(
                div()
                    .id(gpui::ElementId::Name(format!("scrub-{key}").into()))
                    .flex_none()
                    .t(th, "caption")
                    .text_color(if scrubbing {
                        th.color("accent")
                    } else {
                        th.color("text-tertiary")
                    })
                    .when(step > 0.0, |d| {
                        d.cursor(CursorStyle::ResizeLeftRight)
                            .hover(|d| d.text_color(th.color("text-secondary")))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                            s.scrub_start(key, step, e.position.x, &fallback);
                            cx.notify();
                        }),
                    )
                    .child(label),
            )
            .when_some(swatch, |d, c| {
                d.child(
                    div()
                        .id(gpui::ElementId::Name(format!("swatch-{key}").into()))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _: &MouseDownEvent, _, cx| {
                                s.picker_toggle(key, c, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(ui::color_swatch(th, c, th.size("icon-sm"))),
                )
            })
            .child(text)
            .children(trail)
            .into_any_element()
    }

    fn picker_toggle(&mut self, key: &'static str, current: gpui::Hsla, cx: &mut Context<Self>) {
        if self.picker.as_ref().is_some_and(|p| p.key == key) {
            return self.picker_close(cx);
        }
        self.picker_close(cx);
        let c = current.to_rgb();
        let hsva_of = |c: omarki_core::Color| {
            let c = canvas::hsla(c).to_rgb();
            Hsva::from_rgba(c.r, c.g, c.b, c.a)
        };
        // A gradient fill opens as one, with its first stop selected.
        let grad = (key == "background")
            .then(|| {
                let id = self.selected?;
                let b = self.layout.as_ref()?.by_source(id)?;
                match b.paint.as_ref()?.fills.first()? {
                    omarki_layout::paint::Fill::Linear {
                        angle,
                        from,
                        to,
                        at,
                    } => Some(Grad {
                        angle: *angle,
                        stops: [(hsva_of(*from), at[0]), (hsva_of(*to), at[1])],
                        sel: 0,
                    }),
                    _ => None,
                }
            })
            .flatten();
        self.picker = Some(Picker {
            key,
            hsva: grad.map_or(Hsva::from_rgba(c.r, c.g, c.b, c.a), |g| g.stops[0].0),
            grad,
            drag: None,
            txn: None,
        });
        cx.notify();
    }

    fn picker_close(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.picker.take() {
            if let Some(txn) = p.txn {
                let _ = self.editor.commit(txn);
                self.changed(cx);
            }
            cx.notify();
        }
    }

    /// Writes the picker's colour into the open transaction, starting one if needed.
    fn picker_apply(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &mut self.picker else { return };
        if let Some(g) = &mut p.grad {
            g.stops[g.sel].0 = p.hsva;
        }
        let value = p.grad.map_or_else(|| p.hsva.css(), |g| g.css());
        let (key, open) = (p.key, p.txn);
        let Some(op) = self.style_op(&[(key, &value)]) else {
            return;
        };
        let txn =
            open.unwrap_or_else(|| self.editor.begin(self.me.clone(), format!("Change {key}")));
        if self.editor.apply(txn, op).is_ok() {
            if let Some(p) = &mut self.picker {
                p.txn = Some(txn);
            }
            self.changed(cx);
        } else if open.is_none() {
            let _ = self.editor.rollback(txn);
        }
    }

    fn picker_point(&mut self, part: PickPart, at: Point<Pixels>, cx: &mut Context<Self>) {
        let b = match part {
            PickPart::Square => self.picker_bounds.square.get(),
            PickPart::Hue => self.picker_bounds.hue.get(),
            PickPart::Alpha => self.picker_bounds.alpha.get(),
            PickPart::Stop(_) => self.picker_bounds.stops.get(),
        };
        if b.size.width <= px(0.) || b.size.height <= px(0.) {
            return;
        }
        let fx = ((at.x - b.origin.x) / b.size.width).clamp(0.0, 1.0);
        let fy = ((at.y - b.origin.y) / b.size.height).clamp(0.0, 1.0);
        let Some(p) = &mut self.picker else { return };
        let before = p.hsva.css();
        match part {
            PickPart::Square => {
                p.hsva.s = fx;
                p.hsva.v = 1.0 - fy;
            }
            PickPart::Hue => p.hsva.h = fx * 360.0,
            PickPart::Alpha => p.hsva.a = fx,
            PickPart::Stop(i) => {
                if let Some(g) = &mut p.grad {
                    let at = (fx * 100.0).round() / 100.0;
                    if g.stops[i].1 == at {
                        return cx.notify();
                    }
                    g.stops[i].1 = at;
                }
                return self.picker_apply(cx);
            }
        }
        // A click that lands on the colour already set changes nothing, so a token reference stays.
        if p.hsva.css() == before {
            return cx.notify();
        }
        self.picker_apply(cx);
    }

    fn picker_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        if let Some(part) = self.picker.as_ref().and_then(|p| p.drag) {
            self.picker_point(part, e.position, cx);
        }
    }

    /// A one-shot change to the gradient (mode, angle, swap, picking a stop): one undo step.
    fn grad_edit(&mut self, f: impl FnOnce(&mut Picker), cx: &mut Context<Self>) {
        let Some(p) = &mut self.picker else { return };
        f(p);
        self.picker_apply(cx);
        self.picker_end(cx);
    }

    /// The end of a drag is the end of its undo step.
    fn picker_end(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &mut self.picker else { return };
        p.drag = None;
        if let Some(txn) = p.txn.take() {
            let _ = self.editor.commit(txn);
            self.changed(cx);
        }
    }

    /// Saturation square, hue and alpha bars, the value as CSS, the colours this file already uses,
    /// and its colour tokens.
    fn picker_view(&self, key: &'static str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.picker.as_ref().filter(|p| p.key == key)?;
        let th = &self.th;
        let hsva = p.hsva;
        let grad = p.grad;
        let grad_mode = grad.is_some();
        let knob = th.size("icon-sm");
        let ring = th.border_width("strong");
        let white = th.comp_color("canvas", "handle-bg");
        let bar_h = th.space("3");
        let bounds = self.picker_bounds.clone();
        let track = |cell: fn(&PickerBounds) -> &Cell<Bounds<Pixels>>| {
            let bounds = bounds.clone();
            canvas(move |b, _, _| cell(&bounds).set(b), |_, _, _, _| {})
                .absolute()
                .size_full()
        };
        // The knob travels inside its track, inset by half its size, so it never hangs past the edge.
        // Its white ring gets a thin dark outline so it reads on light and dark colours alike.
        let knob_at = |x: f32, y: f32, fill: gpui::Hsla| {
            div()
                .absolute()
                .left(gpui::relative(x))
                .top(gpui::relative(y))
                .ml(-knob / 2.)
                .mt(-knob / 2.)
                .size(knob)
                .rounded_full()
                .border(th.border_width("thin"))
                .border_color(gpui::black().opacity(0.4))
                .child(
                    div()
                        .size_full()
                        .rounded_full()
                        .border(ring)
                        .border_color(white)
                        .bg(fill),
                )
        };
        let travel = |all_sides: bool| {
            div()
                .absolute()
                .left(knob / 2.)
                .right(knob / 2.)
                .when(all_sides, |d| d.top(knob / 2.).bottom(knob / 2.))
                .when(!all_sides, |d| d.top_0().bottom_0())
        };
        let down = |part: PickPart| {
            cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                if let Some(p) = &mut s.picker {
                    p.drag = Some(part);
                }
                s.picker_point(part, e.position, cx);
                cx.stop_propagation();
            })
        };
        let opaque = gpui::Hsla::from(Hsva { a: 1.0, ..hsva }.rgba());
        let square =
            div()
                .id("pick-square")
                .relative()
                .w_full()
                .h(th.size("control-xl") * 4.)
                .rounded(th.radius("md"))
                .bg(gpui::Hsla::from(hsva.hue_only()))
                .cursor(CursorStyle::Crosshair)
                .on_mouse_down(MouseButton::Left, down(PickPart::Square))
                .child(div().absolute().size_full().rounded(th.radius("md")).bg(
                    gpui::linear_gradient(
                        90.,
                        gpui::linear_color_stop(gpui::white(), 0.),
                        gpui::linear_color_stop(gpui::white().opacity(0.), 1.),
                    ),
                ))
                .child(div().absolute().size_full().rounded(th.radius("md")).bg(
                    gpui::linear_gradient(
                        180.,
                        gpui::linear_color_stop(gpui::black().opacity(0.), 0.),
                        gpui::linear_color_stop(gpui::black(), 1.),
                    ),
                ))
                .child(travel(true).child(track(|b| &b.square)).child(knob_at(
                    hsva.s,
                    1.0 - hsva.v,
                    opaque,
                )));
        let hue_of = |h: f32| {
            gpui::Hsla::from(
                Hsva {
                    h,
                    s: 1.0,
                    v: 1.0,
                    a: 1.0,
                }
                .rgba(),
            )
        };
        // A two-stop gradient per sixth of the wheel, since GPUI gradients take two stops.
        let hue = div()
            .id("pick-hue")
            .relative()
            .w_full()
            .h(bar_h)
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(MouseButton::Left, down(PickPart::Hue))
            .child(div().flex().size_full().children((0..6).map(|i| {
                div()
                    .flex_1()
                    .h_full()
                    .when(i == 0, |d| d.rounded_l_full())
                    .when(i == 5, |d| d.rounded_r_full())
                    .bg(gpui::linear_gradient(
                        90.,
                        gpui::linear_color_stop(hue_of(i as f32 * 60.), 0.),
                        gpui::linear_color_stop(hue_of((i + 1) as f32 * 60. - 0.01), 1.),
                    ))
            })))
            .child(travel(false).child(track(|b| &b.hue)).child(knob_at(
                hsva.h / 360.0,
                0.5,
                hue_of(hsva.h),
            )));
        // The bar sits on a neutral ground so even a near-black colour's ramp stays visible.
        let alpha = div()
            .id("pick-alpha")
            .relative()
            .w_full()
            .h(bar_h)
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(MouseButton::Left, down(PickPart::Alpha))
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .bg(th.color("text-tertiary"))
                    .border(th.border_width("thin"))
                    .border_color(th.color("border-default"))
                    .child(div().size_full().rounded_full().bg(gpui::linear_gradient(
                        90.,
                        gpui::linear_color_stop(opaque.opacity(0.), 0.),
                        gpui::linear_color_stop(opaque, 1.),
                    ))),
            )
            .child(travel(false).child(track(|b| &b.alpha)).child(knob_at(
                hsva.a,
                0.5,
                gpui::Hsla::from(hsva.rgba()),
            )));
        // Hex and alpha read like every other value in the panel: boxed, label inside, two to a row.
        let value_box = |label: &'static str, value: String| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(th.space("1-5"))
                .h(th.size("control-sm"))
                .pl(th.space("2"))
                .pr(th.space("2-5"))
                .rounded(th.comp_px("input", "radius-sm"))
                .bg(th.comp_color("input", "bg"))
                .border(th.border_width("thin"))
                .border_color(th.comp_color("input", "border"))
                .child(
                    div()
                        .flex_none()
                        .t(th, "caption")
                        .text_color(th.color("text-tertiary"))
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .t(th, "body-sm")
                        .font_features(th.features("numeric"))
                        .text_color(th.comp_color("input", "fg"))
                        .child(value),
                )
                .into_any_element()
        };
        let readout = ui::pair(
            th,
            value_box("Hex", hsva.hex()),
            value_box("Alpha", format!("{}%", (hsva.a * 100.0).round())),
        );
        // Colours this file already has: its colour tokens first (picked as `{token}` references),
        // then literal values in use, so matching an existing colour is one click.
        let doc = self.doc();
        let modes = omarki_core::ActiveModes::new();
        let mut used: Vec<(Option<String>, omarki_core::Color)> = doc
            .tokens
            .paths()
            .into_iter()
            .filter(|p| {
                doc.tokens
                    .get(p)
                    .is_some_and(|(_, d)| d.ty == omarki_core::TokenType::Color)
            })
            .filter_map(|p| Some((Some(p.clone()), doc.tokens.resolve_color(&p, &modes)?)))
            .collect();
        for n in doc.nodes() {
            for (_, c) in n.style.literal_colors() {
                if !used.iter().any(|(_, u)| *u == c) {
                    used.push((None, c));
                }
            }
        }
        used.truncate(24);
        let current = self
            .selected
            .and_then(|id| self.doc().node(id))
            .and_then(|n| StyleKey::from_css_name(key).and_then(|k| n.style.get_css(k, &Braces)))
            .unwrap_or_default();
        let now = {
            let c = hsva.rgba();
            [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)
        };
        let used =
            div()
                .flex()
                .flex_wrap()
                .gap(th.space("1"))
                .children(used.into_iter().enumerate().map(|(i, (token, c))| {
                    let hsla = canvas::hsla(c);
                    let is_current = match &token {
                        Some(path) => current == format!("{{{path}}}"),
                        None => !current.starts_with('{') && [c.r, c.g, c.b] == now,
                    };
                    div()
                        .id(("pick-used", i))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _: &MouseDownEvent, _, cx| {
                                match &token {
                                    // A gradient stop takes the token's colour: stops are
                                    // edited as literal colours.
                                    Some(path) if !grad_mode => {
                                        let value = format!("{{{path}}}");
                                        s.set_styles(&format!("Use {value}"), &[(key, &value)], cx);
                                        s.picker_close(cx);
                                    }
                                    _ => {
                                        let c = hsla.to_rgb();
                                        if let Some(p) = &mut s.picker {
                                            p.hsva = Hsva::from_rgba(c.r, c.g, c.b, c.a);
                                        }
                                        s.picker_apply(cx);
                                        s.picker_end(cx);
                                    }
                                }
                                cx.stop_propagation();
                            }),
                        )
                        .p(th.border_width("strong"))
                        .rounded(th.radius("sm"))
                        .border(th.border_width("thin"))
                        .border_color(if is_current {
                            th.color("accent")
                        } else {
                            gpui::transparent_black()
                        })
                        .child(ui::color_swatch(th, hsla, th.size("icon-md")))
                }));
        // Fills can be a gradient: Solid or Linear, then the stops on a bar (click picks the
        // nearest, drag moves it), the angle in 45° steps and a swap.
        let fill_ui = (key == "background").then(|| {
            let this = cx.entity().downgrade();
            let mode = ui::tabs(
                th,
                &self.motion,
                "fill-mode",
                &["Solid", "Linear"],
                grad_mode as usize,
                move |i, _, cx| {
                    let _ = this.update(cx, |s, cx| {
                        s.grad_edit(
                            move |p| match (i, p.grad) {
                                (1, None) => {
                                    p.grad = Some(Grad {
                                        angle: 90.0,
                                        stops: [(p.hsva, 0.0), (Hsva { a: 0.0, ..p.hsva }, 1.0)],
                                        sel: 0,
                                    })
                                }
                                (0, Some(g)) => {
                                    p.hsva = g.stops[g.sel].0;
                                    p.grad = None;
                                }
                                _ => {}
                            },
                            cx,
                        )
                    });
                },
            );
            let Some(g) = grad else {
                return mode.into_any_element();
            };
            let color = |i: usize| gpui::Hsla::from(g.stops[i].0.rgba());
            let stop_knob = |i: usize| {
                knob_at(g.stops[i].1, 0.5, color(i)).border_color(if i == g.sel {
                    th.color("accent")
                } else {
                    gpui::black().opacity(0.4)
                })
            };
            let bar = div()
                .id("grad-bar")
                .relative()
                .w_full()
                .h(bar_h)
                .cursor(CursorStyle::ResizeLeftRight)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, e: &MouseDownEvent, _, cx| {
                        let b = s.picker_bounds.stops.get();
                        if let Some(p) = &mut s.picker
                            && let Some(g) = &mut p.grad
                            && b.size.width > px(0.)
                        {
                            let fx = ((e.position.x - b.origin.x) / b.size.width).clamp(0.0, 1.0);
                            let i = if (g.stops[0].1 - fx).abs() <= (g.stops[1].1 - fx).abs() {
                                0
                            } else {
                                1
                            };
                            g.sel = i;
                            p.hsva = g.stops[i].0;
                            p.drag = Some(PickPart::Stop(i));
                        }
                        cx.notify();
                        cx.stop_propagation();
                    }),
                )
                .child(
                    div()
                        .size_full()
                        .rounded_full()
                        .bg(th.color("text-tertiary"))
                        .border(th.border_width("thin"))
                        .border_color(th.color("border-default"))
                        .child(div().size_full().rounded_full().bg(gpui::linear_gradient(
                            90.,
                            gpui::linear_color_stop(color(0), g.stops[0].1),
                            gpui::linear_color_stop(color(1), g.stops[1].1),
                        ))),
                )
                .child(
                    travel(false)
                        .child(track(|b| &b.stops))
                        .child(stop_knob(1 - g.sel))
                        .child(stop_knob(g.sel)),
                );
            let step = |id: &'static str, glyph: &'static str, f: fn(&mut Grad)| {
                let this = cx.entity().downgrade();
                ui::icon_button(th, &self.motion, id, glyph, false, move |_, _, cx| {
                    let _ = this.update(cx, |s, cx| {
                        s.grad_edit(
                            |p| {
                                if let Some(g) = &mut p.grad {
                                    f(g);
                                    p.hsva = g.stops[g.sel].0;
                                }
                            },
                            cx,
                        )
                    });
                })
            };
            let angle = div()
                .flex()
                .items_center()
                .gap(th.space("1"))
                .child(step("grad-ccw", "chevron-left", |g| {
                    g.angle = (g.angle - 45.0).rem_euclid(360.0)
                }))
                .child(value_box("Angle", format!("{}°", g.angle.round())))
                .child(step("grad-cw", "chevron-right", |g| {
                    g.angle = (g.angle + 45.0).rem_euclid(360.0)
                }))
                .child(step("grad-swap", "swap", |g| {
                    let [(a, pa), (b, pb)] = g.stops;
                    g.stops = [(b, 1.0 - pb), (a, 1.0 - pa)];
                    g.sel = 1 - g.sel;
                }));
            div()
                .flex()
                .flex_col()
                .gap(th.space("3"))
                .child(mode)
                .child(bar)
                .child(angle)
                .into_any_element()
        });
        Some(
            div()
                .id("picker")
                .flex()
                .flex_col()
                .gap(th.space("3"))
                .p(th.comp_px("menu", "padding"))
                .rounded(th.comp_px("menu", "radius"))
                .bg(th.comp_color("menu", "bg"))
                .border(th.border_width("thin"))
                .border_color(th.comp_color("menu", "border"))
                .children(fill_ui)
                .child(square)
                .child(hue)
                .child(alpha)
                .child(readout)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(th.space("2"))
                        .child(
                            div()
                                .t(th, "caption")
                                .text_color(th.color("text-tertiary"))
                                .child("In this file"),
                        )
                        .child(used),
                )
                .into_any_element(),
        )
    }

    /// The picker if it is open for `key`, else matching tokens while the field is typed in.
    fn color_tools(&self, key: &'static str, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.picker_view(key, cx)
            .or_else(|| self.token_list(key, cx))
    }

    /// While a colour field is being typed in: the document's colour tokens that match what is
    /// typed, each with its swatch. Picking one writes a `{token}` reference.
    fn token_list(&self, key: &'static str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let e = self.edit.as_ref().filter(|e| e.key == key)?;
        let typed = e
            .line
            .text
            .trim()
            .trim_start_matches('{')
            .trim_end_matches('}');
        let typed = if e.line.all { "" } else { typed };
        let tokens = &self.doc().tokens;
        let modes = omarki_core::ActiveModes::new();
        let hits: Vec<(String, gpui::Hsla)> = tokens
            .paths()
            .into_iter()
            .filter(|p| {
                tokens
                    .get(p)
                    .is_some_and(|(_, d)| d.ty == omarki_core::TokenType::Color)
            })
            .filter(|p| p.contains(typed))
            .filter_map(|p| {
                let c = tokens.resolve_color(&p, &modes)?;
                Some((p, canvas::hsla(c)))
            })
            .take(8)
            .collect();
        if hits.is_empty() {
            return None;
        }
        let th = &self.th;
        Some(
            div()
                .flex()
                .flex_col()
                .p(th.comp_px("menu", "padding"))
                .rounded(th.comp_px("menu", "radius"))
                .bg(th.comp_color("menu", "bg"))
                .border(th.border_width("thin"))
                .border_color(th.comp_color("menu", "border"))
                .children(hits.into_iter().enumerate().map(|(i, (path, c))| {
                    let rid: SharedString = format!("tok-{key}-{i}").into();
                    let hot = self.motion.is_hot(&rid);
                    let value = format!("{{{path}}}");
                    let el = div()
                        .id(gpui::ElementId::Name(rid.clone()))
                        .flex()
                        .items_center()
                        .gap(th.space("2"))
                        .h(th.size("control-sm"))
                        .px(th.space("2"))
                        .rounded(th.comp_px("menu", "item-radius"))
                        .cursor_pointer()
                        .t(th, "body-sm")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _: &MouseDownEvent, w, cx| {
                                s.close_nudge(cx);
                                s.set_styles(&format!("Use {value}"), &[(key, &value)], cx);
                                s.edit_end(w, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(ui::color_swatch(th, c, th.size("icon-sm")))
                        .child(div().truncate().child(path));
                    let (bg, fg) = if hot {
                        (
                            th.comp_color("menu", "item-bg-hover"),
                            th.color("text-primary"),
                        )
                    } else {
                        (gpui::transparent_black(), th.color("text-secondary"))
                    };
                    self.motion
                        .style(self.motion.hoverable(el, rid.clone()), rid, bg, Some(fg))
                }))
                .into_any_element(),
        )
    }

    /// Left, centre, right or justified, as one segmented control.
    fn text_align(&self, n: &Node, cx: &mut Context<Self>) -> AnyElement {
        const AT: [&str; 4] = ["left", "center", "right", "justify"];
        let selected = match style_of(n, "text-align").as_str() {
            "center" => 1,
            "right" | "end" => 2,
            "justify" => 3,
            _ => 0,
        };
        let this = cx.entity().downgrade();
        ui::tabs(
            &self.th,
            &self.motion,
            "text-align",
            &["Left", "Center", "Right", "Justify"],
            selected,
            move |i, _, cx| {
                let _ = this.update(cx, |s, cx| {
                    s.set_styles("Align text", &[("text-align", AT[i])], cx);
                });
            },
        )
        .into_any_element()
    }

    /// Italic, underline, strikethrough and capitals as toggles. Rune has no type glyphs, so each
    /// is its letter set the way it sets text: an italic I, an underlined U, a struck S.
    fn text_style(
        &self,
        n: &Node,
        run: Option<&omarki_layout::paint::PaintRun>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = &self.th;
        let italic = run.is_some_and(|r| r.italic);
        let under = run.is_some_and(|r| r.underline);
        let strike = run.is_some_and(|r| r.strike);
        let caps = style_of(n, "text-transform") == "uppercase";
        type Set = (&'static str, &'static str);
        let items: [(&str, bool, Set, Set); 4] = [
            (
                "I",
                italic,
                ("font-style", "italic"),
                ("font-style", "normal"),
            ),
            (
                "U",
                under,
                ("text-decoration", "underline"),
                ("text-decoration", "none"),
            ),
            (
                "S",
                strike,
                ("text-decoration", "line-through"),
                ("text-decoration", "none"),
            ),
            (
                "Aa",
                caps,
                ("text-transform", "uppercase"),
                ("text-transform", "none"),
            ),
        ];
        let pad = match th.comp("tabs", "padding") {
            crate::ds::tokens::Tok::Px(v) => px(v),
            _ => px(3.0),
        };
        div()
            .flex()
            .w_full()
            .p(pad)
            .gap(th.comp_px("tabs", "gap"))
            .rounded(th.comp_px("tabs", "radius"))
            .bg(th.comp_color("tabs", "bg"))
            .children(
                items
                    .into_iter()
                    .enumerate()
                    .map(|(i, (glyph, on, set, unset))| {
                        let key: SharedString = format!("text-style-{i}").into();
                        let hot = self.motion.is_hot(&key);
                        let (k, v) = if on { unset } else { set };
                        let el = div()
                            .id(gpui::ElementId::Name(key.clone()))
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .h(th.comp_px("tabs", "height") - pad * 2.0)
                            .rounded(th.comp_px("tabs", "tab-radius"))
                            .border(th.border_width("thin"))
                            .border_color(if on {
                                th.comp_color("tabs", "indicator-border")
                            } else {
                                gpui::transparent_black()
                            })
                            .t(th, "label")
                            .cursor_pointer()
                            .when(i == 0, |d| d.italic())
                            .when(i == 1, |d| d.underline())
                            .when(i == 2, |d| d.line_through())
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.set_styles("Style text", &[(k, v)], cx);
                            }))
                            .child(glyph);
                        let (bg, fg) = if on {
                            (
                                th.comp_color("tabs", "indicator-bg"),
                                th.comp_color("tabs", "fg-selected"),
                            )
                        } else if hot {
                            (gpui::transparent_black(), th.comp_color("tabs", "fg-hover"))
                        } else {
                            (gpui::transparent_black(), th.comp_color("tabs", "fg"))
                        };
                        self.motion
                            .style(self.motion.hoverable(el, key.clone()), key, bg, Some(fg))
                    }),
            )
            .into_any_element()
    }

    /// Block, row or column: how a frame lays out its children, as one segmented control.
    fn flow(&self, n: &Node, cx: &mut Context<Self>) -> AnyElement {
        let get = |k: &str| {
            StyleKey::from_css_name(k)
                .and_then(|k| n.style.get_css(k, &Braces))
                .unwrap_or_default()
        };
        let selected = match (get("display").as_str(), get("flex-direction").as_str()) {
            ("flex", d) if d.starts_with("column") => 2,
            ("flex", _) => 1,
            _ => 0,
        };
        let this = cx.entity().downgrade();
        ui::tabs(
            &self.th,
            &self.motion,
            "flow",
            &["Block", "Row", "Column"],
            selected,
            move |i, _, cx| {
                let _ = this.update(cx, |s, cx| {
                    let props: &[(&str, &str)] = match i {
                        0 => &[("display", "block")],
                        1 => &[("display", "flex"), ("flex-direction", "row")],
                        _ => &[("display", "flex"), ("flex-direction", "column")],
                    };
                    s.set_styles("Change layout", props, cx);
                });
            },
        )
        .into_any_element()
    }

    fn inspector(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let th = &self.th;
        let mut body: Vec<AnyElement> = Vec::new();
        let node = self.selected.and_then(|id| self.doc().node(id)).cloned();
        let css = |n: &Node, k: &str| props::get(&n.style, k).unwrap_or_default();
        match node {
            None => {
                body.push(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(th.space("3"))
                        .px(th.space("6"))
                        .py(th.space("16"))
                        .child(crate::ds::icons::glass("sliders", th.size("icon-2xl") * 2.))
                        .child(div().t(th, "label").text_color(th.color("text-primary")).child("Nothing selected"))
                        .child(
                            div()
                                .t(th, "body-sm")
                                .text_color(th.color("text-tertiary"))
                                .text_center()
                                .child("Click a layer on the canvas or in the list to edit its styles."),
                        )
                        .into_any_element(),
                );
            }
            Some(n) => {
                let bx = self
                    .layout
                    .as_ref()
                    .and_then(|l| l.by_source(n.id))
                    .cloned();
                let run = bx
                    .as_ref()
                    .and_then(|b| b.paint.as_ref())
                    .and_then(|p| p.text.as_ref())
                    .and_then(|t| t.runs.first().cloned());
                let flex = css(&n, "display").contains("flex");
                let computed = |k: &str| -> String {
                    match (k, &bx, &run) {
                        ("width", Some(b), _) => format!("{}", b.w.round()),
                        ("height", Some(b), _) => format!("{}", b.h.round()),
                        ("flex-direction", _, _) if flex => "row".into(),
                        ("gap" | "padding-inline" | "padding-block" | "border-radius", _, _) => {
                            "0".into()
                        }
                        ("opacity", _, _) => "1".into(),
                        ("font-size", _, Some(r)) => format!("{}", r.font_size),
                        ("font-weight", _, Some(r)) => format!("{}", r.weight),
                        ("line-height", _, _) => "normal".into(),
                        ("letter-spacing", _, _) => "0".into(),
                        ("font-family", _, Some(r)) => {
                            r.family.clone().unwrap_or_else(|| "Default".into())
                        }
                        ("color", _, Some(r)) => {
                            format!("#{:02x}{:02x}{:02x}", r.color.r, r.color.g, r.color.b)
                        }
                        _ => "–".into(),
                    }
                };
                body.push(
                    div()
                        .flex()
                        .items_center()
                        .gap(th.space("2-5"))
                        .px(th.space("4"))
                        .py(th.space("3"))
                        .child(icon(
                            kind_icon(&n),
                            th.size("icon-md"),
                            th.color("accent"),
                            th.tone_mix(),
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .t(th, "label")
                                        .text_color(th.color("text-primary"))
                                        .truncate()
                                        .child(n.name.clone()),
                                )
                                .child(
                                    div()
                                        .t(th, "caption")
                                        .text_color(th.color("text-tertiary"))
                                        .child({
                                            // The size is in W and H right below.
                                            let base = kind_label(&n).to_string();
                                            match self.also.len() {
                                                0 => base,
                                                k => format!("{base} · {} selected", k + 1),
                                            }
                                        }),
                                ),
                        )
                        .into_any_element(),
                );
                body.push(ui::divider(th).into_any_element());
                let size = ui::pair(
                    th,
                    self.size_field(&n, true, computed("width"), cx),
                    self.size_field(&n, false, computed("height"), cx),
                );
                let mut layout = vec![size];
                if !matches!(n.kind, NodeKind::Text { .. }) {
                    layout.push(self.flow(&n, cx));
                    let pads = [
                        self.field(
                            "Pad X",
                            "padding-inline",
                            1.0,
                            css(&n, "padding-inline"),
                            computed("padding-inline"),
                            cx,
                        ),
                        self.field(
                            "Pad Y",
                            "padding-block",
                            1.0,
                            css(&n, "padding-block"),
                            computed("padding-block"),
                            cx,
                        ),
                    ];
                    if flex {
                        // Where the children sit, beside the space between and around them.
                        let gap =
                            self.field("Gap", "gap", 1.0, css(&n, "gap"), computed("gap"), cx);
                        layout.push(
                            div()
                                .flex()
                                .gap(th.space("2"))
                                .child(self.align_grid(&n, cx))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(th.space("2"))
                                        .child(gap)
                                        .children(pads),
                                )
                                .into_any_element(),
                        );
                    } else {
                        let [x, y] = pads;
                        layout.push(ui::pair(th, x, y));
                    }
                }
                body.push(ui::section(th, "Layout", layout).into_any_element());
                body.push(ui::divider(th).into_any_element());
                let fill = css(&n, "background");
                let swatch = bx
                    .as_ref()
                    .and_then(|b| b.paint.as_ref())
                    .and_then(|p| p.fills.first().cloned());
                body.push(
                    ui::section(
                        th,
                        "Appearance",
                        [
                            ui::pair(
                                th,
                                self.field(
                                    "Radius",
                                    "border-radius",
                                    1.0,
                                    css(&n, "border-radius"),
                                    computed("border-radius"),
                                    cx,
                                ),
                                self.field(
                                    "Opacity",
                                    "opacity",
                                    0.01,
                                    css(&n, "opacity"),
                                    computed("opacity"),
                                    cx,
                                ),
                            ),
                            self.field_with(
                                "Fill",
                                "background",
                                0.0,
                                fill,
                                "None".into(),
                                Some(swatch.map_or(gpui::transparent_black(), |f| match f {
                                    omarki_layout::paint::Fill::Solid(c) => canvas::hsla(c),
                                    omarki_layout::paint::Fill::Linear { from, .. } => {
                                        canvas::hsla(from)
                                    }
                                })),
                                None,
                                cx,
                            ),
                        ]
                        .into_iter()
                        .chain(self.color_tools("background", cx))
                        // Typed, like every field: "1px solid {color.line}". Sides set in CSS
                        // (border-top and so on) still paint; this edits the all-sides stroke.
                        .chain([self.field(
                            "Stroke",
                            "border",
                            0.0,
                            css(&n, "border"),
                            "None".into(),
                            cx,
                        )])
                        .collect(),
                    )
                    .into_any_element(),
                );
                if matches!(n.kind, NodeKind::Text { .. }) {
                    body.push(ui::divider(th).into_any_element());
                    body.push(
                        ui::section(
                            th,
                            "Text",
                            vec![
                                self.field(
                                    "Family",
                                    "font-family",
                                    0.0,
                                    css(&n, "font-family"),
                                    computed("font-family"),
                                    cx,
                                ),
                                ui::pair(
                                    th,
                                    self.field(
                                        "Size",
                                        "font-size",
                                        1.0,
                                        css(&n, "font-size"),
                                        computed("font-size"),
                                        cx,
                                    ),
                                    self.field(
                                        "Weight",
                                        "font-weight",
                                        100.0,
                                        css(&n, "font-weight"),
                                        computed("font-weight"),
                                        cx,
                                    ),
                                ),
                                ui::pair(
                                    th,
                                    self.field(
                                        "Line",
                                        "line-height",
                                        0.05,
                                        css(&n, "line-height"),
                                        computed("line-height"),
                                        cx,
                                    ),
                                    self.field(
                                        "Letter",
                                        "letter-spacing",
                                        0.1,
                                        css(&n, "letter-spacing"),
                                        computed("letter-spacing"),
                                        cx,
                                    ),
                                ),
                                self.field_with(
                                    "Colour",
                                    "color",
                                    0.0,
                                    css(&n, "color"),
                                    computed("color"),
                                    run.as_ref().map(|r| canvas::hsla(r.color)),
                                    None,
                                    cx,
                                ),
                                self.text_align(&n, cx),
                                self.text_style(&n, run.as_ref(), cx),
                            ]
                            .into_iter()
                            .chain(self.color_tools("color", cx))
                            .collect(),
                        )
                        .into_any_element(),
                    );
                }
            }
        }
        div()
            .id("inspector")
            .flex()
            .flex_col()
            .flex_none()
            .w(th.layout("inspector-width"))
            .h_full()
            .overflow_y_scroll()
            .bg(th.color("bg-app"))
            .border_l(th.border_width("thin"))
            .border_color(th.color("border-subtle"))
            .children(body)
    }

    /// How long layout took, the last thing that finished, and the theme.
    fn status(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let th = &self.th;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(th.space("4"))
            .h(th.size("control-sm"))
            .pl(th.space("3"))
            .pr(th.space("1"))
            .bg(th.color("bg-app"))
            .border_t(th.border_width("thin"))
            .border_color(th.color("border-subtle"))
            .t(th, "caption")
            .text_color(th.color("text-tertiary"))
            .child(
                div()
                    .font_features(th.features("numeric"))
                    .child(format!("Layout {:.1} ms", self.layout_ms)),
            )
            .child(div().flex_1())
            .when_some(self.notice.clone(), |d, n| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(th.space("1-5"))
                        .text_color(th.color("text-secondary"))
                        .child(icon(
                            "check",
                            th.size("icon-xs"),
                            th.color("success"),
                            th.tone_mix(),
                        ))
                        .child(n),
                )
            })
            .child(ui::icon_button(
                th,
                &self.motion,
                "theme",
                if th.mode == Mode::Dark { "moon" } else { "sun" },
                false,
                cx.listener(|s, _, w, cx| s.toggle_theme(&ToggleTheme, w, cx)),
            ))
    }
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.alt = window.modifiers().alt;
        if !self.fitted && self.layout.is_some() && self.canvas_bounds.get().size.width > px(0.) {
            self.fit();
        }
        let th = &self.th;
        let layout = self.layout.clone();
        let view = self.view();
        let (sel, hov, chrome) = (self.selected, self.hovered, self.chrome);
        let overlay = canvas::Overlay {
            selected: sel,
            also: self.also.as_slice().into(),
            marquee: self.marquee,
            guides: self.snap_guides(),
            gaps: self.measured_gaps(),
            hovered: hov,
            drop: self
                .drag
                .as_ref()
                .filter(|d| d.active)
                .and_then(|d| d.target)
                .map(|(p, _, bar)| (p, bar)),
            caret: self
                .text_edit
                .as_ref()
                .map(|t| (t.node, t.line.split().0.len(), t.line.all)),
        };
        let bounds_cell = self.canvas_bounds.clone();
        let entity = cx.entity().downgrade();
        let corner = self
            .resize
            .as_ref()
            .map(|r| (r.sx, r.sy))
            .or(self.over_handle);
        let cursor = match self.tool {
            _ if corner.is_some_and(|(sx, sy)| sx == sy) => CursorStyle::ResizeUpLeftDownRight,
            _ if corner.is_some() => CursorStyle::ResizeUpRightDownLeft,
            Tool::Hand => CursorStyle::OpenHand,
            Tool::Frame | Tool::Text => CursorStyle::Crosshair,
            Tool::Select => CursorStyle::Arrow,
        };
        let canvas_area = div()
            .id("canvas")
            .flex_1()
            .h_full()
            .relative()
            .bg(th.color("bg-canvas"))
            .overflow_hidden()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::canvas_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::canvas_down))
            .on_mouse_move(cx.listener(Self::canvas_move))
            .on_scroll(cx.listener(Self::wheel))
            .when(self.text_edit.is_some(), |d| {
                d.track_focus(&self.edit_focus)
                    .on_key_down(cx.listener(Self::text_key))
                    .cursor(CursorStyle::IBeam)
            })
            .child(
                canvas(
                    move |b, _, cx| {
                        if bounds_cell.get() != b {
                            bounds_cell.set(b);
                            let _ = entity.update(cx, |_, cx| cx.notify());
                        }
                    },
                    move |b, _, window, cx| {
                        if let Some(l) = &layout {
                            canvas::paint(l, view, b, overlay.clone(), chrome, window, cx);
                        }
                    },
                )
                .size_full(),
            );
        div()
            .when(
                self.edit.is_none() && self.rename.is_none() && self.text_edit.is_none(),
                |d| d.key_context("Studio"),
            )
            .on_modifiers_changed(cx.listener(|s, e: &gpui::ModifiersChangedEvent, _, cx| {
                if s.alt != e.modifiers.alt {
                    s.alt = e.modifiers.alt;
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|s, _: &SelectPrev, _, cx| s.select_step(-1, cx)))
            .on_action(cx.listener(|s, _: &SelectNext, _, cx| s.select_step(1, cx)))
            .on_action(cx.listener(|s, _: &Collapse, _, cx| s.fold(false, cx)))
            .on_action(cx.listener(|s, _: &Expand, _, cx| s.fold(true, cx)))
            .on_action(cx.listener(|s, _: &Rename, w, cx| {
                if let Some(id) = s.selected {
                    s.rename_start(id, w, cx);
                }
            }))
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::duplicate))
            .on_action(cx.listener(Self::save_to_library))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::select_parent))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::zoom_fit))
            .on_action(cx.listener(Self::zoom_reset))
            .on_action(cx.listener(Self::toggle_theme))
            .on_action(cx.listener(|s, _: &ToolSelect, _, cx| s.set_tool(Tool::Select, cx)))
            .on_action(cx.listener(|s, _: &ToolFrame, _, cx| s.set_tool(Tool::Frame, cx)))
            .on_action(cx.listener(|s, _: &ToolText, _, cx| s.set_tool(Tool::Text, cx)))
            .on_action(cx.listener(|s, _: &ToolHand, _, cx| s.set_tool(Tool::Hand, cx)))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                s.scrub_move(e.position.x, cx);
                s.picker_move(e, cx);
                s.resize_move(e, cx);
                s.drag_move(e, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _: &MouseUpEvent, _, cx| {
                    s.scrub_end(cx);
                    s.picker_end(cx);
                    s.resize_end(cx);
                    s.drag_end(cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|s, _: &MouseUpEvent, _, _| s.drag_pan = None),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _: &MouseUpEvent, _, _| s.drag_pan = None),
            )
            .size_full()
            .flex()
            .flex_col()
            .bg(th.color("bg-app"))
            .text_color(th.color("text-primary"))
            .font_family(crate::ds::fonts::SANS)
            // While a value slides, the slide cursor holds wherever the pointer goes.
            .when(
                self.scrub.is_some()
                    || self
                        .picker
                        .as_ref()
                        .is_some_and(|p| matches!(p.drag, Some(PickPart::Hue | PickPart::Alpha))),
                |d| {
                    d.child(
                        canvas(
                            |_, _, _| {},
                            |_, _, w, _| w.set_window_cursor_style(CursorStyle::ResizeLeftRight),
                        )
                        .absolute()
                        .size_0(),
                    )
                },
            )
            .child(self.toolbar(cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.layers(cx))
                    .child(canvas_area)
                    .child(self.inspector(cx)),
            )
            .child(self.status(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::nudge_css;

    #[test]
    fn nudging_keeps_units_and_floors_at_zero() {
        assert_eq!(nudge_css("88px 48px 72px", 2.0), "90px 50px 74px");
        assert_eq!(nudge_css("12px", -20.0), "0px");
        assert_eq!(nudge_css("0.92", 0.03), "0.95");
    }

    #[test]
    fn an_edited_gradient_lays_out_with_its_stops_where_the_bar_put_them() {
        use crate::ds::color::Hsva;
        use omarki_layout::paint::Fill;
        let red = Hsva {
            h: 0.0,
            s: 1.0,
            v: 1.0,
            a: 1.0,
        };
        let blue = Hsva {
            h: 240.0,
            s: 1.0,
            v: 1.0,
            a: 1.0,
        };
        let g = super::Grad {
            angle: 135.0,
            stops: [(red, 0.2), (blue, 0.75)],
            sel: 1,
        };
        use omarki_core::{Doc, Node, NodeKind, Style, build, css::Braces};
        let mut doc = Doc::new("grad");
        let page = Node::new(NodeKind::Page, "Home");
        let (page_id, mut card) = (page.id, Node::frame("card"));
        let mut style = Style::default();
        style.apply_css("height", "40px", &Braces).unwrap();
        style
            .apply_css("background", &g.css(), &Braces)
            .expect("the editor writes valid CSS");
        card.style = style;
        let hero = card.id;
        for (parent, node) in [(None, page), (Some(page_id), card)] {
            let op = build::insert(&doc, parent, None, vec![node]);
            doc.apply(&op).unwrap();
        }
        let page = page_id;
        let l = omarki_layout::layout_for_paint(
            &doc,
            page,
            1280.0,
            None,
            &[],
            &omarki_layout::ApproxText::default(),
        )
        .unwrap();
        let fills = &l.by_source(hero).unwrap().paint.as_ref().unwrap().fills;
        let Some(Fill::Linear { angle, at, .. }) = fills.first() else {
            panic!("{fills:?}");
        };
        assert_eq!((*angle, *at), (135.0, [0.2, 0.75]));
    }

    #[test]
    fn copied_layers_paste_back_as_siblings_with_fresh_ids() {
        let (doc, page, _) = crate::sample();
        let pick = |name: &str| doc.nodes().find(|n| n.name == name).unwrap().id;
        let (cta, ghost) = (pick("cta"), pick("ghost"));
        let opts = omarki_html::ExportOptions {
            keep_ids: true,
            ..Default::default()
        };
        let clip = [cta, ghost]
            .map(|id| omarki_html::to_html(&doc, id, &opts).unwrap().html)
            .join(super::CLIP_SEPARATOR);
        let (_, groups) = super::clipboard_groups(&doc, &clip);
        assert_eq!(groups.len(), 2, "one group per copied layer");
        let root = &groups[0][0];
        assert_eq!(root.name, "cta");
        assert_ne!(root.id, cta, "ids already in the doc are never reused");
        let mut doc = doc;
        let op = omarki_core::build::insert(&doc, Some(page), None, groups[0].clone());
        doc.apply(&op).expect("pasted layer applies");
        let back = doc.node(root.id).unwrap();
        let old = doc.node(cta).unwrap();
        assert_eq!(back.style, old.style, "styles survive the trip");
    }

    #[test]
    fn sizing_reads_css_the_way_the_browser_lays_it_out() {
        use super::{Sizing, sizing, sizings};
        use omarki_core::{Braces, Op, Style, StylePatch};
        let (mut doc, _, _) = crate::sample();
        let pick = |doc: &omarki_core::Doc, name: &str| {
            doc.nodes().find(|n| n.name == name).unwrap().clone()
        };
        let set = |doc: &mut omarki_core::Doc, name: &str, k: &str, v: &str| {
            let id = pick(doc, name).id;
            let mut st = Style::default();
            st.apply_css(k, v, &Braces).unwrap();
            doc.apply(&Op::SetStyle {
                id,
                mode: None,
                patch: StylePatch::set(st),
            })
            .unwrap();
        };
        // The buttons in a row that doesn't stretch them: as wide as their text, as tall as
        // the row.
        let cta = pick(&doc, "cta");
        assert_eq!(sizing(&doc, &cta, true), Sizing::Hug);
        assert_eq!(sizing(&doc, &cta, false), Sizing::Fill);
        assert_eq!(sizings(&doc, &cta, true).len(), 3);
        // Growing in the row's direction is filling it; a typed size is fixed.
        set(&mut doc, "cta", "flex-grow", "1");
        assert_eq!(sizing(&doc, &pick(&doc, "cta"), true), Sizing::Fill);
        set(&mut doc, "cta", "width", "120px");
        assert_eq!(sizing(&doc, &pick(&doc, "cta"), true), Sizing::Fixed);
        // Opting out of the row's stretch hugs across it.
        set(&mut doc, "cta", "align-self", "center");
        assert_eq!(sizing(&doc, &pick(&doc, "cta"), false), Sizing::Hug);
    }

    #[test]
    fn plain_text_pastes_as_a_text_layer() {
        let (doc, _, _) = crate::sample();
        let (_, g) = super::clipboard_groups(&doc, "  hello there ");
        assert!(
            matches!(&g[0][0].kind, omarki_core::NodeKind::Text { runs } if runs[0].text == "hello there")
        );
        assert!(super::clipboard_groups(&doc, "   ").1.is_empty());
    }
}
