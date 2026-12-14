//! Rune icons, the same semantic names as `design-system/src/js/icons.js`. Duotone is two masks:
//! the stroke at the icon colour and the tone at that colour mixed by `--icon-tone-mix`.

use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, Hsla, IntoElement, ParentElement, Pixels, SharedString, Styled, div, svg};

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

fn find(file: &str) -> Option<&'static [u8]> {
    ICONS
        .binary_search_by(|(n, _)| (*n).cmp(file))
        .ok()
        .map(|i| ICONS[i].1)
}

/// Serves `icons/<file>` from the compiled table. GPUI caches by path, so nothing is re-hashed per frame.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(path
            .strip_prefix("icons/")
            .and_then(find)
            .map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .map(|(n, _)| SharedString::from(format!("icons/{n}")))
            .filter(|p| p.starts_with(path))
            .collect())
    }
}

pub fn exists(name: &str) -> bool {
    find(&format!("{name}.svg")).is_some()
}

/// One icon at `size`, coloured `color`, its duotone layer at `tone_mix`.
pub fn icon(name: &str, size: Pixels, color: Hsla, tone_mix: f32) -> impl IntoElement {
    debug_assert!(exists(name), "unknown icon `{name}`");
    let blocked = name.to_lowercase().contains("sparkle");
    let tone = format!("{name}.tone.svg");
    let has_tone = !blocked && find(&tone).is_some();
    div()
        .relative()
        .flex_none()
        .size(size)
        .when(has_tone, |d| {
            d.child(
                svg()
                    .absolute()
                    .size(size)
                    .path(format!("icons/{tone}"))
                    .text_color(color.opacity(tone_mix)),
            )
        })
        .when(!blocked, |d| {
            d.child(
                svg()
                    .absolute()
                    .size(size)
                    .path(format!("icons/{name}.svg"))
                    .text_color(color),
            )
        })
}

use gpui::prelude::FluentBuilder as _;

/// A Glass icon, full colour, for feature moments: empty states, onboarding, hero tiles.
pub fn glass(name: &str, size: Pixels) -> impl IntoElement {
    debug_assert!(!name.to_lowercase().contains("sparkle"));
    gpui::img(format!("icons/glass/{name}.svg"))
        .size(size)
        .flex_none()
}

#[cfg(test)]
mod tests {
    #[test]
    fn table_is_sorted_and_never_has_a_sparkle() {
        assert!(super::ICONS.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(super::ICONS.iter().all(|(n, _)| !n.contains("sparkle")));
        for n in [
            "layers",
            "frame",
            "rows",
            "columns",
            "grid",
            "text",
            "vector",
            "component",
            "undo",
            "redo",
            "pointer",
            "hand",
            "eye",
            "lock",
        ] {
            assert!(super::exists(n), "{n}");
        }
    }

    #[test]
    fn every_icon_is_duotone() {
        for (file, _) in super::ICONS {
            if let Some(name) = file.strip_suffix(".svg")
                && !name.contains('/')
                && !name.ends_with(".tone")
            {
                assert!(
                    super::exists(&format!("{name}.tone")),
                    "`{name}` has no duotone layer"
                );
            }
        }
    }
}
