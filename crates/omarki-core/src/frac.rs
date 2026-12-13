//! Fractional index keys: strings that sort between any two neighbours, so a move or insert touches one node.

const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const BASE: usize = DIGITS.len();

fn val(c: u8) -> usize {
    DIGITS
        .iter()
        .position(|d| *d == c)
        .expect("fractional key holds only base62 digits")
}

pub fn is_valid(key: &str) -> bool {
    !key.is_empty() && !key.ends_with('0') && key.bytes().all(|b| DIGITS.contains(&b))
}

fn midpoint(a: &[u8], b: Option<&[u8]>) -> Vec<u8> {
    if let Some(b) = b {
        let mut n = 0;
        while n < b.len() && a.get(n).copied().unwrap_or(b'0') == b[n] {
            n += 1;
        }
        if n > 0 {
            let mut out = b[..n].to_vec();
            let rest_a = if n <= a.len() { &a[n..] } else { &[][..] };
            out.extend(midpoint(rest_a, Some(&b[n..])));
            return out;
        }
    }
    let da = a.first().map(|c| val(*c)).unwrap_or(0);
    let db = b.map(|b| val(b[0])).unwrap_or(BASE);
    if db - da > 1 {
        vec![DIGITS[(da + db) / 2]]
    } else if let Some(b) = b.filter(|b| b.len() > 1) {
        vec![b[0]]
    } else {
        let mut out = vec![DIGITS[da]];
        out.extend(midpoint(if a.is_empty() { a } else { &a[1..] }, None));
        out
    }
}

/// A key strictly between `a` and `b`. `None` means open-ended on that side.
pub fn key_between(a: Option<&str>, b: Option<&str>) -> String {
    if let (Some(a), Some(b)) = (a, b) {
        assert!(a < b, "fractional keys out of order: {a} >= {b}");
    }
    let out = midpoint(a.unwrap_or("").as_bytes(), b.map(str::as_bytes));
    String::from_utf8(out).expect("ascii")
}

pub fn keys_after(last: Option<&str>, n: usize) -> Vec<String> {
    let mut out = Vec::with_capacity(n);
    let mut prev = last.map(str::to_string);
    for _ in 0..n {
        let k = key_between(prev.as_deref(), None);
        prev = Some(k.clone());
        out.push(k);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn basic_ordering() {
        let a = key_between(None, None);
        let b = key_between(Some(&a), None);
        let mid = key_between(Some(&a), Some(&b));
        assert!(a < mid && mid < b, "{a} {mid} {b}");
        let first = key_between(None, Some(&a));
        assert!(first < a);
    }

    proptest! {
        #[test]
        fn always_between(ops in proptest::collection::vec(any::<u16>(), 1..200)) {
            let mut keys: Vec<String> = vec![key_between(None, None)];
            for op in ops {
                let i = op as usize % (keys.len() + 1);
                let lo = if i == 0 { None } else { Some(keys[i - 1].as_str()) };
                let hi = keys.get(i).map(String::as_str);
                let k = key_between(lo, hi);
                prop_assert!(is_valid(&k), "invalid key {}", k);
                if let Some(lo) = lo { prop_assert!(lo < k.as_str()); }
                if let Some(hi) = hi { prop_assert!(k.as_str() < hi); }
                keys.insert(i, k);
            }
        }
    }
}
