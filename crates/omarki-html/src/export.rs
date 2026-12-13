use std::collections::BTreeMap;
use std::fmt::Write;

use omarki_core::css::{CssVars, TokenNames, css_var_name};
use omarki_core::tokens::split_path;
use omarki_core::{Doc, NodeId, NodeKind, RNode, Resolver, Role, Style};

#[derive(Clone, Debug)]
pub struct ExportOptions {
    /// Keep `data-omarki-*` attributes so the output can be re-imported losslessly.
    pub keep_ids: bool,
    pub asset_base: String,
    pub icon_base: String,
    /// Avatar URL template with `{style}` and `{seed}`. Without it avatars export as tagged placeholders.
    pub avatar_url_template: Option<String>,
    pub title: Option<String>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions {
            keep_ids: true,
            asset_base: "assets/".into(),
            icon_base: "icons/rune/".into(),
            avatar_url_template: None,
            title: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct HtmlBundle {
    pub html: String,
    pub css: String,
    pub body: String,
    pub classes: BTreeMap<String, String>,
}

impl HtmlBundle {
    pub fn standalone(&self, title: &str) -> String {
        format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>\n{}</style>\n</head>\n<body>\n{}</body>\n</html>\n",
            escape(title),
            self.css,
            self.body
        )
    }
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        format!("n-{out}")
    } else {
        out
    }
}

/// `:root` variables per token, with non-default modes under `[data-<collection>="<mode>"]`.
pub fn tokens_css(doc: &Doc) -> String {
    let names = CssVars::new(
        doc.tokens
            .paths()
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    );
    let alias = |v: &str| match omarki_core::Braces.read(v) {
        Some(p) => names.write(&p),
        None => v.to_string(),
    };
    let mut root = String::new();
    let mut modes: BTreeMap<(String, String), String> = BTreeMap::new();
    for (c, col) in &doc.tokens.collections {
        for (name, def) in &col.tokens {
            let var = css_var_name(&format!("{c}.{name}"));
            for (mode, v) in &def.values {
                let line = format!("  {var}: {};\n", alias(v));
                if *mode == col.default_mode {
                    root.push_str(&line);
                } else {
                    modes
                        .entry((c.clone(), mode.clone()))
                        .or_default()
                        .push_str(&line);
                }
            }
        }
    }
    let mut out = String::new();
    if !root.is_empty() {
        let _ = writeln!(out, ":root {{\n{root}}}");
    }
    for ((c, m), body) in modes {
        let _ = writeln!(out, "[data-{c}=\"{m}\"] {{\n{body}}}");
    }
    out
}

pub const RESET_LAYER: &str = "omarki-reset";
const RESET: &str = "@layer omarki-reset {\n  *, *::before, *::after { box-sizing: border-box; margin: 0; padding: 0; }\n  img, svg { display: block; max-width: 100%; }\n  h1, h2, h3, h4, h5, h6 { font-size: inherit; font-weight: inherit; }\n  button { font: inherit; color: inherit; background: none; border: none; text-align: inherit; }\n}\n";

struct Exporter<'a> {
    doc: &'a Doc,
    opts: &'a ExportOptions,
    names: CssVars,
    used: BTreeMap<String, usize>,
    classes: BTreeMap<String, String>,
    base: String,
    hover: String,
    themed: BTreeMap<String, String>,
    media: BTreeMap<String, String>,
}

