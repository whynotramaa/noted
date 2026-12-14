use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::css::*;

macro_rules! style_props {
    ($( $field:ident : $ty:ty => $css:literal, $variant:ident; )*) => {
        /// Typed CSS. Every field is exactly one CSS property; unset fields emit nothing.
        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        pub struct Style {
            $( #[serde(rename = $css, skip_serializing_if = "Option::is_none")] pub $field: Option<$ty>, )*
        }

        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum StyleKey { $( $variant, )* }

        impl StyleKey {
            pub const ALL: &'static [StyleKey] = &[ $( StyleKey::$variant, )* ];
            pub fn css_name(self) -> &'static str {
                match self { $( StyleKey::$variant => $css, )* }
            }
            pub fn from_css_name(name: &str) -> Option<Self> {
                match name { $( $css => Some(StyleKey::$variant), )* _ => None }
            }
        }

        impl Style {
            pub fn is_set(&self, k: StyleKey) -> bool {
                match k { $( StyleKey::$variant => self.$field.is_some(), )* }
            }
            pub fn copy_from(&mut self, k: StyleKey, other: &Style) {
                match k { $( StyleKey::$variant => self.$field = other.$field.clone(), )* }
            }
            pub fn clear(&mut self, k: StyleKey) {
                match k { $( StyleKey::$variant => self.$field = None, )* }
            }
            pub fn keys(&self) -> Vec<StyleKey> {
                let mut v = Vec::new();
                $( if self.$field.is_some() { v.push(StyleKey::$variant); } )*
                v
            }
            pub fn merge(&mut self, over: &Style) {
                $( if over.$field.is_some() { self.$field = over.$field.clone(); } )*
            }
            pub fn css_decls(&self, names: &dyn TokenNames) -> Vec<(&'static str, String)> {
                let mut v = Vec::new();
                $( if let Some(x) = &self.$field { v.push(($css, CssValue::to_css(x, names))); } )*
                v
            }
            pub fn get_css(&self, k: StyleKey, names: &dyn TokenNames) -> Option<String> {
                match k { $( StyleKey::$variant => self.$field.as_ref().map(|x| CssValue::to_css(x, names)), )* }
            }
            pub fn set_css(&mut self, name: &str, value: &str, names: &dyn TokenNames) -> Result<StyleKey, CssError> {
                match name {
                    $( $css => { self.$field = Some(<$ty as CssValue>::parse_css(value, names)?); Ok(StyleKey::$variant) } )*
                    _ => Err(CssError::UnknownProperty(name.to_string())),
                }
            }
        }
    };
}

style_props! {
    display: Display => "display", Display;
    position: Position => "position", Position;
    top: Value<Dim> => "top", Top;
    right: Value<Dim> => "right", Right;
    bottom: Value<Dim> => "bottom", Bottom;
    left: Value<Dim> => "left", Left;
    z_index: i32 => "z-index", ZIndex;
    width: Value<Dim> => "width", Width;
    height: Value<Dim> => "height", Height;
    min_width: Value<Dim> => "min-width", MinWidth;
    min_height: Value<Dim> => "min-height", MinHeight;
    max_width: Value<Dim> => "max-width", MaxWidth;
    max_height: Value<Dim> => "max-height", MaxHeight;
    aspect_ratio: f32 => "aspect-ratio", AspectRatio;
    flex_direction: FlexDirection => "flex-direction", FlexDirection;
    flex_wrap: FlexWrap => "flex-wrap", FlexWrap;
    justify_content: Justify => "justify-content", JustifyContent;
    align_items: Align => "align-items", AlignItems;
    align_self: Align => "align-self", AlignSelf;
    flex_grow: f32 => "flex-grow", FlexGrow;
    flex_shrink: f32 => "flex-shrink", FlexShrink;
    flex_basis: Value<Dim> => "flex-basis", FlexBasis;
    grid_template_columns: Tracks => "grid-template-columns", GridTemplateColumns;
    grid_template_rows: Tracks => "grid-template-rows", GridTemplateRows;
    grid_column: GridPlacement => "grid-column", GridColumn;
    grid_row: GridPlacement => "grid-row", GridRow;
    row_gap: Value<Dim> => "row-gap", RowGap;
    column_gap: Value<Dim> => "column-gap", ColumnGap;
    padding: Edges => "padding", Padding;
    margin: Edges => "margin", Margin;
    overflow: Overflow => "overflow", Overflow;
    background: Fills => "background", Background;
    border: Stroke => "border", Border;
    border_top: Stroke => "border-top", BorderTop;
    border_right: Stroke => "border-right", BorderRight;
    border_bottom: Stroke => "border-bottom", BorderBottom;
    border_left: Stroke => "border-left", BorderLeft;
    border_radius: Sides<Value<Dim>> => "border-radius", BorderRadius;
    box_shadow: Shadows => "box-shadow", BoxShadow;
    opacity: Value<f32> => "opacity", Opacity;
    mix_blend_mode: BlendMode => "mix-blend-mode", MixBlendMode;
    filter: Blur => "filter", Filter;
    backdrop_filter: Blur => "backdrop-filter", BackdropFilter;
    transform: Transform => "transform", Transform;
    color: Value<Color> => "color", Color;
    font_family: Value<FontFamily> => "font-family", FontFamily;
    font_size: Value<Dim> => "font-size", FontSize;
    font_weight: Value<FontWeight> => "font-weight", FontWeight;
    font_style: FontStyle => "font-style", FontStyle;
    line_height: Value<LineHeight> => "line-height", LineHeight;
    letter_spacing: Value<Dim> => "letter-spacing", LetterSpacing;
    text_align: TextAlign => "text-align", TextAlign;
    text_decoration: TextDecoration => "text-decoration", TextDecoration;
    text_transform: TextTransform => "text-transform", TextTransform;
    cursor: Cursor => "cursor", Cursor;
}

