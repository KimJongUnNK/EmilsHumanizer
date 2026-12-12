//! Reguläre Ausdrücke mit dem Verhalten von Pythons `re`.
//!
//! Die Muster stammen 1:1 aus `humanizer.py`. Damit sie hier dasselbe treffen:
//! - `\w` heißt in Python Buchstabe, Ziffer (auch hochgestellt) oder Unterstrich, also `[\p{L}\p{N}_]`.
//!   Rusts `\w` zählt Akzentzeichen mit und hochgestellte Ziffern nicht, deshalb wird übersetzt.
//! - `\s` heißt in Python zusätzlich die Steuerzeichen 0x1C bis 0x1F.
//! - Look-arounds und Rückverweise übernimmt `fancy-regex`, alles andere läuft über den schnellen `regex`-Automaten.
//! - `re.split` mit Gruppe liefert die Trenner mit, `re.match` ist am Anfang verankert, `re.fullmatch` am Ende.

use std::sync::OnceLock;

/// Übersetzt Python-Klassenkürzel in gleichwertige Rust-Klassen.
pub fn translate(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + 16);
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    let mut in_class = false;
    let mut class_start = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            let n = chars[i + 1];
            match (n, in_class) {
                ('w', false) => out.push_str(r"[\p{L}\p{N}_]"),
                ('w', true) => out.push_str(r"\p{L}\p{N}_"),
                ('W', false) => out.push_str(r"[^\p{L}\p{N}_]"),
                ('s', false) => out.push_str(r"[\s\x1c-\x1f]"),
                ('s', true) => out.push_str(r"\s\x1c-\x1f"),
                ('S', false) => out.push_str(r"[^\s\x1c-\x1f]"),
                ('W', true) | ('S', true) => {
                    panic!("\\W/\\S in einer Klasse wird nicht übersetzt: {pattern}")
                }
                _ => {
                    out.push(c);
                    out.push(n);
                }
            }
            i += 2;
            continue;
        }
        if !in_class && c == '[' {
            in_class = true;
            out.push(c);
            i += 1;
            class_start = out.len();
            if i < chars.len() && chars[i] == '^' {
                out.push('^');
                i += 1;
                class_start = out.len();
            }
            // "]" direkt am Anfang einer Klasse ist ein Zeichen, kein Ende.
            if i < chars.len() && chars[i] == ']' {
                out.push_str(r"\]");
                i += 1;
            }
            continue;
        }
        if in_class && c == ']' && out.len() > class_start {
            in_class = false;
        }
        if in_class && c == '[' {
            // In Python ist "[" in einer Klasse ein normales Zeichen, in Rust leitet es eine verschachtelte Klasse ein.
            out.push_str(r"\[");
            i += 1;
            continue;
        }
        if in_class
            && (c == '&' || c == '~' || c == '-')
            && i + 1 < chars.len()
            && chars[i + 1] == c
        {
            // "&&", "~~" und "--" sind in Rust Mengenoperationen.
            out.push('\\');
            out.push(c);
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Ein Treffer mit seinen Gruppen als Byte-Bereiche.
#[derive(Clone, Debug)]
pub struct M<'t> {
    pub text: &'t str,
    pub groups: Vec<Option<(usize, usize)>>,
}

impl<'t> M<'t> {
    pub fn start(&self) -> usize {
        self.groups[0].unwrap().0
    }
    pub fn end(&self) -> usize {
        self.groups[0].unwrap().1
    }
    pub fn as_str(&self) -> &'t str {
        let (s, e) = self.groups[0].unwrap();
        &self.text[s..e]
    }
    /// Gruppe i; eine nicht beteiligte Gruppe ist wie in Python leer (bei `findall`) bzw. `None`.
    pub fn group(&self, i: usize) -> Option<&'t str> {
        self.groups
            .get(i)
            .copied()
            .flatten()
            .map(|(s, e)| &self.text[s..e])
    }
    pub fn g(&self, i: usize) -> &'t str {
        self.group(i).unwrap_or("")
    }
}

pub struct Re {
    source: String,
    re: fancy_regex::Regex,
    full: OnceLock<fancy_regex::Regex>,
    groups: usize,
}

impl Re {
    pub fn new(pattern: &str) -> Re {
        Re::build(pattern, false)
    }

    /// Wie `re.compile(pattern, re.I)`.
    pub fn ci(pattern: &str) -> Re {
        Re::build(pattern, true)
    }

