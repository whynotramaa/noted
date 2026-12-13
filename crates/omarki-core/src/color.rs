use crate::css::{CssError, CssValue, TokenNames};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const WHITE: Color = Color::rgb(255, 255, 255);
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const TRANSPARENT: Color = Color {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color { r, g, b, a: 255 }
    }

    pub fn hex(&self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    pub fn parse(s: &str) -> Result<Self, CssError> {
        let s = s.trim().to_ascii_lowercase();
        let bad = || CssError::Invalid("color", s.clone());
        if let Some(h) = s.strip_prefix('#') {
            let digit = |i: usize| u8::from_str_radix(&h[i..i + 1], 16).map_err(|_| bad());
            let pair = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map_err(|_| bad());
            return match h.len() {
                3 | 4 => {
                    let a = if h.len() == 4 { digit(3)? * 17 } else { 255 };
                    Ok(Color {
                        r: digit(0)? * 17,
                        g: digit(1)? * 17,
                        b: digit(2)? * 17,
                        a,
                    })
                }
                6 | 8 => {
                    let a = if h.len() == 8 { pair(6)? } else { 255 };
                    Ok(Color {
                        r: pair(0)?,
                        g: pair(2)?,
                        b: pair(4)?,
                        a,
                    })
                }
                _ => Err(bad()),
            };
        }
        if let Some(inner) = s
            .strip_prefix("rgba(")
            .or_else(|| s.strip_prefix("rgb("))
            .and_then(|r| r.strip_suffix(')'))
        {
            let parts: Vec<&str> = inner
                .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
                .filter(|p| !p.is_empty())
                .collect();
            if parts.len() < 3 {
                return Err(bad());
            }
            let ch = |p: &str| -> Result<u8, CssError> {
                if let Some(pct) = p.strip_suffix('%') {
                    let v: f32 = pct.parse().map_err(|_| bad())?;
                    Ok((v / 100.0 * 255.0).round().clamp(0.0, 255.0) as u8)
                } else {
                    let v: f32 = p.parse().map_err(|_| bad())?;
                    Ok(v.round().clamp(0.0, 255.0) as u8)
                }
            };
            let a = match parts.get(3) {
                Some(p) if p.ends_with('%') => ch(p)?,
                Some(p) => {
                    let v: f32 = p.parse().map_err(|_| bad())?;
                    (v * 255.0).round().clamp(0.0, 255.0) as u8
                }
                None => 255,
            };
            return Ok(Color {
                r: ch(parts[0])?,
                g: ch(parts[1])?,
                b: ch(parts[2])?,
                a,
            });
        }
        if let Some(inner) = s.strip_prefix("oklch(").and_then(|r| r.strip_suffix(')')) {
            let parts: Vec<&str> = inner
                .split(|c: char| c == '/' || c.is_whitespace())
                .filter(|p| !p.is_empty())
                .collect();
            if parts.len() < 3 {
                return Err(bad());
            }
            let num = |p: &str| -> Result<f32, CssError> {
                match p.strip_suffix('%') {
                    Some(v) => v.parse::<f32>().map(|x| x / 100.0).map_err(|_| bad()),
                    None => p.trim_end_matches("deg").parse().map_err(|_| bad()),
                }
            };
            let alpha = parts.get(3).map(|p| num(p)).transpose()?.unwrap_or(1.0);
            let mut c = Oklch {
                l: num(parts[0])?,
                c: num(parts[1])?,
                h: num(parts[2])?,
            }
            .to_color();
            c.a = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            return Ok(c);
        }
        match s.as_str() {
            "transparent" => Ok(Color::TRANSPARENT),
            "white" => Ok(Color::WHITE),
            "black" => Ok(Color::BLACK),
            "red" => Ok(Color::rgb(255, 0, 0)),
            _ => Err(bad()),
        }
    }

    pub fn relative_luminance(&self) -> f32 {
        let f = |c: u8| srgb_to_linear(c as f32 / 255.0);
        0.2126 * f(self.r) + 0.7152 * f(self.g) + 0.0722 * f(self.b)
    }

    pub fn contrast_ratio(&self, other: &Color) -> f32 {
        let (a, b) = (self.relative_luminance(), other.relative_luminance());
        let (hi, lo) = if a > b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }

    pub fn over(&self, bg: &Color) -> Color {
        let a = self.a as f32 / 255.0;
        let mix = |f: u8, b: u8| (f as f32 * a + b as f32 * (1.0 - a)).round() as u8;
        Color {
            r: mix(self.r, bg.r),
            g: mix(self.g, bg.g),
            b: mix(self.b, bg.b),
            a: 255,
        }
    }

    pub fn to_oklch(&self) -> Oklch {
        let r = srgb_to_linear(self.r as f32 / 255.0);
        let g = srgb_to_linear(self.g as f32 / 255.0);
        let b = srgb_to_linear(self.b as f32 / 255.0);
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        let ll = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
        let aa = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
        let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
        let c = (aa * aa + bb * bb).sqrt();
        let mut h = bb.atan2(aa).to_degrees();
        if h < 0.0 {
            h += 360.0;
        }
        Oklch { l: ll, c, h }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oklch {
    pub l: f32,
    pub c: f32,
    pub h: f32,
}

impl Oklch {
    fn to_linear(self) -> [f32; 3] {
        let (a, b) = (
            self.c * self.h.to_radians().cos(),
            self.c * self.h.to_radians().sin(),
        );
        let l_ = (self.l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m_ = (self.l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s_ = (self.l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        [
            4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
            -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
            -0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
        ]
    }

    /// Maps into sRGB by reducing chroma until the colour fits, keeping lightness and hue.
    pub fn to_color(self) -> Color {
        let mut probe = self;
        for _ in 0..24 {
            let lin = probe.to_linear();
            if lin.iter().all(|v| (-0.0005..=1.0005).contains(v)) {
                break;
            }
            probe.c *= 0.85;
        }
        let ch = |v: f32| (linear_to_srgb(v.clamp(0.0, 1.0)) * 255.0).round() as u8;
        let [r, g, b] = probe.to_linear();
        Color::rgb(ch(r), ch(g), ch(b))
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

impl CssValue for Color {
    fn to_css(&self, _: &dyn TokenNames) -> String {
        self.hex()
    }
    fn parse_css(s: &str, _: &dyn TokenNames) -> Result<Self, CssError> {
        Color::parse(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_forms() {
        assert_eq!(Color::parse("#fff").unwrap(), Color::WHITE);
        assert_eq!(Color::parse("#11223380").unwrap().a, 0x80);
        assert_eq!(
            Color::parse("rgb(10, 20, 30)").unwrap(),
            Color::rgb(10, 20, 30)
        );
        assert_eq!(Color::parse("rgba(0 0 0 / 0.5)").unwrap().a, 128);
    }

    #[test]
    fn oklch_round_trips_within_one_step() {
        for c in [
            Color::rgb(12, 99, 200),
            Color::rgb(250, 240, 10),
            Color::rgb(30, 30, 30),
        ] {
            let back = c.to_oklch().to_color();
            assert!((c.r as i16 - back.r as i16).abs() <= 1, "{c:?} {back:?}");
            assert!((c.g as i16 - back.g as i16).abs() <= 1, "{c:?} {back:?}");
            assert!((c.b as i16 - back.b as i16).abs() <= 1, "{c:?} {back:?}");
        }
    }

    #[test]
    fn contrast_black_white_is_21() {
        assert!((Color::BLACK.contrast_ratio(&Color::WHITE) - 21.0).abs() < 0.01);
    }
}