impl Serialize for StyleKey {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.css_name())
    }
}

impl<'de> Deserialize<'de> for StyleKey {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        StyleKey::from_css_name(&s)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown CSS property `{s}`")))
    }
}

impl Style {
    pub fn is_empty(&self) -> bool {
        self.keys().is_empty()
    }

    pub fn from_json(v: &serde_json::Value) -> Result<Style, String> {
        serde_json::from_value(v.clone()).map_err(|e| e.to_string())
    }

    /// Token paths referenced anywhere in this style.
    pub fn token_refs(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (_, css) in self.css_decls(&Braces) {
            let mut rest = css.as_str();
            while let Some(start) = rest.find('{') {
                let Some(end) = rest[start..].find('}') else {
                    break;
                };
                out.push(rest[start + 1..start + end].to_string());
                rest = &rest[start + end + 1..];
            }
        }
        out
    }

    /// Every literal colour value, with the property it sits in.
    pub fn literal_colors(&self) -> Vec<(StyleKey, Color)> {
        let mut out = Vec::new();
        let mut push = |k: StyleKey, v: &Value<Color>| {
            if let Value::Literal(c) = v {
                out.push((k, *c));
            }
        };
        if let Some(c) = &self.color {
            push(StyleKey::Color, c);
        }
        for (k, b) in [
            (StyleKey::Border, &self.border),
            (StyleKey::BorderTop, &self.border_top),
            (StyleKey::BorderRight, &self.border_right),
            (StyleKey::BorderBottom, &self.border_bottom),
            (StyleKey::BorderLeft, &self.border_left),
        ] {
            if let Some(b) = b
                && b.style != BorderStyle::None
            {
                push(k, &b.color);
            }
        }
        if let Some(Fills(fills)) = &self.background {
            for p in fills {
                match p {
                    Paint::Solid(c) => push(StyleKey::Background, c),
                    Paint::Linear { stops, .. }
                    | Paint::Radial { stops }
                    | Paint::Conic { stops, .. } => {
                        for s in stops {
                            push(StyleKey::Background, &s.color);
                        }
                    }
                    Paint::Image { .. } => {}
                }
            }
        }
        if let Some(Shadows(sh)) = &self.box_shadow {
            for s in sh {
                push(StyleKey::BoxShadow, &s.color);
            }
        }
        out
    }

