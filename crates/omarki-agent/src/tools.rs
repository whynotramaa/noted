use std::collections::{BTreeMap, BTreeSet};

use omarki_core::{
    Axis, Braces, ComponentId, ComponentSet, Doc, Node, NodeId, NodeKind, Op, Role, Style,
    StyleKey, StylePatch, TextRun, TokenType, Tokens, Variant, build,
};
use omarki_html::{ExportOptions, from_html, react_component, to_html};
use omarki_layout::{ApproxText, layout, responsive_sweep};
use omarki_memory::{Scope, Source};
use omarki_store::library::{LibraryPayload, component_from, insert_ops, snippet_from};
use serde_json::{Value as J, json};

use crate::session::Session;

pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: J,
    pub writes: bool,
}

fn schema(props: &[(&str, &str, &str, bool)]) -> J {
    let mut p = serde_json::Map::new();
    let mut req = Vec::new();
    for (name, ty, desc, required) in props {
        let mut s = match *ty {
            "string[]" => json!({"type": "array", "items": {"type": "string"}}),
            "object[]" => json!({"type": "array", "items": {"type": "object"}}),
            t => json!({"type": t}),
        };
        if !desc.is_empty() {
            s["description"] = json!(desc);
        }
        p.insert(name.to_string(), s);
        if *required {
            req.push(json!(name));
        }
    }
    let mut o = json!({"type": "object", "properties": p});
    if !req.is_empty() {
        o["required"] = J::Array(req);
    }
    o
}

macro_rules! tools {
    ($( $name:literal, $writes:literal, $desc:literal, [ $( ($p:literal, $t:literal, $d:literal, $r:literal) ),* $(,)? ] );* $(;)?) => {
        pub fn list() -> Vec<Tool> {
            vec![ $( Tool { name: $name, description: $desc, writes: $writes, schema: schema(&[ $( ($p, $t, $d, $r) ),* ]) } ),* ]
        }
    };
}

