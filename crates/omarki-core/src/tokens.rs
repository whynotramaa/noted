use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::color::Color;
use crate::css::{Braces, CssValue, Dim, FontFamily, FontWeight, TokenNames};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TokenType {
    Color,
    Dimension,
    Number,
    FontFamily,
    FontWeight,
    Shadow,
    Duration,
}

impl TokenType {
    pub fn validate(&self, literal: &str) -> Result<(), String> {
        let ok = match self {
            TokenType::Color => Color::parse_css(literal, &Braces).is_ok(),
            TokenType::Dimension => Dim::parse_css(literal, &Braces).is_ok(),
            TokenType::Number => f32::parse_css(literal, &Braces).is_ok(),
            TokenType::FontFamily => FontFamily::parse_css(literal, &Braces).is_ok(),
            TokenType::FontWeight => FontWeight::parse_css(literal, &Braces).is_ok(),
            TokenType::Shadow => crate::css::Shadows::parse_css(literal, &Braces).is_ok(),
            TokenType::Duration => literal.ends_with("ms") || literal.ends_with('s'),
        };
        if ok {
            Ok(())
        } else {
            Err(format!("`{literal}` is not a valid {self:?} token value"))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TokenDef {
    #[serde(rename = "type")]
    pub ty: TokenType,
    /// Value per mode. Either a CSS literal or an alias like `{color.blue.500}`.
    pub values: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    pub modes: Vec<String>,
    pub default_mode: String,
    #[serde(default)]
    pub tokens: BTreeMap<String, TokenDef>,
}

impl Collection {
    pub fn new(modes: &[&str]) -> Self {
        Collection {
            modes: modes.iter().map(|m| m.to_string()).collect(),
            default_mode: modes.first().copied().unwrap_or("default").to_string(),
            tokens: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum TokenError {
    #[error("unknown token `{0}`")]
    Unknown(String),
    #[error("alias cycle through `{0}`")]
    Cycle(String),
    #[error("unknown collection `{0}`")]
    UnknownCollection(String),
    #[error("unknown mode `{1}` in collection `{0}`")]
    UnknownMode(String, String),
    #[error("{0}")]
    Invalid(String),
}

/// Token paths are `<collection>.<name>`, so a path names its collection.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tokens {
    pub collections: BTreeMap<String, Collection>,
}

pub type ActiveModes = BTreeMap<String, String>;

pub fn split_path(path: &str) -> Option<(&str, &str)> {
    path.split_once('.')
}

impl Tokens {
    pub fn paths(&self) -> Vec<String> {
        self.collections
            .iter()
            .flat_map(|(c, col)| col.tokens.keys().map(move |t| format!("{c}.{t}")))
            .collect()
    }

    pub fn get(&self, path: &str) -> Option<(&Collection, &TokenDef)> {
        let (c, name) = split_path(path)?;
        let col = self.collections.get(c)?;
        Some((col, col.tokens.get(name)?))
    }

    pub fn raw(&self, path: &str, modes: &ActiveModes) -> Result<&str, TokenError> {
        let (col, def) = self
            .get(path)
            .ok_or_else(|| TokenError::Unknown(path.into()))?;
        let (c, _) = split_path(path).expect("checked");
        let mode = modes.get(c).unwrap_or(&col.default_mode);
        def.values
            .get(mode)
            .or_else(|| def.values.get(&col.default_mode))
            .or_else(|| def.values.values().next())
            .map(String::as_str)
            .ok_or_else(|| TokenError::Unknown(path.into()))
    }

    /// Resolves aliases to a CSS literal under the active modes.
    pub fn resolve(&self, path: &str, modes: &ActiveModes) -> Result<String, TokenError> {
        let mut seen = BTreeSet::new();
        let mut cur = path.to_string();
        loop {
            if !seen.insert(cur.clone()) {
                return Err(TokenError::Cycle(cur));
            }
            let raw = self.raw(&cur, modes)?;
            match Braces.read(raw) {
                Some(next) => cur = next,
                None => return Ok(raw.to_string()),
            }
        }
    }

    pub fn resolve_color(&self, path: &str, modes: &ActiveModes) -> Option<Color> {
        Color::parse(&self.resolve(path, modes).ok()?).ok()
    }

    pub fn resolve_px(&self, path: &str, modes: &ActiveModes) -> Option<f32> {
        Dim::parse_css(&self.resolve(path, modes).ok()?, &Braces)
            .ok()?
            .px()
    }

    pub fn set(
        &mut self,
        path: &str,
        mode: Option<&str>,
        value: Option<String>,
        ty: Option<TokenType>,
    ) -> Result<(), TokenError> {
        let (c, name) = split_path(path).ok_or_else(|| {
            TokenError::Invalid(format!("token path `{path}` needs a collection prefix"))
        })?;
        let col = self
            .collections
            .get_mut(c)
            .ok_or_else(|| TokenError::UnknownCollection(c.into()))?;
        let mode = mode
            .map(str::to_string)
            .unwrap_or_else(|| col.default_mode.clone());
        if !col.modes.contains(&mode) {
            return Err(TokenError::UnknownMode(c.into(), mode));
        }
        match value {
            None => {
                if let Some(def) = col.tokens.get_mut(name) {
                    def.values.remove(&mode);
                    if def.values.is_empty() {
                        col.tokens.remove(name);
                    }
                }
            }
            Some(v) => {
                let existing = col.tokens.get(name).map(|d| d.ty);
                let ty = ty.or(existing).ok_or_else(|| {
                    TokenError::Invalid(format!("new token `{path}` needs a type"))
                })?;
                if Braces.read(&v).is_none() {
                    ty.validate(&v).map_err(TokenError::Invalid)?;
                }
                let def = col
                    .tokens
                    .entry(name.to_string())
                    .or_insert_with(|| TokenDef {
                        ty,
                        values: BTreeMap::new(),
                        description: String::new(),
                    });
                def.ty = ty;
                def.values.insert(mode, v);
            }
        }
        self.check_cycles()
    }

    pub fn check_cycles(&self) -> Result<(), TokenError> {
        for (c, col) in &self.collections {
            for mode in &col.modes {
                for name in col.tokens.keys() {
                    let mut modes = ActiveModes::new();
                    modes.insert(c.clone(), mode.clone());
                    if let Err(TokenError::Cycle(p)) = self.resolve(&format!("{c}.{name}"), &modes)
                    {
                        return Err(TokenError::Cycle(p));
                    }
                }
            }
        }
        Ok(())
    }

    /// Generates `to` from `from` in OKLCH: lightness flips around the middle, hue holds, chroma eases off.
    pub fn derive_dark_mode(
        &mut self,
        collection: &str,
        from: &str,
        to: &str,
    ) -> Result<usize, TokenError> {
        let col = self
            .collections
            .get_mut(collection)
            .ok_or_else(|| TokenError::UnknownCollection(collection.into()))?;
        if !col.modes.iter().any(|m| m == from) {
            return Err(TokenError::UnknownMode(collection.into(), from.into()));
        }
        if !col.modes.iter().any(|m| m == to) {
            col.modes.push(to.to_string());
        }
        let mut n = 0;
        for def in col.tokens.values_mut() {
            let Some(src) = def.values.get(from).cloned() else {
                continue;
            };
            let derived = if def.ty == TokenType::Color && Braces.read(&src).is_none() {
                match Color::parse(&src) {
                    Ok(c) => {
                        let mut lch = c.to_oklch();
                        lch.l = (1.0 - lch.l * 0.92).clamp(0.08, 0.98);
                        lch.c *= 0.88;
                        let mut out = lch.to_color();
                        out.a = c.a;
                        out.hex()
                    }
                    Err(_) => src,
                }
            } else {
                src
            };
            def.values.insert(to.to_string(), derived);
            n += 1;
        }
        Ok(n)
    }

    /// W3C Design Tokens format. Modes beyond the default go in `$extensions.omarki.modes`.
    pub fn to_w3c(&self) -> serde_json::Value {
        let mut root = serde_json::Map::new();
        for (c, col) in &self.collections {
            let mut group = serde_json::Map::new();
            group.insert(
                "$extensions".into(),
                json!({"omarki": {"modes": col.modes, "defaultMode": col.default_mode}}),
            );
            for (name, def) in &col.tokens {
                let mut node = &mut group;
                let parts: Vec<&str> = name.split('.').collect();
                for p in &parts[..parts.len() - 1] {
                    node = node
                        .entry(p.to_string())
                        .or_insert_with(|| json!({}))
                        .as_object_mut()
                        .expect("token group is an object");
                }
                let default = def
                    .values
                    .get(&col.default_mode)
                    .cloned()
                    .unwrap_or_default();
                let others: BTreeMap<_, _> = def
                    .values
                    .iter()
                    .filter(|(m, _)| **m != col.default_mode)
                    .collect();
                let mut tok = json!({"$type": def.ty, "$value": default});
                if !def.description.is_empty() {
                    tok["$description"] = json!(def.description);
                }
                if !others.is_empty() {
                    tok["$extensions"] = json!({"omarki": {"modes": others}});
                }
                node.insert(parts[parts.len() - 1].to_string(), tok);
            }
            root.insert(c.clone(), serde_json::Value::Object(group));
        }
        serde_json::Value::Object(root)
    }

    pub fn from_w3c(v: &serde_json::Value) -> Result<Tokens, TokenError> {
        let obj = v
            .as_object()
            .ok_or_else(|| TokenError::Invalid("tokens.json root must be an object".into()))?;
        let mut out = Tokens::default();
        for (c, group) in obj {
            if c.starts_with('$') {
                continue;
            }
            let modes: Vec<String> = group
                .pointer("/$extensions/omarki/modes")
                .and_then(|m| serde_json::from_value(m.clone()).ok())
                .unwrap_or_else(|| vec!["default".into()]);
            let default_mode = group
                .pointer("/$extensions/omarki/defaultMode")
                .and_then(|m| m.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| modes[0].clone());
            let mut col = Collection {
                modes,
                default_mode,
                tokens: BTreeMap::new(),
            };
            walk(group, "", None, &mut col)?;
            out.collections.insert(c.clone(), col);
        }
        out.check_cycles()?;
        Ok(out)
    }
}

fn walk(
    v: &serde_json::Value,
    prefix: &str,
    inherited: Option<TokenType>,
    col: &mut Collection,
) -> Result<(), TokenError> {
    let Some(obj) = v.as_object() else {
        return Ok(());
    };
    let ty = obj
        .get("$type")
        .map(|t| {
            serde_json::from_value::<TokenType>(t.clone())
                .map_err(|e| TokenError::Invalid(e.to_string()))
        })
        .transpose()?
        .or(inherited);
    if let Some(value) = obj.get("$value") {
        let ty = ty.ok_or_else(|| TokenError::Invalid(format!("token `{prefix}` has no $type")))?;
        let as_text = match value {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            other => {
                return Err(TokenError::Invalid(format!(
                    "token `{prefix}`: unsupported value {other}"
                )));
            }
        };
        let mut values = BTreeMap::new();
        values.insert(col.default_mode.clone(), as_text);
        if let Some(extra) = obj
            .get("$extensions")
            .and_then(|e| e.pointer("/omarki/modes"))
            .and_then(|m| m.as_object())
        {
            for (m, val) in extra {
                if let Some(s) = val.as_str() {
                    values.insert(m.clone(), s.to_string());
                }
            }
        }
        let description = obj
            .get("$description")
            .and_then(|d| d.as_str())
            .unwrap_or_default()
            .to_string();
        col.tokens.insert(
            prefix.to_string(),
            TokenDef {
                ty,
                values,
                description,
            },
        );
        return Ok(());
    }
    for (k, child) in obj {
        if k.starts_with('$') {
            continue;
        }
        let path = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        walk(child, &path, ty, col)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Tokens {
        let mut t = Tokens::default();
        t.collections
            .insert("color".into(), Collection::new(&["light", "dark"]));
        t.collections
            .insert("space".into(), Collection::new(&["default"]));
        t.set(
            "color.blue.500",
            None,
            Some("#2563eb".into()),
            Some(TokenType::Color),
        )
        .unwrap();
        t.set(
            "color.primary",
            None,
            Some("{color.blue.500}".into()),
            Some(TokenType::Color),
        )
        .unwrap();
        t.set("color.primary", Some("dark"), Some("#93c5fd".into()), None)
            .unwrap();
        t.set(
            "space.md",
            None,
            Some("16px".into()),
            Some(TokenType::Dimension),
        )
        .unwrap();
        t
    }

    #[test]
    fn resolves_aliases_per_mode() {
        let t = sample();
        let mut m = ActiveModes::new();
        assert_eq!(t.resolve("color.primary", &m).unwrap(), "#2563eb");
        m.insert("color".into(), "dark".into());
        assert_eq!(t.resolve("color.primary", &m).unwrap(), "#93c5fd");
        assert_eq!(t.resolve_px("space.md", &m), Some(16.0));
    }

    #[test]
    fn rejects_cycles_and_bad_values() {
        let mut t = sample();
        assert!(
            t.set("color.blue.500", None, Some("{color.primary}".into()), None)
                .is_err()
        );
        assert!(
            t.set(
                "space.lg",
                None,
                Some("big".into()),
                Some(TokenType::Dimension)
            )
            .is_err()
        );
    }

    #[test]
    fn w3c_round_trip() {
        let t = sample();
        let back = Tokens::from_w3c(&t.to_w3c()).unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn dark_mode_flips_lightness() {
        let mut t = Tokens::default();
        t.collections
            .insert("color".into(), Collection::new(&["light"]));
        t.set(
            "color.bg",
            None,
            Some("#ffffff".into()),
            Some(TokenType::Color),
        )
        .unwrap();
        t.set(
            "color.fg",
            None,
            Some("#111827".into()),
            Some(TokenType::Color),
        )
        .unwrap();
        t.derive_dark_mode("color", "light", "dark").unwrap();
        let mut m = ActiveModes::new();
        m.insert("color".into(), "dark".into());
        let bg = t.resolve_color("color.bg", &m).unwrap();
        let fg = t.resolve_color("color.fg", &m).unwrap();
        assert!(bg.relative_luminance() < 0.1, "{bg:?}");
        assert!(fg.relative_luminance() > 0.5, "{fg:?}");
    }
}