    /// Every literal pixel length used for spacing (padding, margin, gaps).
    pub fn literal_spacing(&self) -> Vec<(StyleKey, f32)> {
        let mut out = Vec::new();
        let mut one = |k: StyleKey, v: &Value<Dim>| {
            if let Value::Literal(d) = v
                && let Some(px) = d.px()
            {
                out.push((k, px));
            }
        };
        if let Some(p) = &self.padding {
            p.iter().for_each(|v| one(StyleKey::Padding, v));
        }
        if let Some(m) = &self.margin {
            m.iter().for_each(|v| one(StyleKey::Margin, v));
        }
        if let Some(g) = &self.row_gap {
            one(StyleKey::RowGap, g);
        }
        if let Some(g) = &self.column_gap {
            one(StyleKey::ColumnGap, g);
        }
        out
    }
}

/// A partial style change: `set` overwrites keys, `unset` removes them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StylePatch {
    #[serde(default, skip_serializing_if = "is_empty_boxed")]
    pub set: Box<Style>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unset: Vec<StyleKey>,
}

/// Shorthands that expand exactly onto longhand fields. Anything else stays unknown on purpose.
pub const SHORTHANDS: &[&str] = &["gap", "flex", "inset", "flex-flow", "background-color"];

impl Style {
    /// The stroke on each side (top, right, bottom, left): the side's own, else `border`'s, as
    /// the cascade resolves them in a browser. `none` on a side removes it.
    pub fn side_strokes(&self) -> [Option<&Stroke>; 4] {
        [
            &self.border_top,
            &self.border_right,
            &self.border_bottom,
            &self.border_left,
        ]
        .map(|s| {
            s.as_ref()
                .or(self.border.as_ref())
                .filter(|s| s.style != BorderStyle::None)
        })
    }

    /// The fields a property name sets: itself for a longhand, its parts for a supported shorthand.
    pub fn longhands(name: &str) -> Option<Vec<StyleKey>> {
        use StyleKey::*;
        Some(match name {
            "gap" => vec![RowGap, ColumnGap],
            "flex" => vec![FlexGrow, FlexShrink, FlexBasis],
            "inset" => vec![Top, Right, Bottom, Left],
            "flex-flow" => vec![FlexDirection, FlexWrap],
            "background-color" => vec![Background],
            n => vec![StyleKey::from_css_name(n)?],
        })
    }

    /// Like `set_css`, but also takes the shorthands in `SHORTHANDS`. All parts are set, or none.
    pub fn apply_css(
        &mut self,
        name: &str,
        value: &str,
        names: &dyn TokenNames,
    ) -> Result<Vec<StyleKey>, CssError> {
        let parts: Vec<String> = split_top(value.trim(), ' ')
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect();
        let bad = || CssError::Invalid("shorthand", format!("{name}: {value}"));
        let mut t = Style::default();
        let set = |t: &mut Style, k: &str, v: &str| t.set_css(k, v, names);
        match name {
            "gap" => match parts.as_slice() {
                [a] => {
                    set(&mut t, "row-gap", a)?;
                    set(&mut t, "column-gap", a)?;
                }
                [a, b] => {
                    set(&mut t, "row-gap", a)?;
                    set(&mut t, "column-gap", b)?;
                }
                _ => return Err(bad()),
            },
            "inset" => {
                let (top, right, bottom, left) = match parts.as_slice() {
                    [a] => (a, a, a, a),
                    [a, b] => (a, b, a, b),
                    [a, b, c] => (a, b, c, b),
                    [a, b, c, d] => (a, b, c, d),
                    _ => return Err(bad()),
                };
                set(&mut t, "top", top)?;
                set(&mut t, "right", right)?;
                set(&mut t, "bottom", bottom)?;
                set(&mut t, "left", left)?;
            }
            "flex" => {
                let num = |s: &str| s.parse::<f32>().is_ok();
                let (g, sh, b) = match parts.as_slice() {
                    [k] if k == "none" => ("0", "0", "auto"),
                    [k] if k == "auto" => ("1", "1", "auto"),
                    [k] if k == "initial" => ("0", "1", "auto"),
                    [g] if num(g) => (g.as_str(), "1", "0%"),
                    [b] => ("1", "1", b.as_str()),
                    [g, s] if num(g) && num(s) => (g.as_str(), s.as_str(), "0%"),
                    [g, b] if num(g) => (g.as_str(), "1", b.as_str()),
                    [g, s, b] => (g.as_str(), s.as_str(), b.as_str()),
                    _ => return Err(bad()),
                };
                set(&mut t, "flex-grow", g)?;
                set(&mut t, "flex-shrink", sh)?;
                set(&mut t, "flex-basis", b)?;
            }
            "flex-flow" => {
                if parts.is_empty() || parts.len() > 2 {
                    return Err(bad());
                }
                for p in &parts {
                    if set(&mut t, "flex-direction", p).is_err() {
                        set(&mut t, "flex-wrap", p)?;
                    }
                }
            }
            "background-color" => {
                set(&mut t, "background", value)?;
            }
            _ => return self.set_css(name, value, names).map(|k| vec![k]),
        }
        self.merge(&t);
        Ok(t.keys())
    }
}

