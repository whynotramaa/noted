use std::collections::{BTreeMap, BTreeSet};

use omarki_core::css::{CssValue, CssVars, Dim, Display};
use omarki_core::tokens::{Collection, TokenType};
use omarki_core::{
    Braces, Color, Doc, Node, NodeId, NodeKind, Op, RNode, Resolver, Role, Style, TextRun, Tokens,
    frac,
};
use scraper::{ElementRef, Html, Selector};
use serde::Serialize;

use crate::cssparse::{self, Rule};

#[derive(Clone, Debug, Default, Serialize)]
pub struct ImportResult {
    /// Pre-order subtree; the first node is the root and has no parent yet.
    pub nodes: Vec<Node>,
    pub warnings: Vec<String>,
    /// Tokens discovered in `:root` and `[data-x="y"]` variable blocks.
    pub tokens: Tokens,
    pub breakpoints: BTreeMap<String, f32>,
}

impl ImportResult {
    /// The op that inserts this subtree under `parent` at `index`.
    /// What has to land before the nodes: token collections and breakpoints the doc lacks.
    pub fn setup_ops(&self, doc: &Doc) -> Vec<Op> {
        let mut ops: Vec<Op> = self
            .tokens
            .collections
            .iter()
            .filter(|(n, _)| !doc.tokens.collections.contains_key(*n))
            .map(|(n, c)| Op::SetCollection {
                name: n.clone(),
                collection: Some(c.clone()),
            })
            .collect();
        ops.extend(
            self.breakpoints
                .iter()
                .filter(|(n, _)| !doc.breakpoints.contains_key(*n))
                .map(|(n, w)| Op::SetBreakpoint {
                    name: n.clone(),
                    max_width: Some(*w),
                }),
        );
        ops
    }

    pub fn into_op(mut self, doc: &Doc, parent: Option<NodeId>, index: Option<usize>) -> Op {
        if let Some(root) = self.nodes.first_mut()
            && parent.is_none()
        {
            root.kind = NodeKind::Page;
        }
        omarki_core::build::insert(doc, parent, index, self.nodes)
    }
}

const SKIP: &[&str] = &[
    "script", "style", "head", "meta", "link", "noscript", "template", "title",
];
const INLINE: &[&str] = &[
    "span", "b", "strong", "em", "i", "u", "s", "small", "code", "mark", "br", "sub", "sup",
];

#[derive(Default)]
struct Compound {
    tag: Option<String>,
    class: Option<String>,
    id: Option<String>,
}

impl Compound {
    fn parse(s: &str) -> Option<(Compound, u32)> {
        if s.is_empty() || s.contains(['[', '*', ':', '+', '~']) {
            return None;
        }
        let mut c = Compound::default();
        let mut spec = 0;
        let first_special = s.find(['.', '#']).unwrap_or(s.len());
        if first_special > 0 {
            let tag = &s[..first_special];
            if !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return None;
            }
            c.tag = Some(tag.to_ascii_lowercase());
            spec += 1;
        }
        let mut rest = &s[first_special..];
        while !rest.is_empty() {
            let kind = rest.as_bytes()[0];
            let body = &rest[1..];
            let end = body.find(['.', '#']).unwrap_or(body.len());
            let name = body[..end].to_string();
            match kind {
                b'.' if c.class.is_none() && !name.is_empty() => {
                    c.class = Some(name);
                    spec += 10;
                }
                b'#' if !name.is_empty() => {
                    c.id = Some(name);
                    spec += 100;
                }
                _ => return None,
            }
            rest = &body[end..];
        }
        Some((c, spec))
    }

    fn matches(&self, el: &ElementRef) -> bool {
        let v = el.value();
        self.tag.as_deref().is_none_or(|t| t == v.name())
            && self
                .class
                .as_deref()
                .is_none_or(|c| v.classes().any(|k| k == c))
            && self.id.as_deref().is_none_or(|i| Some(i) == v.id())
    }
}

/// A compound selector plus the ancestors it requires, nearest first. `true` marks `>`.
struct Sel {
    subject: Compound,
    ancestors: Vec<(Compound, bool)>,
    mode: Option<String>,
    specificity: u32,
}

