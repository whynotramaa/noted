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

/// Loads every `.ttf` in the font folder. Returns how many it found.
pub fn load(cx: &App) -> usize {
    let Ok(entries) = std::fs::read_dir(dir()) else {
        log::warn!(
            "no fonts at {}: run design-system/scripts/build-app-fonts.py",
            dir().display()
        );
        return 0;
    };
    let fonts: Vec<Cow<'static, [u8]>> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "ttf"))
        .filter_map(|p| std::fs::read(p).ok().map(Cow::Owned))
        .collect();
    let n = fonts.len();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        log::warn!("fonts: {e}");
    }
    n
}
