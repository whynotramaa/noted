//! Renderer-agnostic display list: everything a painter needs per box, with tokens resolved for the
//! active modes and inherited text properties applied. The desktop canvas paints exactly this.

use omarki_core::css::{
    Dim, FontStyle, Paint as Layer, TextAlign, TextDecoration, TextTransform, Value,
};
use omarki_core::{ActiveModes, Color, Doc, NodeKind, Style, TextRun};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Fill {
    Solid(Color),
    /// The first and last stops, and where they sit along the line (0 to 1).
    Linear {
        angle: f32,
        from: Color,
        to: Color,
        at: [f32; 2],
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PaintRun {
    pub text: String,
    pub color: Color,
    pub font_size: f32,
    pub weight: u16,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub family: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PaintText {
    pub runs: Vec<PaintRun>,
    pub line_height: f32,
    pub letter_spacing: f32,
    pub align: TextAlign,
    /// Byte offsets where lines after the first start, as the layout pass broke them. Painters
    /// follow these instead of wrapping again, so the canvas shows the lines layout measured.
    pub lines: Vec<usize>,
}

/// A box's stroke per side (top, right, bottom, left). A side with no stroke has width 0.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Border {
    pub widths: [f32; 4],
    pub colors: [Color; 4],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Paint {
    /// Bottom layer first.
    pub fills: Vec<Fill>,
    pub image: Option<String>,
    pub border: Option<Border>,
    /// Top-left, top-right, bottom-right, bottom-left.
    pub radius: [f32; 4],
    pub opacity: f32,
    pub shadows: Vec<Shadow>,
    pub clip: bool,
    /// Padding plus border per side (top, right, bottom, left): where content, and text, starts.
    pub inset: [f32; 4],
    pub text: Option<PaintText>,
}

/// Text properties that flow from parent to child, as in CSS.
#[derive(Clone, Debug)]
pub struct TextInherit {
    pub color: Color,
    pub family: Option<String>,
    pub weight: u16,
    pub italic: bool,
    pub align: TextAlign,
    pub decoration: TextDecoration,
    pub transform: TextTransform,
}

impl Default for TextInherit {
    fn default() -> Self {
        TextInherit {
            color: Color {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            family: None,
            weight: 400,
            italic: false,
            align: TextAlign::Start,
            decoration: TextDecoration::None,
            transform: TextTransform::None,
        }
    }
}

/// `text-transform` applied to a run's text. Layout measures and paint draws this same string.
pub(crate) fn transform(text: &str, t: TextTransform) -> String {
    match t {
        TextTransform::Uppercase => text.to_uppercase(),
        TextTransform::Lowercase => text.to_lowercase(),
        TextTransform::Capitalize => text
            .split(' ')
            .map(|w| {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" "),
        TextTransform::None => text.to_string(),
    }
}

pub(crate) struct Resolve<'a> {
    pub doc: &'a Doc,
    pub tmodes: &'a ActiveModes,
}

impl Resolve<'_> {
    pub fn color(&self, v: &Value<Color>) -> Option<Color> {
        match v {
            Value::Literal(c) => Some(*c),
            Value::Token(t) => self.doc.tokens.resolve_color(t, self.tmodes),
        }
    }

    fn px(&self, v: &Value<Dim>) -> Option<f32> {
        match v {
            Value::Literal(d) => d.px(),
            Value::Token(t) => {
                let raw = self.doc.tokens.resolve(t, self.tmodes).ok()?;
                <Dim as omarki_core::css::CssValue>::parse_css(&raw, &omarki_core::css::Braces)
                    .ok()?
                    .px()
            }
        }
    }

    fn f32(&self, v: &Value<f32>) -> Option<f32> {
        match v {
            Value::Literal(x) => Some(*x),
            Value::Token(t) => self.doc.tokens.resolve(t, self.tmodes).ok()?.parse().ok(),
        }
    }

    /// Applies a style's inheritable text properties on top of `inh`.
    pub fn inherit(&self, style: &Style, inh: &TextInherit) -> TextInherit {
        let mut next = inh.clone();
        if let Some(c) = style.color.as_ref().and_then(|c| self.color(c)) {
            next.color = c;
        }
        if let Some(Value::Literal(f)) = &style.font_family {
            next.family = Some(f.0.clone());
        }
        if let Some(Value::Literal(w)) = &style.font_weight {
            next.weight = w.0;
        }
        if let Some(fs) = style.font_style {
            next.italic = fs == FontStyle::Italic;
        }
        if let Some(a) = style.text_align {
            next.align = a;
        }
        if let Some(d) = style.text_decoration {
            next.decoration = d;
        }
        if let Some(t) = style.text_transform {
            next.transform = t;
        }
        next
    }

    pub fn paint(
        &self,
        kind: &NodeKind,
        style: &Style,
        inh: &TextInherit,
        font_size: f32,
        line_height: f32,
        letter_spacing: f32,
    ) -> Paint {
        let mut p = Paint {
            opacity: 1.0,
            ..Default::default()
        };
        if let Some(bg) = &style.background {
            for layer in bg.0.iter().rev() {
                match layer {
                    Layer::Solid(c) => p.fills.extend(self.color(c).map(Fill::Solid)),
                    Layer::Linear { angle, stops } => {
                        let first = stops.first().and_then(|s| self.color(&s.color));
                        let last = stops.last().and_then(|s| self.color(&s.color));
                        if let (Some(from), Some(to)) = (first, last) {
                            p.fills.push(if from == to {
                                Fill::Solid(from)
                            } else {
                                let pos = |s: Option<&omarki_core::css::Stop>, d: f32| {
                                    s.and_then(|s| s.at)
                                        .map_or(d, |a| (a / 100.0).clamp(0.0, 1.0))
                                };
                                Fill::Linear {
                                    angle: *angle,
                                    from,
                                    to,
                                    at: [pos(stops.first(), 0.0), pos(stops.last(), 1.0)],
                                }
                            });
                        }
                    }
                    Layer::Radial { stops } | Layer::Conic { stops, .. } => {
                        p.fills.extend(
                            stops
                                .first()
                                .and_then(|s| self.color(&s.color))
                                .map(Fill::Solid),
                        );
                    }
                    Layer::Image { asset, .. } => p.image = Some(asset.clone()),
                }
            }
        }
        if let NodeKind::Image { asset, .. } = kind {
            p.image = Some(asset.clone());
        }
        let sides = style.side_strokes().map(|b| {
            b.and_then(|b| Some((self.px(&b.width)?, self.color(&b.color)?)))
                .filter(|(w, _)| *w > 0.0)
        });
        if sides.iter().any(Option::is_some) {
            p.border = Some(Border {
                widths: sides.map(|s| s.map_or(0.0, |s| s.0)),
                colors: sides.map(|s| s.map_or(Color::TRANSPARENT, |s| s.1)),
            });
        }
        if let Some(r) = &style.border_radius {
            p.radius = [
                r.top.clone(),
                r.right.clone(),
                r.bottom.clone(),
                r.left.clone(),
            ]
            .map(|v| self.px(&v).unwrap_or(0.0));
        }
        if let Some(o) = style.opacity.as_ref().and_then(|o| self.f32(o)) {
            p.opacity = o.clamp(0.0, 1.0);
        }
        if let Some(sh) = &style.box_shadow {
            p.shadows =
                sh.0.iter()
                    .filter(|s| !s.inset)
                    .filter_map(|s| {
                        Some(Shadow {
                            x: s.x,
                            y: s.y,
                            blur: s.blur,
                            spread: s.spread,
                            color: self.color(&s.color)?,
                        })
                    })
                    .collect();
        }
        if let Some(pad) = &style.padding {
            p.inset =
                [&pad.top, &pad.right, &pad.bottom, &pad.left].map(|v| self.px(v).unwrap_or(0.0));
        }
        if let Some(b) = p.border {
            for (i, w) in b.widths.into_iter().enumerate() {
                p.inset[i] += w;
            }
        }
        p.clip = matches!(style.overflow, Some(o) if o != omarki_core::css::Overflow::Visible);
        if let NodeKind::Text { runs } = kind {
            let base = self.inherit(style, inh);
            p.text = Some(PaintText {
                runs: runs.iter().map(|r| self.run(r, &base, font_size)).collect(),
                line_height,
                letter_spacing,
                align: base.align,
                lines: Vec::new(),
            });
        }
        p
    }

    fn run(&self, r: &TextRun, base: &TextInherit, font_size: f32) -> PaintRun {
        let t = self.inherit(&r.style, base);
        let text = transform(&r.text, t.transform);
        PaintRun {
            text,
            color: t.color,
            font_size: r
                .style
                .font_size
                .as_ref()
                .and_then(|v| self.px(v))
                .unwrap_or(font_size),
            weight: t.weight,
            italic: t.italic,
            underline: t.decoration == TextDecoration::Underline,
            strike: t.decoration == TextDecoration::LineThrough,
            family: t.family,
        }
    }
}
