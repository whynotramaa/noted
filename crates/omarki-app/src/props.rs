//! Inspector properties. Most are one CSS property; `padding-inline` and `padding-block` are the
//! horizontal and vertical pairs of the single `padding` field, so a two-box padding control can
//! read and write them without the style model growing a field.

use omarki_core::{Braces, Style, StyleKey};

/// The four sides of a CSS box shorthand, top, right, bottom, left.
pub fn sides(v: &str) -> Option<[String; 4]> {
    let p: Vec<&str> = v.split_whitespace().collect();
    let s = |i: usize| p[i].to_string();
    Some(match p.len() {
        1 => [s(0), s(0), s(0), s(0)],
        2 => [s(0), s(1), s(0), s(1)],
        3 => [s(0), s(1), s(2), s(1)],
        4 => [s(0), s(1), s(2), s(3)],
        _ => return None,
    })
}

/// The shortest shorthand for four sides.
pub fn join([t, r, b, l]: [String; 4]) -> String {
    if r == l {
        if t == b {
            if t == r { t } else { format!("{t} {r}") }
        } else {
            format!("{t} {r} {b}")
        }
    } else {
        format!("{t} {r} {b} {l}")
    }
}

fn pair(a: &str, b: &str) -> String {
    if a == b {
        a.to_string()
    } else {
        format!("{a} {b}")
    }
}

/// The value shown for `key`, or None when unset.
pub fn get(style: &Style, key: &str) -> Option<String> {
    let css = |k: &str| StyleKey::from_css_name(k).and_then(|k| style.get_css(k, &Braces));
    match key {
        "padding-inline" | "padding-block" => {
            let [t, r, b, l] = sides(&css("padding")?)?;
            Some(if key == "padding-inline" {
                pair(&l, &r)
            } else {
                pair(&t, &b)
            })
        }
        "gap" => match (css("row-gap"), css("column-gap")) {
            (Some(r), Some(c)) => Some(pair(&r, &c)),
            (r, c) => r.or(c),
        },
        k => css(k),
    }
}

/// The real property and value that setting `key` to `value` writes. One value sets both sides of
/// a pair; two set them in order (left right, or top bottom).
pub fn set(style: &Style, key: &str, value: &str) -> Option<(&'static str, String)> {
    let pick = |v: &str| -> Option<(String, String)> {
        let p: Vec<&str> = v.split_whitespace().collect();
        match p.as_slice() {
            [a] => Some((a.to_string(), a.to_string())),
            [a, b] => Some((a.to_string(), b.to_string())),
            _ => None,
        }
    };
    match key {
        "padding-inline" | "padding-block" => {
            let cur = StyleKey::from_css_name("padding")
                .and_then(|k| style.get_css(k, &Braces))
                .unwrap_or_else(|| "0px".into());
            let [t, r, b, l] = sides(&cur)?;
            let (x, y) = pick(value)?;
            let s = if key == "padding-inline" {
                [t, y, b, x]
            } else {
                [x, r, y, l]
            };
            Some(("padding", join(s)))
        }
        "gap" => Some(("gap", value.to_string())),
        _ => StyleKey::from_css_name(key).map(|k| (k.css_name(), value.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(padding: &str) -> Style {
        let mut s = Style::default();
        s.apply_css("padding", padding, &Braces).unwrap();
        s
    }

    #[test]
    fn padding_pairs_read_and_write_through_the_shorthand() {
        let s = style("88px 48px 72px");
        assert_eq!(get(&s, "padding-inline").as_deref(), Some("48px"));
        assert_eq!(get(&s, "padding-block").as_deref(), Some("88px 72px"));
        assert_eq!(
            set(&s, "padding-inline", "20px"),
            Some(("padding", "88px 20px 72px".into()))
        );
        assert_eq!(
            set(&s, "padding-block", "10px"),
            Some(("padding", "10px 48px".into()))
        );
        assert_eq!(
            set(&s, "padding-inline", "1px 2px"),
            Some(("padding", "88px 2px 72px 1px".into()))
        );
        assert_eq!(
            set(&Style::default(), "padding-block", "8px"),
            Some(("padding", "8px 0px".into()))
        );
        assert_eq!(set(&s, "width", "10px"), Some(("width", "10px".into())));
        let mut g = Style::default();
        g.apply_css("gap", "8px", &Braces).unwrap();
        assert_eq!(get(&g, "gap").as_deref(), Some("8px"));
        g.apply_css("column-gap", "12px", &Braces).unwrap();
        assert_eq!(get(&g, "gap").as_deref(), Some("8px 12px"));
    }
}