impl Exporter<'_> {
    fn class_for(&mut self, n: &RNode) -> String {
        let base = slug(&n.name);
        let count = self.used.entry(base.clone()).or_insert(0);
        *count += 1;
        let class = if *count == 1 {
            base
        } else {
            format!("{base}-{count}")
        };
        self.classes.insert(n.key.clone(), class.clone());
        class
    }

    fn decls(&self, s: &Style) -> String {
        s.css_decls(&self.names)
            .into_iter()
            .map(|(k, v)| format!("  {k}: {v};\n"))
            .collect()
    }

    fn rules(&mut self, class: &str, n: &RNode) {
        if !n.style.is_empty() {
            let _ = writeln!(self.base, ".{class} {{\n{}}}", self.decls(&n.style));
        }
        for (mode, style) in n.modes.iter() {
            if style.is_empty() {
                continue;
            }
            let body = self.decls(style);
            let Some((coll, value)) = mode.split_once(':') else {
                continue;
            };
            match coll {
                "state" => {
                    let sel = match value {
                        "hover" => format!(".{class}:hover"),
                        "pressed" | "active" => format!(".{class}:active"),
                        "focus" => format!(".{class}:focus-visible"),
                        "disabled" => {
                            format!(".{class}:disabled, .{class}[aria-disabled=\"true\"]")
                        }
                        other => format!(".{class}[data-state=\"{other}\"]"),
                    };
                    let _ = writeln!(self.hover, "{sel} {{\n{body}}}");
                }
                "breakpoint" => {
                    if self.doc.breakpoints.contains_key(value) {
                        let inner: String = style
                            .css_decls(&self.names)
                            .into_iter()
                            .map(|(k, v)| format!("    {k}: {v};\n"))
                            .collect();
                        let _ = writeln!(
                            self.media.entry(value.to_string()).or_default(),
                            "  .{class} {{\n{inner}  }}"
                        );
                    }
                }
                _ => {
                    let _ = writeln!(
                        self.themed.entry(mode.clone()).or_default(),
                        "[data-{coll}=\"{value}\"] .{class} {{\n{body}}}"
                    );
                }
            }
        }
    }

    fn attrs(&self, n: &RNode) -> String {
        if !self.opts.keep_ids {
            return String::new();
        }
        format!(
            " data-omarki-id=\"{}\" data-omarki-name=\"{}\"",
            escape(&n.key),
            escape(&n.name)
        )
    }

    fn node(&mut self, n: &RNode, out: &mut String, depth: usize) {
        let class = self.class_for(n);
        self.rules(&class, n);
        let pad = "  ".repeat(depth);
        let attrs = self.attrs(n);
        let tag = n.role.map(|r| r.tag()).unwrap_or(match &*n.kind {
            NodeKind::Text { .. } => "p",
            NodeKind::Image { .. } => "img",
            _ => "div",
        });
        match (&*n.kind, n.role) {
            (_, Some(Role::Icon)) => {
                let name = n
                    .props
                    .get("icon")
                    .and_then(|i| i.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("circle");
                let _ = writeln!(
                    out,
                    "{pad}<img class=\"{class}\" src=\"{}{}.svg\" alt=\"\" aria-hidden=\"true\" data-icon-set=\"rune\"{attrs}>",
                    self.opts.icon_base,
                    escape(name)
                );
            }
            (_, Some(Role::Avatar)) => {
                let a = n.props.get("avatar");
                let style = a
                    .and_then(|a| a.get("style"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("folk");
                let seed = a
                    .and_then(|a| a.get("seed"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let src = match &self.opts.avatar_url_template {
                    Some(t) => format!(
                        " src=\"{}\"",
                        escape(&t.replace("{style}", style).replace("{seed}", seed))
                    ),
                    None => String::new(),
                };
                let _ = writeln!(
                    out,
                    "{pad}<img class=\"{class}\"{src} alt=\"\" data-avatar=\"inkfolk\" data-avatar-style=\"{}\" data-avatar-seed=\"{}\"{attrs}>",
                    escape(style),
                    escape(seed)
                );
            }
            (NodeKind::Image { asset, alt }, _) => {
                let _ = writeln!(
                    out,
                    "{pad}<img class=\"{class}\" src=\"{}{}\" alt=\"{}\"{attrs}>",
                    self.opts.asset_base,
                    escape(asset),
                    escape(alt)
                );
            }
            (NodeKind::Vector { path, view_box }, _) => {
                let vb = view_box
                    .map(|v| format!(" viewBox=\"{} {} {} {}\"", v[0], v[1], v[2], v[3]))
                    .unwrap_or_default();
                let _ = writeln!(
                    out,
                    "{pad}<svg class=\"{class}\"{vb} xmlns=\"http://www.w3.org/2000/svg\"{attrs}><path d=\"{}\" fill=\"currentColor\"/></svg>",
                    escape(path)
                );
            }
            (NodeKind::Text { runs }, _) => {
                let mut inner = String::new();
                for (i, run) in runs.iter().enumerate() {
                    let text = escape(&run.text).replace('\n', "<br>");
                    if run.style.is_empty() {
                        inner.push_str(&text);
                    } else {
                        let rc = format!("{class}-r{i}");
                        let _ = writeln!(self.base, ".{rc} {{\n{}}}", self.decls(&run.style));
                        let _ = write!(inner, "<span class=\"{rc}\">{text}</span>");
                    }
                }
                let _ = writeln!(out, "{pad}<{tag} class=\"{class}\"{attrs}>{inner}</{tag}>");
            }
            (NodeKind::Shader { .. } | NodeKind::Model3d { .. }, _) => {
                let _ = writeln!(
                    out,
                    "{pad}<div class=\"{class}\" data-omarki-fallback=\"{}\"{attrs}></div>",
                    n.kind.name()
                );
            }
            _ => {
                let _ = writeln!(out, "{pad}<{tag} class=\"{class}\"{attrs}>");
                for c in &n.children {
                    self.node(c, out, depth + 1);
                }
                let _ = writeln!(out, "{pad}</{tag}>");
            }
        }
    }
}

/// Exports a page or frame. Instances and repeaters are expanded; every style property becomes exactly one declaration.
pub fn to_html(doc: &Doc, root: NodeId, opts: &ExportOptions) -> Option<HtmlBundle> {
    let r = Resolver::new(doc).resolve(root)?;
    let mut ex = Exporter {
        doc,
        opts,
        names: CssVars::new(
            doc.tokens
                .paths()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        ),
        used: BTreeMap::new(),
        classes: BTreeMap::new(),
        base: String::new(),
        hover: String::new(),
        themed: BTreeMap::new(),
        media: BTreeMap::new(),
    };
    let mut body = String::new();
    ex.node(&r, &mut body, 0);
    let mut css = String::new();
    css.push_str(RESET);
    css.push_str(&tokens_css(doc));
    css.push_str(&ex.base);
    css.push_str(&ex.hover);
    for v in ex.themed.values() {
        css.push_str(v);
    }
    let mut bps: Vec<(&String, &f32)> = doc.breakpoints.iter().collect();
    bps.sort_by(|a, b| b.1.total_cmp(a.1));
    for (name, max) in bps {
        if let Some(rules) = ex.media.get(name) {
            let _ = writeln!(css, "@media (max-width: {}px) {{\n{rules}}}", max);
        }
    }
    let title = opts.title.clone().unwrap_or_else(|| r.name.to_string());
    let mut bundle = HtmlBundle {
        html: String::new(),
        css,
        body,
        classes: ex.classes,
    };
    bundle.html = bundle.standalone(&title);
    Some(bundle)
}

fn pascal(s: &str) -> String {
    let mut out = String::new();
    for part in s
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
    {
        let mut cs = part.chars();
        if let Some(f) = cs.next() {
            out.push(f.to_ascii_uppercase());
            out.extend(cs);
        }
    }
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        format!("C{out}")
    } else {
        out
    }
}

/// A React component (JSX + a CSS file) for a page or frame. Styling stays in plain CSS, one class per node.
pub fn react_component(doc: &Doc, root: NodeId) -> Option<(String, String, String)> {
    let opts = ExportOptions {
        keep_ids: false,
        ..Default::default()
    };
    let b = to_html(doc, root, &opts)?;
    let name = pascal(&doc.node(root)?.name);
    let jsx = b
        .body
        .replace("class=\"", "className=\"")
        .replace("<br>", "<br />")
        .replace("\"/></svg>", "\" /></svg>");
    let jsx = close_void(&jsx, "img");
    let body: String = jsx.lines().map(|l| format!("      {l}\n")).collect();
    let file = format!(
        "import \"./{name}.css\";\n\nexport default function {name}() {{\n  return (\n    <>\n{body}    </>\n  );\n}}\n"
    );
    Some((format!("{name}.jsx"), file, b.css))
}

fn close_void(s: &str, tag: &str) -> String {
    let open = format!("<{tag} ");
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(&open) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let end = tail.find('>').unwrap_or(tail.len() - 1);
        let el = &tail[..end];
        out.push_str(el.trim_end_matches('/'));
        out.push_str(" />");
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

pub fn collection_of(path: &str) -> &str {
    split_path(path).map(|(c, _)| c).unwrap_or(path)
}