    fn build(pattern: &str, ignore_case: bool) -> Re {
        let translated = translate(pattern);
        let source = if ignore_case {
            format!("(?i){translated}")
        } else {
            translated
        };
        let re = fancy_regex::RegexBuilder::new(&source)
            .backtrack_limit(10_000_000)
            .build()
            .unwrap_or_else(|e| panic!("Muster {pattern:?} lässt sich nicht übersetzen: {e}"));
        let groups = re.captures_len() - 1;
        Re {
            source,
            re,
            full: OnceLock::new(),
            groups,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.source
    }

    fn caps_at<'t>(&self, text: &'t str, pos: usize) -> Option<M<'t>> {
        let caps = self
            .re
            .captures_from_pos(text, pos)
            .expect("Regex-Laufzeitfehler")?;
        Some(M {
            text,
            groups: (0..caps.len())
                .map(|i| caps.get(i).map(|m| (m.start(), m.end())))
                .collect(),
        })
    }

    /// Alle nicht überlappenden Treffer von links nach rechts (`re.finditer`).
    pub fn find_iter<'t>(&self, text: &'t str) -> Vec<M<'t>> {
        let mut out = Vec::new();
        let mut pos = 0;
        while pos <= text.len() {
            let Some(m) = self.caps_at(text, pos) else {
                break;
            };
            let (s, e) = m.groups[0].unwrap();
            if e == s {
                // Leerer Treffer: ein Zeichen weiter, wie Python.
                pos = e + text[e..].chars().next().map_or(1, |c| c.len_utf8());
            } else {
                pos = e;
            }
            out.push(m);
        }
        out
    }

    pub fn search<'t>(&self, text: &'t str) -> Option<M<'t>> {
        self.caps_at(text, 0)
    }

    pub fn is_match(&self, text: &str) -> bool {
        self.re.is_match(text).expect("Regex-Laufzeitfehler")
    }

    /// `re.match`: Treffer nur am Anfang.
    pub fn match_start<'t>(&self, text: &'t str) -> Option<M<'t>> {
        // Bei Links-zuerst-Semantik ist der früheste Treffer, wenn er bei 0 beginnt, genau der verankerte.
        self.search(text).filter(|m| m.start() == 0)
    }

    pub fn matches_start(&self, text: &str) -> bool {
        self.match_start(text).is_some()
    }

    /// `re.fullmatch`.
    pub fn fullmatch(&self, text: &str) -> bool {
        let full = self.full.get_or_init(|| {
            fancy_regex::RegexBuilder::new(&format!("^(?:{})\\z", self.source))
                .backtrack_limit(10_000_000)
                .build()
                .unwrap()
        });
        full.is_match(text).expect("Regex-Laufzeitfehler")
    }

    /// `re.findall` ohne oder mit genau einer Gruppe: Liste der Treffer bzw. der Gruppe.
    pub fn findall(&self, text: &str) -> Vec<String> {
        assert!(
            self.groups <= 1,
            "findall mit mehreren Gruppen: findall_groups nehmen"
        );
        self.find_iter(text)
            .into_iter()
            .map(|m| {
                if self.groups == 1 {
                    m.g(1).to_string()
                } else {
                    m.as_str().to_string()
                }
            })
            .collect()
    }

    /// `re.findall` mit mehreren Gruppen: Liste der Gruppen-Tupel.
    pub fn findall_groups(&self, text: &str) -> Vec<Vec<String>> {
        self.find_iter(text)
            .into_iter()
            .map(|m| (1..=self.groups).map(|i| m.g(i).to_string()).collect())
            .collect()
    }

    pub fn count(&self, text: &str) -> usize {
        self.find_iter(text).len()
    }

    /// `re.sub` mit einer Funktion als Ersatz.
    pub fn sub_fn(&self, text: &str, mut f: impl FnMut(&M) -> String) -> String {
        self.subn_fn(text, usize::MAX, &mut f)
    }

    pub fn subn_fn(&self, text: &str, limit: usize, f: &mut dyn FnMut(&M) -> String) -> String {
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for (n, m) in self.find_iter(text).into_iter().enumerate() {
            if n >= limit {
                break;
            }
            out.push_str(&text[last..m.start()]);
            out.push_str(&f(&m));
            last = m.end();
        }
        out.push_str(&text[last..]);
        out
    }

    /// `re.sub` mit einer Ersatz-Vorlage wie in Python: `\1`, `\g<1>`; sonst wörtlich.
    pub fn sub(&self, text: &str, template: &str) -> String {
        let pieces = parse_template(template);
        self.sub_fn(text, |m| expand(&pieces, m))
    }

    /// `re.sub(..., count=n)`.
    pub fn subn(&self, text: &str, template: &str, limit: usize) -> String {
        let pieces = parse_template(template);
        self.subn_fn(text, limit, &mut |m| expand(&pieces, m))
    }

    /// `re.split`: mit Gruppen stehen die Trenner (bzw. die Gruppen) mit in der Liste.
    pub fn split(&self, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut last = 0;
        for m in self.find_iter(text) {
            out.push(text[last..m.start()].to_string());
            for i in 1..=self.groups {
                out.push(m.g(i).to_string());
            }
            last = m.end();
        }
        out.push(text[last..].to_string());
        out
    }
}

