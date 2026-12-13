use std::collections::BTreeMap;

use serde::de::DeserializeOwned;

use crate::color::Color;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CssError {
    #[error("invalid {0} value: `{1}`")]
    Invalid(&'static str, String),
    #[error("unknown CSS property `{0}`")]
    UnknownProperty(String),
    #[error("unknown token `{0}`")]
    UnknownToken(String),
}

/// How token references are spelled: `{color.primary}` in the model and JSON, `var(--color-primary)` in exported CSS.
pub trait TokenNames {
    fn write(&self, path: &str) -> String;
    fn read(&self, s: &str) -> Option<String>;
}

pub struct Braces;

impl TokenNames for Braces {
    fn write(&self, path: &str) -> String {
        format!("{{{path}}}")
    }
    fn read(&self, s: &str) -> Option<String> {
        let inner = s.strip_prefix('{')?.strip_suffix('}')?;
        (!inner.is_empty() && !inner.contains(['{', '}', ' '])).then(|| inner.to_string())
    }
}

pub fn css_var_name(path: &str) -> String {
    let mut out = String::from("--");
    for ch in path.chars() {
        out.push(if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            ch
        } else {
            '-'
        });
    }
    out
}

/// Reads `var(--x)` back to a token path using the known token set.
#[derive(Default)]
pub struct CssVars {
    by_var: BTreeMap<String, String>,
}

impl CssVars {
    pub fn new<'a>(paths: impl IntoIterator<Item = &'a str>) -> Self {
        CssVars {
            by_var: paths
                .into_iter()
                .map(|p| (css_var_name(p), p.to_string()))
                .collect(),
        }
    }
}

impl TokenNames for CssVars {
    fn write(&self, path: &str) -> String {
        format!("var({})", css_var_name(path))
    }
    fn read(&self, s: &str) -> Option<String> {
        let inner = s.strip_prefix("var(")?.strip_suffix(')')?;
        let name = inner.split(',').next()?.trim();
        self.by_var
            .get(name)
            .cloned()
            .or_else(|| name.strip_prefix("--").map(|n| n.replace('-', ".")))
    }
}

pub trait CssValue: Sized {
    fn to_css(&self, names: &dyn TokenNames) -> String;
    fn parse_css(s: &str, names: &dyn TokenNames) -> Result<Self, CssError>;
}

pub(crate) fn fmt_num(v: f32) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { "0".into() } else { format!("{r}") }
}

pub(crate) fn parse_num(s: &str, what: &'static str) -> Result<f32, CssError> {
    let v: f32 = s
        .trim()
        .parse()
        .map_err(|_| CssError::Invalid(what, s.to_string()))?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(CssError::Invalid(what, s.to_string()))
    }
}

/// Splits on `sep` (or ASCII whitespace when `sep` is ' ') outside (), {} and quotes.
pub fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for ch in s.chars() {
        if let Some(q) = quote {
            cur.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                cur.push(ch);
            }
            '(' | '{' => {
                depth += 1;
                cur.push(ch);
            }
            ')' | '}' => {
                depth -= 1;
                cur.push(ch);
            }
            c if depth == 0
                && ((sep == ' ' && c.is_ascii_whitespace()) || (sep != ' ' && c == sep)) =>
            {
                if !cur.trim().is_empty() {
                    out.push(cur.trim().to_string());
                }
                cur.clear();
            }
            c => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value<T> {
    Token(String),
    Literal(T),
}

impl<T> Value<T> {
    pub fn token(&self) -> Option<&str> {
        match self {
            Value::Token(t) => Some(t),
            Value::Literal(_) => None,
        }
    }
    pub fn literal(&self) -> Option<&T> {
        match self {
            Value::Literal(v) => Some(v),
            Value::Token(_) => None,
        }
    }
}

impl<T> From<T> for Value<T> {
    fn from(v: T) -> Self {
        Value::Literal(v)
    }
}

impl<T: CssValue> CssValue for Value<T> {
    fn to_css(&self, names: &dyn TokenNames) -> String {
        match self {
            Value::Token(p) => names.write(p),
            Value::Literal(v) => v.to_css(names),
        }
    }
    fn parse_css(s: &str, names: &dyn TokenNames) -> Result<Self, CssError> {
        match names.read(s.trim()) {
            Some(p) => Ok(Value::Token(p)),
            None => T::parse_css(s, names).map(Value::Literal),
        }
    }
}

macro_rules! css_serde {
    ($($t:ty),* $(,)?) => {$(
        impl serde::Serialize for $t {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(&CssValue::to_css(self, &Braces))
            }
        }
        impl<'de> serde::Deserialize<'de> for $t {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                deserialize_css(d)
            }
        }
    )*};
}
#[allow(unused_imports)]
pub(crate) use css_serde;