fn parse_selector(raw: &str) -> Option<Sel> {
    let mut s = raw.trim();
    let mut mode = None;
    if let Some(rest) = s.strip_prefix("[data-") {
        let close = rest.find(']')?;
        let (k, v) = rest[..close].split_once('=')?;
        mode = Some(format!("{}:{}", k, v.trim_matches(['"', '\''])));
        s = rest[close + 1..].trim();
    }
    let spaced = s.replace('>', " > ");
    let mut parts: Vec<&str> = spaced.split_whitespace().collect();
    let last = parts.pop()?;
    let (last, pseudo) = match last.find(':') {
        Some(i) => (&last[..i], Some(&last[i + 1..])),
        None => (last, None),
    };
    if let Some(p) = pseudo {
        let state = match p {
            "hover" => "hover",
            "active" => "pressed",
            "focus" | "focus-visible" => "focus",
            "disabled" => "disabled",
            _ => return None,
        };
        mode = Some(format!("state:{state}"));
    }
    let (subject, mut specificity) = Compound::parse(last)?;
    let mut ancestors = Vec::new();
    let mut child = false;
    for p in parts.into_iter().rev() {
        if p == ">" {
            if child {
                return None;
            }
            child = true;
            continue;
        }
        let (c, spec) = Compound::parse(p)?;
        specificity += spec;
        ancestors.push((c, child));
        child = false;
    }
    if child {
        return None;
    }
    Some(Sel {
        subject,
        ancestors,
        mode,
        specificity,
    })
}

impl Sel {
    fn matches(&self, el: &ElementRef) -> bool {
        if !self.subject.matches(el) {
            return false;
        }
        let mut cur = *el;
        for (want, direct) in &self.ancestors {
            loop {
                let Some(up) = cur.parent().and_then(ElementRef::wrap) else {
                    return false;
                };
                cur = up;
                if want.matches(&cur) {
                    break;
                }
                if *direct {
                    return false;
                }
            }
        }
        true
    }
}

type Decls = Vec<(String, String)>;
type CssRule = (Sel, Option<f32>, Decls, usize);

struct Importer<'a> {
    names: CssVars,
    rules: Vec<CssRule>,
    warnings: BTreeSet<String>,
    breakpoint_names: BTreeMap<u32, String>,
    used_ids: BTreeSet<NodeId>,
    doc: &'a Doc,
    out: Vec<Node>,
}

fn guess_type(v: &str) -> TokenType {
    if Color::parse(v).is_ok() {
        TokenType::Color
    } else if v.parse::<f32>().is_ok() {
        TokenType::Number
    } else if Dim::parse_css(v, &Braces).is_ok() {
        TokenType::Dimension
    } else {
        TokenType::FontFamily
    }
}

fn var_to_path(var: &str) -> Option<String> {
    let name = var.strip_prefix("--")?;
    let (c, rest) = name.split_once('-')?;
    Some(format!("{c}.{}", rest.replace('-', ".")))
}

