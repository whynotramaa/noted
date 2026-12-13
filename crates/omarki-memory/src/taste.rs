//! Pairwise preference ranker over structural features. Image embeddings would add a second feature block; the
//! training loop does not change.

use std::collections::BTreeSet;

use omarki_core::css::{Dim, Paint, Value};
use omarki_core::{ActiveModes, Color, Doc, NodeId, NodeKind};
use serde::{Deserialize, Serialize};

pub const FEATURES: &[&str] = &[
    "bias",
    "log_nodes",
    "depth",
    "text_ratio",
    "radius",
    "padding",
    "distinct_colors",
    "token_ratio",
    "shadows",
    "gradients",
    "font_size",
    "dark_surface",
];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Features(pub Vec<f32>);

fn px(v: &Value<Dim>, doc: &Doc) -> Option<f32> {
    match v {
        Value::Literal(d) => d.px(),
        Value::Token(t) => doc.tokens.resolve_px(t, &ActiveModes::new()),
    }
}

impl Features {
    pub fn of(doc: &Doc, root: NodeId) -> Features {
        let ids = doc.subtree(root);
        let n = ids.len().max(1) as f32;
        let mut depth = 0usize;
        let (mut text, mut radius, mut pad, mut shadows, mut grads, mut font, mut fonts) =
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let (mut tokens, mut literals) = (0.0f32, 0.0f32);
        let mut colors: BTreeSet<String> = BTreeSet::new();
        let mut dark = 0.0;
        for id in &ids {
            let Some(node) = doc.node(*id) else { continue };
            depth = depth.max(doc.ancestors(*id).len());
            let s = &node.style;
            if matches!(node.kind, NodeKind::Text { .. }) {
                text += 1.0;
            }
            if let Some(r) = &s.border_radius {
                radius += r
                    .iter()
                    .filter_map(|v| px(v, doc))
                    .fold(0.0, f32::max)
                    .min(48.0);
            }
            if let Some(p) = &s.padding {
                pad += p.iter().filter_map(|v| px(v, doc)).sum::<f32>() / 4.0;
            }
            if let Some(sh) = &s.box_shadow {
                shadows += sh.0.len() as f32;
            }
            if let Some(f) = &s.background {
                for p in &f.0 {
                    match p {
                        Paint::Linear { .. } | Paint::Radial { .. } | Paint::Conic { .. } => {
                            grads += 1.0
                        }
                        Paint::Solid(Value::Literal(c)) if *id == root => {
                            dark = if c.relative_luminance() < 0.2 {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        Paint::Solid(Value::Token(t)) if *id == root => {
                            dark = doc
                                .tokens
                                .resolve_color(t, &ActiveModes::new())
                                .map(|c: Color| {
                                    if c.relative_luminance() < 0.2 {
                                        1.0
                                    } else {
                                        0.0
                                    }
                                })
                                .unwrap_or(0.0)
                        }
                        _ => {}
                    }
                }
            }
            if let Some(fs) = s.font_size.as_ref().and_then(|v| px(v, doc)) {
                font += fs;
                fonts += 1.0;
            }
            for (_, c) in s.literal_colors() {
                colors.insert(c.hex());
            }
            let refs = s.token_refs().len() as f32;
            tokens += refs;
            literals += s.keys().len() as f32 - refs.min(s.keys().len() as f32);
        }
        Features(vec![
            1.0,
            n.ln_1p() / 5.0,
            depth as f32 / 8.0,
            text / n,
            radius / n / 16.0,
            pad / n / 32.0,
            (colors.len() as f32).ln_1p() / 3.0,
            if tokens + literals > 0.0 {
                tokens / (tokens + literals)
            } else {
                0.0
            },
            (shadows / n).min(1.0),
            (grads / n).min(1.0),
            if fonts > 0.0 {
                font / fonts / 32.0
            } else {
                0.0
            },
            dark,
        ])
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TasteModel {
    pub weights: Vec<f32>,
    pub pairs_seen: u32,
    pub learning_rate: f32,
    pub l2: f32,
}

impl Default for TasteModel {
    fn default() -> Self {
        TasteModel {
            weights: vec![0.0; FEATURES.len()],
            pairs_seen: 0,
            learning_rate: 0.5,
            l2: 0.001,
        }
    }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

impl TasteModel {
    pub fn score(&self, f: &Features) -> f32 {
        self.weights.iter().zip(&f.0).map(|(w, x)| w * x).sum()
    }

    /// One Bradley-Terry SGD step on a (preferred, rejected) pair.
    pub fn learn(&mut self, preferred: &Features, rejected: &Features) {
        let diff: Vec<f32> = preferred
            .0
            .iter()
            .zip(&rejected.0)
            .map(|(a, b)| a - b)
            .collect();
        let p = sigmoid(self.weights.iter().zip(&diff).map(|(w, d)| w * d).sum());
        for (w, d) in self.weights.iter_mut().zip(&diff) {
            *w += self.learning_rate * ((1.0 - p) * d - self.l2 * *w);
        }
        self.pairs_seen += 1;
    }

    pub fn prob_prefers(&self, a: &Features, b: &Features) -> f32 {
        sigmoid(self.score(a) - self.score(b))
    }

    pub fn rank<'a, T>(&self, items: &'a [(T, Features)]) -> Vec<(&'a T, f32)> {
        let mut out: Vec<(&T, f32)> = items.iter().map(|(t, f)| (t, self.score(f))).collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1));
        out
    }

    pub fn explain(&self) -> Vec<(&'static str, f32)> {
        let mut v: Vec<(&str, f32)> = FEATURES
            .iter()
            .copied()
            .zip(self.weights.iter().copied())
            .skip(1)
            .collect();
        v.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        v
    }
}
