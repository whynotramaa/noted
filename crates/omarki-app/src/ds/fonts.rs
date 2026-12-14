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

/// One family as the Fonts page shows it: the weights it really has and, when it came from the
/// workspace, the files that brought it.
#[derive(Clone, Debug, Default)]
pub struct Family {
    pub name: String,
    /// Weights rounded to the CSS hundreds, 100 to 900.
    pub weights: std::collections::BTreeSet<u16>,
    pub italic: bool,
    pub mono: bool,
    /// Ships with Omarki rather than the system or the workspace.
    pub bundled: bool,
    pub added: Vec<PathBuf>,
}

/// Every family this machine can draw, from the system, the bundled fonts and the workspace's
/// own fonts, read from the files themselves. Slow enough to keep off the UI thread.
pub fn catalog(workspace: &std::path::Path) -> Vec<Family> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    db.load_fonts_dir(dir());
    let mine = workspace_dir(workspace);
    db.load_fonts_dir(&mine);
    let mut by: std::collections::BTreeMap<String, Family> = Default::default();
    for face in db.faces() {
        let Some((name, _)) = face.families.first() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let f = by.entry(name.to_lowercase()).or_insert_with(|| Family {
            name: name.clone(),
            ..Family::default()
        });
        f.weights.insert(bucket(face.weight.0));
        f.italic |= face.style != fontdb::Style::Normal;
        f.mono |= face.monospaced;
        if let fontdb::Source::File(p) = &face.source
            && p.starts_with(dir())
        {
            f.bundled = true;
        }
        if let fontdb::Source::File(p) = &face.source
            && p.starts_with(&mine)
            && !f.added.contains(p)
        {
            f.added.push(p.clone());
        }
    }
    by.into_values().collect()
}

/// A font weight rounded to the nearest CSS hundred.
pub fn bucket(w: u16) -> u16 {
    (w.saturating_add(50) / 100 * 100).clamp(100, 900)
}

/// The name a weight goes by.
pub fn weight_name(w: u16) -> &'static str {
    match w {
        100 => "Thin",
        200 => "ExtraLight",
        300 => "Light",
        400 => "Regular",
        500 => "Medium",
        600 => "SemiBold",
        700 => "Bold",
        800 => "ExtraBold",
        _ => "Black",
    }
}

#[cfg(test)]
mod catalog_tests {
    #[test]
    fn reads_the_weights_each_family_has() {
        // The licensed font files stay out of the repo; without them there is nothing to read.
        if super::font_files(&super::dir()).is_empty() {
            return;
        }
        let cat = super::catalog(std::path::Path::new("/nonexistent"));
        let season = cat
            .iter()
            .find(|f| f.name == "Season Mix")
            .expect("bundled");
        assert_eq!(
            season.weights.iter().copied().collect::<Vec<_>>(),
            vec![400, 500, 600, 700]
        );
        assert!(season.added.is_empty());
        assert_eq!(super::bucket(450), 500);
        assert_eq!(super::bucket(1000), 900);
    }
}
