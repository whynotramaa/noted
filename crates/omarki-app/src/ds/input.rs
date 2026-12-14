//! A one-line value editor for inspector fields: no IME, no mouse selection. It starts with
//! everything selected, so the first keystroke replaces the value, as in every design tool.

#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// Text changed or nothing happened; stay in edit.
    Edit,
    Commit,
    Cancel,
    /// Arrow keys: commit the value moved by this many steps.
    Nudge(f32),
}

#[derive(Clone, Debug)]
pub struct LineEdit {
    pub text: String,
    /// Caret as a char index.
    pub caret: usize,
    pub all: bool,
}

impl LineEdit {
    pub fn new(text: &str) -> Self {
        LineEdit {
            caret: text.chars().count(),
            text: text.to_string(),
            all: true,
        }
    }

    fn byte(&self, ch: usize) -> usize {
        self.text
            .char_indices()
            .nth(ch)
            .map_or(self.text.len(), |(b, _)| b)
    }

    /// `key` is GPUI's key name, `typed` the character it produces, if any.
    pub fn key(&mut self, key: &str, typed: Option<&str>, shift: bool, ctrl: bool) -> Outcome {
        // Some platforms report the space bar by name only.
        let typed = typed.or((key == "space").then_some(" "));
        let n = self.text.chars().count();
        match key {
            "enter" | "tab" => return Outcome::Commit,
            "escape" => return Outcome::Cancel,
            "up" => return Outcome::Nudge(if shift { 10.0 } else { 1.0 }),
            "down" => return Outcome::Nudge(if shift { -10.0 } else { -1.0 }),
            "left" => {
                self.caret = if self.all {
                    0
                } else {
                    self.caret.saturating_sub(1)
                }
            }
            "right" => self.caret = if self.all { n } else { (self.caret + 1).min(n) },
            "home" => self.caret = 0,
            "end" => self.caret = n,
            "a" if ctrl => {
                self.all = true;
                return Outcome::Edit;
            }
            "backspace" | "delete" if self.all => {
                self.text.clear();
                self.caret = 0;
            }
            "backspace" if self.caret > 0 => {
                let (a, b) = (self.byte(self.caret - 1), self.byte(self.caret));
                self.text.replace_range(a..b, "");
                self.caret -= 1;
            }
            "delete" if self.caret < n => {
                let (a, b) = (self.byte(self.caret), self.byte(self.caret + 1));
                self.text.replace_range(a..b, "");
            }
            _ => match typed {
                Some(t) if !ctrl && !t.chars().any(char::is_control) => {
                    if self.all {
                        self.text.clear();
                        self.caret = 0;
                    }
                    let at = self.byte(self.caret);
                    self.text.insert_str(at, t);
                    self.caret += t.chars().count();
                }
                _ => return Outcome::Edit,
            },
        }
        self.all = false;
        Outcome::Edit
    }

    /// Inserts text at the caret, replacing everything if it is all selected.
    pub fn insert(&mut self, t: &str) {
        if self.all {
            self.text.clear();
            self.caret = 0;
            self.all = false;
        }
        let at = self.byte(self.caret);
        self.text.insert_str(at, t);
        self.caret += t.chars().count();
    }

    /// Text before and after the caret, for drawing it.
    pub fn split(&self) -> (&str, &str) {
        self.text.split_at(self.byte(self.caret))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(e: &mut LineEdit, s: &str) {
        for c in s.chars() {
            e.key(&c.to_string(), Some(&c.to_string()), false, false);
        }
    }

    #[test]
    fn first_key_replaces_then_edits_at_the_caret() {
        let mut e = LineEdit::new("24px");
        typed(&mut e, "32");
        assert_eq!(e.text, "32");
        e.key("left", None, false, false);
        typed(&mut e, "1");
        assert_eq!(e.text, "312");
        e.key("backspace", None, false, false);
        assert_eq!((e.text.as_str(), e.split().0), ("32", "3"));
        e.key("end", None, false, false);
        typed(&mut e, "px");
        assert_eq!(e.text, "32px");
    }

    #[test]
    fn keys_that_end_or_nudge() {
        let mut e = LineEdit::new("1");
        assert_eq!(e.key("up", None, true, false), Outcome::Nudge(10.0));
        assert_eq!(e.key("down", None, false, false), Outcome::Nudge(-1.0));
        assert_eq!(e.key("enter", None, false, false), Outcome::Commit);
        assert_eq!(e.key("escape", None, false, false), Outcome::Cancel);
        assert_eq!(e.key("c", Some("c"), false, true), Outcome::Edit);
        assert_eq!(e.text, "1", "ctrl chords never type");
    }

    #[test]
    fn space_types_even_without_a_key_char() {
        let mut e = LineEdit::new("");
        typed(&mut e, "a");
        e.key("space", None, false, false);
        typed(&mut e, "b");
        assert_eq!(e.text, "a b");
    }

    #[test]
    fn multibyte_text_is_safe() {
        let mut e = LineEdit::new("a·b");
        e.all = false;
        e.key("left", None, false, false);
        e.key("backspace", None, false, false);
        assert_eq!(e.text, "ab");
    }
}
