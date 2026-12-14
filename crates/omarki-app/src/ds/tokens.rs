//! The design system's tokens, read from `design-system/tokens/tokens.json` at compile time and
//! resolved with the same rules as `scripts/build-tokens.mjs`. Nothing here is a copied value.

use std::collections::HashMap;
use std::sync::OnceLock;

use gpui::{Hsla, Pixels, Rgba, px};
use serde_json::Value as J;

const SOURCE: &str = include_str!("../../../../design-system/tokens/tokens.json");

fn json() -> &'static J {
    static J: OnceLock<J> = OnceLock::new();
    J.get_or_init(|| serde_json::from_str(SOURCE).expect("design-system/tokens/tokens.json parses"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Dark,
    Light,
}

impl Mode {
    fn key(self) -> &'static str {
        match self {
            Mode::Dark => "dark",
            Mode::Light => "light",
        }
    }
}

/// A resolved token: a colour, a length, or anything else as text.
#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Color(Hsla),
    Px(f32),
    Em(f32),
    Number(f32),
    Text(String),
}

fn parse_color(s: &str) -> Option<Hsla> {
    let c = omarki_core::Color::parse(s.trim()).ok()?;
    Some(
        Rgba {
            r: c.r as f32 / 255.0,
            g: c.g as f32 / 255.0,
            b: c.b as f32 / 255.0,
            a: c.a as f32 / 255.0,
        }
        .into(),
    )
}

fn parse(s: &str) -> Tok {
    let t = s.trim();
    if let Some(c) = parse_color(t) {
        return Tok::Color(c);
    }
    if let Some(n) = t.strip_suffix("px").and_then(|n| n.parse().ok()) {
        return Tok::Px(n);
    }
    if let Some(n) = t.strip_suffix("em").and_then(|n| n.parse().ok()) {
        return Tok::Em(n);
    }
    if let Some(n) = t.strip_suffix("ms").and_then(|n| n.parse().ok()) {
        return Tok::Number(n);
    }
    if let Ok(n) = t.parse() {
        return Tok::Number(n);
    }
    Tok::Text(t.to_string())
}

const REF_GROUPS: &[&str] = &[
    "space",
    "radius",
    "size",
    "border-width",
    "text",
    "weight",
    "blur",
    "z",
    "duration",
    "ease",
    "spring",
    "stagger",
    "opacity",
    "layout",
];

