//! Inkfolk avatars (MIT, vendored in `design-system/src/vendor/inkfolk`), ported so a seed gives the
//! byte-identical SVG on web and desktop. Always seeded by a stable ID, never a name or email.
//! The `avatar_matches_the_web_build` test holds the port to the JS output.

use std::f64::consts::PI;
use std::fmt::Write as _;

const BLACK: &str = "#181622";
const CREAM: &str = "#fffaf2";
const WHITE: &str = "#fff";
const PAPER: [&str; 8] = [
    "#ffd77b", "#ffbca6", "#abbaff", "#a1e1cf", "#ffafd5", "#c8afff", "#9fdcff", "#cae992",
];
const ACCENTS: [&str; 8] = [
    "#5544d8", "#ff6049", "#ffb724", "#147c76", "#f778af", "#216dda", "#e34554", "#262438",
];
const SKINS: [&str; 9] = [
    "#ffd3ac", "#ac6040", "#ffbd8d", "#754334", "#e89962", "#c67c50", "#ffdfc5", "#8d5038",
    "#f2b48a",
];
const HAIRS: [&str; 13] = [
    "#231c28", "#442938", "#221f2d", "#c14f2f", "#713c28", "#252238", "#ffbb44", "#161624",
    "#ff8fc7", "#5b8cff", "#9c7bff", "#3fbfa3", "#9a9aa8",
];
const HAIR: [&str; 14] = [
    "waves", "curls", "bob", "bun", "crop", "long", "beanie", "coils", "bald", "scarf", "spiky",
    "mohawk", "ponytail", "afro",
];
const GLASSES: [&str; 4] = ["none", "round", "square", "shades"];
const MOUTH: [&str; 6] = ["smile", "grin", "calm", "laugh", "smirk", "wow"];
const EXTRA: [&str; 4] = ["none", "headphones", "flower", "sparkle"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Folk,
    Ink,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Shape {
    Circle,
    Rounded,
}

/// FNV-1a over UTF-16 code units, as `hash.js` does with `charCodeAt`.
fn hash_seed(input: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for u in input.encode_utf16() {
        h ^= u as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

struct Dice<'a>(&'a str);

impl Dice<'_> {
    fn roll(&self, key: &str, max: u32) -> u32 {
        let mut n = hash_seed(&format!("{}|{key}", self.0));
        n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
        n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
        (n ^ (n >> 16)) % max
    }
}

/// A number as JavaScript prints it in a template string.
fn n(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    format!("{v}")
}

fn p(d: &str, c: &str, s: f64, ink: &str) -> String {
    format!(
        r#"<path d="{d}" fill="{c}" stroke="{ink}" stroke-width="{}"/>"#,
        n(s)
    )
}

#[allow(clippy::too_many_arguments)]
fn rect(x: f64, y: f64, w: f64, h: f64, c: &str, r: f64, s: f64, ink: &str) -> String {
    format!(
        r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{c}" stroke="{ink}" stroke-width="{}"/>"#,
        n(x),
        n(y),
        n(w),
        n(h),
        n(r),
        n(s)
    )
}

#[allow(clippy::too_many_arguments)]
fn oval(x: f64, y: f64, w: f64, h: f64, c: &str, s: f64, ink: &str) -> String {
    format!(
        r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{c}" stroke="{ink}" stroke-width="{}"/>"#,
        n(x),
        n(y),
        n(w),
        n(h),
        n(s)
    )
}

fn dot(x: f64, y: f64, r: f64, c: &str, s: f64, ink: &str) -> String {
    oval(x, y, r, r, c, s, ink)
}

fn g(t: &str, art: &str) -> String {
    format!(r#"<g transform="{t}">{art}</g>"#)
}

fn reflect(art: &str) -> String {
    format!("{art}{}", g("translate(160 0) scale(-1 1)", art))
}

fn repeat(count: usize, f: impl Fn(f64) -> String) -> String {
    (0..count).map(|i| f(i as f64)).collect()
}

fn portrait(r: &Dice, ink: bool) -> String {
    let pick =
        |key: &str, choices: &[&'static str]| choices[r.roll(key, choices.len() as u32) as usize];
    let hair = pick("hair", &HAIR);
    let glasses = if r.roll("specs", 5) < 2 {
        pick("glasses", &GLASSES)
    } else {
        "none"
    };
    let mouth = pick("mouth", &MOUTH);
    let extra = if r.roll("extras", 3) != 0 {
        "none"
    } else {
        pick("extra", &EXTRA)
    };
    let skin = if ink {
        WHITE
    } else {
        SKINS[r.roll("skin", SKINS.len() as u32) as usize]
    };
    let h = if ink {
        BLACK
    } else {
        HAIRS[r.roll("hairColor", HAIRS.len() as u32) as usize]
    };
    let shirt = if ink {
        if r.roll("shirt", 2) != 0 {
            WHITE
        } else {
            BLACK
        }
    } else {
        ACCENTS[r.roll("shirt", 8) as usize]
    };
    let trim = if ink {
        BLACK
    } else {
        ACCENTS[r.roll("hat", 7) as usize]
    };
    let w = if ink { 2.1 } else { 1.9 };

    let background_hair = match hair {
        "long" => p(
            "M32 132Q33 103 34 72Q30 20 80 21Q130 18 126 75L135 137Z",
            h,
            w,
            BLACK,
        ),
        "bob" => rect(31., 24., 98., 97., h, 39., w, BLACK),
        "bun" => dot(66., 30., 24., h, w, BLACK) + &dot(86., 24., 20., h, w, BLACK),
        "coils" => repeat(14, |i| {
            dot(
                80. + 42. * (i * 0.45).cos(),
                66. + 36. * (i * 0.45).sin(),
                18. + r.roll(&format!("curl{i}"), 7) as f64,
                h,
                1.,
                BLACK,
            )
        }),
        "scarf" => p(
            "M29 145Q35 110 32 76C30 4 125 1 127 68Q127 113 137 145Z",
            trim,
            w,
            BLACK,
        ),
        "ponytail" => p(
            "M110 46Q146 52 140 98Q137 122 120 132Q130 98 112 74Z",
            h,
            w,
            BLACK,
        ),
        "afro" => {
            dot(80., 54., 44., h, w, BLACK)
                + &repeat(16, |i| {
                    dot(
                        80. + 46. * ((i * PI) / 8.).cos(),
                        54. + 40. * ((i * PI) / 8.).sin(),
                        15. + r.roll(&format!("puff{i}"), 5) as f64,
                        h,
                        w,
                        BLACK,
                    )
                })
                + &dot(80., 54., 46., h, 0., BLACK)
        }
        _ => String::new(),
    };

    let mut body = p(
        "M12 176Q12 131 57 123L106 123Q149 131 148 176Z",
        shirt,
        w,
        BLACK,
    );
    if r.roll("pattern", 3) == 1 {
        body += &repeat(3, |i| {
            p(
                &format!(
                    "M{} {}h{}",
                    n(26. - i * 5.),
                    n(143. + i * 9.),
                    n(108. + i * 10.)
                ),
                "none",
                3.,
                if shirt == WHITE { BLACK } else { CREAM },
            )
        });
    }
    body += &p(
        "M64 99L63 122Q60 128 51 129Q83 158 109 128Q97 126 96 120L96 101Z",
        skin,
        w,
        BLACK,
    );
    body += &p("M65 103L95 101L95 115Q82 126 65 120Z", BLACK, 0., BLACK);
    body += &p(
        "M46 131Q81 166 114 130M33 150L31 163M129 149L132 164",
        "none",
        w,
        BLACK,
    );

    let ears = reflect(
        &(oval(43., 84., 10., 12., skin, w, BLACK) + &p("M39 84q2-7 7 1", "none", w, BLACK)),
    );
    let head = p(
        "M43 68C43 42 60 31 82 31C110 31 120 49 118 78C117 102 111 117 87 119C62 121 47 109 45 89",
        skin,
        w,
        BLACK,
    );
    let brows = reflect(&g(
        &format!("rotate({} 63 69)", r.roll("brow", 20) as i64 - 10),
        &p(
            "M56 69Q62 66 68 68",
            "none",
            if ink { 3.2 } else { 2.6 },
            if h == BLACK { h } else { BLACK },
        ),
    ));
    let eyes = format!(
        r#"<g class="of-blink">{}</g>"#,
        reflect(&oval(64., 80., 2.9, 4.6, BLACK, 0., BLACK))
    );
    let mut face = brows + &eyes + &p("M82 79q0 6 3 10q1 3-6 3", "none", 1.8, BLACK);
    face += &if ink {
        reflect(&p("M55 91l-2 3m6-2-2 3m6-3-2 3", "none", 1., BLACK))
    } else {
        reflect(&oval(58., 92., 7., 3.5, "#fc8668", 0., BLACK))
    };
    if r.roll("freckle", 4) == 0 {
        face += &reflect(
            &(dot(56., 89., 0.9, BLACK, 0., BLACK)
                + &dot(61., 92., 0.9, BLACK, 0., BLACK)
                + &dot(63., 89., 0.9, BLACK, 0., BLACK)),
        );
    }
    face += &match mouth {
        "smile" => p("M74 101q8 7 17-2", "none", 2.2, BLACK),
        "calm" => p("M77 102l9-1", "none", 2.2, BLACK),
        "grin" => p("M70 99q11 3 23-1-3 10-12 10-7 0-11-9", WHITE, 1.8, BLACK),
        "laugh" => {
            p("M72 98q10 3 20-1-1 13-10 13-9 0-10-12", BLACK, 1.7, BLACK)
                + &p(
                    "M76 105q7-4 12 0-5 7-12 0",
                    if ink { WHITE } else { "#ff847e" },
                    0.,
                    BLACK,
                )
        }
        "smirk" => p("M73 103q9 2 18-6", "none", 2.2, BLACK) + &p("M90 96l3 2", "none", 1.6, BLACK),
        _ => oval(82., 104., 4., 5.2, BLACK, 0., BLACK),
    };

    let specs = if glasses == "none" {
        String::new()
    } else {
        let lens = if glasses == "round" {
            dot(63., 81., 13., "none", 2.4, BLACK)
        } else {
            rect(
                49.,
                71.,
                27.,
                19.,
                if glasses == "shades" { BLACK } else { "none" },
                6.,
                2.5,
                BLACK,
            )
        };
        let glare = if glasses == "shades" {
            p("M56 82l5-6m0 8 6-8", "none", 1.5, WHITE)
        } else {
            String::new()
        };
        reflect(&(lens + &glare + &p("M50 78l-8-3", "none", 2.4, BLACK)))
            + &p("M76 79q4-3 8 0", "none", 2.3, BLACK)
    };

    let locks = match hair {
        "waves" => {
            p(
                "M40 76Q21 42 47 36C43 20 65 9 85 20Q120 6 124 35Q140 49 119 76L113 73L107 45Q79 65 60 52Q56 65 48 65L47 79Z",
                h,
                w,
                BLACK,
            ) + &p("M52 32Q58 22 70 26M95 29Q111 24 113 37", "none", 1.6, CREAM)
        }
        "curls" => {
            repeat(9, |i| {
                dot(
                    43. + 9. * i,
                    52. - (i * 0.39).sin() * 18. + r.roll(&format!("x{i}"), 8) as f64,
                    12. + r.roll(&format!("y{i}"), 6) as f64,
                    h,
                    w,
                    h,
                )
            }) + &repeat(4, |i| {
                p(
                    &format!("M{} {}q-1-7 6-6", n(47. + i * 17.), n(48. - i.sin() * 14.)),
                    "none",
                    1.5,
                    CREAM,
                )
            })
        }
        "bob" => {
            p(
                "M42 78Q23 19 80 21Q135 19 120 83L111 56L92 58L88 45L86 58H54L45 84Z",
                h,
                w,
                BLACK,
            ) + &p("M44 64Q46 42 54 39M64 51L66 40", "none", 1.3, WHITE)
        }
        "bun" => {
            p(
                "M40 76Q23 26 75 23Q124 20 122 75L112 68Q102 48 83 43Q70 60 52 62L46 80Z",
                h,
                w,
                BLACK,
            ) + &p(
                "M56 48Q69 42 78 28M48 44l13-13M68 17q9-9 18-3",
                "none",
                1.4,
                CREAM,
            )
        }
        "crop" => p(
            "M43 78Q34 65 39 45Q38 31 58 29L56 20L79 23L96 14L95 22Q131 22 118 77L113 65Q114 54 102 46L63 53L53 50L48 78Z",
            h,
            w,
            BLACK,
        ),
        "long" => {
            p(
                "M39 97C22 57 33 22 75 21Q117 15 123 68Q113 65 100 40Q84 60 55 61Q55 89 39 97Z",
                h,
                w,
                BLACK,
            ) + &p("M45 74Q42 38 82 29", "none", 1.4, WHITE)
        }
        "coils" => {
            repeat(8, |i| {
                dot(
                    42. + i * 10.,
                    50. - (i * 0.45).sin() * 13.,
                    10. + r.roll(&format!("coil{i}"), 8) as f64,
                    h,
                    0.,
                    BLACK,
                )
            }) + &p(
                "M38 48q-4-10 8-11m13-5q-1-7 8-5m29 6q6-6 10 0",
                "none",
                1.6,
                CREAM,
            )
        }
        "beanie" => {
            p("M38 61Q26 13 78 13Q126 13 123 59Z", trim, w, BLACK)
                + &repeat(5, |i| {
                    p(
                        &format!("M{} 46q0-16 {} -23", n(49. + i * 16.), n((2. - i) * 6.)),
                        "none",
                        1.4,
                        if ink { WHITE } else { BLACK },
                    )
                })
                + &rect(34., 44., 93., 20., trim, 7., w, BLACK)
                + &rect(86., 47., 22., 14., CREAM, 2., 1.6, BLACK)
                + &p("M91 55l4 2 7-5", "none", 1.8, BLACK)
        }
        "scarf" => {
            p(
                "M54 116Q27 106 35 55C43 4 120 2 126 65Q137 109 114 128L102 122Q129 74 91 43Q42 51 54 116Z",
                trim,
                w,
                BLACK,
            ) + &p("M43 111Q26 52 66 33", "none", 1.6, WHITE)
        }
        "spiky" => {
            p(
                "M43 76Q35 52 44 41L38 22L56 31L60 11L72 27L83 7L91 27L105 12L106 31L124 24L117 45Q125 60 119 77L112 60Q99 47 80 49Q61 47 50 59Z",
                h,
                w,
                BLACK,
            ) + &p("M60 26l4-8M86 22l3-9", "none", 1.4, CREAM)
        }
        "mohawk" => {
            p(
                "M64 42Q62 22 70 6Q77 15 82 4Q88 15 93 7Q99 24 97 42Q81 35 64 42Z",
                h,
                w,
                BLACK,
            ) + &p("M75 14q2 8 1 18", "none", 1.3, CREAM)
        }
        "ponytail" => {
            p(
                "M40 76Q23 26 75 23Q124 20 122 75L112 68Q104 50 84 45Q70 60 52 62L46 80Z",
                h,
                w,
                BLACK,
            ) + &dot(117., 50., 5.5, trim, 1.6, BLACK)
                + &p("M56 36Q66 28 80 29", "none", 1.4, CREAM)
        }
        "afro" => {
            repeat(7, |i| {
                dot(
                    46. + i * 11.3,
                    44. - ((i / 6.) * PI).sin() * 10. + r.roll(&format!("fro{i}"), 5) as f64,
                    11. + r.roll(&format!("froR{i}"), 4) as f64,
                    h,
                    w,
                    h,
                )
            }) + &repeat(4, |i| {
                p(
                    &format!("M{} {}q2-6 8-4", n(50. + i * 18.), n(36. - i.sin() * 8.)),
                    "none",
                    1.5,
                    CREAM,
                )
            })
        }
        _ => String::new(),
    };

    let earring = if r.roll("ear", 3) == 0 {
        reflect(&dot(
            42.,
            96.,
            4.2,
            if ink { WHITE } else { "#ffd43f" },
            1.7,
            BLACK,
        ))
    } else {
        String::new()
    };
    let beard = if r.roll("beard", 4) == 0
        && !["scarf", "bun", "long", "bob", "ponytail"].contains(&hair)
    {
        p(
            "M44 81Q52 107 66 102L69 111Q79 116 96 109L98 103Q112 107 118 80Q120 126 85 126Q46 126 44 81Z",
            h,
            1.6,
            BLACK,
        )
    } else {
        String::new()
    };
    // `sparkle` draws nothing here and nothing on the web: never a sparkle.
    let accessory = match extra {
        "headphones" => {
            p("M37 84Q28 6 80 8Q132 6 123 84", "none", 6., BLACK)
                + &p("M37 84Q28 6 80 8Q132 6 123 84", "none", 3., trim)
                + &reflect(
                    &(rect(27., 70., 17., 30., trim, 7., w, BLACK)
                        + &rect(33., 76., 5., 18., BLACK, 2., 0., BLACK)),
                )
        }
        "flower" => {
            repeat(5, |i| {
                dot(
                    114. + 7. * ((i * 2. * PI) / 5.).cos(),
                    40. + 7. * ((i * 2. * PI) / 5.).sin(),
                    5.5,
                    if ink { WHITE } else { "#ff8fc7" },
                    1.5,
                    BLACK,
                )
            }) + &dot(
                114.,
                40.,
                4.,
                if ink { BLACK } else { "#ffd43f" },
                1.5,
                BLACK,
            )
        }
        _ => String::new(),
    };

    let mut out = background_hair;
    out += &body;
    out += &g(
        &format!("rotate({} 80 106)", r.roll("angle", 13) as i64 - 6),
        &(ears
            + &head
            + &beard
            + &g("translate(2 0)", &(face + &specs))
            + &earring
            + &locks
            + &accessory),
    );
    out
}

/// The avatar SVG for `seed` (a stable user, agent or workspace ID), 160 units square.
pub fn avatar_svg(seed: &str, style: Style, shape: Shape) -> String {
    let seed = seed.trim();
    assert!(!seed.is_empty(), "avatars are seeded by a stable ID");
    let style_id = match style {
        Style::Folk => "folk",
        Style::Ink => "ink",
    };
    let r = Dice(seed);
    // `queryFor` in generate.js, for the settings the design system uses.
    let mut query = format!("seed={}", url_encode(seed));
    query.push_str("&size=160");
    if shape == Shape::Rounded {
        query.push_str("&shape=rounded");
    }
    query.push_str("&motion=false");
    let mut id = String::from("odd");
    write!(id, "{}", radix36(hash_seed(&format!("{query}{style_id}")))).ok();
    let bg = PAPER[r.roll(&format!("paper/{style_id}"), PAPER.len() as u32) as usize];
    let radius = match shape {
        Shape::Circle => 80,
        Shape::Rounded => 32,
    };
    let art = portrait(&r, style == Style::Ink);
    let name = match style {
        Style::Folk => "Folks",
        Style::Ink => "Ink",
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 160" width="160" height="160" role="img" aria-label="{name} avatar"><defs><clipPath id="{id}"><rect width="160" height="160" rx="{radius}"/></clipPath></defs><g clip-path="url(#{id})" stroke-linecap="round" stroke-linejoin="round"><rect width="160" height="160" fill="{bg}"/><g transform="translate(80 80) rotate(0) scale(1 1) translate(-80 -80)"><g id="{id}head">{art}</g></g></g></svg>"#
    )
}

/// `<n-avatar>` for GPUI: the SVG is built once per seed and kept as a decoded image.
pub fn avatar(
    th: &super::tokens::Theme,
    seed: &str,
    size: gpui::Pixels,
    shape: Shape,
) -> impl gpui::IntoElement {
    use gpui::{Styled, img};
    thread_local! {
        static CACHE: std::cell::RefCell<std::collections::HashMap<(String, Shape), std::sync::Arc<gpui::Image>>> =
            Default::default();
    }
    let image = CACHE.with(|c| {
        c.borrow_mut()
            .entry((seed.to_string(), shape))
            .or_insert_with(|| {
                std::sync::Arc::new(gpui::Image::from_bytes(
                    gpui::ImageFormat::Svg,
                    avatar_svg(seed, Style::Folk, shape).into_bytes(),
                ))
            })
            .clone()
    });
    let radius = match shape {
        Shape::Circle => size / 2.,
        Shape::Rounded => th.radius("md"),
    };
    img(image).size(size).flex_none().rounded(radius)
}

/// This machine's stable user ID, made once and kept in the config directory. Avatars are seeded
/// by it, never by a name or an email.
pub fn local_user_id() -> String {
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .unwrap_or_else(std::env::temp_dir)
        .join("omarki");
    let path = dir.join("user-id");
    if let Ok(id) = std::fs::read_to_string(&path)
        && id.trim().starts_with("usr_")
    {
        return id.trim().to_string();
    }
    let id = format!("usr_{}", ulid::Ulid::generate());
    let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, &id));
    id
}

fn radix36(mut v: u32) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if v == 0 {
        return "0".into();
    }
    let mut s = Vec::new();
    while v > 0 {
        s.push(D[(v % 36) as usize]);
        v /= 36;
    }
    s.reverse();
    String::from_utf8(s).expect("ascii")
}

/// `URLSearchParams` encoding for the characters stable IDs use.
fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => write!(out, "%{b:02X}").expect("string"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Same seed, same bytes as `avatarSvg` in design-system/src/js/avatar.js.
    #[test]
    fn avatar_matches_the_web_build() {
        let script = r#"
globalThis.HTMLElement ??= class {};
const { avatarSvg } = await import(process.argv[1]);
const out = [];
for (let i = 0; i < 300; i++) for (const style of ["folk", "ink"]) for (const shape of ["circle", "rounded"])
  out.push(avatarSvg("usr_" + i.toString(36) + "x" + (i * 7919), { style, shape }));
out.push(avatarSvg("agent_01JF9Q", { style: "folk" }));
process.stdout.write(JSON.stringify(out));
"#;
        let js = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../design-system/src/js/avatar.js"
        );
        let Ok(o) = std::process::Command::new("node")
            .args(["--input-type=module", "-e", script, js])
            .output()
        else {
            eprintln!("node not found: skipping the web comparison");
            return;
        };
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let want: Vec<String> = serde_json::from_slice(&o.stdout).unwrap();
        let mut got = Vec::new();
        for i in 0..300u32 {
            for style in [Style::Folk, Style::Ink] {
                for shape in [Shape::Circle, Shape::Rounded] {
                    got.push(avatar_svg(
                        &format!("usr_{}x{}", radix36(i), i * 7919),
                        style,
                        shape,
                    ));
                }
            }
        }
        got.push(avatar_svg("agent_01JF9Q", Style::Folk, Shape::Circle));
        assert_eq!(want.len(), got.len());
        for (k, (w, g)) in want.iter().zip(&got).enumerate() {
            assert_eq!(w, g, "avatar {k} differs");
        }
        assert!(
            got.iter().all(|s| !s.contains("M0 -9Q1 -1 7 0")),
            "never a sparkle"
        );
    }
}
