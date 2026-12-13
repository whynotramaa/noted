//! A small CSS reader: plain rules, comments and one level of @media. Enough for our own output and typical hand-written CSS.

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub media_max_width: Option<f32>,
    pub selectors: Vec<String>,
    pub decls: Vec<(String, String)>,
}

fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

pub fn parse_decls(block: &str) -> Vec<(String, String)> {
    omarki_core::css::split_top(block, ';')
        .into_iter()
        .filter_map(|d| {
            let (k, v) = d.split_once(':')?;
            let v = v.trim().trim_end_matches("!important").trim();
            Some((k.trim().to_ascii_lowercase(), v.to_string()))
        })
        .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        .collect()
}

fn block_end(s: &str, open: usize) -> Option<usize> {
    let mut depth = 0;
    for (i, ch) in s[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_media(prelude: &str) -> Option<f32> {
    let i = prelude.find("max-width")?;
    let rest = &prelude[i + "max-width".len()..];
    let rest = rest.trim_start().strip_prefix(':')?.trim_start();
    let end = rest.find("px")?;
    rest[..end].trim().parse().ok()
}

pub fn parse(css: &str) -> Vec<Rule> {
    let css = strip_comments(css);
    let mut out = Vec::new();
    parse_into(&css, None, &mut out);
    out
}

fn parse_into(css: &str, media: Option<f32>, out: &mut Vec<Rule>) {
    let mut pos = 0;
    while let Some(rel) = css[pos..].find('{') {
        let open = pos + rel;
        let prelude = css[pos..open].trim();
        let Some(close) = block_end(css, open) else {
            break;
        };
        let body = &css[open + 1..close];
        if let Some(at) = prelude.strip_prefix('@') {
            if at.starts_with("layer") && at.contains(crate::export::RESET_LAYER) {
            } else if at.starts_with("layer") {
                parse_into(body, media, out);
            } else if at.starts_with("media") {
                parse_into(body, parse_media(at).or(media), out);
            }
        } else if !prelude.is_empty() {
            out.push(Rule {
                media_max_width: media,
                selectors: prelude
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
                decls: parse_decls(body),
            });
        }
        pos = close + 1;
    }
}