pub(crate) fn deserialize_css<'de, D: serde::Deserializer<'de>, T: CssValue>(
    d: D,
) -> Result<T, D::Error> {
    let raw = <serde_json::Value as serde::Deserialize>::deserialize(d)?;
    let text = match raw {
        serde_json::Value::String(s) => s,
        serde_json::Value::Number(n) => n.to_string(),
        other => {
            return Err(serde::de::Error::custom(format!(
                "expected a CSS string, got {other}"
            )));
        }
    };
    T::parse_css(&text, &Braces).map_err(serde::de::Error::custom)
}

impl<T: CssValue> serde::Serialize for Value<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let text = self.to_css(&Braces);
        if let Value::Literal(_) = self {
            if let Ok(n) = text.parse::<i64>() {
                return s.serialize_i64(n);
            }
            if let Ok(n) = text.parse::<f64>()
                && n.is_finite()
                && !text.ends_with('.')
            {
                return s.serialize_f64(n);
            }
        }
        s.serialize_str(&text)
    }
}

impl<'de, T: CssValue> serde::Deserialize<'de> for Value<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        deserialize_css(d)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dim {
    Px(f32),
    Percent(f32),
    Rem(f32),
    Auto,
    FitContent,
    MinContent,
    MaxContent,
}

impl CssValue for Dim {
    fn to_css(&self, _: &dyn TokenNames) -> String {
        match self {
            Dim::Px(v) if *v == 0.0 => "0".into(),
            Dim::Px(v) => format!("{}px", fmt_num(*v)),
            Dim::Percent(v) => format!("{}%", fmt_num(*v)),
            Dim::Rem(v) => format!("{}rem", fmt_num(*v)),
            Dim::Auto => "auto".into(),
            Dim::FitContent => "fit-content".into(),
            Dim::MinContent => "min-content".into(),
            Dim::MaxContent => "max-content".into(),
        }
    }
    fn parse_css(s: &str, _: &dyn TokenNames) -> Result<Self, CssError> {
        let s = s.trim();
        Ok(match s {
            "auto" => Dim::Auto,
            "fit-content" => Dim::FitContent,
            "min-content" => Dim::MinContent,
            "max-content" => Dim::MaxContent,
            _ => {
                if let Some(v) = s.strip_suffix("px") {
                    Dim::Px(parse_num(v, "length")?)
                } else if let Some(v) = s.strip_suffix("rem") {
                    Dim::Rem(parse_num(v, "length")?)
                } else if let Some(v) = s.strip_suffix('%') {
                    Dim::Percent(parse_num(v, "length")?)
                } else {
                    Dim::Px(parse_num(s, "length")?)
                }
            }
        })
    }
}

impl Dim {
    pub fn px(&self) -> Option<f32> {
        match self {
            Dim::Px(v) => Some(*v),
            Dim::Rem(v) => Some(v * 16.0),
            _ => None,
        }
    }
}

impl CssValue for f32 {
    fn to_css(&self, _: &dyn TokenNames) -> String {
        fmt_num(*self)
    }
    fn parse_css(s: &str, _: &dyn TokenNames) -> Result<Self, CssError> {
        parse_num(s, "number")
    }
}

