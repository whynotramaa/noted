use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use omarki_core::css::{Dim, FontFamily, Paint, Sides, Value};
use omarki_core::{
    ActiveModes, Author, Braces, Color, CommitGuard, Doc, Node, NodeId, NodeKind, Op, Role, Style,
    StyleKey, StylePatch, TokenType, Violation,
};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warn,
    Off,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RuleConfig {
    pub level: Level,
    pub value: serde_json::Value,
    pub scope: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ScopeDoc {
    pub scope: String,
    pub prose: String,
}

/// Rules merged across scopes, most specific last and winning.
#[derive(Clone, Debug, Default, Serialize)]
pub struct RuleSet {
    pub rules: BTreeMap<String, RuleConfig>,
    pub prose: Vec<ScopeDoc>,
    /// When false (the default) only agents are blocked; humans get warnings.
    pub block_humans: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum RulesError {
    #[error("{scope}: bad omarki-rules block: {source}")]
    Toml {
        scope: String,
        source: toml::de::Error,
    },
    #[error("{scope}: rule `{rule}`: {msg}")]
    Rule {
        scope: String,
        rule: String,
        msg: String,
    },
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub const KNOWN: &[&str] = &[
    "no-raw-hex",
    "spacing-grid",
    "icon-set",
    "avatar",
    "avatar-styles",
    "no-absolute-in-flex",
    "min-contrast",
    "min-tap-target",
    "fonts",
    "no-detach",
];

/// Splits an OMARKI.md into prose and the TOML inside its ```omarki-rules fence.
pub fn split_markdown(md: &str) -> (String, Option<String>) {
    let mut prose = String::new();
    let mut rules = None;
    let mut in_block = false;
    let mut block = String::new();
    for line in md.lines() {
        let t = line.trim_start();
        if !in_block && (t.starts_with("```omarki-rules") || t.starts_with("~~~omarki-rules")) {
            in_block = true;
            continue;
        }
        if in_block && (t.starts_with("```") || t.starts_with("~~~")) {
            in_block = false;
            rules = Some(std::mem::take(&mut block));
            continue;
        }
        if in_block {
            block.push_str(line);
            block.push('\n');
        } else {
            prose.push_str(line);
            prose.push('\n');
        }
    }
    (prose.trim().to_string(), rules)
}

fn to_json(v: &toml::Value) -> serde_json::Value {
    serde_json::to_value(v).unwrap_or(serde_json::Value::Null)
}

impl RuleSet {
    /// Layers one scope's OMARKI.md over what is already loaded.
    pub fn layer(&mut self, scope: &str, md: &str) -> Result<(), RulesError> {
        let (prose, block) = split_markdown(md);
        if !prose.is_empty() {
            self.prose.push(ScopeDoc {
                scope: scope.to_string(),
                prose,
            });
        }
        let Some(block) = block else { return Ok(()) };
        let table: toml::Table = toml::from_str(&block).map_err(|source| RulesError::Toml {
            scope: scope.into(),
            source,
        })?;
        for (name, raw) in table {
            if !KNOWN.contains(&name.as_str()) {
                return Err(RulesError::Rule {
                    scope: scope.into(),
                    rule: name,
                    msg: format!("unknown rule; known rules: {}", KNOWN.join(", ")),
                });
            }
            let (level, value) = match &raw {
                toml::Value::Boolean(true) => (Level::Error, serde_json::Value::Bool(true)),
                toml::Value::Boolean(false) => (Level::Off, serde_json::Value::Null),
                toml::Value::String(s) if s == "error" || s == "warn" || s == "off" => (
                    match s.as_str() {
                        "error" => Level::Error,
                        "warn" => Level::Warn,
                        _ => Level::Off,
                    },
                    serde_json::Value::Bool(true),
                ),
                toml::Value::Table(t) => {
                    let level = match t.get("level").and_then(|l| l.as_str()).unwrap_or("error") {
                        "warn" => Level::Warn,
                        "off" => Level::Off,
                        _ => Level::Error,
                    };
                    (
                        level,
                        t.get("value")
                            .map(to_json)
                            .unwrap_or(serde_json::Value::Bool(true)),
                    )
                }
                other => (Level::Error, to_json(other)),
            };
            self.rules.insert(
                name,
                RuleConfig {
                    level,
                    value,
                    scope: scope.into(),
                },
            );
        }
        Ok(())
    }

    /// Loads `<ws>/OMARKI.md`, then client, project, file and page scopes when given, in that order.
    pub fn load(workspace: &Path, chain: &[(&str, &str)]) -> Result<RuleSet, RulesError> {
        let mut rs = RuleSet::default();
        let mut try_layer = |scope: &str, path: &Path| -> Result<(), RulesError> {
            if path.exists() {
                rs.layer(scope, &std::fs::read_to_string(path)?)?;
            }
            Ok(())
        };
        try_layer("org", &workspace.join("OMARKI.md"))?;
        for (kind, name) in chain {
            let dir = match *kind {
                "client" => workspace.join("clients").join(name),
                "project" => workspace.join("projects").join(name),
                other => workspace.join(format!("{other}s")).join(name),
            };
            try_layer(&format!("{kind}:{name}"), &dir.join("OMARKI.md"))?;
        }
        Ok(rs)
    }

    fn get(&self, name: &str) -> Option<&RuleConfig> {
        self.rules.get(name).filter(|r| r.level != Level::Off)
    }

    pub fn prose_block(&self) -> String {
        self.prose
            .iter()
            .map(|p| format!("## Rules ({})\n{}\n", p.scope, p.prose))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn summary(&self) -> Vec<String> {
        self.rules
            .iter()
            .filter(|(_, r)| r.level != Level::Off)
            .map(|(k, r)| format!("{k} = {} ({:?}, from {})", r.value, r.level, r.scope))
            .collect()
    }

    pub fn lint(&self, doc: &Doc, only: Option<&BTreeSet<NodeId>>) -> Vec<Violation> {
        let mut out = Vec::new();
        let ids: Vec<NodeId> = match only {
            Some(set) => {
                let mut all: BTreeSet<NodeId> = set.clone();
                for id in set {
                    all.extend(doc.subtree(*id));
                }
                all.into_iter().collect()
            }
            None => doc.nodes().map(|n| n.id).collect(),
        };
        for id in ids {
            if let Some(n) = doc.node(id) {
                self.lint_node(doc, n, &mut out);
            }
        }
        out
    }

    fn v(&self, rule: &str, n: &Node, message: String, out: &mut Vec<Violation>) {
        if n.waived(rule) {
            return;
        }
        let hard = self
            .rules
            .get(rule)
            .is_some_and(|r| r.level == Level::Error);
        out.push(Violation {
            rule: rule.into(),
            node: Some(n.id),
            message,
            hard,
        });
    }

    fn lint_node(&self, doc: &Doc, n: &Node, out: &mut Vec<Violation>) {
        let styles: Vec<(&str, &Style)> = std::iter::once(("base", &n.style))
            .chain(n.modes.iter().map(|(m, s)| (m.as_str(), s)))
            .collect();
        if self.get("no-raw-hex").is_some() {
            for (mode, s) in &styles {
                for (k, c) in s.literal_colors() {
                    if c.a == 0 {
                        continue;
                    }
                    self.v(
                        "no-raw-hex",
                        n,
                        format!(
                            "`{}` uses raw colour {} ({mode}); use a colour token",
                            k.css_name(),
                            c.hex()
                        ),
                        out,
                    );
                }
            }
        }
        if let Some(r) = self.get("spacing-grid") {
            let grid = r.value.as_f64().unwrap_or(8.0) as f32;
            for (mode, s) in &styles {
                for (k, px) in s.literal_spacing() {
                    if px != 0.0 && (px % grid).abs() > 0.001 {
                        self.v(
                            "spacing-grid",
                            n,
                            format!(
                                "`{}` is {px}px ({mode}); spacing must be a multiple of {grid}px",
                                k.css_name()
                            ),
                            out,
                        );
                    }
                }
            }
        }
        if let Some(r) = self.get("icon-set") {
            let want = r.value.as_str().unwrap_or("rune");
            if n.role == Some(Role::Icon) {
                let set = n
                    .props
                    .get("icon")
                    .and_then(|i| i.get("set"))
                    .and_then(|s| s.as_str());
                if set != Some(want) {
                    self.v(
                        "icon-set",
                        n,
                        format!(
                            "icon uses set {:?}; only `{want}` icons are allowed",
                            set.unwrap_or("none")
                        ),
                        out,
                    );
                }
            }
        }
        if let Some(r) = self.get("avatar") {
            let want = r.value.as_str().unwrap_or("inkfolk");
            if n.role == Some(Role::Avatar) {
                let a = n.props.get("avatar");
                let provider = a.and_then(|a| a.get("provider")).and_then(|v| v.as_str());
                let seed = a
                    .and_then(|a| a.get("seed"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if matches!(n.kind, NodeKind::Text { .. })
                    || doc.subtree(n.id).iter().skip(1).any(|c| {
                        doc.node(*c)
                            .is_some_and(|c| matches!(c.kind, NodeKind::Text { .. }))
                    })
                {
                    self.v(
                        "avatar",
                        n,
                        "avatar contains text; initials avatars are not allowed".into(),
                        out,
                    );
                } else if provider != Some(want) {
                    self.v(
                        "avatar",
                        n,
                        format!(
                            "avatar provider is {:?}; use `{want}`",
                            provider.unwrap_or("none")
                        ),
                        out,
                    );
                } else if seed.is_empty() {
                    self.v(
                        "avatar",
                        n,
                        "avatar needs a stable seed (the user or agent id)".into(),
                        out,
                    );
                }
                if let Some(styles) = self.get("avatar-styles").and_then(|r| r.value.as_array()) {
                    let st = a
                        .and_then(|a| a.get("style"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if !styles.iter().any(|s| s.as_str() == Some(st)) {
                        self.v(
                            "avatar-styles",
                            n,
                            format!(
                                "avatar style `{st}` is not one of {}",
                                serde_json::Value::Array(styles.clone())
                            ),
                            out,
                        );
                    }
                }
            }
        }
        if self.get("no-absolute-in-flex").is_some()
            && n.style.position == Some(omarki_core::css::Position::Absolute)
            && let Some(p) = n.parent.and_then(|p| doc.node(p))
            && matches!(
                p.style.display,
                Some(omarki_core::css::Display::Flex | omarki_core::css::Display::Grid)
            )
        {
            self.v(
                "no-absolute-in-flex",
                n,
                format!(
                    "absolute child inside a {} container; reorder instead or add a waiver",
                    p.style.display.map(|d| d.as_css()).unwrap_or("")
                ),
                out,
            );
        }
        if let Some(r) = self.get("min-tap-target") {
            let min = r.value.as_f64().unwrap_or(44.0) as f32;
            if matches!(n.role, Some(Role::Button | Role::Link | Role::Input)) {
                for (k, v) in [("width", &n.style.width), ("height", &n.style.height)] {
                    if let Some(Value::Literal(Dim::Px(px))) = v
                        && *px < min
                    {
                        self.v(
                            "min-tap-target",
                            n,
                            format!("{k} {px}px is under the {min}px tap target"),
                            out,
                        );
                    }
                }
            }
        }
        if let Some(r) = self.get("fonts") {
            let allowed: Vec<String> = r
                .value
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_lowercase))
                        .collect()
                })
                .unwrap_or_default();
            for (mode, s) in &styles {
                if let Some(ff) = &s.font_family {
                    let family = match ff {
                        Value::Literal(FontFamily(f)) => Some(f.clone()),
                        Value::Token(t) => doc.tokens.resolve(t, &ActiveModes::new()).ok(),
                    };
                    if let Some(f) = family {
                        let first = f
                            .split(',')
                            .next()
                            .unwrap_or("")
                            .trim()
                            .trim_matches(['"', '\''])
                            .to_lowercase();
                        if !allowed.contains(&first) {
                            self.v(
                                "fonts",
                                n,
                                format!("font `{first}` ({mode}) is not in the allowed list"),
                                out,
                            );
                        }
                    }
                }
            }
        }
        if self.get("no-detach").is_some() && n.props.contains_key("detached_from") {
            self.v(
                "no-detach",
                n,
                "detached instance; reattach or add a waiver".into(),
                out,
            );
        }
        if let Some(r) = self.get("min-contrast") {
            let min = r.value.as_f64().unwrap_or(4.5) as f32;
            if matches!(n.kind, NodeKind::Text { .. }) {
                for (label, modes) in mode_sets(doc) {
                    if let (Some(fg), Some(bg)) =
                        (inherited_color(doc, n, &modes), backdrop(doc, n, &modes))
                    {
                        let ratio = fg.over(&bg).contrast_ratio(&bg);
                        if ratio + 0.005 < min {
                            self.v(
                                "min-contrast",
                                n,
                                format!(
                                    "contrast {ratio:.2}:1 under {min}:1 ({label}: {} on {})",
                                    fg.hex(),
                                    bg.hex()
                                ),
                                out,
                            );
                        }
                    }
                }
            }
        }
    }

    /// Mechanical fixes: raw colours that match a colour token, and spacing off the grid.
    pub fn fixes(&self, doc: &Doc, only: Option<&BTreeSet<NodeId>>) -> Vec<Op> {
        let mut ops = Vec::new();
        let colors: Vec<(String, Color)> = doc
            .tokens
            .paths()
            .into_iter()
            .filter(|p| {
                doc.tokens
                    .get(p)
                    .is_some_and(|(_, d)| d.ty == TokenType::Color)
            })
            .filter_map(|p| {
                Some((
                    p.clone(),
                    doc.tokens.resolve_color(&p, &ActiveModes::new())?,
                ))
            })
            .collect();
        let grid = self
            .get("spacing-grid")
            .and_then(|r| r.value.as_f64())
            .map(|g| g as f32);
        for v in self.lint(doc, only) {
            let Some(n) = v.node.and_then(|id| doc.node(id)) else {
                continue;
            };
            let fix_style = |s: &Style| -> Option<StylePatch> {
                let mut out = s.clone();
                let mut changed = false;
                if v.rule == "no-raw-hex" {
                    let swap = |c: &mut Value<Color>, changed: &mut bool| {
                        if let Value::Literal(lit) = c
                            && let Some((p, _)) = colors.iter().find(|(_, tc)| tc == lit)
                        {
                            *c = Value::Token(p.clone());
                            *changed = true;
                        }
                    };
                    if let Some(c) = out.color.as_mut() {
                        swap(c, &mut changed);
                    }
                    for b in [
                        &mut out.border,
                        &mut out.border_top,
                        &mut out.border_right,
                        &mut out.border_bottom,
                        &mut out.border_left,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        swap(&mut b.color, &mut changed);
                    }
                    if let Some(f) = out.background.as_mut() {
                        for p in f.0.iter_mut() {
                            if let Paint::Solid(c) = p {
                                swap(c, &mut changed);
                            }
                        }
                    }
                }
                if v.rule == "spacing-grid"
                    && let Some(g) = grid
                {
                    let snap = |d: &mut Value<Dim>, changed: &mut bool| {
                        if let Value::Literal(Dim::Px(px)) = d {
                            let r = (*px / g).round() * g;
                            if r != *px {
                                *px = r;
                                *changed = true;
                            }
                        }
                    };
                    let sides = |s: &mut Option<Sides<Value<Dim>>>, changed: &mut bool| {
                        if let Some(s) = s {
                            for d in [&mut s.top, &mut s.right, &mut s.bottom, &mut s.left] {
                                snap(d, changed);
                            }
                        }
                    };
                    sides(&mut out.padding, &mut changed);
                    sides(&mut out.margin, &mut changed);
                    if let Some(d) = out.row_gap.as_mut() {
                        snap(d, &mut changed);
                    }
                    if let Some(d) = out.column_gap.as_mut() {
                        snap(d, &mut changed);
                    }
                }
                if !changed {
                    return None;
                }
                let mut set = Style::default();
                for k in StyleKey::ALL {
                    if out.get_css(*k, &Braces) != s.get_css(*k, &Braces) {
                        set.copy_from(*k, &out);
                    }
                }
                Some(StylePatch::set(set))
            };
            if let Some(p) = fix_style(&n.style) {
                ops.push(Op::SetStyle {
                    id: n.id,
                    mode: None,
                    patch: p,
                });
            }
            for (m, s) in &n.modes {
                if let Some(p) = fix_style(s) {
                    ops.push(Op::SetStyle {
                        id: n.id,
                        mode: Some(m.clone()),
                        patch: p,
                    });
                }
            }
        }
        ops.dedup();
        ops
    }
}

fn mode_sets(doc: &Doc) -> Vec<(String, ActiveModes)> {
    let mut out = vec![("default".to_string(), ActiveModes::new())];
    for (c, col) in &doc.tokens.collections {
        let has_color = col.tokens.values().any(|t| t.ty == TokenType::Color);
        if !has_color {
            continue;
        }
        for m in col.modes.iter().filter(|m| **m != col.default_mode) {
            out.push((
                format!("{c}:{m}"),
                ActiveModes::from([(c.clone(), m.clone())]),
            ));
        }
    }
    out
}

fn color_of(doc: &Doc, v: &Value<Color>, modes: &ActiveModes) -> Option<Color> {
    match v {
        Value::Literal(c) => Some(*c),
        Value::Token(t) => doc.tokens.resolve_color(t, modes),
    }
}

fn effective(n: &Node, modes: &ActiveModes) -> Style {
    let mut s = n.style.clone();
    for (c, m) in modes {
        if let Some(o) = n.modes.get(&format!("{c}:{m}")) {
            s.merge(o);
        }
    }
    s
}

fn inherited_color(doc: &Doc, n: &Node, modes: &ActiveModes) -> Option<Color> {
    std::iter::once(n.id)
        .chain(doc.ancestors(n.id))
        .filter_map(|id| doc.node(id))
        .find_map(|a| {
            effective(a, modes)
                .color
                .as_ref()
                .and_then(|c| color_of(doc, c, modes))
        })
        .or(Some(Color::BLACK))
}

fn backdrop(doc: &Doc, n: &Node, modes: &ActiveModes) -> Option<Color> {
    for id in std::iter::once(n.id).chain(doc.ancestors(n.id)) {
        let a = doc.node(id)?;
        if let Some(f) = &effective(a, modes).background {
            match f.0.last() {
                Some(Paint::Solid(c)) => {
                    return color_of(doc, c, modes).map(|c| c.over(&Color::WHITE));
                }
                Some(_) => return None,
                None => {}
            }
        }
    }
    Some(Color::WHITE)
}

/// Blocks agent transactions on hard violations among the nodes they touched.
pub struct RuleGuard(pub RuleSet);

impl CommitGuard for RuleGuard {
    fn check(&self, doc: &Doc, touched: &BTreeSet<NodeId>, author: &Author) -> Vec<Violation> {
        let mut v = self.0.lint(doc, Some(touched));
        if !author.is_agent() && !self.0.block_humans {
            for x in &mut v {
                x.hard = false;
            }
        }
        v
    }
}
