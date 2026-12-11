//! Kleine Nachbauten von Python-Grundfunktionen, deren Verhalten Rust anders hat:
//! `str.split()`, `str.strip()`, Slicing nach Zeichen statt Bytes, `round()` mit Bankrundung, `dict.fromkeys`.

/// `str.isspace()` für ein Zeichen.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// `s.split()`: an Leerraum, ohne leere Teile.
pub fn split(s: &str) -> Vec<&str> {
    s.split(is_space).filter(|p| !p.is_empty()).collect()
}

/// `len(s.split())`.
pub fn wc(s: &str) -> usize {
    s.split(is_space).filter(|p| !p.is_empty()).count()
}

/// `s.split(None, 1)`.
pub fn split1(s: &str) -> Vec<&str> {
    let t = s.trim_start_matches(is_space);
    match t.find(is_space) {
        None if t.is_empty() => vec![],
        None => vec![t],
        Some(i) => {
            let rest = t[i..].trim_start_matches(is_space);
            if rest.is_empty() {
                vec![&t[..i]]
            } else {
                vec![&t[..i], rest]
            }
        }
    }
}

/// `s.strip()`.
pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

pub fn lstrip(s: &str) -> &str {
    s.trim_start_matches(is_space)
}

pub fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

/// `s.strip(chars)`.
pub fn strip_chars<'a>(s: &'a str, chars: &str) -> &'a str {
    s.trim_matches(|c| chars.contains(c))
}

pub fn rstrip_chars<'a>(s: &'a str, chars: &str) -> &'a str {
    s.trim_end_matches(|c| chars.contains(c))
}

/// `s.lower()`.
pub fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// `len(s)` in Zeichen.
pub fn clen(s: &str) -> usize {
    s.chars().count()
}

/// `s[:n]` in Zeichen.
pub fn head(s: &str, n: usize) -> &str {
    match s.char_indices().nth(n) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

/// `s[a:b]` in Zeichen (a, b nicht negativ).
pub fn slice(s: &str, a: usize, b: usize) -> &str {
    let start = s.char_indices().nth(a).map_or(s.len(), |(i, _)| i);
    let end = s.char_indices().nth(b).map_or(s.len(), |(i, _)| i);
    if start >= end {
        ""
    } else {
        &s[start..end]
    }
}

/// `s[:-1]` in Zeichen.
pub fn drop_last(s: &str) -> &str {
    match s.char_indices().last() {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

pub fn last_char(s: &str) -> Option<char> {
    s.chars().last()
}

pub fn first_char(s: &str) -> Option<char> {
    s.chars().next()
}

/// `s[:1].isupper()`.
pub fn starts_upper(s: &str) -> bool {
    first_char(s).is_some_and(|c| c.is_uppercase())
}

/// `round(x)` mit Bankrundung (0,5 → 0, 1,5 → 2, 2,5 → 2).
pub fn round(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// `round(x, 2)`: Rusts Formatierung rundet wie Python exakt an der Dezimaldarstellung, bei Gleichstand gerade.
pub fn round2(x: f64) -> f64 {
    format!("{x:.2}").parse().unwrap()
}

/// `sum(floats)` wie ab Python 3.12: kompensierte Summe nach Neumaier, Startwert 0.
pub fn sum(items: impl IntoIterator<Item = f64>) -> f64 {
    let mut it = items.into_iter();
    let Some(mut f) = it.next() else { return 0.0 };
    let mut c = 0.0f64;
    for x in it {
        let t = f + x;
        if f.abs() >= x.abs() {
            c += (f - t) + x;
        } else {
            c += (x - t) + f;
        }
        f = t;
    }
    if c != 0.0 && c.is_finite() {
        f += c;
    }
    f
}

/// `list(dict.fromkeys(items))`.
pub fn unique<T: PartialEq + Clone>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for i in items {
        if !out.contains(&i) {
            out.push(i);
        }
    }
    out
}

/// Index des ersten größten Werts, wie `max(range, key=...)` (Python nimmt bei Gleichstand den ersten).
pub fn argmax_first<T>(items: &[T], mut key: impl FnMut(&T) -> f64) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, item) in items.iter().enumerate() {
        let k = key(item);
        if best.is_none_or(|(_, b)| k > b) {
            best = Some((i, k));
        }
    }
    best.map(|(i, _)| i)
}

/// Python-`str` eines kleinen Zahlenwerts in einer Liste: `", ".join(map(str, ints))`.
pub fn join_ints(v: &[i64], sep: &str) -> String {
    v.iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(sep)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rundung() {
        assert_eq!(round(0.5), 0);
        assert_eq!(round(1.5), 2);
        assert_eq!(round(2.5), 2);
        assert_eq!(round2(0.125), 0.12);
        assert_eq!(round2(0.375), 0.38);
        assert_eq!(round2(0.1251), 0.13);
        assert_eq!(round2(2.675), 2.67); // 2.675 liegt binär knapp darunter, Python liefert 2.67
        assert_eq!(round2(0.45), 0.45);
    }

    #[test]
    fn zerlegen() {
        assert_eq!(split("  a  b\tc "), vec!["a", "b", "c"]);
        assert_eq!(split1("60 %"), vec!["60", "%"]);
        assert_eq!(head("Grüße", 3), "Grü");
        assert_eq!(slice("abcdef", 2, 4), "cd");
    }
}
