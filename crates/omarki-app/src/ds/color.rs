//! Colour maths for the picker: HSV, the space a saturation square and a hue bar edit, and CSS output.

/// Hue in degrees (0 to 360), saturation, value and alpha in 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsva {
    pub h: f32,
    pub s: f32,
    pub v: f32,
    pub a: f32,
}

impl Hsva {
    pub fn from_rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d == 0.0 {
            0.0
        } else if max == r {
            60.0 * ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        let s = if max == 0.0 { 0.0 } else { d / max };
        Hsva { h, s, v: max, a }
    }

    pub fn rgb(self) -> [f32; 3] {
        let c = self.v * self.s;
        let hp = (self.h.rem_euclid(360.0)) / 60.0;
        let x = c * (1.0 - (hp.rem_euclid(2.0) - 1.0).abs());
        let (r, g, b) = match hp as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = self.v - c;
        [r + m, g + m, b + m]
    }

    pub fn rgba(self) -> gpui::Rgba {
        let [r, g, b] = self.rgb();
        gpui::Rgba { r, g, b, a: self.a }
    }

    /// The pure hue at full saturation and value: the colour of the square's top-right corner.
    pub fn hue_only(self) -> gpui::Rgba {
        Hsva {
            s: 1.0,
            v: 1.0,
            a: 1.0,
            ..self
        }
        .rgba()
    }

    /// `#rrggbb`, alpha left out.
    pub fn hex(self) -> String {
        Hsva { a: 1.0, ..self }.css()
    }

    /// `#rrggbb` when opaque, `rgba(r, g, b, a)` otherwise.
    pub fn css(self) -> String {
        let [r, g, b] = self
            .rgb()
            .map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        if self.a >= 0.999 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            let a = (self.a.clamp(0.0, 1.0) * 100.0).round() / 100.0;
            format!("rgba({r}, {g}, {b}, {a})")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Hsva;

    #[test]
    fn round_trips_through_rgb_and_writes_css() {
        for (r, g, b) in [
            (0.09, 0.094, 0.102),
            (1.0, 0.416, 0.0),
            (0.294, 0.247, 0.839),
            (0.5, 0.5, 0.5),
        ] {
            let c = Hsva::from_rgba(r, g, b, 1.0).rgb();
            assert!((c[0] - r).abs() < 1e-4 && (c[1] - g).abs() < 1e-4 && (c[2] - b).abs() < 1e-4);
        }
        assert_eq!(
            Hsva {
                h: 0.0,
                s: 1.0,
                v: 1.0,
                a: 1.0
            }
            .css(),
            "#ff0000"
        );
        assert_eq!(
            Hsva {
                h: 120.0,
                s: 1.0,
                v: 1.0,
                a: 0.5
            }
            .css(),
            "rgba(0, 255, 0, 0.5)"
        );
        assert_eq!(
            Hsva {
                h: 240.0,
                s: 0.0,
                v: 0.0,
                a: 1.0
            }
            .css(),
            "#000000"
        );
        assert_eq!(Hsva::from_rgba(1.0, 0.0, 1.0, 1.0).h, 300.0);
    }
}