#[allow(clippy::borrowed_box)]
fn is_empty_boxed(s: &Box<Style>) -> bool {
    s.is_empty()
}

impl StylePatch {
    pub fn set(style: Style) -> Self {
        StylePatch {
            set: Box::new(style),
            unset: vec![],
        }
    }

    pub fn keys(&self) -> Vec<StyleKey> {
        let mut k = self.set.keys();
        k.extend(self.unset.iter().copied());
        k.sort();
        k.dedup();
        k
    }

    pub fn apply(&self, target: &mut Style) -> StylePatch {
        let inverse = self.inverse_against(target);
        for k in &self.unset {
            target.clear(*k);
        }
        target.merge(&self.set);
        inverse
    }

    pub fn inverse_against(&self, current: &Style) -> StylePatch {
        let mut inv = StylePatch::default();
        for k in self.keys() {
            if current.is_set(k) {
                inv.set.copy_from(k, current);
            } else {
                inv.unset.push(k);
            }
        }
        inv
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shorthands_expand_onto_longhands() {
        let mut s = Style::default();
        s.apply_css("gap", "8px {space.md}", &Braces).unwrap();
        assert_eq!(s.get_css(StyleKey::RowGap, &Braces).unwrap(), "8px");
        assert_eq!(
            s.get_css(StyleKey::ColumnGap, &Braces).unwrap(),
            "{space.md}"
        );
        s.apply_css("flex", "1", &Braces).unwrap();
        assert_eq!(s.get_css(StyleKey::FlexBasis, &Braces).unwrap(), "0%");
        s.apply_css("inset", "0 4px", &Braces).unwrap();
        assert_eq!(s.get_css(StyleKey::Left, &Braces).unwrap(), "4px");
        s.apply_css("flex-flow", "wrap column", &Braces).unwrap();
        assert_eq!(
            s.get_css(StyleKey::FlexDirection, &Braces).unwrap(),
            "column"
        );
        let before = s.clone();
        assert!(
            s.apply_css("inset", "1px 2px 3px 4px 5px", &Braces)
                .is_err()
        );
        assert!(s.apply_css("gap", "8px nonsense", &Braces).is_err());
        assert_eq!(s, before, "a bad shorthand sets nothing");
    }

    #[test]
    fn json_uses_css_property_names() {
        let s: Style = serde_json::from_value(serde_json::json!({
            "display": "flex",
            "padding": "8px {space.md}",
            "background": "{color.surface}",
            "border-radius": 12,
            "opacity": 0.9,
        }))
        .unwrap();
        assert_eq!(s.display, Some(Display::Flex));
        let back = serde_json::to_value(&s).unwrap();
        assert_eq!(back["padding"], "8px {space.md}");
        assert_eq!(back["border-radius"], "12px");
        assert_eq!(
            s.token_refs(),
            vec!["space.md".to_string(), "color.surface".to_string()]
        );
    }

    #[test]
    fn unknown_properties_are_rejected() {
        let r: Result<Style, _> = serde_json::from_value(serde_json::json!({"colour": "#fff"}));
        assert!(r.is_err());
    }

    #[test]
    fn patch_inverse_restores() {
        let mut s = Style {
            width: Some(Value::Literal(Dim::Px(10.0))),
            ..Default::default()
        };
        let original = s.clone();
        let patch = StylePatch {
            set: Box::new(Style {
                height: Some(Value::Literal(Dim::Auto)),
                ..Default::default()
            }),
            unset: vec![StyleKey::Width],
        };
        let inv = patch.apply(&mut s);
        assert!(s.width.is_none() && s.height.is_some());
        inv.apply(&mut s);
        assert_eq!(s, original);
    }
}