tools! {
    "get_tree", false, "Compact tree from a node (default: every page). Nodes without a type are frames. Use depth and fields to keep it small.", [
        ("root", "string", "Node id; omit for all pages", false),
        ("depth", "integer", "Levels below root, default 3", false),
        ("fields", "string[]", "Extra fields: style, modes, props, order", false),
    ];
    "get_node", false, "One node with style (CSS property names, tokens as {path}), modes, props and children ids.", [
        ("id", "string", "", true),
    ];
    "find", false, "Find nodes by name substring, kind or role. Returns rows of [id, name, type, parent].", [
        ("query", "string", "Case-insensitive substring of the name or text", false),
        ("kind", "string", "frame, text, image, vector, instance, page...", false),
        ("role", "string", "button, heading1, icon, avatar...", false),
        ("limit", "integer", "Default 50", false),
    ];
    "get_tokens", false, "All token collections with modes and values.", [];
    "get_components", false, "Component sets: axes, props, variants and usage counts.", [];
    "get_layout", false, "Computed boxes for a subtree at a viewport width, as rows of [id, name, x, y, w, h] in whole px. Text sizes are estimates.", [
        ("root", "string", "Page or frame id", true),
        ("width", "number", "Viewport width in px, default 1280", false),
        ("modes", "string[]", "Extra modes such as theme:dark or state:hover", false),
    ];
    "explain_node", false, "Which rules, history entries and memories shaped a node.", [
        ("id", "string", "", true),
    ];
    "write_html", true, "Parse HTML (with optional <style>) into nodes under a parent. Unmappable CSS is reported, not dropped silently.", [
        ("parent", "string", "Parent node id", true),
        ("html", "string", "HTML fragment or document", true),
        ("index", "integer", "Position among siblings; default end", false),
    ];
    "insert", true, "Insert nodes from JSON: {type, name, text?, style?, role?, props?, children?}. Style keys are CSS property names.", [
        ("parent", "string", "Parent node id; omit only to create a page", false),
        ("node", "object", "Node spec", true),
        ("index", "integer", "Position among siblings; default end", false),
    ];
    "set_style", true, "Set CSS properties on many nodes at once. Values are CSS strings; tokens as {color.primary}.", [
        ("ids", "string[]", "", true),
        ("css", "object", "Map of CSS property to value", false),
        ("unset", "string[]", "CSS properties to remove", false),
        ("mode", "string", "Mode override such as state:hover, breakpoint:mobile, color:dark", false),
    ];
    "set_text", true, "Replace a text node's content.", [
        ("id", "string", "", true),
        ("text", "string", "Plain text", true),
    ];
    "set_props", true, "Set name, role and props on a node. Icon role: props.icon = {set, name}. Avatar role: props.avatar = {provider, style, seed}.", [
        ("id", "string", "", true),
        ("name", "string", "New name", false),
        ("role", "string", "Semantic role, or empty to clear", false),
        ("props", "object", "Props to set; null removes a key", false),
    ];
    "move", true, "Move a node to a new parent and position.", [
        ("id", "string", "", true),
        ("parent", "string", "New parent id", true),
        ("index", "integer", "Position; default end", false),
    ];
    "delete", true, "Delete nodes and their subtrees.", [
        ("ids", "string[]", "", true),
    ];
    "duplicate", true, "Copy a subtree next to the original.", [
        ("id", "string", "", true),
    ];
    "create_component", true, "Turn frames into a component set. One root per variant; axes describe the variant matrix.", [
        ("name", "string", "Component name", true),
        ("variants", "object[]", "[{root: id, values: {axis: value}}]", true),
        ("axes", "object", "{axis: [values]}", false),
        ("description", "string", "What it is for", false),
    ];
    "add_variant", true, "Add a variant to an existing component set.", [
        ("component", "string", "", true),
        ("root", "string", "Root node of the variant", true),
        ("values", "object", "{axis: value}", true),
    ];
    "instantiate", true, "Insert an instance of a component.", [
        ("component", "string", "", true),
        ("parent", "string", "Parent node id", true),
        ("variant", "object", "{axis: value}", false),
        ("props", "object", "Prop values", false),
        ("index", "integer", "Position", false),
    ];
    "set_tokens", true, "Create or change tokens. New collections are created with the given modes.", [
        ("tokens", "object[]", "[{path, value, mode?, type?}] where type is color, dimension, number, fontFamily, fontWeight, shadow, duration", true),
        ("modes", "object", "{collection: [modes]} for collections that do not exist yet", false),
    ];
    "derive_dark_mode", true, "Generate a mode from another with OKLCH rules, for review and refinement.", [
        ("collection", "string", "Usually color", true),
        ("from", "string", "Source mode, e.g. light", true),
        ("to", "string", "New mode, e.g. dark", true),
    ];
    "begin", false, "Start a transaction: later writes become one undo step and rules are checked at commit.", [
        ("label", "string", "What this change is", true),
    ];
    "commit", true, "Commit the open transaction. Fails with the broken rules if any hard rule is violated.", [];
    "rollback", true, "Discard the open transaction.", [];
    "search_library", false, "Search the workspace library by name, tag and description.", [
        ("query", "string", "Search terms", true),
    ];
    "save_to_library", false, "Save a node (as snippet) or a component to the workspace library. Needs the library grant.", [
        ("node", "string", "Node id for a snippet", false),
        ("component", "string", "", false),
        ("name", "string", "Library name", true),
        ("tags", "string[]", "Tags", false),
        ("description", "string", "Description", false),
    ];
    "insert_from_library", true, "Insert a library item under a parent. Components keep their identity across files.", [
        ("item", "string", "", true),
        ("parent", "string", "Parent node id", true),
        ("index", "integer", "Position", false),
    ];
    "import_design_system", true, "Import tokens from W3C tokens.json or from CSS variables in HTML, into this file and optionally the library.", [
        ("tokens_json", "object", "W3C design tokens", false),
        ("html", "string", "HTML or CSS text with :root and [data-x] variables", false),
        ("save_as", "string", "Also save to the library under this name (library grant)", false),
    ];
    "get_context", false, "Rules then relevant team memory for a task, within a token budget.", [
        ("task", "string", "What you are about to do", true),
        ("entities", "string[]", "Clients, components, people involved", false),
        ("budget", "integer", "Token budget, default 1200", false),
    ];
    "remember", false, "Propose a fact for team memory. It waits in the review inbox until a human approves. Needs the memory grant.", [
        ("fact", "string", "One fact", true),
        ("entities", "string[]", "What it is about", false),
        ("scope", "string", "org, client:<name>, project:<name>, file:<name>; default is the session's narrowest", false),
    ];
    "get_rules", false, "The merged rules for this session, structured and prose.", [];
    "lint", false, "Rule violations for a subtree or the whole file.", [
        ("root", "string", "Node id; omit for the whole file", false),
    ];
    "fix_all", true, "Apply mechanical fixes: raw colours to matching tokens, spacing snapped to the grid.", [
        ("root", "string", "Node id; omit for the whole file", false),
    ];
    "a11y_audit", false, "Contrast, tap targets, roles and responsive overflow for a subtree.", [
        ("root", "string", "Page or frame id", true),
    ];
    "export_html", false, "HTML and CSS for a page or frame. Needs the export grant.", [
        ("root", "string", "Page or frame id", true),
        ("keep_ids", "boolean", "Keep data-omarki attributes for re-import", false),
    ];
    "export_react", false, "A React component and CSS file. Needs the export grant.", [
        ("root", "string", "Page or frame id", true),
    ];
    "export_tokens", false, "Tokens as W3C JSON and as CSS variables. Needs the export grant.", [];
    "history", false, "Recent ops with author and transaction.", [
        ("limit", "integer", "Default 30", false),
        ("node", "string", "Only entries touching this node", false),
    ];
}

type R = Result<J, String>;

