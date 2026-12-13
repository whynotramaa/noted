use std::collections::BTreeMap;

use serde::Serialize;

use crate::component::PropKind;
use crate::doc::Doc;
use crate::id::{ComponentId, NodeId};
use crate::node::{NodeKind, Override, Role, TextRun};
use crate::style::Style;

/// A node with instances and repeaters expanded. `key` is unique in the tree; `source` is the doc node it came from.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RNode {
    pub key: String,
    pub source: NodeId,
    pub name: String,
    pub kind: NodeKind,
    pub style: Style,
    pub modes: BTreeMap<String, Style>,
    pub role: Option<Role>,
    pub props: BTreeMap<String, serde_json::Value>,
    pub component: Option<ComponentId>,
    pub children: Vec<RNode>,
}

impl RNode {
    /// Base style with the given modes layered on, in order.
    pub fn effective_style(&self, modes: &[String]) -> Style {
        let mut s = self.style.clone();
        for m in modes {
            if let Some(o) = self.modes.get(m) {
                s.merge(o);
            }
        }
        s
    }

    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a RNode)) {
        f(self);
        for c in &self.children {
            c.walk(f);
        }
    }

    pub fn count(&self) -> usize {
        1 + self.children.iter().map(RNode::count).sum::<usize>()
    }
}

pub struct Resolver<'a> {
    doc: &'a Doc,
    max_depth: usize,
}

#[derive(Default, Clone)]
struct Patch {
    overrides: BTreeMap<NodeId, Override>,
}

impl<'a> Resolver<'a> {
    pub fn new(doc: &'a Doc) -> Self {
        Resolver { doc, max_depth: 24 }
    }

    pub fn resolve(&self, id: NodeId) -> Option<RNode> {
        self.node(id, &id.to_string(), &Patch::default(), &mut Vec::new())
    }

    fn node(
        &self,
        id: NodeId,
        key: &str,
        patch: &Patch,
        stack: &mut Vec<ComponentId>,
    ) -> Option<RNode> {
        let n = self.doc.node(id)?;
        let ov = patch.overrides.get(&id);
        if ov.and_then(|o| o.hidden) == Some(true) {
            return None;
        }
        if stack.len() > self.max_depth {
            return None;
        }
        match &n.kind {
            NodeKind::Instance {
                component,
                variant,
                props,
                overrides,
            } => {
                let mut r = self.instance(*component, variant, props, overrides, key, stack)?;
                r.source = id;
                r.name = n.name.clone();
                r.style.merge(&n.style);
                for (m, s) in &n.modes {
                    r.modes.entry(m.clone()).or_default().merge(s);
                }
                if let Some(o) = ov {
                    r.style.merge(&o.style);
                }
                if n.role.is_some() {
                    r.role = n.role;
                }
                r.props.extend(n.props.clone());
                Some(r)
            }
            NodeKind::Repeater {
                component,
                data,
                bind,
            } => {
                let mut children = Vec::new();
                for (i, record) in data.iter().enumerate() {
                    let props: BTreeMap<String, serde_json::Value> = bind
                        .iter()
                        .filter_map(|(prop, field)| {
                            record.get(field).map(|v| (prop.clone(), v.clone()))
                        })
                        .collect();
                    if let Some(c) = self.instance(
                        *component,
                        &BTreeMap::new(),
                        &props,
                        &[],
                        &format!("{key}/{i}"),
                        stack,
                    ) {
                        children.push(c);
                    }
                }
                Some(RNode {
                    key: key.to_string(),
                    source: id,
                    name: n.name.clone(),
                    kind: NodeKind::Frame,
                    style: n.style.clone(),
                    modes: n.modes.clone(),
                    role: n.role,
                    props: n.props.clone(),
                    component: None,
                    children,
                })
            }
            kind => {
                let mut style = n.style.clone();
                let mut kind = kind.clone();
                if let Some(o) = ov {
                    style.merge(&o.style);
                    if let (Some(text), NodeKind::Text { runs }) = (&o.text, &mut kind) {
                        *runs = text.clone();
                    }
                }
                let children = self
                    .doc
                    .children(Some(id))
                    .into_iter()
                    .filter_map(|c| {
                        let ck = if key.contains('/') {
                            format!("{key}/{c}")
                        } else {
                            c.to_string()
                        };
                        self.node(c, &ck, patch, stack)
                    })
                    .collect();
                Some(RNode {
                    key: key.to_string(),
                    source: id,
                    name: n.name.clone(),
                    kind,
                    style,
                    modes: n.modes.clone(),
                    role: n.role,
                    props: n.props.clone(),
                    component: None,
                    children,
                })
            }
        }
    }

    fn instance(
        &self,
        component: ComponentId,
        variant: &BTreeMap<String, String>,
        props: &BTreeMap<String, serde_json::Value>,
        overrides: &[Override],
        key: &str,
        stack: &mut Vec<ComponentId>,
    ) -> Option<RNode> {
        if stack.contains(&component) {
            return None;
        }
        let set = self.doc.component(component)?;
        let v = set.pick(variant)?;
        let mut patch = Patch {
            overrides: overrides.iter().map(|o| (o.target, o.clone())).collect(),
        };
        for def in &set.props {
            let value = props.get(&def.name).unwrap_or(&def.default);
            match &def.kind {
                PropKind::Text { target } => {
                    if let Some(s) = value.as_str() {
                        patch
                            .overrides
                            .entry(*target)
                            .or_insert_with(|| blank(*target))
                            .text = Some(vec![TextRun::plain(s)]);
                    }
                }
                PropKind::Boolean { target } => {
                    if value == &serde_json::Value::Bool(false) {
                        patch
                            .overrides
                            .entry(*target)
                            .or_insert_with(|| blank(*target))
                            .hidden = Some(true);
                    }
                }
                PropKind::Number | PropKind::Slot { .. } => {}
            }
        }
        stack.push(component);
        let inner_key = format!("{key}/{}", v.root);
        let mut r = self.node(v.root, &inner_key, &patch, stack);
        stack.pop();
        if let Some(r) = &mut r {
            r.key = key.to_string();
            r.component = Some(component);
            for (k, v) in props {
                r.props.insert(format!("prop.{k}"), v.clone());
            }
        }
        r
    }
}

fn blank(target: NodeId) -> Override {
    Override {
        target,
        style: Style::default(),
        text: None,
        hidden: None,
    }
}
