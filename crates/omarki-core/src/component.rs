use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::id::{ComponentId, NodeId};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Axis {
    pub name: String,
    pub values: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PropKind {
    /// Replaces the text of `target`.
    Text { target: NodeId },
    /// Shows or hides `target`.
    Boolean { target: NodeId },
    /// Sets a numeric prop exposed to data binding.
    Number,
    /// Fills a slot node.
    Slot { target: NodeId },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PropDef {
    pub name: String,
    #[serde(flatten)]
    pub kind: PropKind,
    #[serde(default)]
    pub default: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    pub values: BTreeMap<String, String>,
    /// Root node of this variant's subtree, living in the document like any other node.
    pub root: NodeId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComponentSet {
    pub id: ComponentId,
    pub name: String,
    #[serde(default)]
    pub axes: Vec<Axis>,
    #[serde(default)]
    pub props: Vec<PropDef>,
    pub variants: Vec<Variant>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl ComponentSet {
    /// Best match for the requested axis values; unspecified axes fall back to each axis's first value.
    pub fn pick(&self, want: &BTreeMap<String, String>) -> Option<&Variant> {
        let mut full = BTreeMap::new();
        for a in &self.axes {
            let v = want.get(&a.name).or_else(|| a.values.first());
            if let Some(v) = v {
                full.insert(a.name.clone(), v.clone());
            }
        }
        self.variants.iter().max_by_key(|v| {
            full.iter()
                .filter(|(k, val)| v.values.get(*k) == Some(val))
                .count()
        })
    }

    pub fn missing_variants(&self) -> Vec<BTreeMap<String, String>> {
        let mut combos: Vec<BTreeMap<String, String>> = vec![BTreeMap::new()];
        for a in &self.axes {
            combos = combos
                .into_iter()
                .flat_map(|c| {
                    a.values.iter().map(move |v| {
                        let mut c = c.clone();
                        c.insert(a.name.clone(), v.clone());
                        c
                    })
                })
                .collect();
        }
        combos
            .into_iter()
            .filter(|c| !self.variants.iter().any(|v| &v.values == c))
            .collect()
    }
}