impl CssValue for i32 {
    fn to_css(&self, _: &dyn TokenNames) -> String {
        self.to_string()
    }
    fn parse_css(s: &str, _: &dyn TokenNames) -> Result<Self, CssError> {
        s.trim()
            .parse()
            .map_err(|_| CssError::Invalid("integer", s.into()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FontFamily(pub String);

impl CssValue for FontFamily {
    fn to_css(&self, _: &dyn TokenNames) -> String {
        self.0.clone()
    }
    fn parse_css(s: &str, _: &dyn TokenNames) -> Result<Self, CssError> {
        let s = s.trim();
        if s.is_empty() {
            Err(CssError::Invalid("font-family", s.into()))
        } else {
            Ok(FontFamily(s.into()))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontWeight(pub u16);

impl CssValue for FontWeight {
    fn to_css(&self, _: &dyn TokenNames) -> String {
        self.0.to_string()
    }
    fn parse_css(s: &str, _: &dyn TokenNames) -> Result<Self, CssError> {
        match s.trim() {
            "normal" => Ok(FontWeight(400)),
            "bold" => Ok(FontWeight(700)),
            v => v
                .parse::<u16>()
                .ok()
                .filter(|w| (1..=1000).contains(w))
                .map(FontWeight)
                .ok_or_else(|| CssError::Invalid("font-weight", s.into())),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineHeight {
    Normal,
    Number(f32),
    Length(Dim),
}

impl CssValue for LineHeight {
    fn to_css(&self, n: &dyn TokenNames) -> String {
        match self {
            LineHeight::Normal => "normal".into(),
            LineHeight::Number(v) => fmt_num(*v),
            LineHeight::Length(d) => d.to_css(n),
        }
    }
    fn parse_css(s: &str, n: &dyn TokenNames) -> Result<Self, CssError> {
        let s = s.trim();
        if s == "normal" {
            return Ok(LineHeight::Normal);
        }
        match s.parse::<f32>() {
            Ok(v) if v.is_finite() => Ok(LineHeight::Number(v)),
            _ => Dim::parse_css(s, n).map(LineHeight::Length),
        }
    }
}

macro_rules! keyword_enum {
    ($name:ident, $what:literal { $($variant:ident = $css:literal),* $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($variant),* }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),*];
            pub fn as_css(&self) -> &'static str { match self { $($name::$variant => $css),* } }
        }
        impl CssValue for $name {
            fn to_css(&self, _: &dyn TokenNames) -> String { self.as_css().to_string() }
            fn parse_css(s: &str, _: &dyn TokenNames) -> Result<Self, CssError> {
                match s.trim() { $($css => Ok($name::$variant),)* _ => Err(CssError::Invalid($what, s.to_string())) }
            }
        }
        css_serde!($name);
    };
}

keyword_enum!(Display, "display" { Block = "block", Flex = "flex", Grid = "grid", None = "none" });
keyword_enum!(Position, "position" { Relative = "relative", Absolute = "absolute", Sticky = "sticky", Fixed = "fixed" });
keyword_enum!(FlexDirection, "flex-direction" { Row = "row", Column = "column", RowReverse = "row-reverse", ColumnReverse = "column-reverse" });
keyword_enum!(FlexWrap, "flex-wrap" { NoWrap = "nowrap", Wrap = "wrap", WrapReverse = "wrap-reverse" });
keyword_enum!(Justify, "justify-content" {
    Start = "flex-start", Center = "center", End = "flex-end",
    SpaceBetween = "space-between", SpaceAround = "space-around", SpaceEvenly = "space-evenly", Stretch = "stretch",
});
keyword_enum!(Align, "align" { Stretch = "stretch", Start = "flex-start", Center = "center", End = "flex-end", Baseline = "baseline" });
keyword_enum!(TextAlign, "text-align" { Left = "left", Center = "center", Right = "right", Justify = "justify", Start = "start", End = "end" });
keyword_enum!(FontStyle, "font-style" { Normal = "normal", Italic = "italic" });
keyword_enum!(TextDecoration, "text-decoration" { None = "none", Underline = "underline", LineThrough = "line-through" });
keyword_enum!(TextTransform, "text-transform" { None = "none", Uppercase = "uppercase", Lowercase = "lowercase", Capitalize = "capitalize" });
keyword_enum!(Overflow, "overflow" { Visible = "visible", Hidden = "hidden", Scroll = "scroll", Auto = "auto", Clip = "clip" });
keyword_enum!(Cursor, "cursor" { Default = "default", Pointer = "pointer", Text = "text", Grab = "grab", Move = "move", NotAllowed = "not-allowed" });
keyword_enum!(BlendMode, "mix-blend-mode" {
    Normal = "normal", Multiply = "multiply", Screen = "screen", Overlay = "overlay", Darken = "darken",
    Lighten = "lighten", ColorDodge = "color-dodge", ColorBurn = "color-burn", HardLight = "hard-light",
    SoftLight = "soft-light", Difference = "difference", Exclusion = "exclusion", Hue = "hue",
    Saturation = "saturation", Color = "color", Luminosity = "luminosity",
});
keyword_enum!(BorderStyle, "border-style" { Solid = "solid", Dashed = "dashed", Dotted = "dotted", None = "none" });
keyword_enum!(ImageFit, "background-size" { Cover = "cover", Contain = "contain", Fill = "100% 100%" });

css_serde!(Dim, Color, FontFamily, FontWeight, LineHeight);

/// Four sides, each a value or token. Serialised as CSS shorthand: `8px {space.md}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Sides<T> {
    pub top: T,
    pub right: T,
    pub bottom: T,
    pub left: T,
}

impl<T: Clone> Sides<T> {
    pub fn all(v: T) -> Self {
        Sides {
            top: v.clone(),
            right: v.clone(),
            bottom: v.clone(),
            left: v,
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        [&self.top, &self.right, &self.bottom, &self.left].into_iter()
    }
}

impl<T: CssValue + Clone + PartialEq> CssValue for Sides<T> {
    fn to_css(&self, n: &dyn TokenNames) -> String {
        let p: Vec<String> = self.iter().map(|v| v.to_css(n)).collect();
        if p[1] == p[3] {
            if p[0] == p[2] {
                if p[0] == p[1] {
                    return p[0].clone();
                }
                return format!("{} {}", p[0], p[1]);
            }
            return format!("{} {} {}", p[0], p[1], p[2]);
        }
        p.join(" ")
    }
    fn parse_css(s: &str, n: &dyn TokenNames) -> Result<Self, CssError> {
        let parts = split_top(s, ' ')
            .iter()
            .map(|p| T::parse_css(p, n))
            .collect::<Result<Vec<_>, _>>()?;
        let (t, r, b, l) = match parts.as_slice() {
            [a] => (a, a, a, a),
            [a, b] => (a, b, a, b),
            [a, b, c] => (a, b, c, b),
            [a, b, c, d] => (a, b, c, d),
            _ => return Err(CssError::Invalid("box shorthand", s.into())),
        };
        Ok(Sides {
            top: t.clone(),
            right: r.clone(),
            bottom: b.clone(),
            left: l.clone(),
        })
    }
}

pub type Edges = Sides<Value<Dim>>;

impl<T: CssValue + Clone + PartialEq> serde::Serialize for Sides<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_css(&Braces))
    }
}
impl<'de, T: CssValue + Clone + PartialEq> serde::Deserialize<'de> for Sides<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        deserialize_css(d)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Track {
    Len(Dim),
    Fr(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tracks(pub Vec<Track>);

impl CssValue for Tracks {
    fn to_css(&self, n: &dyn TokenNames) -> String {
        if self.0.is_empty() {
            return "none".into();
        }
        self.0
            .iter()
            .map(|t| match t {
                Track::Len(d) => d.to_css(n),
                Track::Fr(f) => format!("{}fr", fmt_num(*f)),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
    fn parse_css(s: &str, n: &dyn TokenNames) -> Result<Self, CssError> {
        let mut out = Vec::new();
        if s.trim() == "none" {
            return Ok(Tracks(out));
        }
        for part in split_top(s, ' ') {
            if let Some(inner) = part
                .strip_prefix("repeat(")
                .and_then(|r| r.strip_suffix(')'))
            {
                let args = split_top(inner, ',');
                let [count, body] = args.as_slice() else {
                    return Err(CssError::Invalid("grid tracks", s.into()));
                };
                let count: usize = count
                    .parse()
                    .map_err(|_| CssError::Invalid("grid tracks", s.into()))?;
                let body = Tracks::parse_css(body, n)?;
                for _ in 0..count.min(256) {
                    out.extend(body.0.iter().cloned());
                }
            } else if let Some(f) = part.strip_suffix("fr") {
                out.push(Track::Fr(parse_num(f, "grid tracks")?));
            } else {
                out.push(Track::Len(Dim::parse_css(&part, n)?));
            }
        }
        Ok(Tracks(out))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    Auto,
    Index(i16),
    Span(u16),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridPlacement {
    pub start: Line,
    pub end: Line,
}

impl CssValue for GridPlacement {
    fn to_css(&self, _: &dyn TokenNames) -> String {
        let f = |l: &Line| match l {
            Line::Auto => "auto".to_string(),
            Line::Index(i) => i.to_string(),
            Line::Span(s) => format!("span {s}"),
        };
        if self.end == Line::Auto {
            f(&self.start)
        } else {
            format!("{} / {}", f(&self.start), f(&self.end))
        }
    }
    fn parse_css(s: &str, _: &dyn TokenNames) -> Result<Self, CssError> {
        let bad = || CssError::Invalid("grid placement", s.into());
        let line = |p: &str| -> Result<Line, CssError> {
            let p = p.trim();
            if p == "auto" {
                Ok(Line::Auto)
            } else if let Some(n) = p.strip_prefix("span") {
                n.trim().parse().map(Line::Span).map_err(|_| bad())
            } else {
                p.parse().map(Line::Index).map_err(|_| bad())
            }
        };
        let mut it = s.split('/');
        let start = line(it.next().ok_or_else(bad)?)?;
        let end = it.next().map(line).transpose()?.unwrap_or(Line::Auto);
        if it.next().is_some() {
            return Err(bad());
        }
        Ok(GridPlacement { start, end })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub color: Value<Color>,
    pub at: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Solid(Value<Color>),
    Linear { angle: f32, stops: Vec<Stop> },
    Radial { stops: Vec<Stop> },
    Conic { from: f32, stops: Vec<Stop> },
    Image { asset: String, fit: ImageFit },
}

fn stops_css(stops: &[Stop], n: &dyn TokenNames) -> String {
    stops
        .iter()
        .map(|s| match s.at {
            Some(at) => format!("{} {}%", s.color.to_css(n), fmt_num(at)),
            None => s.color.to_css(n),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn parse_stops(parts: &[String], n: &dyn TokenNames) -> Result<Vec<Stop>, CssError> {
    parts
        .iter()
        .map(|p| {
            let bits = split_top(p, ' ');
            let color = Value::<Color>::parse_css(&bits[0], n)?;
            let at = match bits.get(1) {
                Some(b) => Some(parse_num(b.trim_end_matches('%'), "gradient stop")?),
                None => None,
            };
            Ok(Stop { color, at })
        })
        .collect()
}

impl Paint {
    fn layer_css(&self, n: &dyn TokenNames, last: bool) -> String {
        match self {
            Paint::Solid(c) if last => c.to_css(n),
            Paint::Solid(c) => {
                let c = c.to_css(n);
                format!("linear-gradient({c}, {c})")
            }
            Paint::Linear { angle, stops } => format!(
                "linear-gradient({}deg, {})",
                fmt_num(*angle),
                stops_css(stops, n)
            ),
            Paint::Radial { stops } => format!("radial-gradient({})", stops_css(stops, n)),
            Paint::Conic { from, stops } => format!(
                "conic-gradient(from {}deg, {})",
                fmt_num(*from),
                stops_css(stops, n)
            ),
            Paint::Image { asset, fit } => {
                format!("url(\"asset:{asset}\") center / {} no-repeat", fit.as_css())
            }
        }
    }

    fn parse_layer(s: &str, n: &dyn TokenNames) -> Result<Self, CssError> {
        let s = s.trim();
        let func = |name: &str| {
            s.strip_prefix(name)
                .and_then(|r| r.strip_prefix('('))
                .and_then(|r| r.strip_suffix(')'))
        };
        if let Some(inner) = func("linear-gradient") {
            let args = split_top(inner, ',');
            let (angle, rest) = match args.first().and_then(|a| a.strip_suffix("deg")) {
                Some(a) => (parse_num(a, "gradient angle")?, &args[1..]),
                None => (180.0, &args[..]),
            };
            let stops = parse_stops(rest, n)?;
            let solid = args.len() == 2
                && stops.len() == 2
                && stops[0] == stops[1]
                && stops[0].at.is_none();
            if solid {
                return Ok(Paint::Solid(stops[0].color.clone()));
            }
            return Ok(Paint::Linear { angle, stops });
        }
        if let Some(inner) = func("radial-gradient") {
            return Ok(Paint::Radial {
                stops: parse_stops(&split_top(inner, ','), n)?,
            });
        }
        if let Some(inner) = func("conic-gradient") {
            let args = split_top(inner, ',');
            let (from, rest) = match args
                .first()
                .and_then(|a| a.strip_prefix("from "))
                .and_then(|a| a.trim().strip_suffix("deg"))
            {
                Some(a) => (parse_num(a, "conic angle")?, &args[1..]),
                None => (0.0, &args[..]),
            };
            return Ok(Paint::Conic {
                from,
                stops: parse_stops(rest, n)?,
            });
        }
        if let Some(rest) = s.strip_prefix("url(") {
            let close = rest
                .find(')')
                .ok_or_else(|| CssError::Invalid("background", s.into()))?;
            let url = rest[..close].trim_matches(['"', '\'']);
            let asset = url.strip_prefix("asset:").unwrap_or(url).to_string();
            let tail = &rest[close + 1..];
            let fit = if tail.contains("contain") {
                ImageFit::Contain
            } else if tail.contains("100% 100%") {
                ImageFit::Fill
            } else {
                ImageFit::Cover
            };
            return Ok(Paint::Image { asset, fit });
        }
        Value::<Color>::parse_css(s, n).map(Paint::Solid)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fills(pub Vec<Paint>);

impl CssValue for Fills {
    fn to_css(&self, n: &dyn TokenNames) -> String {
        if self.0.is_empty() {
            return "none".into();
        }
        let last = self.0.len() - 1;
        self.0
            .iter()
            .enumerate()
            .map(|(i, p)| p.layer_css(n, i == last))
            .collect::<Vec<_>>()
            .join(", ")
    }
    fn parse_css(s: &str, n: &dyn TokenNames) -> Result<Self, CssError> {
        if s.trim() == "none" {
            return Ok(Fills(vec![]));
        }
        split_top(s, ',')
            .iter()
            .map(|l| Paint::parse_layer(l, n))
            .collect::<Result<_, _>>()
            .map(Fills)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub width: Value<Dim>,
    pub style: BorderStyle,
    pub color: Value<Color>,
}

impl CssValue for Stroke {
    fn to_css(&self, n: &dyn TokenNames) -> String {
        if self.style == BorderStyle::None {
            return "none".into();
        }
        format!(
            "{} {} {}",
            self.width.to_css(n),
            self.style.as_css(),
            self.color.to_css(n)
        )
    }
    fn parse_css(s: &str, n: &dyn TokenNames) -> Result<Self, CssError> {
        if s.trim() == "none" {
            return Ok(Stroke {
                width: Value::Literal(Dim::Px(0.0)),
                style: BorderStyle::None,
                color: Value::Literal(Color::TRANSPARENT),
            });
        }
        let mut width = Value::Literal(Dim::Px(1.0));
        let mut style = BorderStyle::Solid;
        let mut color = Value::Literal(Color::BLACK);
        for part in split_top(s, ' ') {
            if let Ok(st) = BorderStyle::parse_css(&part, n) {
                style = st;
            } else if let Ok(w) = Value::<Dim>::parse_css(&part, n).and_then(|v| match &v {
                Value::Literal(Dim::Px(_)) | Value::Literal(Dim::Rem(_)) => Ok(v),
                Value::Token(t) if t.starts_with("border") || t.starts_with("stroke") => Ok(v),
                _ => Err(CssError::Invalid("border width", part.clone())),
            }) {
                width = w;
            } else {
                color = Value::<Color>::parse_css(&part, n)?;
            }
        }
        Ok(Stroke {
            width,
            style,
            color,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub inset: bool,
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Value<Color>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shadows(pub Vec<Shadow>);

impl CssValue for Shadows {
    fn to_css(&self, n: &dyn TokenNames) -> String {
        if self.0.is_empty() {
            return "none".into();
        }
        self.0
            .iter()
            .map(|s| {
                let px = |v: f32| Dim::Px(v).to_css(n);
                format!(
                    "{}{} {} {} {} {}",
                    if s.inset { "inset " } else { "" },
                    px(s.x),
                    px(s.y),
                    px(s.blur),
                    px(s.spread),
                    s.color.to_css(n)
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
    fn parse_css(s: &str, n: &dyn TokenNames) -> Result<Self, CssError> {
        if s.trim() == "none" {
            return Ok(Shadows(vec![]));
        }
        let mut out = Vec::new();
        for layer in split_top(s, ',') {
            let mut inset = false;
            let mut lens = Vec::new();
            let mut color = Value::Literal(Color::rgb(0, 0, 0));
            for part in split_top(&layer, ' ') {
                if part == "inset" {
                    inset = true;
                } else if let Ok(Dim::Px(v)) = Dim::parse_css(&part, n) {
                    lens.push(v);
                } else {
                    color = Value::<Color>::parse_css(&part, n)?;
                }
            }
            if !(2..=4).contains(&lens.len()) {
                return Err(CssError::Invalid("box-shadow", layer));
            }
            lens.resize(4, 0.0);
            out.push(Shadow {
                inset,
                x: lens[0],
                y: lens[1],
                blur: lens[2],
                spread: lens[3],
                color,
            });
        }
        Ok(Shadows(out))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blur(pub f32);

impl CssValue for Blur {
    fn to_css(&self, _: &dyn TokenNames) -> String {
        format!("blur({}px)", fmt_num(self.0))
    }
    fn parse_css(s: &str, _: &dyn TokenNames) -> Result<Self, CssError> {
        let inner = s
            .trim()
            .strip_prefix("blur(")
            .and_then(|r| r.strip_suffix(')'));
        let inner = inner.ok_or_else(|| CssError::Invalid("blur", s.into()))?;
        parse_num(inner.trim().trim_end_matches("px"), "blur").map(Blur)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub tx: f32,
    pub ty: f32,
    pub rotate: f32,
    pub sx: f32,
    pub sy: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Transform {
            tx: 0.0,
            ty: 0.0,
            rotate: 0.0,
            sx: 1.0,
            sy: 1.0,
        }
    }
}

impl CssValue for Transform {
    fn to_css(&self, _: &dyn TokenNames) -> String {
        let mut parts = Vec::new();
        if self.tx != 0.0 || self.ty != 0.0 {
            parts.push(format!(
                "translate({}px, {}px)",
                fmt_num(self.tx),
                fmt_num(self.ty)
            ));
        }
        if self.rotate != 0.0 {
            parts.push(format!("rotate({}deg)", fmt_num(self.rotate)));
        }
        if self.sx != 1.0 || self.sy != 1.0 {
            parts.push(format!("scale({}, {})", fmt_num(self.sx), fmt_num(self.sy)));
        }
        if parts.is_empty() {
            "none".into()
        } else {
            parts.join(" ")
        }
    }
    fn parse_css(s: &str, _: &dyn TokenNames) -> Result<Self, CssError> {
        let mut t = Transform::default();
        if s.trim() == "none" {
            return Ok(t);
        }
        let bad = || CssError::Invalid("transform", s.into());
        for f in split_top(s, ' ') {
            let open = f.find('(').ok_or_else(bad)?;
            let name = &f[..open];
            let args: Vec<f32> = f[open + 1..]
                .strip_suffix(')')
                .ok_or_else(bad)?
                .split(',')
                .map(|a| {
                    parse_num(
                        a.trim().trim_end_matches("px").trim_end_matches("deg"),
                        "transform",
                    )
                })
                .collect::<Result<_, _>>()?;
            match (name, args.as_slice()) {
                ("translate", [x]) => t.tx = *x,
                ("translate", [x, y]) => (t.tx, t.ty) = (*x, *y),
                ("translateX", [x]) => t.tx = *x,
                ("translateY", [y]) => t.ty = *y,
                ("rotate", [r]) => t.rotate = *r,
                ("scale", [v]) => (t.sx, t.sy) = (*v, *v),
                ("scale", [x, y]) => (t.sx, t.sy) = (*x, *y),
                _ => return Err(bad()),
            }
        }
        Ok(t)
    }
}

css_serde!(
    Tracks,
    GridPlacement,
    Fills,
    Stroke,
    Shadows,
    Blur,
    Transform
);

pub fn parse_json_css<T: CssValue + DeserializeOwned>(v: &serde_json::Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rt<T: CssValue + PartialEq + std::fmt::Debug>(s: &str) {
        let v = T::parse_css(s, &Braces).unwrap();
        let out = v.to_css(&Braces);
        assert_eq!(T::parse_css(&out, &Braces).unwrap(), v, "{s} -> {out}");
    }

    #[test]
    fn values_round_trip() {
        rt::<Value<Dim>>("{space.md}");
        rt::<Value<Dim>>("12.5px");
        rt::<Edges>("8px {space.lg}");
        rt::<Fills>("linear-gradient(90deg, #ff0000 0%, {color.brand} 100%), #ffffff");
        rt::<Fills>("{color.surface}, url(\"asset:abc\") center / contain no-repeat");
        rt::<Fills>("linear-gradient(#ff0000, #ff0000), #000");
        rt::<Shadows>("0 1px 2px 0 #00000033, inset 0 0 0 1px {color.border}");
        rt::<Stroke>("1px solid {color.border}");
        rt::<Tracks>("repeat(3, 1fr) 200px");
        rt::<GridPlacement>("1 / span 2");
        rt::<Transform>("translate(4px, 8px) rotate(45deg)");
        rt::<LineHeight>("1.5");
    }

    #[test]
    fn solid_fill_below_top_layer_survives() {
        let f = Fills(vec![
            Paint::Solid(Value::Literal(Color::rgb(255, 0, 0))),
            Paint::Solid(Value::Token("color.bg".into())),
        ]);
        let css = f.to_css(&Braces);
        assert_eq!(Fills::parse_css(&css, &Braces).unwrap(), f);
    }

    #[test]
    fn css_vars_map_back_to_paths() {
        let vars = CssVars::new(["color.brand-500", "space.md"]);
        let v = Value::<Color>::parse_css("var(--color-brand-500)", &vars).unwrap();
        assert_eq!(v, Value::Token("color.brand-500".into()));
    }

    #[test]
    fn json_accepts_numbers_and_strings() {
        let v: Value<Dim> = serde_json::from_str("16").unwrap();
        assert_eq!(v, Value::Literal(Dim::Px(16.0)));
        let v: Value<f32> = serde_json::from_str("\"{opacity.muted}\"").unwrap();
        assert_eq!(v, Value::Token("opacity.muted".into()));
        assert_eq!(
            serde_json::to_string(&Value::Literal(0.5f32)).unwrap(),
            "0.5"
        );
    }
}
