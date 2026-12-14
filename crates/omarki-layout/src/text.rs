/// The face text is set in: the first family of a stack, weight and slant. Measurers that only
/// know one face may ignore the family, but must not ignore it when they can shape it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face<'a> {
    pub family: Option<&'a str>,
    pub weight: u16,
    pub italic: bool,
}

impl Face<'_> {
    pub const fn regular(weight: u16) -> Face<'static> {
        Face {
            family: None,
            weight,
            italic: false,
        }
    }
}

/// Text measurement seam. The real implementation (shaping, fallback, browser-matching breaks) plugs in here.
pub trait TextMeasurer {
    fn measure(
        &self,
        text: &str,
        font_size: f32,
        face: Face<'_>,
        line_height: f32,
        letter_spacing: f32,
        max_width: Option<f32>,
    ) -> (f32, f32);

    /// `line-height: normal` at this size. Browsers take it from the font's metrics; the default
    /// is the common 1.2 estimate.
    fn normal_line_height(&self, font_size: f32) -> f32 {
        font_size * 1.2
    }

    /// Byte offsets where lines after the first start when `text` wraps at `max_width`. Must
    /// agree with `measure`. The default reports none, and painters then keep one line per paragraph.
    fn breaks(
        &self,
        _text: &str,
        _font_size: f32,
        _face: Face<'_>,
        _letter_spacing: f32,
        _max_width: f32,
    ) -> Vec<usize> {
        Vec::new()
    }
}

/// What a greedy wrap produced: where lines after the first start, the widest line and the count.
pub struct Wrapped {
    pub breaks: Vec<usize>,
    pub widest: f32,
    pub lines: usize,
}

/// Greedy word wrap over pre-collapsed text, shared by every measurer so sizes and breaks agree.
/// `word` returns a word's advance; `space` is the advance of one space. A word wider than the
/// line still gets a line of its own, as in CSS without `overflow-wrap`.
pub fn wrap(
    text: &str,
    max_width: Option<f32>,
    space: f32,
    word: &mut dyn FnMut(&str) -> f32,
) -> Wrapped {
    let mut out = Wrapped {
        breaks: Vec::new(),
        widest: 0.0,
        lines: 0,
    };
    let mut para_start = 0;
    for para in text.split('\n') {
        if para_start > 0 {
            out.breaks.push(para_start);
        }
        out.lines += 1;
        let mut line = 0f32;
        let mut at = para_start;
        for (i, w) in para.split(' ').enumerate() {
            let ww = word(w);
            if i == 0 {
                line = ww;
            } else if max_width.is_some_and(|m| line + space + ww > m + 0.01) {
                out.widest = out.widest.max(line);
                out.breaks.push(at);
                out.lines += 1;
                line = ww;
            } else {
                line += space + ww;
            }
            at += w.len() + 1;
        }
        out.widest = out.widest.max(line);
        para_start += para.len() + 1;
    }
    out
}

/// Average-advance estimate with greedy word wrap. Good enough for structure and overflow checks, not for fidelity.
pub struct ApproxText {
    pub advance_em: f32,
}

impl Default for ApproxText {
    fn default() -> Self {
        ApproxText { advance_em: 0.52 }
    }
}

impl TextMeasurer for ApproxText {
    fn measure(
        &self,
        text: &str,
        font_size: f32,
        _face: Face<'_>,
        line_height: f32,
        letter_spacing: f32,
        max_width: Option<f32>,
    ) -> (f32, f32) {
        let char_w = font_size * self.advance_em + letter_spacing;
        let w = wrap(text, max_width, char_w, &mut |w| {
            w.chars().count() as f32 * char_w
        });
        let (widest, lines) = (w.widest, w.lines);
        (widest.ceil(), lines.max(1) as f32 * line_height)
    }

    fn breaks(
        &self,
        text: &str,
        font_size: f32,
        _face: Face<'_>,
        letter_spacing: f32,
        max_width: f32,
    ) -> Vec<usize> {
        let char_w = font_size * self.advance_em + letter_spacing;
        wrap(text, Some(max_width), char_w, &mut |w| {
            w.chars().count() as f32 * char_w
        })
        .breaks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaks_agree_with_measure() {
        let m = ApproxText { advance_em: 0.5 };
        let text = "aaaa bbbb cccc\ndd";
        let (_, h) = m.measure(text, 10.0, Face::regular(400), 10.0, 0.0, Some(50.0));
        let b = m.breaks(text, 10.0, Face::regular(400), 0.0, 50.0);
        assert_eq!(b, vec![10, 15]);
        assert_eq!(h, (b.len() + 1) as f32 * 10.0);
        assert_eq!(&text[b[0]..b[1] - 1], "cccc");
    }
}
