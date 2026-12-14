//! Matter and Season Mix. They are licensed, so they are never in the repo or the binary: the app
//! loads the static instances cut by `design-system/scripts/build-app-fonts.py` from disk.

use std::{borrow::Cow, path::PathBuf};

use gpui::App;

pub const SANS: &str = "Matter";
pub const DISPLAY: &str = "Season Mix";

fn dir() -> PathBuf {
    std::env::var_os("OMARKI_FONTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../design-system/src/fonts/app")
        })
}

/// Loads every `.ttf` in the app's font folder. Returns how many it found.
pub fn load(cx: &App) -> usize {
    if !dir().is_dir() {
        log::warn!(
            "no fonts at {}: run design-system/scripts/build-app-fonts.py",
            dir().display()
        );
        return 0;
    }
    load_files(cx, &font_files(&dir()))
}

/// Font files GPUI can load, in `dir`, sorted.
pub fn font_files(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| is_font(p))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

pub fn is_font(p: &std::path::Path) -> bool {
    p.extension()
        .and_then(|x| x.to_str())
        .is_some_and(|x| matches!(x.to_ascii_lowercase().as_str(), "ttf" | "otf"))
}

pub fn load_files(cx: &App, files: &[PathBuf]) -> usize {
    let fonts: Vec<Cow<'static, [u8]>> = files
        .iter()
        .filter_map(|p| std::fs::read(p).ok().map(Cow::Owned))
        .collect();
    let n = fonts.len();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        log::warn!("fonts: {e}");
    }
    n
}

/// Where a workspace keeps the fonts added to it.
pub fn workspace_dir(root: &std::path::Path) -> PathBuf {
    root.join(".omarki/fonts")
}

/// The first family in a CSS `font-family` list, unquoted.
pub fn first_family(css: &str) -> Option<String> {
    let f = css
        .split(',')
        .next()?
        .trim()
        .trim_matches(['"', '\''])
        .trim();
    (!f.is_empty()).then(|| f.to_string())
}

/// CSS generic families: always available, never "missing".
pub fn is_generic(family: &str) -> bool {
    matches!(
        family,
        "serif"
            | "sans-serif"
            | "monospace"
            | "cursive"
            | "fantasy"
            | "system-ui"
            | "ui-sans-serif"
            | "ui-serif"
            | "ui-monospace"
            | "inherit"
            | "initial"
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_first_family_of_a_stack() {
        assert_eq!(
            super::first_family("'Season Mix', serif").as_deref(),
            Some("Season Mix")
        );
        assert_eq!(super::first_family("Matter").as_deref(), Some("Matter"));
        assert_eq!(super::first_family("  "), None);
        assert!(super::is_generic("sans-serif") && !super::is_generic("Inter"));
    }
}
