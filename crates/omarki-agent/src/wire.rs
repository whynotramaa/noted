//! What the agent sees on the wire. Ids become short session handles (`@12`), whole floats lose
//! their `.0`, and the payload goes out once. Tools themselves work in full ids; only this layer
//! knows about handles, so files and logs never contain them.

use std::collections::HashMap;

use serde_json::Value as J;

const ID_KEYS: &[&str] = &["id", "ids", "parent", "root", "node", "component", "item"];

#[derive(Default)]
pub struct Handles {
    short: HashMap<String, String>,
    long: Vec<String>,
}

fn is_ulid(s: &str) -> bool {
    s.len() == 26
        && s.as_bytes()[0] <= b'7'
        && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'H' | b'J' | b'K' | b'M' | b'N' | b'P'..=b'T' | b'V'..=b'Z'))
}

impl Handles {
    fn shorten_id(&mut self, long: &str) -> String {
        if let Some(h) = self.short.get(long) {
            return h.clone();
        }
        self.long.push(long.to_string());
        let h = format!("@{}", self.long.len());
        self.short.insert(long.to_string(), h.clone());
        h
    }

    fn expand_id(&self, s: &str) -> Option<&str> {
        let n: usize = s.strip_prefix('@')?.parse().ok()?;
        self.long.get(n.checked_sub(1)?).map(String::as_str)
    }

    /// Rewrites handles back to full ids, only under keys that carry ids.
    pub fn expand_args(&self, args: &mut J) {
        let J::Object(map) = args else { return };
        for (k, v) in map.iter_mut() {
            if !ID_KEYS.contains(&k.as_str()) {
                continue;
            }
            match v {
                J::String(s) => {
                    if let Some(l) = self.expand_id(s) {
                        *s = l.to_string();
                    }
                }
                J::Array(items) => {
                    for item in items {
                        if let J::String(s) = item
                            && let Some(l) = self.expand_id(s)
                        {
                            *s = l.to_string();
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Replaces every full id with its handle, in values, keys and running text.
    pub fn shorten(&mut self, v: &mut J) {
        match v {
            J::String(s) => {
                if s.len() >= 26 {
                    *s = self.shorten_text(s);
                }
            }
            J::Array(items) => items.iter_mut().for_each(|i| self.shorten(i)),
            J::Object(map) => {
                for val in map.values_mut() {
                    self.shorten(val);
                }
                // Keys are almost never ids, so only rebuild the map when one is.
                if map.keys().any(|k| k.len() >= 26) {
                    let old = std::mem::take(map);
                    for (k, val) in old {
                        map.insert(self.shorten_text(&k), val);
                    }
                }
            }
            J::Number(n) => {
                if let Some(f) = n.as_f64()
                    && !n.is_i64()
                    && !n.is_u64()
                    && f.fract() == 0.0
                    && f.abs() < 9e15
                {
                    *v = J::from(f as i64);
                }
            }
            _ => {}
        }
    }

    pub fn shorten_text(&mut self, s: &str) -> String {
        if s.len() < 26 {
            return s.to_string();
        }
        if is_ulid(s) {
            return self.shorten_id(s);
        }
        let mut out = String::with_capacity(s.len());
        let mut word = String::new();
        for c in s.chars().chain(std::iter::once('\0')) {
            if c.is_ascii_alphanumeric() {
                word.push(c);
                continue;
            }
            if is_ulid(&word) {
                out.push_str(&self.shorten_id(&word));
            } else {
                out.push_str(&word);
            }
            word.clear();
            if c != '\0' {
                out.push(c);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn handles_round_trip_and_leave_text_alone() {
        let mut h = Handles::default();
        let a = "01M9RCT1M25T92QPKZHQEMWGYC";
        let mut out = json!({"id": a, "w": 1280.0, "x": 0.5, "msg": format!("node {a} is locked"), "kids": {a: 1}});
        h.shorten(&mut out);
        assert_eq!(
            out,
            json!({"id": "@1", "w": 1280, "x": 0.5, "msg": "node @1 is locked", "kids": {"@1": 1}})
        );
        let mut args = json!({"id": "@1", "ids": ["@1", "@9"], "text": "@1"});
        h.expand_args(&mut args);
        assert_eq!(args, json!({"id": a, "ids": [a, "@9"], "text": "@1"}));
    }
}