fn s<'a>(a: &'a J, k: &str) -> Option<&'a str> {
    a.get(k).and_then(J::as_str)
}

fn req<'a>(a: &'a J, k: &str) -> Result<&'a str, String> {
    s(a, k).ok_or_else(|| format!("missing `{k}`"))
}

fn id(a: &J, k: &str) -> Result<NodeId, String> {
    req(a, k)?.parse()
}

fn opt_id(a: &J, k: &str) -> Result<Option<NodeId>, String> {
    s(a, k).map(str::parse).transpose()
}

fn ids(a: &J, k: &str) -> Result<Vec<NodeId>, String> {
    a.get(k)
        .and_then(J::as_array)
        .ok_or_else(|| format!("missing `{k}`"))?
        .iter()
        .map(|v| v.as_str().ok_or("ids must be strings")?.parse())
        .collect()
}

fn index(a: &J) -> Option<usize> {
    a.get("index").and_then(J::as_u64).map(|v| v as usize)
}

fn strings(a: &J, k: &str) -> Vec<String> {
    a.get(k)
        .and_then(J::as_array)
        .map(|v| {
            v.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn role(name: &str) -> Result<Option<Role>, String> {
    if name.is_empty() {
        return Ok(None);
    }
    serde_json::from_value(json!(name))
        .map(Some)
        .map_err(|_| format!("unknown role `{name}`"))
}

fn node_json(doc: &Doc, n: &Node, depth: usize, fields: &BTreeSet<String>) -> J {
    let mut o = json!({"id": n.id, "name": n.name});
    if !matches!(n.kind, NodeKind::Frame) {
        o["type"] = json!(n.kind.name());
    }
    if let Some(r) = n.role {
        o["role"] = json!(r);
    }
    if let Some(t) = n.kind.text() {
        o["text"] = json!(if t.chars().count() > 120 {
            format!("{}…", t.chars().take(120).collect::<String>())
        } else {
            t
        });
    }
    if let NodeKind::Instance {
        component, variant, ..
    } = &n.kind
    {
        o["component"] = json!(component);
        if !variant.is_empty() {
            o["variant"] = json!(variant);
        }
    }
    if fields.contains("style") && !n.style.is_empty() {
        o["style"] = json!(n.style);
    }
    if fields.contains("modes") && !n.modes.is_empty() {
        o["modes"] = json!(n.modes);
    }
    if fields.contains("props") && !n.props.is_empty() {
        o["props"] = json!(n.props);
    }
    if fields.contains("order") {
        o["order"] = json!(n.order);
    }
    let kids = doc.children(Some(n.id));
    if !kids.is_empty() {
        if depth == 0 {
            o["children_count"] = json!(kids.len());
        } else {
            o["children"] = J::Array(
                kids.iter()
                    .filter_map(|c| doc.node(*c))
                    .map(|c| node_json(doc, c, depth - 1, fields))
                    .collect(),
            );
        }
    }
    o
}

/// Builds pre-order nodes from `{type, name, text?, style?, role?, props?, children?}`.
fn spec_nodes(spec: &J, parent: Option<NodeId>, out: &mut Vec<Node>) -> Result<(), String> {
    let ty = s(spec, "type").unwrap_or(if spec.get("text").is_some() {
        "text"
    } else {
        "frame"
    });
    let name = s(spec, "name").unwrap_or(ty).to_string();
    let kind = match ty {
        "frame" => NodeKind::Frame,
        "page" => NodeKind::Page,
        "text" => NodeKind::Text {
            runs: vec![TextRun::plain(s(spec, "text").unwrap_or_default())],
        },
        "image" => NodeKind::Image {
            asset: s(spec, "asset").unwrap_or_default().into(),
            alt: s(spec, "alt").unwrap_or_default().into(),
        },
        "vector" => NodeKind::Vector {
            path: s(spec, "path").unwrap_or_default().into(),
            view_box: None,
        },
        "slot" => NodeKind::Slot { name: name.clone() },
        other => {
            return Err(format!(
                "unsupported node type `{other}` (use frame, text, image, vector, slot, page)"
            ));
        }
    };
    let mut n = Node::new(kind, name);
    n.parent = parent;
    if let Some(st) = spec.get("style") {
        n.style = Style::from_json(st)?;
    }
    if let Some(r) = s(spec, "role") {
        n.role = role(r)?;
    }
    if let Some(p) = spec.get("props").and_then(J::as_object) {
        n.props = p.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    }
    let id = n.id;
    out.push(n);
    for c in spec
        .get("children")
        .and_then(J::as_array)
        .into_iter()
        .flatten()
    {
        spec_nodes(c, Some(id), out)?;
    }
    Ok(())
}

fn css_patch(a: &J) -> Result<StylePatch, String> {
    let mut patch = StylePatch::default();
    if let Some(css) = a.get("css").and_then(J::as_object) {
        for (k, v) in css {
            let text = match v {
                J::String(s) => s.clone(),
                J::Number(n) => n.to_string(),
                other => return Err(format!("`{k}`: expected a CSS string, got {other}")),
            };
            patch
                .set
                .set_css(k, &text, &Braces)
                .map_err(|e| format!("`{k}`: {e}"))?;
        }
    }
    for k in strings(a, "unset") {
        patch.unset.push(
            StyleKey::from_css_name(&k).ok_or_else(|| format!("unknown CSS property `{k}`"))?,
        );
    }
    Ok(patch)
}

fn component_id(a: &J, k: &str) -> Result<ComponentId, String> {
    req(a, k)?.parse()
}

fn now() -> u64 {
    omarki_store::workspace::now_ms()
}

pub fn call(sess: &mut Session, name: &str, a: &J) -> R {
    let doc = &sess.editor.doc;
    match name {
        "get_tree" => {
            let depth = a.get("depth").and_then(J::as_u64).unwrap_or(3) as usize;
            let fields: BTreeSet<String> = strings(a, "fields").into_iter().collect();
            let roots = match opt_id(a, "root")? {
                Some(r) => vec![r],
                None => doc.pages(),
            };
            let out: Vec<J> = roots
                .iter()
                .filter_map(|r| doc.node(*r))
                .map(|n| node_json(doc, n, depth, &fields))
                .collect();
            Ok(json!({"nodes": out, "total_nodes": doc.len()}))
        }
        "get_node" => {
            let n = doc.node(id(a, "id")?).ok_or("no such node")?;
            let mut o = serde_json::to_value(n).map_err(|e| e.to_string())?;
            o["children"] = json!(doc.children(Some(n.id)));
            Ok(o)
        }
        "find" => {
            let q = s(a, "query").map(str::to_lowercase);
            let kind = s(a, "kind");
            let role_f = s(a, "role").map(role).transpose()?.flatten();
            let limit = a.get("limit").and_then(J::as_u64).unwrap_or(50) as usize;
            let hits: Vec<J> = doc
                .nodes()
                .filter(|n| {
                    q.as_ref().is_none_or(|q| {
                        n.name.to_lowercase().contains(q)
                            || n.kind.text().is_some_and(|t| t.to_lowercase().contains(q))
                    })
                })
                .filter(|n| kind.is_none_or(|k| n.kind.name() == k))
                .filter(|n| role_f.is_none_or(|r| n.role == Some(r)))
                .take(limit)
                .map(|n| json!([n.id, n.name, n.kind.name(), n.parent]))
                .collect();
            Ok(json!({"cols": ["id", "name", "type", "parent"], "rows": hits}))
        }
        "get_tokens" => {
            Ok(json!({"collections": doc.tokens.collections, "breakpoints": doc.breakpoints}))
        }
        "get_components" => Ok(json!({"components": doc.components().map(|c| json!({
            "id": c.id, "name": c.name, "axes": c.axes, "props": c.props, "variants": c.variants,
            "missing_variants": c.missing_variants(), "usages": doc.component_usages(c.id).len(),
        })).collect::<Vec<_>>()})),
        "get_layout" => {
            let root = id(a, "root")?;
            let width = a.get("width").and_then(J::as_f64).unwrap_or(1280.0) as f32;
            let r = layout(
                doc,
                root,
                width,
                None,
                &strings(a, "modes"),
                &ApproxText::default(),
            )
            .ok_or("cannot lay out that node")?;
            Ok(
                json!({"modes": r.modes, "cols": ["id", "name", "x", "y", "w", "h"], "rows": r.boxes.iter().map(|b| json!([b.source, b.name, b.x.round(), b.y.round(), b.w.round(), b.h.round()])).collect::<Vec<_>>(), "note": "text is measured with an average-advance estimate"}),
            )
        }
        "explain_node" => {
            let nid = id(a, "id")?;
            let n = doc.node(nid).ok_or("no such node")?;
            let history: Vec<J> = sess.editor.log().iter().filter(|e| e.op.touched().contains(&nid)).map(|e| json!({"seq": e.seq, "author": e.author, "label": e.label, "op": e.op.label()})).collect();
            let violations = sess.rules.lint(doc, Some(&BTreeSet::from([nid])));
            let entities = vec![n.name.to_lowercase()];
            let memories: Vec<J> = sess
                .memory
                .retrieve(&n.name, &sess.chain(), &entities, now(), 5)
                .into_iter()
                .map(|(f, sc)| json!({"fact": f.text, "scope": f.scope, "score": sc}))
                .collect();
            Ok(
                json!({"history": history, "rule_violations": violations, "waivers": n.waivers, "related_memories": memories, "rules_in_force": sess.rules.summary()}),
            )
        }
        "write_html" => {
            let parent = id(a, "parent")?;
            let r = from_html(req(a, "html")?, doc);
            let warnings = r.warnings.clone();
            let mut ops: Vec<Op> = Vec::new();
            for (name, col) in &r.tokens.collections {
                if !doc.tokens.collections.contains_key(name) {
                    ops.push(Op::SetCollection {
                        name: name.clone(),
                        collection: Some(col.clone()),
                    });
                }
            }
            for (n, w) in &r.breakpoints {
                if !doc.breakpoints.contains_key(n) {
                    ops.push(Op::SetBreakpoint {
                        name: n.clone(),
                        max_width: Some(*w),
                    });
                }
            }
            let count = r.nodes.len();
            let root = r.nodes.first().map(|n| n.id);
            ops.push(r.into_op(doc, Some(parent), index(a)));
            let mut out = sess.write("write_html", ops)?;
            out["root"] = json!(root);
            out["nodes"] = json!(count);
            out["warnings"] = json!(warnings);
            Ok(out)
        }
        "insert" => {
            let parent = opt_id(a, "parent")?;
            let mut nodes = Vec::new();
            spec_nodes(a.get("node").ok_or("missing `node`")?, None, &mut nodes)?;
            if parent.is_none() {
                nodes[0].kind = NodeKind::Page;
            }
            let root = nodes[0].id;
            for n in &mut nodes {
                n.created_by = Some(sess.author.clone());
            }
            let op = build::insert(doc, parent, index(a), nodes);
            let mut out = sess.write("insert", vec![op])?;
            out["root"] = json!(root);
            Ok(out)
        }
        "set_style" => {
            let patch = css_patch(a)?;
            let mode = s(a, "mode").map(str::to_string);
            let ops = ids(a, "ids")?
                .into_iter()
                .map(|id| Op::SetStyle {
                    id,
                    mode: mode.clone(),
                    patch: patch.clone(),
                })
                .collect();
            sess.write("set_style", ops)
        }
        "set_text" => {
            let nid = id(a, "id")?;
            let n = doc.node(nid).ok_or("no such node")?;
            if !matches!(n.kind, NodeKind::Text { .. }) {
                return Err("not a text node".into());
            }
            sess.write(
                "set_text",
                vec![Op::SetKind {
                    id: nid,
                    kind: NodeKind::Text {
                        runs: vec![TextRun::plain(req(a, "text")?)],
                    },
                }],
            )
        }
        "set_props" => {
            let nid = id(a, "id")?;
            let mut ops = Vec::new();
            if let Some(n) = s(a, "name") {
                ops.push(Op::SetName {
                    id: nid,
                    name: n.into(),
                });
            }
            if let Some(r) = s(a, "role") {
                ops.push(Op::SetRole {
                    id: nid,
                    role: role(r)?,
                });
            }
            for (k, v) in a.get("props").and_then(J::as_object).into_iter().flatten() {
                ops.push(Op::SetProp {
                    id: nid,
                    key: k.clone(),
                    value: (!v.is_null()).then(|| v.clone()),
                });
            }
            sess.write("set_props", ops)
        }
        "move" => {
            let op = build::move_to(doc, id(a, "id")?, Some(id(a, "parent")?), index(a));
            sess.write("move", vec![op])
        }
        "delete" => {
            let ops = ids(a, "ids")?
                .into_iter()
                .map(|id| Op::Delete { id })
                .collect();
            sess.write("delete", ops)
        }
        "duplicate" => {
            let nid = id(a, "id")?;
            let n = doc.node(nid).ok_or("no such node")?;
            let mut nodes = build::clone_subtree(doc, nid);
            let pos = doc
                .children(n.parent)
                .iter()
                .position(|c| *c == nid)
                .map(|p| p + 1);
            let root = nodes[0].id;
            nodes[0].name = format!("{} copy", n.name);
            let op = build::insert(doc, n.parent, pos, nodes);
            let mut out = sess.write("duplicate", vec![op])?;
            out["root"] = json!(root);
            Ok(out)
        }
        "create_component" => {
            let cid = ComponentId::new();
            let variants: Vec<Variant> = a
                .get("variants")
                .and_then(J::as_array)
                .ok_or("missing `variants`")?
                .iter()
                .map(|v| -> Result<Variant, String> {
                    let root = id(v, "root")?;
                    doc.node(root).ok_or_else(|| format!("no node {root}"))?;
                    let values = v
                        .get("values")
                        .map(|x| serde_json::from_value(x.clone()))
                        .transpose()
                        .map_err(|e| e.to_string())?
                        .unwrap_or_default();
                    Ok(Variant { values, root })
                })
                .collect::<Result<_, _>>()?;
            let mut axes: Vec<Axis> = match a.get("axes").and_then(J::as_object) {
                Some(o) => o
                    .iter()
                    .map(|(k, v)| Axis {
                        name: k.clone(),
                        values: v
                            .as_array()
                            .map(|x| {
                                x.iter()
                                    .filter_map(|s| s.as_str().map(str::to_string))
                                    .collect()
                            })
                            .unwrap_or_default(),
                    })
                    .collect(),
                None => vec![],
            };
            if axes.is_empty() {
                let mut seen: BTreeMap<String, Vec<String>> = BTreeMap::new();
                for v in &variants {
                    for (k, val) in &v.values {
                        let e = seen.entry(k.clone()).or_default();
                        if !e.contains(val) {
                            e.push(val.clone());
                        }
                    }
                }
                axes = seen
                    .into_iter()
                    .map(|(name, values)| Axis { name, values })
                    .collect();
            }
            let set = ComponentSet {
                id: cid,
                name: req(a, "name")?.into(),
                axes,
                props: vec![],
                variants,
                description: s(a, "description").unwrap_or_default().into(),
                tags: vec![],
            };
            let mut out = sess.write(
                "create_component",
                vec![Op::SetComponent {
                    id: cid,
                    set: Some(set),
                }],
            )?;
            out["component"] = json!(cid);
            Ok(out)
        }
        "add_variant" => {
            let cid = component_id(a, "component")?;
            let mut set = doc.component(cid).ok_or("no such component")?.clone();
            let values: BTreeMap<String, String> =
                serde_json::from_value(a.get("values").cloned().unwrap_or(J::Null))
                    .map_err(|e| e.to_string())?;
            for (k, v) in &values {
                match set.axes.iter_mut().find(|ax| &ax.name == k) {
                    Some(ax) if !ax.values.contains(v) => ax.values.push(v.clone()),
                    Some(_) => {}
                    None => set.axes.push(Axis {
                        name: k.clone(),
                        values: vec![v.clone()],
                    }),
                }
            }
            set.variants.push(Variant {
                values,
                root: id(a, "root")?,
            });
            sess.write(
                "add_variant",
                vec![Op::SetComponent {
                    id: cid,
                    set: Some(set),
                }],
            )
        }
        "instantiate" => {
            let cid = component_id(a, "component")?;
            let set = doc.component(cid).ok_or("no such component")?;
            let variant = a
                .get("variant")
                .map(|v| serde_json::from_value(v.clone()))
                .transpose()
                .map_err(|e| e.to_string())?
                .unwrap_or_default();
            let props = a
                .get("props")
                .and_then(J::as_object)
                .map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                .unwrap_or_default();
            let inst = Node::new(
                NodeKind::Instance {
                    component: cid,
                    variant,
                    props,
                    overrides: vec![],
                },
                set.name.clone(),
            );
            let nid = inst.id;
            let op = build::insert(doc, Some(id(a, "parent")?), index(a), vec![inst]);
            let mut out = sess.write("instantiate", vec![op])?;
            out["root"] = json!(nid);
            Ok(out)
        }
        "set_tokens" => {
            let mut ops = Vec::new();
            let mut tokens = doc.tokens.clone();
            let modes: BTreeMap<String, Vec<String>> = a
                .get("modes")
                .map(|m| serde_json::from_value(m.clone()))
                .transpose()
                .map_err(|e| e.to_string())?
                .unwrap_or_default();
            for t in a
                .get("tokens")
                .and_then(J::as_array)
                .ok_or("missing `tokens`")?
            {
                let path = req(t, "path")?;
                let (c, _) = path
                    .split_once('.')
                    .ok_or("token paths look like collection.name")?;
                if !tokens.collections.contains_key(c) {
                    let m: Vec<&str> = modes
                        .get(c)
                        .map(|v| v.iter().map(String::as_str).collect())
                        .unwrap_or_else(|| vec!["default"]);
                    let col = omarki_core::Collection::new(&m);
                    tokens.collections.insert(c.into(), col.clone());
                    ops.push(Op::SetCollection {
                        name: c.into(),
                        collection: Some(col),
                    });
                }
                let ty: Option<TokenType> = t
                    .get("type")
                    .map(|x| serde_json::from_value(x.clone()))
                    .transpose()
                    .map_err(|e| format!("type: {e}"))?;
                let value = match t.get("value") {
                    Some(J::String(v)) => Some(v.clone()),
                    Some(J::Number(n)) => Some(n.to_string()),
                    Some(J::Null) | None => None,
                    Some(other) => return Err(format!("{path}: bad value {other}")),
                };
                tokens
                    .set(path, s(t, "mode"), value.clone(), ty)
                    .map_err(|e| format!("{path}: {e}"))?;
                ops.push(Op::SetToken {
                    path: path.into(),
                    mode: s(t, "mode").map(str::to_string),
                    value,
                    ty,
                });
            }
            sess.write("set_tokens", ops)
        }
        "derive_dark_mode" => {
            let c = req(a, "collection")?;
            let mut col_tokens = Tokens {
                collections: doc.tokens.collections.clone(),
            };
            let n = col_tokens
                .derive_dark_mode(c, req(a, "from")?, req(a, "to")?)
                .map_err(|e| e.to_string())?;
            let col = col_tokens.collections.remove(c).expect("exists");
            let mut out = sess.write(
                "derive_dark_mode",
                vec![Op::SetCollection {
                    name: c.into(),
                    collection: Some(col),
                }],
            )?;
            out["derived"] = json!(n);
            Ok(out)
        }
        "begin" => {
            if sess.open_txn.is_some() {
                return Err("a transaction is already open; commit or roll back first".into());
            }
            let txn = sess.editor.begin(sess.author.clone(), req(a, "label")?);
            sess.open_txn = Some(txn);
            Ok(json!({"txn": txn}))
        }
        "commit" => {
            let txn = sess.open_txn.take().ok_or("no open transaction")?;
            match sess.editor.commit(txn) {
                Ok(r) => {
                    sess.persist()?;
                    Ok(json!({"committed": r.txn, "ops": r.ops, "warnings": r.warnings}))
                }
                Err(e) => Err(format!("{e}. The transaction was rolled back.")),
            }
        }
        "rollback" => {
            let txn = sess.open_txn.take().ok_or("no open transaction")?;
            let n = sess.editor.rollback(txn).map_err(|e| e.to_string())?;
            Ok(json!({"rolled_back_ops": n}))
        }
        "search_library" => {
            let ws = sess.workspace.as_ref().ok_or("no workspace")?;
            Ok(
                json!({"items": ws.search(req(a, "query")?).into_iter().take(20).map(|(it, sc)| json!({
                "id": it.id, "name": it.name, "tags": it.tags, "description": it.description, "score": sc,
                "type": match it.payload { LibraryPayload::Snippet { .. } => "snippet", LibraryPayload::Component { .. } => "component", LibraryPayload::System { .. } => "system" },
            })).collect::<Vec<_>>()}),
            )
        }
        "save_to_library" => {
            if !sess.grants.library {
                return Err("library writes need the library grant".into());
            }
            let payload = match (opt_id(a, "node")?, s(a, "component")) {
                (_, Some(c)) => component_from(doc, c.parse()?).ok_or("no such component")?,
                (Some(n), None) => snippet_from(doc, n).ok_or("no such node")?,
                (None, None) => return Err("give `node` or `component`".into()),
            };
            let ws = sess.workspace.as_ref().ok_or("no workspace")?;
            let item = ws
                .save_item(
                    req(a, "name")?,
                    strings(a, "tags"),
                    s(a, "description").unwrap_or_default(),
                    payload,
                )
                .map_err(|e| e.to_string())?;
            Ok(json!({"saved": item.id}))
        }
        "insert_from_library" => {
            let ws = sess.workspace.as_ref().ok_or("no workspace")?;
            let item = ws.item(req(a, "item")?).ok_or("no such library item")?;
            let (ops, root) = insert_ops(doc, &item, id(a, "parent")?, index(a))?;
            let mut out = sess.write("insert_from_library", ops)?;
            out["root"] = json!(root);
            Ok(out)
        }
        "import_design_system" => {
            let tokens = if let Some(t) = a.get("tokens_json") {
                Tokens::from_w3c(t).map_err(|e| e.to_string())?
            } else if let Some(h) = s(a, "html") {
                let wrapped = if h.contains("<style") {
                    h.to_string()
                } else {
                    format!("<style>{h}</style>")
                };
                from_html(&wrapped, &Doc::new("scratch")).tokens
            } else {
                return Err("give `tokens_json` or `html`".into());
            };
            let count: usize = tokens.collections.values().map(|c| c.tokens.len()).sum();
            let ops: Vec<Op> = tokens
                .collections
                .iter()
                .map(|(n, c)| Op::SetCollection {
                    name: n.clone(),
                    collection: Some(c.clone()),
                })
                .collect();
            let mut out = sess.write("import_design_system", ops)?;
            if let Some(name) = s(a, "save_as") {
                if !sess.grants.library {
                    return Err(
                        "tokens imported, but saving to the library needs the library grant".into(),
                    );
                }
                let ws = sess.workspace.as_ref().ok_or("no workspace")?;
                let item = ws
                    .save_item(
                        name,
                        vec!["design-system".into()],
                        "",
                        LibraryPayload::System {
                            tokens,
                            breakpoints: sess.editor.doc.breakpoints.clone(),
                        },
                    )
                    .map_err(|e| e.to_string())?;
                out["library_item"] = json!(item.id);
            }
            out["tokens"] = json!(count);
            Ok(out)
        }
        "get_context" => {
            let budget = a.get("budget").and_then(J::as_u64).unwrap_or(1200) as usize;
            let mut rules = sess.rules.prose_block();
            let summary = sess.rules.summary();
            if !summary.is_empty() {
                rules.push_str("\n## Enforced checks\n");
                for l in summary {
                    rules.push_str(&format!("- {l}\n"));
                }
            }
            let chain = sess.chain();
            let ctx = sess.memory.context(
                req(a, "task")?,
                &chain,
                &strings(a, "entities"),
                &rules,
                budget,
                now(),
            );
            sess.persist()?;
            Ok(json!({"context": ctx.text, "tokens": ctx.tokens, "truncated": ctx.truncated}))
        }
        "remember" => {
            if !sess.grants.memory {
                return Err("memory writes need the memory grant".into());
            }
            let scope: Scope = match s(a, "scope") {
                Some(x) => x.parse()?,
                None => sess.default_scope(),
            };
            if !sess.chain().contains(&scope) {
                return Err(format!("scope {scope} is outside this session"));
            }
            let by = sess.author.key();
            let fid = sess.memory.propose(
                req(a, "fact")?,
                scope,
                strings(a, "entities"),
                Source::Chat { by },
                0.6,
                now(),
            );
            sess.persist()?;
            let f = sess.memory.get(fid).expect("just proposed");
            Ok(
                json!({"proposed": fid, "status": f.status, "contradicts": f.contradicts, "note": "waiting for human review"}),
            )
        }
        "get_rules" => Ok(json!({"checks": sess.rules.rules, "prose": sess.rules.prose_block()})),
        "lint" => {
            let only = opt_id(a, "root")?.map(|r| BTreeSet::from([r]));
            let v = sess.rules.lint(doc, only.as_ref());
            Ok(json!({"violations": v, "count": v.len()}))
        }
        "fix_all" => {
            let only = opt_id(a, "root")?.map(|r| BTreeSet::from([r]));
            let ops = sess.rules.fixes(doc, only.as_ref());
            if ops.is_empty() {
                return Ok(json!({"fixed": 0}));
            }
            let n = ops.len();
            let mut out = sess.write("fix_all", ops)?;
            out["fixed"] = json!(n);
            Ok(out)
        }
        "a11y_audit" => {
            let root = id(a, "root")?;
            let set = BTreeSet::from([root]);
            let checks = ["min-contrast", "min-tap-target", "avatar"];
            let v: Vec<_> = sess
                .rules
                .lint(doc, Some(&set))
                .into_iter()
                .filter(|x| checks.contains(&x.rule.as_str()))
                .collect();
            let unlabeled: Vec<J> = doc
                .subtree(root)
                .into_iter()
                .filter_map(|i| doc.node(i))
                .filter(|n| {
                    matches!(&n.kind, NodeKind::Image { alt, .. } if alt.is_empty())
                        && n.role != Some(Role::Icon)
                })
                .map(|n| json!({"id": n.id, "issue": "image without alt text"}))
                .collect();
            let headings: Vec<u8> = doc
                .subtree(root)
                .into_iter()
                .filter_map(|i| doc.node(i)?.role)
                .filter_map(|r| match r {
                    Role::Heading1 => Some(1),
                    Role::Heading2 => Some(2),
                    Role::Heading3 => Some(3),
                    Role::Heading4 => Some(4),
                    _ => None,
                })
                .collect();
            let skips = headings.windows(2).filter(|w| w[1] > w[0] + 1).count();
            let sweep = responsive_sweep(
                doc,
                root,
                &[320.0, 390.0, 768.0, 1024.0, 1440.0],
                &ApproxText::default(),
            );
            Ok(json!({
                "violations": v,
                "images_without_alt": unlabeled,
                "heading_level_skips": skips,
                "has_h1": headings.contains(&1),
                "overflow_by_width": sweep.into_iter().filter(|(_, i)| !i.is_empty()).map(|(w, i)| json!({"width": w, "parent_child": i})).collect::<Vec<_>>(),
            }))
        }
        "export_html" => {
            if !sess.grants.export {
                return Err("export needs the export grant".into());
            }
            let opts = ExportOptions {
                keep_ids: a.get("keep_ids").and_then(J::as_bool).unwrap_or(false),
                ..Default::default()
            };
            let b = to_html(doc, id(a, "root")?, &opts).ok_or("no such node")?;
            Ok(json!({"html": b.html}))
        }
        "export_react" => {
            if !sess.grants.export {
                return Err("export needs the export grant".into());
            }
            let (file, jsx, css) = react_component(doc, id(a, "root")?).ok_or("no such node")?;
            Ok(json!({"file": file, "jsx": jsx, "css": css}))
        }
        "export_tokens" => {
            if !sess.grants.export {
                return Err("export needs the export grant".into());
            }
            Ok(json!({"w3c": doc.tokens.to_w3c(), "css": omarki_html::tokens_css(doc)}))
        }
        "history" => {
            let limit = a.get("limit").and_then(J::as_u64).unwrap_or(30) as usize;
            let node = opt_id(a, "node")?;
            let entries: Vec<J> = sess
                .editor
                .log()
                .iter()
                .rev()
                .filter(|e| node.is_none_or(|n| e.op.touched().contains(&n)))
                .take(limit)
                .map(|e| json!({"seq": e.seq, "txn": e.txn, "author": e.author, "label": e.label, "op": e.op.label(), "ids": e.op.touched(), "at_ms": e.at_ms}))
                .collect();
            Ok(json!({"entries": entries}))
        }
        other => Err(format!("unknown tool `{other}`")),
    }
}