/// Resolves `{group.key}` references to raw strings, following the JS build's rules.
fn resolve_raw(value: &str, mode: Mode, path: &str, depth: usize) -> String {
    assert!(depth < 16, "{path}: reference loop");
    let j = json();
    let mut out = String::new();
    let mut rest = value;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let end = rest[start..]
            .find('}')
            .map(|e| start + e)
            .unwrap_or_else(|| panic!("{path}: unclosed reference"));
        let inner = &rest[start + 1..end];
        let (group, key) = inner
            .split_once('.')
            .unwrap_or_else(|| panic!("{path}: bad reference {{{inner}}}"));
        let hit = if let Some(p) = j["primitive"].get(group) {
            p.get(key).and_then(J::as_str).map(str::to_string)
        } else if group == "color" {
            j["theme"][mode.key()]
                .get(key)
                .and_then(J::as_str)
                .map(|v| resolve_raw(v, mode, path, depth + 1))
        } else if group == "weight" {
            j["font"]["weight"]
                .get(key)
                .and_then(J::as_str)
                .map(str::to_string)
        } else if group == "text" {
            // `{text.label-size}` is `text.label.size`, as in the CSS variable `--text-label-size`.
            key.rsplit_once('-')
                .and_then(|(style, field)| j["text"].get(style)?.get(field)?.as_str())
                .map(str::to_string)
        } else if REF_GROUPS.contains(&group) {
            let node = match group {
                "duration" | "ease" | "stagger" => &j["motion"][group],
                _ => &j[group],
            };
            node.get(key)
                .and_then(J::as_str)
                .map(|v| resolve_raw(v, mode, path, depth + 1))
        } else {
            None
        };
        out.push_str(&hit.unwrap_or_else(|| panic!("{path}: unknown reference {{{inner}}}")));
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

#[derive(Clone, Copy, Debug)]
pub struct TextStyle {
    pub size: f32,
    pub line: f32,
    pub tracking_em: f32,
    pub weight: f32,
    pub display: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

impl Spring {
    /// Position of a unit spring released at rest from 0 towards 1, sampled at `t` seconds.
    /// Same integrator and settle test as the token build, so the curves match the CSS `linear()` ones.
    pub fn at(&self, t: f32) -> f32 {
        let dt = 1.0 / 600.0;
        let (mut x, mut v, mut time) = (0.0f32, 0.0f32, 0.0f32);
        while time < t {
            let a = (-self.stiffness * (x - 1.0) - self.damping * v) / self.mass;
            v += a * dt;
            x += v * dt;
            time += dt;
        }
        x
    }

    /// Time until the spring stays within the build's settle tolerance.
    pub fn duration(&self) -> f32 {
        let dt = 1.0 / 600.0;
        let (mut x, mut v, mut t, mut settled) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        while t < 10.0 {
            let a = (-self.stiffness * (x - 1.0) - self.damping * v) / self.mass;
            v += a * dt;
            x += v * dt;
            t += dt;
            settled = if (x - 1.0).abs() < 0.0015 && v.abs() < 0.02 {
                settled + dt
            } else {
                0.0
            };
            if settled > 0.05 {
                break;
            }
        }
        t
    }
}

pub struct Theme {
    pub mode: Mode,
    colors: HashMap<String, Hsla>,
    cache: std::cell::RefCell<HashMap<String, Tok>>,
}

impl Theme {
    pub fn new(mode: Mode) -> Theme {
        let colors = json()["theme"][mode.key()]
            .as_object()
            .expect("theme")
            .iter()
            .filter_map(|(k, v)| {
                let raw = resolve_raw(v.as_str()?, mode, &format!("theme.{}.{k}", mode.key()), 0);
                parse_color(&raw).map(|c| (k.clone(), c))
            })
            .collect();
        Theme {
            mode,
            colors,
            cache: Default::default(),
        }
    }

    /// `--icon-tone-mix`, the share of the icon colour its duotone layer gets.
    pub fn tone_mix(&self) -> f32 {
        json()["theme"][self.mode.key()]["icon-tone-mix"]
            .as_str()
            .and_then(|v| v.trim().strip_suffix('%')?.parse::<f32>().ok())
            .map(|p| p / 100.0)
            .expect("theme icon-tone-mix is a percentage")
    }

    /// A semantic colour such as `bg-app` or `text-secondary`.
    pub fn color(&self, name: &str) -> Hsla {
        *self
            .colors
            .get(name)
            .unwrap_or_else(|| panic!("unknown colour token `{name}`"))
    }

    /// Any token by path, e.g. `motion.ease.out`.
    /// A `font.features.*` token, `"tnum" 1, "zero" 0` in CSS, as GPUI font features.
    pub fn features(&self, name: &str) -> gpui::FontFeatures {
        let Tok::Text(t) = self.lookup(&format!("font.features.{name}")) else {
            return gpui::FontFeatures::default();
        };
        let list = t
            .split(',')
            .filter_map(|f| {
                let mut it = f.split_whitespace();
                let tag = it.next()?.trim_matches('"').to_string();
                let on = it.next().and_then(|v| v.parse().ok()).unwrap_or(1);
                (tag.len() == 4).then_some((tag, on))
            })
            .collect();
        gpui::FontFeatures(std::sync::Arc::new(list))
    }

    pub fn token(&self, path: &str) -> Tok {
        self.lookup(path)
    }

    fn lookup(&self, path: &str) -> Tok {
        if let Some(t) = self.cache.borrow().get(path) {
            return t.clone();
        }
        let mut node = json();
        for part in path.split('.') {
            node = node
                .get(part)
                .unwrap_or_else(|| panic!("unknown token `{path}`"));
        }
        let raw = node
            .as_str()
            .unwrap_or_else(|| panic!("token `{path}` is not a value"));
        let tok = parse(&resolve_raw(raw, self.mode, path, 0));
        self.cache
            .borrow_mut()
            .insert(path.to_string(), tok.clone());
        tok
    }

    fn px_of(&self, path: &str) -> Pixels {
        match self.lookup(path) {
            Tok::Px(v) | Tok::Number(v) => px(v),
            other => panic!("token `{path}` is not a length: {other:?}"),
        }
    }

    pub fn space(&self, k: &str) -> Pixels {
        self.px_of(&format!("space.{k}"))
    }
    pub fn radius(&self, k: &str) -> Pixels {
        self.px_of(&format!("radius.{k}"))
    }
    pub fn size(&self, k: &str) -> Pixels {
        self.px_of(&format!("size.{k}"))
    }
    pub fn layout(&self, k: &str) -> Pixels {
        self.px_of(&format!("layout.{k}"))
    }
    pub fn border_width(&self, k: &str) -> Pixels {
        self.px_of(&format!("border-width.{k}"))
    }

    /// A component token such as `("button", "height-md")`, resolved for this theme.
    pub fn comp(&self, component: &str, key: &str) -> Tok {
        self.lookup(&format!("component.{component}.{key}"))
    }
    pub fn comp_px(&self, component: &str, key: &str) -> Pixels {
        self.px_of(&format!("component.{component}.{key}"))
    }
    pub fn comp_color(&self, component: &str, key: &str) -> Hsla {
        match self.comp(component, key) {
            Tok::Color(c) => c,
            other => panic!("component.{component}.{key} is not a colour: {other:?}"),
        }
    }

    pub fn text(&self, name: &str) -> TextStyle {
        let n = |k: &str| match self.lookup(&format!("text.{name}.{k}")) {
            Tok::Px(v) | Tok::Number(v) | Tok::Em(v) => v,
            other => panic!("text.{name}.{k}: {other:?}"),
        };
        let display = json()["text"][name].get("family").and_then(J::as_str) == Some("display");
        TextStyle {
            size: n("size"),
            line: n("line"),
            tracking_em: n("tracking"),
            weight: n("weight"),
            display,
        }
    }

    pub fn spring(&self, name: &str) -> Spring {
        let s = &json()["motion"]["spring"][name];
        let f = |k: &str| {
            s[k].as_f64()
                .unwrap_or_else(|| panic!("motion.spring.{name}.{k}")) as f32
        };
        Spring {
            stiffness: f("stiffness"),
            damping: f("damping"),
            mass: f("mass"),
        }
    }

    pub fn duration_ms(&self, name: &str) -> f32 {
        match self.lookup(&format!("motion.duration.{name}")) {
            Tok::Number(v) | Tok::Px(v) => v,
            other => panic!("motion.duration.{name}: {other:?}"),
        }
    }

    pub fn opacity(&self, name: &str) -> f32 {
        match self.lookup(&format!("opacity.{name}")) {
            Tok::Number(v) => v,
            other => panic!("opacity.{name}: {other:?}"),
        }
    }
}

pub const SANS: &str = "Matter";
pub const DISPLAY: &str = "Season Mix";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_colour_and_component_token_resolves_in_both_modes() {
        for mode in [Mode::Dark, Mode::Light] {
            let t = Theme::new(mode);
            let theme = json()["theme"][mode.key()].as_object().unwrap();
            for k in theme.keys().filter(|k| *k != "color-scheme") {
                let raw = resolve_raw(theme[k].as_str().unwrap(), mode, k, 0);
                if parse_color(&raw).is_some() {
                    t.color(k);
                }
            }
            for (comp, vals) in json()["component"].as_object().unwrap() {
                for k in vals.as_object().unwrap().keys() {
                    t.comp(comp, k);
                }
            }
            for name in json()["text"].as_object().unwrap().keys() {
                t.text(name);
            }
        }
    }

    #[test]
    fn numeric_features_come_from_the_token() {
        let f = Theme::new(Mode::Dark).features("numeric");
        assert_eq!(*f.0, vec![("tnum".to_string(), 1), ("zero".to_string(), 0)]);
    }

    #[test]
    fn springs_settle_like_the_token_build() {
        let t = Theme::new(Mode::Dark);
        let ms = |n: &str| (t.spring(n).duration() * 1000.0).round();
        // Printed by `npm run tokens`: snappy=482ms smooth=518ms bouncy=743ms wobbly=1230ms gentle=678ms
        for (n, want) in [
            ("snappy", 482.0),
            ("smooth", 518.0),
            ("bouncy", 743.0),
            ("wobbly", 1230.0),
            ("gentle", 678.0),
        ] {
            assert!((ms(n) - want).abs() <= 2.0, "{n}: {} vs {want}", ms(n));
        }
    }
}