impl Importer<'_> {
    fn breakpoint(&mut self, w: f32) -> String {
        if let Some((n, _)) = self
            .doc
            .breakpoints
            .iter()
            .find(|(_, v)| (**v - w).abs() < 0.5)
        {
            return n.clone();
        }
        self.breakpoint_names
            .entry(w as u32)
            .or_insert_with(|| format!("w{}", w as u32))
            .clone()
    }

    fn apply_decls(&mut self, style: &mut Style, decls: &[(String, String)], ctx: &str) {
        for (k, v) in decls {
            if k.starts_with("--") {
                continue;
            }
            if let Err(e) = style.apply_css(k, v, &self.names) {
                self.warnings.insert(format!("{ctx}: {e}"));
            }
        }
    }

    fn style_for(&mut self, el: &ElementRef) -> (Style, BTreeMap<String, Style>) {
        let tag = el.value().name();
        let mut hits: Vec<(u32, usize, Option<String>, Decls)> = Vec::new();
        let mut bp_hits = Vec::new();
        for (sel, media, decls, idx) in &self.rules {
            if sel.matches(el) {
                let mode = match (media, &sel.mode) {
                    (Some(w), _) => {
                        bp_hits.push(*w);
                        Some(format!("@{w}"))
                    }
                    (None, m) => m.clone(),
                };
                hits.push((sel.specificity, *idx, mode, decls.clone()));
            }
        }
        hits.sort_by_key(|(s, i, _, _)| (*s, *i));
        let mut base = Style::default();
        let mut modes: BTreeMap<String, Style> = BTreeMap::new();
        for (_, _, mode, decls) in hits {
            match mode {
                None => self.apply_decls(&mut base, &decls, tag),
                Some(m) => {
                    let key = match m.strip_prefix('@') {
                        Some(w) => {
                            format!("breakpoint:{}", self.breakpoint(w.parse().unwrap_or(0.0)))
                        }
                        None => m,
                    };
                    let mut s = modes.remove(&key).unwrap_or_default();
                    self.apply_decls(&mut s, &decls, tag);
                    modes.insert(key, s);
                }
            }
        }
        if let Some(inline) = el.value().attr("style") {
            let decls = cssparse::parse_decls(inline);
            self.apply_decls(&mut base, &decls, tag);
        }
        (base, modes)
    }

    fn id_for(&mut self, el: &ElementRef) -> NodeId {
        let wanted = el
            .value()
            .attr("data-omarki-id")
            .and_then(|s| s.parse::<NodeId>().ok());
        let id = match wanted {
            Some(id) if !self.used_ids.contains(&id) => id,
            _ => NodeId::new(),
        };
        self.used_ids.insert(id);
        id
    }

    fn name_for(el: &ElementRef) -> String {
        el.value()
            .attr("data-omarki-name")
            .map(str::to_string)
            .or_else(|| el.value().classes().next().map(str::to_string))
            .or_else(|| el.value().id().map(str::to_string))
            .unwrap_or_else(|| el.value().name().to_string())
    }

    fn is_text_only(el: &ElementRef) -> bool {
        el.children().all(|c| match c.value() {
            scraper::Node::Text(_) | scraper::Node::Comment(_) => true,
            scraper::Node::Element(e) => {
                INLINE.contains(&e.name())
                    && ElementRef::wrap(c).is_some_and(|e| Self::is_text_only(&e))
            }
            _ => true,
        })
    }

    fn runs(&mut self, el: &ElementRef) -> Vec<TextRun> {
        let mut runs: Vec<TextRun> = Vec::new();
        for c in el.children() {
            match c.value() {
                scraper::Node::Text(t) => push_text(&mut runs, &collapse(t), Style::default()),
                scraper::Node::Element(e) if e.name() == "br" => {
                    push_text(&mut runs, "\n", Style::default())
                }
                scraper::Node::Element(e) => {
                    if let Some(child) = ElementRef::wrap(c) {
                        let (mut style, _) = self.style_for(&child);
                        let mut ua = ua_inline(e.name());
                        ua.merge(&style);
                        style = ua;
                        for r in self.runs(&child) {
                            let mut s = style.clone();
                            s.merge(&r.style);
                            push_text(&mut runs, &r.text, s);
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(first) = runs.first_mut() {
            first.text = first.text.trim_start().to_string();
        }
        if let Some(last) = runs.last_mut() {
            last.text = last.text.trim_end().to_string();
        }
        runs.retain(|r| !r.text.is_empty());
        runs
    }

    fn element(&mut self, el: &ElementRef, parent: Option<NodeId>, order: String) {
        let tag = el.value().name().to_string();
        let (mut style, modes) = self.style_for(el);
        // Our own exports already carry every style explicitly; only foreign HTML leans on the browser.
        if el.value().attr("data-omarki-id").is_none() {
            ua_block(&tag, &mut style);
        }
        let id = self.id_for(el);
        let name = Self::name_for(el);
        let mut role = Role::from_tag(&tag);
        let mut props = BTreeMap::new();
        let kind = match tag.as_str() {
            "img" => {
                let src = el.value().attr("src").unwrap_or_default();
                if el.value().attr("data-avatar").is_some() {
                    role = Some(Role::Avatar);
                    props.insert(
                        "avatar".to_string(),
                        serde_json::json!({
                            "provider": el.value().attr("data-avatar").unwrap_or("inkfolk"),
                            "style": el.value().attr("data-avatar-style").unwrap_or("folk"),
                            "seed": el.value().attr("data-avatar-seed").unwrap_or(""),
                        }),
                    );
                    NodeKind::Frame
                } else if el.value().attr("data-icon-set").is_some() {
                    role = Some(Role::Icon);
                    let icon = src
                        .rsplit('/')
                        .next()
                        .unwrap_or("")
                        .trim_end_matches(".svg");
                    props.insert(
                        "icon".to_string(),
                        serde_json::json!({"set": el.value().attr("data-icon-set"), "name": icon}),
                    );
                    NodeKind::Frame
                } else {
                    NodeKind::Image {
                        asset: src.strip_prefix("assets/").unwrap_or(src).to_string(),
                        alt: el.value().attr("alt").unwrap_or_default().to_string(),
                    }
                }
            }
            "svg" => {
                let path = Selector::parse("path")
                    .ok()
                    .and_then(|s| el.select(&s).next())
                    .and_then(|p| p.value().attr("d"))
                    .unwrap_or_default();
                let view_box = el.value().attr("viewBox").and_then(|v| {
                    let n: Vec<f32> = v.split([' ', ',']).filter_map(|x| x.parse().ok()).collect();
                    (n.len() == 4).then(|| [n[0], n[1], n[2], n[3]])
                });
                NodeKind::Vector {
                    path: path.to_string(),
                    view_box,
                }
            }
            _ if el.value().attr("data-omarki-fallback").is_some() => {
                self.warnings.insert(format!(
                    "{name}: {} layer imported as an empty frame",
                    el.value().attr("data-omarki-fallback").unwrap_or("")
                ));
                NodeKind::Frame
            }
            // Flex and grid containers blockify their children, so each stays its own item.
            _ if !matches!(style.display, Some(Display::Flex | Display::Grid))
                && Self::is_text_only(el)
                && el.text().any(|t| !t.trim().is_empty()) =>
            {
                NodeKind::Text {
                    runs: self.runs(el),
                }
            }
            _ => NodeKind::Frame,
        };
        if tag == "p" && matches!(kind, NodeKind::Text { .. }) {
            role = None;
        }
        let mut node = Node::new(kind, name);
        node.id = id;
        node.parent = parent;
        node.order = order;
        node.style = style;
        node.modes = modes;
        node.role = role;
        node.props = props;
        let descend = matches!(node.kind, NodeKind::Frame)
            && !matches!(node.role, Some(Role::Icon | Role::Avatar));
        self.out.push(node);
        if descend {
            self.children(el, id);
        }
    }

    fn children(&mut self, el: &ElementRef, parent: NodeId) {
        let mut last: Option<String> = None;
        for c in el.children() {
            let key = frac::key_between(last.as_deref(), None);
            match c.value() {
                scraper::Node::Element(e) if SKIP.contains(&e.name()) => {}
                scraper::Node::Element(_) => {
                    if let Some(child) = ElementRef::wrap(c) {
                        self.element(&child, Some(parent), key.clone());
                        last = Some(key);
                    }
                }
                scraper::Node::Text(t) if !t.trim().is_empty() => {
                    let mut n = Node::text("text", collapse(t).trim());
                    n.parent = Some(parent);
                    n.order = key.clone();
                    self.out.push(n);
                    last = Some(key);
                }
                _ => {}
            }
        }
    }
}

/// Chrome's UA defaults for block tags, baked into real styles so the canvas, which has no UA
/// stylesheet, sees what a browser shows. Only fills what the author left unset. `em` margins
/// follow the element's own final font size; inherited sizes are assumed to be the 16px default.
fn ua_block(tag: &str, style: &mut Style) {
    let (size_em, margin_em, bold) = match tag {
        "h1" => (Some(2.0), 0.67, true),
        "h2" => (Some(1.5), 0.83, true),
        "h3" => (Some(1.17), 1.0, true),
        "h4" => (Some(1.0), 1.33, true),
        "h5" => (Some(0.83), 1.67, true),
        "h6" => (Some(0.67), 2.33, true),
        "p" | "ul" | "ol" | "dl" => (None, 1.0, false),
        _ => return,
    };
    let px = |v: f32| format!("{}px", (v * 100.0).round() / 100.0);
    if let Some(em) = size_em
        && style.font_size.is_none()
    {
        let _ = style.apply_css("font-size", &px(16.0 * em), &Braces);
    }
    if bold && style.font_weight.is_none() {
        let _ = style.apply_css("font-weight", "700", &Braces);
    }
    let fs = style
        .get_css(omarki_core::StyleKey::FontSize, &Braces)
        .and_then(|v| v.strip_suffix("px")?.parse::<f32>().ok())
        .unwrap_or(16.0 * size_em.unwrap_or(1.0));
    if style.margin.is_none() {
        let _ = style.apply_css("margin", &format!("{} 0px", px(margin_em * fs)), &Braces);
    }
    if matches!(tag, "ul" | "ol") && style.padding.is_none() {
        let _ = style.apply_css("padding", "0px 0px 0px 40px", &Braces);
    }
}

fn ua_inline(tag: &str) -> Style {
    let decl = match tag {
        "em" | "i" => Some(("font-style", "italic")),
        "strong" | "b" => Some(("font-weight", "700")),
        "u" => Some(("text-decoration", "underline")),
        "s" => Some(("text-decoration", "line-through")),
        "code" => Some(("font-family", "ui-monospace, monospace")),
        _ => None,
    };
    let mut s = Style::default();
    if let Some((k, v)) = decl {
        let _ = s.apply_css(k, v, &Braces);
    }
    s
}

fn collapse(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut ws = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !ws {
                out.push(' ');
            }
            ws = true;
        } else {
            out.push(ch);
            ws = false;
        }
    }
    out
}

fn push_text(runs: &mut Vec<TextRun>, text: &str, style: Style) {
    if let Some(last) = runs.last_mut()
        && last.style == style
    {
        last.text.push_str(text);
        return;
    }
    runs.push(TextRun {
        text: text.to_string(),
        style,
    });
}

/// Parses HTML (with any `<style>` blocks) into a subtree. Tokens resolve against `doc` plus any variables the page defines.
pub fn from_html(html: &str, doc: &Doc) -> ImportResult {
    let parsed = Html::parse_document(html);
    let style_sel = Selector::parse("style").expect("static selector");
    let css: String = parsed
        .select(&style_sel)
        .map(|s| s.text().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    let rules: Vec<Rule> = cssparse::parse(&css);

    let mut tokens = Tokens::default();
    let mut warnings = BTreeSet::new();
    let mut paths: Vec<String> = doc.tokens.paths();
    for rule in &rules {
        let mode = rule.selectors.first().and_then(|s| {
            let rest = s.strip_prefix("[data-")?.strip_suffix(']')?;
            let (c, m) = rest.split_once('=')?;
            Some((c.to_string(), m.trim_matches(['"', '\'']).to_string()))
        });
        let is_root = rule.selectors.iter().any(|s| s == ":root");
        if !is_root && mode.is_none() {
            continue;
        }
        for (k, v) in rule.decls.iter().filter(|(k, _)| k.starts_with("--")) {
            let Some(path) = doc
                .tokens
                .paths()
                .into_iter()
                .find(|p| omarki_core::css::css_var_name(p) == *k)
                .or_else(|| var_to_path(k))
            else {
                continue;
            };
            let (c, _) = path
                .split_once('.')
                .expect("var_to_path gives a dotted path");
            let col = tokens
                .collections
                .entry(c.to_string())
                .or_insert_with(|| Collection::new(&["default"]));
            let mode_name = match &mode {
                Some((mc, m)) if mc == c => m.clone(),
                Some(_) => continue,
                None => col.default_mode.clone(),
            };
            if !col.modes.contains(&mode_name) {
                col.modes.push(mode_name.clone());
            }
            let value = match v.strip_prefix("var(").and_then(|r| r.strip_suffix(')')) {
                Some(inner) => match var_to_path(inner.trim()) {
                    Some(p) => format!("{{{p}}}"),
                    None => v.clone(),
                },
                None => v.clone(),
            };
            let existing = tokens.get(&path).map(|(_, d)| d.ty);
            let ty = existing.unwrap_or_else(|| guess_type(&value));
            if let Err(e) = tokens.set(&path, Some(&mode_name), Some(value), Some(ty)) {
                warnings.insert(format!("token {path}: {e}"));
            }
            paths.push(path);
        }
    }
    paths.sort();
    paths.dedup();

    let mut imp = Importer {
        names: CssVars::new(paths.iter().map(String::as_str)),
        rules: Vec::new(),
        warnings,
        breakpoint_names: BTreeMap::new(),
        used_ids: doc.nodes().map(|n| n.id).collect(),
        doc,
        out: Vec::new(),
    };
    for (i, rule) in rules.iter().enumerate() {
        for s in &rule.selectors {
            if s == ":root" || (s.starts_with("[data-") && s.ends_with(']')) {
                continue;
            }
            match parse_selector(s) {
                Some(sel) => imp
                    .rules
                    .push((sel, rule.media_max_width, rule.decls.clone(), i)),
                None => {
                    imp.warnings.insert(format!(
                        "selector `{s}` is too complex to map and was skipped"
                    ));
                }
            }
        }
    }
    let body_sel = Selector::parse("body").expect("static selector");
    if let Some(body) = parsed.select(&body_sel).next() {
        // `body { background; color; font }` belongs to the design: it becomes the root frame.
        // Its margin is the browser's page inset, not part of the design.
        let (mut body_style, body_modes) = imp.style_for(&body);
        body_style.clear(omarki_core::StyleKey::Margin);
        if !body_modes.is_empty() {
            imp.warnings
                .insert("breakpoint styles on `body` were skipped".into());
        }
        let elems: Vec<ElementRef> = body
            .children()
            .filter_map(ElementRef::wrap)
            .filter(|e| !SKIP.contains(&e.value().name()))
            .collect();
        if !body_style.is_empty() {
            let mut root = Node::frame("body");
            root.style = body_style;
            let rid = root.id;
            imp.out.push(root);
            imp.children(&body, rid);
        } else if elems.len() == 1
            && body.children().all(|c| {
                c.value().as_text().is_none_or(|t| t.trim().is_empty())
                    || ElementRef::wrap(c).is_some()
            })
        {
            imp.element(&elems[0], None, String::new());
        } else {
            let root = Node::frame("imported");
            let rid = root.id;
            imp.out.push(root);
            imp.children(&body, rid);
        }
    }
    let breakpoints = imp
        .breakpoint_names
        .iter()
        .map(|(w, n)| (n.clone(), *w as f32))
        .collect();
    ImportResult {
        nodes: imp.out,
        warnings: imp.warnings.into_iter().collect(),
        tokens,
        breakpoints,
    }
}

/// Exports `root`, re-imports the HTML and lists every difference between the resolved tree and what came back.
pub fn round_trip_diff(doc: &Doc, root: NodeId) -> Vec<String> {
    let Some(bundle) = crate::export::to_html(doc, root, &crate::export::ExportOptions::default())
    else {
        return vec!["root not found".into()];
    };
    let mut empty = doc.clone();
    for id in empty.pages() {
        let _ = empty.apply(&Op::Delete { id });
    }
    let imported = from_html(&bundle.html, &empty);
    let by_id: BTreeMap<NodeId, &Node> = imported.nodes.iter().map(|n| (n.id, n)).collect();
    let Some(r) = Resolver::new(doc).resolve(root) else {
        return vec!["root not found".into()];
    };
    let mut diffs: Vec<String> = imported
        .warnings
        .iter()
        .map(|w| format!("warning: {w}"))
        .collect();
    let mut seen = 0usize;
    compare(&r, &by_id, &mut diffs, &mut seen, true);
    if seen != imported.nodes.len() {
        diffs.push(format!(
            "node count: {} exported, {} imported",
            seen,
            imported.nodes.len()
        ));
    }
    diffs
}

fn compare(
    r: &RNode,
    by_id: &BTreeMap<NodeId, &Node>,
    diffs: &mut Vec<String>,
    seen: &mut usize,
    is_root: bool,
) {
    *seen += 1;
    let found = r
        .key
        .parse::<NodeId>()
        .ok()
        .and_then(|id| by_id.get(&id))
        .copied();
    let Some(n) = found.or_else(|| {
        by_id
            .values()
            .find(|n| n.name == *r.name && n.style == *r.style)
            .copied()
    }) else {
        diffs.push(format!("{}: missing after import", r.name));
        return;
    };
    if n.style != *r.style {
        diffs.push(format!(
            "{}: style {:?} became {:?}",
            r.name,
            serde_json::to_string(&r.style).ok(),
            serde_json::to_string(&n.style).ok()
        ));
    }
    if n.modes != *r.modes {
        diffs.push(format!("{}: modes differ", r.name));
    }
    if !is_root
        && n.kind.name() != r.kind.name()
        && !(r
            .role
            .is_some_and(|x| matches!(x, Role::Icon | Role::Avatar)))
    {
        diffs.push(format!(
            "{}: kind {} became {}",
            r.name,
            r.kind.name(),
            n.kind.name()
        ));
    }
    if n.kind.text() != r.kind.text() {
        diffs.push(format!(
            "{}: text {:?} became {:?}",
            r.name,
            r.kind.text(),
            n.kind.text()
        ));
    }
    if n.role != r.role && !(is_root && r.role.is_none()) {
        diffs.push(format!("{}: role {:?} became {:?}", r.name, r.role, n.role));
    }
    for c in &r.children {
        compare(c, by_id, diffs, seen, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(sel: &str, html: &str, target: &str) -> bool {
        let s = parse_selector(sel).expect(sel);
        let doc = Html::parse_fragment(html);
        let el = doc
            .select(&Selector::parse(target).unwrap())
            .next()
            .unwrap();
        s.matches(&el)
    }

    #[test]
    fn descendant_and_child_selectors() {
        let html = r#"<div class="card"><section><h3 id="t">x</h3></section></div>"#;
        assert!(hit(".card h3", html, "#t"));
        assert!(hit("div.card section > h3", html, "#t"));
        assert!(!hit(".card > h3", html, "#t"));
        assert!(!hit(".grid h3", html, "#t"));
        assert_eq!(parse_selector(".card h3").unwrap().specificity, 11);
        assert!(parse_selector(".a + .b").is_none());
        assert!(parse_selector("> .b").is_none());
        assert!(parse_selector(".a >").is_none());
        assert_eq!(
            parse_selector(".card .btn:hover").unwrap().mode.as_deref(),
            Some("state:hover")
        );
    }

    #[test]
    fn body_styles_become_the_root_frame() {
        let html = r#"<html><head><style>body{margin:0;background:#111111;color:#eeeeee}</style></head>
            <body><div class="wrap">hi</div></body></html>"#;
        let doc = omarki_core::Doc::new("t");
        let r = from_html(html, &doc);
        let root = &r.nodes[0];
        assert_eq!(root.name, "body");
        let get = |k| root.style.get_css(k, &omarki_core::css::Braces);
        assert_eq!(
            get(omarki_core::StyleKey::Background).as_deref(),
            Some("#111111")
        );
        assert_eq!(
            get(omarki_core::StyleKey::Color).as_deref(),
            Some("#eeeeee")
        );
        assert!(
            !root.style.is_set(omarki_core::StyleKey::Margin),
            "the page inset is dropped"
        );

        let plain = from_html(r#"<body><div class="wrap">hi</div></body>"#, &doc);
        assert_ne!(
            plain.nodes[0].name, "body",
            "no body styles, no extra frame"
        );
    }
}
