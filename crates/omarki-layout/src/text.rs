/// Text measurement seam. The real implementation (shaping, fallback, browser-matching breaks) plugs in here.
pub trait TextMeasurer {
    fn measure(
        &self,
        text: &str,
        font_size: f32,
        weight: u16,
        line_height: f32,
        letter_spacing: f32,
        max_width: Option<f32>,
    ) -> (f32, f32);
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
        _weight: u16,
        line_height: f32,
        letter_spacing: f32,
        max_width: Option<f32>,
    ) -> (f32, f32) {
        let char_w = font_size * self.advance_em + letter_spacing;
        let word_w = |w: &str| w.chars().count() as f32 * char_w;
        let space = char_w;
        let mut lines = 0usize;
        let mut widest: f32 = 0.0;
        for para in text.split('\n') {
            let mut cur: f32 = 0.0;
            lines += 1;
            for word in para.split_whitespace() {
                let w = word_w(word);
                let next = if cur == 0.0 { w } else { cur + space + w };
                match max_width {
                    Some(max) if next > max && cur > 0.0 => {
                        widest = widest.max(cur);
                        lines += 1;
                        cur = w;
                    }
                    _ => cur = next,
                }
            }
            widest = widest.max(cur);
        }
        (widest.ceil(), lines.max(1) as f32 * line_height)
    }
}