enum Piece {
    Lit(String),
    Group(usize),
}

fn parse_template(t: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut lit = String::new();
    let chars: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            let n = chars[i + 1];
            if n.is_ascii_digit() {
                out.push(Piece::Lit(std::mem::take(&mut lit)));
                out.push(Piece::Group(n.to_digit(10).unwrap() as usize));
                i += 2;
                continue;
            }
            if n == 'g' && i + 2 < chars.len() && chars[i + 2] == '<' {
                let close = chars[i + 3..].iter().position(|&c| c == '>').unwrap() + i + 3;
                let num: String = chars[i + 3..close].iter().collect();
                out.push(Piece::Lit(std::mem::take(&mut lit)));
                out.push(Piece::Group(num.parse().unwrap()));
                i = close + 1;
                continue;
            }
            lit.push(match n {
                'n' => '\n',
                't' => '\t',
                '\\' => '\\',
                other => other,
            });
            i += 2;
            continue;
        }
        lit.push(chars[i]);
        i += 1;
    }
    out.push(Piece::Lit(lit));
    out
}

fn expand(pieces: &[Piece], m: &M) -> String {
    let mut s = String::new();
    for p in pieces {
        match p {
            Piece::Lit(l) => s.push_str(l),
            Piece::Group(i) => s.push_str(m.g(*i)),
        }
    }
    s
}

/// `re.escape`.
pub fn escape(s: &str) -> String {
    regex::escape(s)
}

/// Einmal übersetzte Muster, global wie in Python auf Modulebene.
#[macro_export]
macro_rules! re {
    ($name:ident, $pat:expr) => {
        pub static $name: std::sync::LazyLock<$crate::rx::Re> =
            std::sync::LazyLock::new(|| $crate::rx::Re::new($pat));
    };
    ($name:ident, $pat:expr, i) => {
        pub static $name: std::sync::LazyLock<$crate::rx::Re> =
            std::sync::LazyLock::new(|| $crate::rx::Re::ci($pat));
    };
}

/// Muster, die erst zur Laufzeit entstehen (mit eingesetzten Namen), werden zwischengespeichert.
pub fn dynamic(pattern: &str, ignore_case: bool) -> std::sync::Arc<Re> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    static CACHE: OnceLock<Mutex<HashMap<(String, bool), Arc<Re>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (pattern.to_string(), ignore_case);
    if let Some(r) = cache.lock().unwrap().get(&key) {
        return r.clone();
    }
    let r = Arc::new(if ignore_case {
        Re::ci(pattern)
    } else {
        Re::new(pattern)
    });
    let mut c = cache.lock().unwrap();
    if c.len() > 4096 {
        c.clear();
    }
    c.insert(key, r.clone());
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn klassen() {
        assert_eq!(translate(r"[\wäöüß-]+"), r"[\p{L}\p{N}_äöüß-]+");
        assert_eq!(translate(r"\s+\w"), r"[\s\x1c-\x1f]+[\p{L}\p{N}_]");
        assert_eq!(translate(r"[^\]]*"), r"[^\]]*");
        assert_eq!(translate(r"[⟦\[]"), r"[⟦\[]");
        assert_eq!(translate(r"[]a]"), r"[\]a]");
        let r = Re::new(r"\w+");
        assert_eq!(r.findall("m² ok_1 é"), vec!["m²", "ok_1", "é"]);
    }

    #[test]
    fn split_und_sub() {
        let r = Re::new(r"(\n\s*)");
        assert_eq!(r.split("a\nb\n\nc"), vec!["a", "\n", "b", "\n\n", "c"]);
        let r = Re::new(r"(\d)\.(?=\d)");
        assert_eq!(r.sub("28.09.2026", r"\1"), "28092026");
        assert!(Re::new("ab|a").fullmatch("ab"));
        assert!(Re::new("a|ab").fullmatch("ab"));
    }
}
