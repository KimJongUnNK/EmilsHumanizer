//! Die reinen Textfunktionen aus `humanizer.py`, in derselben Reihenfolge und mit denselben Namen.
//! Jede Funktion liefert für jede Eingabe dasselbe wie das Python-Original (geprüft über `tests/orakel.rs`).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use crate::consts::*;
use crate::difflib;
use crate::py::{self, wc};
use crate::rx::{self, Re};

pub type Mapping = Vec<(String, String)>;
pub type Stems = BTreeSet<String>;
pub type Fact = (String, String, String);

thread_local! {
    /// Platzhalter → Original des Absatzes, der gerade umgeschrieben wird (`_ACTIVE`).
    pub static ACTIVE: RefCell<Mapping> = const { RefCell::new(Vec::new()) };
    /// Autorennamen des Absatzes, der gerade umgeschrieben wird (`_NAMES`).
    pub static NAMES: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

pub fn active() -> Mapping {
    ACTIVE.with(|a| a.borrow().clone())
}

pub fn active_names() -> BTreeSet<String> {
    NAMES.with(|n| n.borrow().clone())
}

pub fn set_context(mapping: Mapping, names: BTreeSet<String>) {
    ACTIVE.with(|a| *a.borrow_mut() = mapping);
    NAMES.with(|n| *n.borrow_mut() = names);
}

fn map_get<'a>(m: &'a Mapping, k: &str) -> Option<&'a str> {
    m.iter().find(|(t, _)| t == k).map(|(_, o)| o.as_str())
}

fn inter(a: &Stems, b: &Stems) -> usize {
    a.intersection(b).count()
}

fn div(a: usize, b: usize) -> f64 {
    a as f64 / b as f64
}

crate::re!(SENT_SPLIT, r#"(?<=[.!?…])\s+"#);
// "Als J. den Titel wählte", "Mehmed II. am 29. Mai": Einzelbuchstaben und römische Zahlen beenden keinen Satz.
crate::re!(INITIAL, r#"\b([A-ZÄÖÜ]|[IVX]{2,})\.(?=\s+[A-Za-zÄÖÜäöüß])"#);
crate::re!(WS, r#"\s+"#);
crate::re!(NONSPACE, r#"\S+"#);

// --- Sätze -------------------------------------------------------------------------------------------------------

pub fn _mask(text: &str) -> String {
    let t = ABBREVIATIONS.sub_fn(text, |m| m.g(1).replace('.', ""));
    INITIAL.sub(&NUMBER_DOT.sub(&t, r"\1"), r"\1")
}

pub fn raw_sentences(text: &str) -> Vec<String> {
    let keep = "\u{2024}";
    let masked = ABBREVIATIONS.sub_fn(text, |m| m.as_str().replace('.', keep));
    let masked = NUMBER_DOT.sub_fn(&masked, |m| format!("{}{}", m.g(1), keep));
    let masked = INITIAL.sub_fn(&masked, |m| format!("{}{}", m.g(1), keep));
    SENT_SPLIT
        .split(py::strip(&masked))
        .into_iter()
        .filter(|p| !p.is_empty())
        .map(|p| p.replace(keep, "."))
        .collect()
}

pub fn sentences(text: &str) -> Vec<String> {
    SENT_SPLIT
        .split(py::strip(&_mask(text)))
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect()
}

fn burst_of(lens: &[usize]) -> f64 {
    if lens.len() < 2 {
        return 0.0;
    }
    let mean = lens.iter().sum::<usize>() as f64 / lens.len() as f64;
    let var = py::sum(lens.iter().map(|&l| (l as f64 - mean).powi(2))) / lens.len() as f64;
    py::round2(var.powf(0.5) / mean)
}

pub fn burstiness(text: &str) -> f64 {
    let lens: Vec<usize> = sentences(text).iter().map(|s| wc(s)).collect();
    burst_of(&lens)
}

pub fn tell_count(text: &str) -> usize {
    let low = py::lower(text);
    AI_TELLS
        .iter()
        .map(|t| low.matches(t).count())
        .sum::<usize>()
        + text.matches('—').count()
        + text.matches(" – ").count()
}

/// Zeichen- (nicht Byte-) Bereiche wie in Python.
pub fn diff_spans(old: &str, new: &str) -> (Vec<(usize, usize)>, Vec<(usize, usize)>) {
    fn words(t: &str) -> Vec<(usize, usize, &str)> {
        let starts: Vec<usize> = t.char_indices().map(|(i, _)| i).collect();
        let ci = |b: usize| starts.partition_point(|&x| x < b);
        NONSPACE
            .find_iter(t)
            .into_iter()
            .map(|m| (ci(m.start()), ci(m.end()), m.as_str()))
            .collect()
    }
    let a = words(old);
    let b = words(new);
    let aw: Vec<&str> = a.iter().map(|w| w.2).collect();
    let bw: Vec<&str> = b.iter().map(|w| w.2).collect();
    let mut sm = difflib::SequenceMatcher::new(&aw, &bw, false);
    let (mut gone, mut added) = (Vec::new(), Vec::new());
    for (tag, i1, i2, j1, j2) in sm.get_opcodes() {
        if tag == difflib::Tag::Equal {
            continue;
        }
        if i2 > i1 {
            gone.push((a[i1].0, a[i2 - 1].1));
        }
        if j2 > j1 {
            added.push((b[j1].0, b[j2 - 1].1));
        }
    }
    (gone, added)
}

pub fn changed_share(new: &str, added: &[(usize, usize)]) -> i64 {
    let total = wc(new);
    if total == 0 {
        return 0;
    }
    let n: usize = added.iter().map(|&(s, e)| wc(py::slice(new, s, e))).sum();
    py::round(100.0 * n as f64 / total as f64)
}

// --- Prompt ------------------------------------------------------------------------------------------------------

pub fn style_text(style: &str) -> &'static str {
    STYLES
        .iter()
        .find(|(k, _)| *k == style)
        .map(|(_, v)| *v)
        .unwrap_or_else(|| panic!("Stil {style:?} unbekannt"))
}

pub fn style_groups(style: &str) -> &'static [&'static str] {
    STYLE_GROUPS
        .iter()
        .find(|(k, _)| *k == style)
        .map(|(_, v)| *v)
        .unwrap_or(&[])
}

pub fn system_prompt(style: &str, examples: &[String]) -> String {
    let mut prompt = format!("{SYSTEM}\nStil: {}", style_text(style));
    if !examples.is_empty() {
        prompt.push('\n');
        prompt.push_str(EXAMPLES_INTRO);
        for e in examples {
            prompt.push_str(&format!("\n\n<beispiel>\n{e}\n</beispiel>"));
        }
    }
    prompt
}

pub fn crutches(result: &str) -> Vec<String> {
    static WEIL: std::sync::LazyLock<Re> = std::sync::LazyLock::new(|| Re::new(r#",\s+weil\b"#));
    static STARTS: std::sync::LazyLock<Re> = std::sync::LazyLock::new(|| {
        Re::new(r#"(?:^|[.!?]\s+)(Zudem|Denn|Außerdem|Gleichzeitig|Dabei|Somit|Daher)\b"#)
    });
    let limit = 2.max(sentences(result).len() / 8);
    let mut found = Vec::new();
    let weil = WEIL.count(result);
    if weil > limit {
        found.push(format!("{weil}-mal \", weil …\" angehängt"));
    }
    let starts = STARTS.findall(result);
    if starts.len() > limit {
        let set: BTreeSet<&String> = starts.iter().collect();
        let names: Vec<&str> = set.into_iter().map(|s| s.as_str()).collect();
        found.push(format!(
            "{} Sätze mit {} begonnen",
            starts.len(),
            names.join("/")
        ));
    }
    found
}

// --- Zitate und Quellenangaben -----------------------------------------------------------------------------------

pub fn _token(kind: &str, i: usize) -> String {
    let mut letters = String::new();
    let mut i = i + 1;
    while i > 0 {
        let r = (i - 1) % 26;
        i = (i - 1) / 26;
        letters.insert(0, (b'a' + r as u8) as char);
    }
    format!("⟦{kind}{letters}⟧")
}

pub fn protect(text: &str) -> (String, Mapping) {
    let mut mapping: Mapping = Vec::new();
    let mut swap = |kind: &str, re: &Re, text: &str| -> String {
        re.sub_fn(text, |m| {
            let whole = m.as_str();
            if TOKEN.fullmatch(whole) {
                return whole.to_string();
            }
            let k = kind.chars().next().unwrap();
            let n = mapping
                .iter()
                .filter(|(t, _)| t.chars().nth(1) == Some(k))
                .count();
            let token = _token(kind, n);
            mapping.push((token.clone(), whole.to_string()));
            token
        })
    };
    let t = swap("Z", &QUOTE, text);
    let t = swap("Q", &CITATION, &t);
    (t, mapping)
}

crate::re!(
    UNWRAP_CITED,
    r#"\(\s*(?:(?:vgl\.|siehe|s\.|nach)\s*)?((?:⟦Q[a-z]+⟧\s*[;,]?\s*)+)\)"#
);
crate::re!(QTOKEN, r#"⟦Q[a-z]+⟧"#);

pub fn unwrap_cited_tokens(text: &str) -> String {
    UNWRAP_CITED.sub_fn(text, |m| QTOKEN.findall(m.g(1)).join(" "))
}

pub fn fix_nested_citations(text: &str) -> String {
    NESTED_VGL.sub(text, r"\1")
}

crate::re!(BENT_TOKEN, r#"[⟦\[]\s*([QZ])\s*([a-z]+)\s*[⟧\]]"#);

pub fn normalize_tokens(text: &str, mapping: Option<&Mapping>) -> String {
    let mut text = BENT_TOKEN.sub(text, "⟦\\1\\2⟧");
    text = unwrap_cited_tokens(&text);
    let act;
    let m = match mapping {
        Some(m) => m,
        None => {
            act = active();
            &act
        }
    };
    for (token, original) in m {
        if !text.contains(token.as_str()) && text.contains(original.as_str()) {
            text = text.replacen(original.as_str(), token, 1);
        }
    }
    text
}

pub fn author_names(text: &str) -> BTreeSet<String> {
    const SKIP: &[&str] = &[
        "S", "Vgl", "Editors", "Hrsg", "Ebd", "Ders", "Dies", "Aufl", "Bd", "Jg", "Nr",
    ];
    let mut out = BTreeSet::new();
    for c in CITATION.findall(text) {
        if TOKEN.fullmatch(&c) {
            continue;
        }
        for a in citation_parts(&c).0 {
            if !SKIP.contains(&a.as_str()) && py::clen(&a) >= 3 {
                out.insert(a);
            }
        }
    }
    out
}

pub fn _names_in(sentence: &str, names: &BTreeSet<String>) -> BTreeSet<String> {
    let plain = CITATION.sub(sentence, " ");
    names
        .iter()
        .filter(|n| rx::dynamic(&format!(r"\b{}\b", rx::escape(n)), false).is_match(&plain))
        .cloned()
        .collect()
}

crate::re!(
    AUTHOR_PAIR,
    r#"\b([A-ZÄÖÜ][\wäöüß-]+) und ([A-ZÄÖÜ][\wäöüß-]+)\b"#
);

pub fn missing_attributions(
    source: &str,
    result: &str,
    names: Option<&BTreeSet<String>>,
) -> Vec<String> {
    let names: BTreeSet<String> = match names {
        Some(n) => n.clone(),
        None => author_names(source)
            .union(&active_names())
            .cloned()
            .collect(),
    };
    let outs = raw_sentences(result);
    let mut lost = Vec::new();
    for original in raw_sentences(source) {
        let mut broke = false;
        for name in _names_in(&original, &names) {
            let near: Vec<&String> = outs
                .iter()
                .filter(|s| overlap(&original, s) >= 0.3)
                .collect();
            let near: Vec<&String> = if near.is_empty() {
                outs.iter().collect()
            } else {
                near
            };
            let single: BTreeSet<String> = [name.clone()].into();
            if !near.iter().any(|s| _names_in(s, &single).contains(&name)) {
                lost.push(original.clone());
                broke = true;
                break;
            }
        }
        if !broke {
            let plain = CITATION.sub(&original, " ");
            for pair in AUTHOR_PAIR.findall_groups(&plain) {
                let (a, b) = (&pair[0], &pair[1]);
                let ab: BTreeSet<String> = [a.clone(), b.clone()].into();
                let near: Vec<&String> = outs
                    .iter()
                    .filter(|s| overlap(&original, s) >= 0.3 && !_names_in(s, &ab).is_empty())
                    .collect();
                let joined = format!("{a} und {b}");
                if names.contains(a)
                    && names.contains(b)
                    && !near.is_empty()
                    && !near.iter().any(|s| s.contains(&joined))
                {
                    lost.push(original.clone());
                    break;
                }
            }
        }
    }
    lost
}

pub fn missing_subjunctive(source: &str, result: &str) -> Vec<String> {
    let outs = raw_sentences(result);
    let mut lost = Vec::new();
    for original in raw_sentences(source) {
        if !SUBJUNCTIVE.is_match(&QUOTE.sub(&original, " ")) {
            continue;
        }
        let near: Vec<&String> = outs
            .iter()
            .filter(|s| overlap(&original, s) >= 0.3)
            .collect();
        if !near.is_empty()
            && !near
                .iter()
                .any(|s| SUBJUNCTIVE.is_match(&QUOTE.sub(s, " ")))
        {
            lost.push(original);
        }
    }
    lost
}

pub fn original_hints(text: &str) -> Vec<String> {
    let mut hints = Vec::new();
    let blocks = split_blocks(text).0;
    let skip = protected_blocks(&blocks);
    let blocks: Vec<String> = blocks
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !skip.contains(i))
        .map(|(_, b)| b)
        .collect();
    for paragraph in &blocks {
        let chars: Vec<char> = paragraph.chars().collect();
        let mut depth: i64 = 0;
        let mut start: Option<usize> = None;
        let snippet = |s: usize| -> String {
            let end = (s + 45).min(chars.len());
            py::strip(&chars[s..end].iter().collect::<String>()).to_string()
        };
        for (i, &ch) in chars.iter().enumerate() {
            if ch == '(' {
                if depth == 0 {
                    start = Some(i);
                } else if depth >= 1 {
                    hints.push(format!(
                        "Klammer nicht geschlossen: „{}…“",
                        snippet(start.unwrap())
                    ));
                    depth = 0;
                    start = Some(i);
                }
                depth += 1;
            } else if ch == ')' {
                depth = (depth - 1).max(0);
            }
        }
        if depth > 0 {
            if let Some(s) = start {
                hints.push(format!("Klammer nicht geschlossen: „{}…“", snippet(s)));
            }
        }
    }
    for paragraph in &blocks {
        let mut raw: BTreeMap<String, String> = BTreeMap::new();
        for r in raw_sentences(paragraph) {
            raw.insert(_mask(&r), r);
        }
        for sentence in repeated_sentences(paragraph) {
            let shown = raw
                .get(&sentence)
                .cloned()
                .unwrap_or_else(|| sentence.clone());
            hints.push(format!(
                "Satz wiederholt einen vorherigen: „{}…“",
                py::head(&shown, 60)
            ));
        }
    }
    py::unique(hints)
}

pub fn unprotect(text: &str, mapping: &Mapping) -> String {
    let mut text = text.to_string();
    for (token, original) in mapping {
        text = text.replace(token.as_str(), original);
    }
    text
}

pub fn invented_citations(source: &str, result: &str) -> Vec<String> {
    let have: BTreeSet<String> = CITATION.findall(source).into_iter().collect();
    let mut found: Vec<String> = CITATION
        .findall(result)
        .into_iter()
        .filter(|c| !have.contains(c))
        .collect();
    for m in PLACEHOLDER.find_iter(result) {
        let s = py::strip(m.as_str());
        if !source.contains(s) {
            found.push(s.to_string());
        }
    }
    py::unique(found)
}

crate::re!(SPACE_PUNCT4, r#"\s+([.,;:])"#);

pub fn strip_placeholders(text: &str) -> String {
    SPACE_PUNCT4.sub(&PLACEHOLDER.sub(text, ""), r"\1")
}

crate::re!(CIT_HEAD, r#"^\((?:vgl\.|siehe|s\.|nach|zit\. n\.)\s*"#, i);
crate::re!(CAP_WORD, r#"[A-ZÄÖÜ][\wäöüß-]+"#);
crate::re!(DIGITS, r#"\d+"#);

pub fn citation_parts(citation: &str) -> (Vec<String>, Vec<String>) {
    let inner = CIT_HEAD.sub(citation, "");
    let inner = py::rstrip_chars(&inner, ")");
    let authors = CAP_WORD
        .findall(inner)
        .into_iter()
        .filter(|w| w != "S" && w != "Vgl")
        .collect();
    (authors, DIGITS.findall(inner))
}

pub fn narrative_citation(citation: &str, result: &str) -> bool {
    let (authors, numbers) = citation_parts(citation);
    !authors.is_empty()
        && sentences(result).iter().any(|s| {
            authors.iter().all(|a| s.contains(a.as_str()))
                && numbers.iter().all(|n| s.contains(n.as_str()))
        })
}

pub fn missing_citations(source: &str, result: &str) -> Vec<String> {
    py::unique(CITATION.findall(source))
        .into_iter()
        .filter(|c| !result.contains(c.as_str()) && !narrative_citation(c, result))
        .collect()
}

pub fn doubled_citations(source: &str, result: &str) -> Vec<String> {
    py::unique(CITATION.findall(result))
        .into_iter()
        .filter(|c| result.matches(c.as_str()).count() > source.matches(c.as_str()).count())
        .collect()
}

pub fn unchanged_sentences(source: &str, result: &str, threshold: f64) -> Vec<String> {
    let originals = sentences(source);
    if originals.is_empty() {
        return Vec::new();
    }
    sentences(result)
        .into_iter()
        .filter(|s| {
            let mut best = f64::NEG_INFINITY;
            for o in &originals {
                best = best.max(difflib::str_ratio(s, o));
            }
            best >= threshold
        })
        .collect()
}

// --- Satzbaupläne ------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PoolEntry(pub usize, pub Vec<usize>, pub String);

pub fn paragraph_pool(texts: &[String]) -> Vec<PoolEntry> {
    let mut pool = Vec::new();
    for text in texts {
        for p in raw_paragraphs(text) {
            let lengths: Vec<usize> = sentences(&p).iter().map(|s| wc(s)).collect();
            if (2..=9).contains(&lengths.len()) && lengths.iter().all(|&n| (1..=70).contains(&n)) {
                pool.push(PoolEntry(lengths.iter().sum(), lengths, p));
            }
        }
    }
    pool
}

pub fn fallback_plan(words: usize, strict: bool) -> Vec<i64> {
    let shape = [1.7, 0.6, 1.0, 2.1, 0.8, 1.3];
    let unit = (words as f64 / 7.0).max(4.0);
    let least = if strict { 5 } else { 3 };
    let mut plan: Vec<i64> = Vec::new();
    while (plan.iter().sum::<i64>() as f64) < words as f64 * 0.9 {
        plan.push(least.max(py::round(shape[plan.len() % shape.len()] * unit)));
    }
    plan
}

pub fn sentence_plan(
    paragraph: &str,
    pool: &[PoolEntry],
    rng: &mut crate::mt::PyRandom,
    strict: bool,
) -> (Vec<i64>, String) {
    let words = wc(paragraph);
    let count = sentences(paragraph).len() as i64;
    let mut candidates: Vec<&PoolEntry> = pool
        .iter()
        .filter(|c| {
            0.75 * words as f64 <= c.0 as f64
                && c.0 as f64 <= 1.25 * words as f64
                && (c.1.len() as i64 - count).abs() <= 2
        })
        .collect();
    rng.shuffle(&mut candidates);
    for c in candidates.iter().take(60) {
        let plan: Vec<i64> =
            c.1.iter()
                .map(|&n| 3.max(py::round((n * words) as f64 / c.0 as f64)))
                .collect();
        if usable_plan(&plan, strict) {
            return (plan, c.2.clone());
        }
    }
    (fallback_plan(words, strict), String::new())
}

fn spread_text(plan: &[i64]) -> String {
    plan.iter()
        .map(|&n| format!("{}x.", "x ".repeat((n - 1).max(0) as usize)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `burstiness(" ".join("x " * (n - 1) + "x." for n in lengths))`.
pub fn spread(lengths: &[i64]) -> f64 {
    burstiness(&spread_text(lengths))
}

pub fn usable_plan(plan: &[i64], strict: bool) -> bool {
    let (least, short) = if strict { (5, 8) } else { (3, 6) };
    plan.len() >= 2
        && plan.iter().all(|&n| least <= n && n <= 45)
        && plan.iter().filter(|&&n| n < short).count() <= 1
        && spread(plan) >= 0.35
}

crate::re!(TWO_LETTERS, r#"[A-Za-zÄÖÜäöüß]{2}"#);

pub fn fragments(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for sentence in sentences(text) {
        let words = py::split(&sentence);
        if words.len() <= 2 || words.iter().filter(|w| TWO_LETTERS.is_match(w)).count() < 2 {
            found.push(sentence.clone());
        }
    }
    found
}

pub fn plan_fit(plan: &[i64], result: &str) -> f64 {
    let lengths: Vec<i64> = sentences(result).iter().map(|s| wc(s) as i64).collect();
    if lengths.is_empty() {
        return 1.0;
    }
    let error = |target: &[i64]| -> f64 {
        let missing = (target.len() as i64 - lengths.len() as i64).abs();
        let sum = py::sum(
            target
                .iter()
                .zip(lengths.iter())
                .map(|(a, b)| (a - b).abs() as f64 / *a as f64),
        );
        (sum + missing as f64) / target.len().max(lengths.len()) as f64
    };
    let mut best = error(plan);
    if lengths.len() + 1 == plan.len() {
        for i in 0..plan.len() {
            let mut t = plan.to_vec();
            t.remove(i);
            let e = error(&t);
            if e < best {
                best = e;
            }
        }
    }
    best
}

crate::re!(COMMA_BEFORE_SPLIT, r#"[.!?;:,–]"#);

/// `COMMA_SPLICE.search(text)`: zwei Hauptsätze nur mit Komma.
pub fn comma_splice(text: &str) -> bool {
    for m in COMMA_AFTER.find_iter(text) {
        let parts = COMMA_BEFORE_SPLIT.split(&text[..m.start()]);
        let before = parts.last().unwrap();
        let words = py::split(before);
        if words.len() >= 3
            && !"eEn".contains(py::last_char(words[words.len() - 1]).unwrap())
            && words[1..]
                .iter()
                .any(|w| COMMA_VERB.fullmatch(w) && !COMMA_SKIP.contains(w))
        {
            return true;
        }
    }
    false
}

pub fn habits(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, name) in HABIT_NAMES.iter().enumerate() {
        let hit = if i < HABIT_PATTERNS.len() {
            HABIT_PATTERNS[i].is_match(text)
        } else {
            comma_splice(text)
        };
        if hit {
            out.push(name.to_string());
        }
    }
    out
}

pub fn paragraph_request(
    paragraph: &str,
    plan: &[i64],
    avoid: Option<&[String]>,
    qualifiers: Option<&[String]>,
) -> String {
    let mut cited: Vec<(String, String)> = Vec::new();
    for c in CITATION.findall(paragraph) {
        let k = _mask(&c);
        if let Some(e) = cited.iter_mut().find(|(m, _)| *m == k) {
            e.1 = c;
        } else {
            cited.push((k, c));
        }
    }
    let mut claims = String::new();
    for s in sentences(paragraph) {
        for (m, c) in &cited {
            if s.contains(m.as_str()) {
                let claim = CITATION.sub(&s.replace(m.as_str(), ""), "");
                claims.push_str(&format!(
                    "Die Quellenangabe {c} belegt diese Aussage und bleibt bei ihr: \"{}\"\n",
                    py::strip(&claim)
                ));
            }
        }
    }
    let mut required = CITATION.findall(paragraph);
    required.extend(facts(paragraph).into_iter().map(|f| f.2));
    let required = py::unique(required);
    let lines: Vec<String> = plan
        .iter()
        .enumerate()
        .map(|(i, n)| format!("Satz {}: etwa {} Wörter", i + 1, n))
        .collect();
    let mut out = format!(
        "Schreib diesen Absatz um.\n\nBauplan: genau {} Sätze.\n{}\n\n",
        plan.len(),
        lines.join("\n")
    );
    out.push_str(
        "So kommst du auf den Bauplan: Sätze zusammenlegen, lange Sätze teilen, die Reihenfolge der Aussagen im \
         Absatz ändern, ein anderes Subjekt wählen, aktiv statt passiv. Kein Satz darf so bleiben, wie er in der \
         Vorlage steht. Verbinde zusammengelegte Sätze nur so, wie die Vorlage die Aussagen verbindet: kein \
         \"obwohl\" ohne Gegensatz in der Vorlage, kein \"sodass\" ohne Folge in der Vorlage. Sonst Relativsatz, \
         Apposition, Doppelpunkt oder \"und\". Ein kurzer Satz bringt eine Aussage der Vorlage auf den Punkt \
         und fügt nichts hinzu.\n",
    );
    if !required.is_empty() {
        out.push_str(&format!(
            "Diese Angaben müssen wörtlich vorkommen, Zahlen als Ziffern wie in der Vorlage: {}\n",
            required.join("; ")
        ));
    }
    if let Some(q) = qualifiers.filter(|q| !q.is_empty()) {
        out.push_str(&format!(
            "Diese Einschränkungen müssen erhalten bleiben: {}\n",
            q.join("; ")
        ));
    }
    out.push_str(&claims);
    if let Some(a) = avoid.filter(|a| !a.is_empty()) {
        out.push_str(&format!(
            "Diese Wendungen sind verboten: {}\n",
            a.join(", ")
        ));
    }
    let hedges = extract_hedges(paragraph);
    if !hedges.is_empty() {
        out.push_str(&format!(
            "Diese Abschwächungen und Modalverben behalten ihre Bedeutung (Synonym erlaubt, \"muss\" bleibt \"muss\"): {}\n",
            hedges.join(", ")
        ));
    }
    let named = _names_in(paragraph, &active_names());
    if !named.is_empty() {
        let list: Vec<&str> = named.iter().map(|s| s.as_str()).collect();
        out.push_str(&format!(
            "Wer etwas sagt, bleibt genannt: Autorennamen im Satz ({}) bleiben bei ihrer Aussage, indirekte Rede bleibt \
             im Konjunktiv (biete, sei, habe).\n",
            list.join(", ")
        ));
    }
    out.push_str(
        "Jeder kurze Satz trägt eine eigene Aussage der Vorlage. Wiederhole nie den Satz davor mit anderen Worten, \
         und schreib keine Sätze, die nur werten (\"Sicherheit ist entscheidend.\"). Zwei Hauptsätze trennst du mit \
         Punkt oder verbindest sie mit \"und\", nie nur mit Komma.\n",
    );
    out.push_str("Füge nichts hinzu, was nicht im Absatz steht.\n\n");
    out.push_str(&format!("Absatz:\n{paragraph}"));
    out
}

fn connector_kind(word: &str) -> &'static str {
    let group = |name: &str| CONNECTORS.iter().find(|(k, _)| *k == name).unwrap().1;
    if group("Gegensatz").contains(&word) {
        "einen Gegensatz, den"
    } else if group("Folge").contains(&word) {
        "eine Folge, die"
    } else {
        "einen Grund, den"
    }
}

pub fn paragraph_problems(
    source: &str,
    result: &str,
    plan: &[i64],
    avoid: Option<&[String]>,
    qualifiers: Option<&[String]>,
    strict: bool,
) -> Vec<String> {
    let avoid = avoid.unwrap_or(&[]);
    let qualifiers = qualifiers.unwrap_or(&[]);
    let mut found = Vec::new();
    let lost = missing_qualifiers(qualifiers, result);
    if !lost.is_empty() {
        found.push(format!(
            "Diese Einschränkungen aus der Vorlage fehlen und müssen rein: {}.",
            lost.join("; ")
        ));
    }
    for (citation, claim) in misplaced_citations(source, result) {
        found.push(format!(
            "Die Quellenangabe {citation} steht bei der falschen Aussage. Sie belegt \"{claim}\" und muss bei genau diesem Inhalt stehen."
        ));
    }
    for sentence in repeated_sentences(result) {
        found.push(format!(
            "Dieser Satz wiederholt, was schon dasteht, streich ihn oder sag etwas anderes: \"{}…\"",
            py::head(&sentence, 70)
        ));
    }
    for (word, _extra, where_) in new_connectors(source, result) {
        let kind = connector_kind(&word);
        let shown: Vec<String> = where_
            .iter()
            .take(3)
            .map(|s| format!("\"{}…\"", py::head(s, 80)))
            .collect();
        found.push(format!(
            "Mit \"{word}\" behauptest du {kind} die Vorlage nicht nennt: {}. Verbinde diese Aussagen neutral oder lass zwei Sätze stehen.",
            shown.join(" / ")
        ));
    }
    for sentence in unsupported_sentences(source, result, 1.0 / 3.0) {
        found.push(format!(
            "Dieser Satz hat keine Grundlage in der Vorlage, streich ihn: \"{sentence}\""
        ));
    }
    let repeated: Vec<String> = habits(result)
        .into_iter()
        .filter(|h| avoid.contains(h))
        .collect();
    if !repeated.is_empty() {
        found.push(format!(
            "Diese verbotenen Wendungen stehen noch drin, formuliere anders: {}.",
            repeated.join(", ")
        ));
    }
    if strict {
        for fragment in fragments(result) {
            found.push(format!("Das ist kein vollständiger Satz: \"{fragment}\". Bau ihn in einen Nachbarsatz ein."));
        }
    }
    let added = added_facts(source, result);
    if !added.is_empty() {
        found.push(format!(
            "Diese Angaben stehen nicht in der Vorlage und müssen raus: {}.",
            added.join(", ")
        ));
    }
    let mut gone = missing_facts(source, result);
    gone.extend(missing_citations(source, result));
    if !gone.is_empty() {
        found.push(format!(
            "Diese Angaben fehlen und müssen wörtlich rein: {}.",
            gone.join("; ")
        ));
    }
    let doubled = doubled_citations(source, result);
    if !doubled.is_empty() {
        found.push(format!(
            "Diese Quellenangabe steht jetzt öfter als in der Vorlage, sie gehört nur einmal hin: {}.",
            doubled.join("; ")
        ));
    }
    let (words, target) = (wc(result), wc(source));
    if !(0.8 * target as f64 <= words as f64 && words as f64 <= 1.2 * target as f64) {
        found.push(format!(
            "Der Absatz hat {words} Wörter, er soll etwa {target} haben. Nichts hinzuerfinden, nichts weglassen."
        ));
    }
    if plan_fit(plan, result) > 0.4 {
        let got: Vec<i64> = sentences(result).iter().map(|s| wc(s) as i64).collect();
        found.push(format!(
            "Deine Sätze haben {} Wörter. Der Bauplan verlangt {} Sätze mit {} Wörtern. Halte dich an den Bauplan.",
            py::join_ints(&got, ", "),
            plan.len(),
            py::join_ints(plan, ", ")
        ));
    }
    let same = unchanged_sentences(source, result, 0.8);
    if !same.is_empty() {
        let shown: Vec<String> = same
            .iter()
            .map(|s| format!("\"{}…\"", py::head(s, 60)))
            .collect();
        found.push(format!(
            "Diese Sätze hast du fast wörtlich übernommen, bau sie um: {}.",
            shown.join(" / ")
        ));
    }
    let low = py::lower(result);
    let left: Vec<&str> = AI_TELLS
        .iter()
        .filter(|t| low.contains(**t))
        .copied()
        .collect();
    if !left.is_empty() {
        found.push(format!(
            "Diese Floskeln stehen noch drin: {}. Formuliere sie konkret.",
            left.join(", ")
        ));
    }
    for crutch in crutches(result) {
        found.push(format!(
            "Du hast {crutch}. Das wirkt mechanisch, bau diese Sätze anders."
        ));
    }
    found
}

pub fn paragraph_badness(
    source: &str,
    result: &str,
    plan: &[i64],
    avoid: Option<&[String]>,
    qualifiers: Option<&[String]>,
    strict: bool,
) -> f64 {
    let avoid = avoid.unwrap_or(&[]);
    let qualifiers = qualifiers.unwrap_or(&[]);
    let (words, target) = (wc(result) as f64, wc(source) as f64);
    let fidelity = 20 * missing_qualifiers(qualifiers, result).len()
        + 25 * misplaced_citations(source, result).len()
        + 10 * repeated_sentences(result).len()
        + 20 * new_connectors(source, result)
            .iter()
            .map(|c| c.1)
            .sum::<usize>()
        + 20 * unsupported_sentences(source, result, 1.0 / 3.0).len();
    let repeated = habits(result)
        .into_iter()
        .filter(|h| avoid.contains(h))
        .count();
    let off = (((words - target).abs() / target.max(1.0)) - 0.2).max(0.0) * 100.0;
    let mut score = (25
        * (missing_facts(source, result).len()
            + added_facts(source, result).len()
            + missing_citations(source, result).len()
            + doubled_citations(source, result).len())) as f64;
    score += off;
    score += 15.0 * plan_fit(plan, result).min(1.0);
    score += (18 * unchanged_sentences(source, result, 0.8).len()) as f64;
    score += (12 * tell_count(result)) as f64;
    score += (5 * crutches(result).len()) as f64;
    score += (12 * repeated) as f64;
    score += fidelity as f64;
    score += if strict {
        (25 * fragments(result).len()) as f64
    } else {
        0.0
    };
    score
}

crate::re!(INNER_BREAKS, r#"\s*\n+\s*"#);

pub fn flatten(paragraph: &str) -> String {
    normalize_tokens(py::strip(&INNER_BREAKS.sub(paragraph, " ")), None)
}

pub fn meta_talk(source: &str, text: &str) -> Vec<String> {
    META_TALK
        .find_iter(text)
        .into_iter()
        .map(|m| m.as_str().to_string())
        .filter(|w| !rx::dynamic(&rx::escape(w), true).is_match(source))
        .collect()
}

/// Ergebnis von `sentence_issues`: nur nicht leere Einträge, in fester Reihenfolge.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Issues {
    pub floskel: Vec<String>,
    pub woertlich: Vec<String>,
    pub verknuepfung: Vec<String>,
    pub unbelegt: Vec<String>,
}

impl Issues {
    pub fn is_empty(&self) -> bool {
        self.floskel.is_empty()
            && self.woertlich.is_empty()
            && self.verknuepfung.is_empty()
            && self.unbelegt.is_empty()
    }

    pub fn to_json(&self) -> serde_json::Value {
        let mut m = serde_json::Map::new();
        for (k, v) in [
            ("floskel", &self.floskel),
            ("wörtlich", &self.woertlich),
            ("verknüpfung", &self.verknuepfung),
            ("unbelegt", &self.unbelegt),
        ] {
            if !v.is_empty() {
                m.insert(k.to_string(), serde_json::json!(v));
            }
        }
        serde_json::Value::Object(m)
    }

    pub fn from_json(v: &serde_json::Value) -> Issues {
        let get = |k: &str| -> Vec<String> {
            v.get(k)
                .and_then(|x| x.as_array())
                .map(|a| a.iter().map(|s| s.as_str().unwrap().to_string()).collect())
                .unwrap_or_default()
        };
        Issues {
            floskel: get("floskel"),
            woertlich: get("wörtlich"),
            verknuepfung: get("verknüpfung"),
            unbelegt: get("unbelegt"),
        }
    }
}

fn connector_re(w: &str) -> std::sync::Arc<Re> {
    rx::dynamic(&format!(r"\b{w}\b"), true)
}

pub fn sentence_issues(source: &str, sentence: &str) -> Issues {
    let low = py::lower(sentence);
    let mut floskel: Vec<String> = AI_TELLS
        .iter()
        .filter(|t| low.contains(**t))
        .map(|t| t.to_string())
        .collect();
    floskel.extend(habits(sentence));
    let woertlich: Vec<String> = unchanged_sentences(source, sentence, 0.8)
        .into_iter()
        .take(1)
        .collect();
    let mut verknuepfung = Vec::new();
    for (_, words) in CONNECTORS {
        for w in *words {
            let r = connector_re(w);
            if r.is_match(sentence) && !r.is_match(source) {
                verknuepfung.push(connector_name(w));
            }
        }
    }
    let mut unbelegt = unsupported_clauses(source, sentence);
    unbelegt.extend(added_negations(source, sentence).into_iter().take(1));
    unbelegt.extend(invented_citations(source, sentence));
    unbelegt.extend(meta_talk(source, sentence));
    Issues {
        floskel,
        woertlich,
        verknuepfung,
        unbelegt,
    }
}

pub fn issue_score(issues: &Issues) -> usize {
    issues.floskel.len()
        + 2 * issues.woertlich.len()
        + 2 * issues.verknuepfung.len()
        + 3 * issues.unbelegt.len()
}

pub fn repair_request(sentence: &str, issues: &Issues) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !issues.floskel.is_empty() {
        lines.push(format!(
            "Vermeide diese Wendungen: {}. Sag konkret, was gemeint ist.",
            issues.floskel.join(", ")
        ));
    }
    if !issues.woertlich.is_empty() {
        lines.push(
            "Der Satz klingt noch fast wie zuvor. Stell ihn um: beginne mit einem anderen Satzteil, wähle andere Verben \
             und Wörter. Der Inhalt bleibt gleich. Erwähne diese Anweisung nicht im Satz."
                .to_string(),
        );
    }
    if !issues.verknuepfung.is_empty() {
        let words: Vec<String> = issues
            .verknuepfung
            .iter()
            .map(|w| format!("\"{w}\""))
            .collect();
        lines.push(format!(
            "Die Wörter {} behaupten einen Zusammenhang, der nicht belegt ist. Verbinde die Aussagen neutral (mit \"und\", \
             Relativsatz oder Doppelpunkt) oder mach zwei Sätze daraus.",
            words.join(", ")
        ));
    }
    if !issues.unbelegt.is_empty() {
        let parts: Vec<String> = issues.unbelegt.iter().map(|u| format!("\"{u}\"")).collect();
        lines.push(format!(
            "Diese Teile stehen nicht im Text, lass sie weg: {}. Erfinde keine Quelle, keine Verneinung und keine Begründung.",
            parts.join(" / ")
        ));
    }
    let mut keep = CITATION.findall(sentence);
    keep.extend(facts(&CITATION.sub(sentence, " ")).into_iter().map(|f| f.2));
    let keep = py::unique(keep);
    if !keep.is_empty() {
        lines.push(format!(
            "Diese Angaben bleiben wörtlich: {}",
            keep.join("; ")
        ));
    }
    format!(
        "Formuliere diesen Satz neu.\n{}\n\nSatz: {sentence}",
        lines.join("\n")
    )
}

pub fn keeps_content(
    source: &str,
    old: &str,
    new: &str,
    qualifiers: &[String],
    loose: bool,
) -> bool {
    let old_stems = core_stems(old);
    let carried: Vec<String> = qualifiers
        .iter()
        .filter(|q| core_stems(q).is_subset(&old_stems))
        .cloned()
        .collect();
    let n_old = wc(old) as f64;
    let (low, high) = if loose {
        (0.5, 2.0 * n_old + 4.0)
    } else {
        (0.6, 1.6 * n_old + 3.0)
    };
    let n_new = wc(new) as f64;
    let names = active_names();
    !py::strip(new).is_empty()
        && low * n_old <= n_new
        && n_new <= high
        && missing_facts(old, new).is_empty()
        && CITATION
            .findall(old)
            .iter()
            .all(|c| new.contains(c.as_str()))
        && added_facts(source, new).is_empty()
        && unsupported_sentences(source, new, 1.0 / 3.0).is_empty()
        && missing_qualifiers(&carried, new).is_empty()
        && missing_hedges(&extract_hedges(old), new).is_empty()
        && (_negations(new) as i64)
            >= _negations(old) as i64
                - if added_negations(source, old).is_empty() {
                    0
                } else {
                    1
                }
        && added_negations(source, new).is_empty()
        && invented_citations(source, new).is_empty()
        && keeps_statement(old, new)
        && added_facts(old, new).is_empty()
        && _names_in(old, &names).is_subset(&_names_in(new, &names))
        && (!SUBJUNCTIVE.is_match(&QUOTE.sub(old, " "))
            || SUBJUNCTIVE.is_match(&QUOTE.sub(new, " ")))
}

crate::re!(
    REPLY_HEAD,
    r#"^(?:Satz|Neuer Satz|Umformulierung)\s*:\s*"#,
    i
);

pub fn clean_reply(reply: &str) -> String {
    let reply = flatten(reply);
    let reply = REPLY_HEAD.sub(&reply, "");
    let reply = strip_list_echo(&reply);
    py::strip(py::strip_chars(&reply, "\"„“”»«")).to_string()
}

crate::re!(ANY_DIGIT, r#"\d"#);

pub fn strip_list_echo(text: &str) -> String {
    let Some(m) = LIST_ECHO.search(text) else {
        return text.to_string();
    };
    let pieces: Vec<&str> = m
        .as_str()
        .split(';')
        .map(|p| py::strip_chars(p, " ."))
        .filter(|p| !p.is_empty())
        .collect();
    if pieces
        .iter()
        .all(|p| wc(p) <= 3 && (ANY_DIGIT.is_match(p) || wc(p) == 1) && !TOKEN.is_match(p))
    {
        let head = &text[..m.start()];
        let dot = if py::rstrip(head).ends_with('.') {
            ""
        } else {
            "."
        };
        return format!("{}{}", py::rstrip_chars(head, " ,;"), dot);
    }
    text.to_string()
}

crate::re!(MULTI_SPACE, r#"\s{2,}"#);

fn stock_replace(i: usize, text: &str) -> String {
    let p = &STOCK_PATTERNS[i];
    match i {
        0 => p.sub(text, "Außerdem"),
        1 => p.sub(text, "außerdem"),
        2 => p.sub(text, r"große\1 Rolle"),
        3 => p.sub_fn(text, |m| {
            format!("{}ichtig", if m.g(1) == "E" { "W" } else { "w" })
        }),
        4 => p.sub_fn(text, |m| {
            format!("{}otwendig", if m.g(1) == "U" { "N" } else { "n" })
        }),
        5 => p.sub_fn(text, |m| format!("{}etztlich", m.g(1))),
        6 => p.sub(text, "sichern"),
        7 => p.sub(text, r"\1 "),
        _ => unreachable!(),
    }
}

pub fn strip_stock_words(source: &str, sentence: &str, qualifiers: &[String]) -> String {
    let mut new = sentence.to_string();
    for i in 0..STOCK_PATTERNS.len() {
        new = stock_replace(i, &new);
    }
    new = MULTI_SPACE.sub(&new, " ");
    if new != sentence
        && keeps_content(source, sentence, &new, qualifiers, true)
        && issue_score(&sentence_issues(source, &new))
            < issue_score(&sentence_issues(source, sentence))
    {
        return new;
    }
    sentence.to_string()
}

pub fn new_citations(sentence: &str, rest: &str) -> Vec<String> {
    let act = active();
    let resolve = |c: &str| map_get(&act, c).unwrap_or(c).to_string();
    let seen: BTreeSet<String> = CITATION.findall(rest).iter().map(|c| resolve(c)).collect();
    CITATION
        .findall(sentence)
        .into_iter()
        .filter(|c| !seen.contains(&resolve(c)))
        .collect()
}

pub fn bare_reference(sentence: &str) -> bool {
    let rest = WS.sub(&CITATION.sub(sentence, " "), " ");
    let rest = py::strip_chars(&rest, " .;,");
    let words = py::split(rest);
    CITATION.is_match(sentence)
        && words.len() <= 4
        && words
            .iter()
            .all(|w| py::starts_upper(w) || ["et", "al", "und", "sowie", "u.", "a."].contains(w))
}

pub fn covered_by_rest(sentence: &str, rest: &str, share: f64) -> bool {
    let stems = core_stems(sentence);
    stems.len() >= 4 && div(inter(&stems, &core_stems(rest)), stems.len()) >= share
}

pub fn drop_unfounded(source: &str, parts: &[String], strict: bool) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    let joined_all = parts.join(" ");
    for (i, sentence) in parts.iter().enumerate() {
        let rest: Vec<&str> = parts[..i]
            .iter()
            .chain(parts[i + 1..].iter())
            .map(|s| s.as_str())
            .collect();
        let rest = rest.join(" ");
        let carries = CITATION.is_match(sentence) || !missing_facts(sentence, &rest).is_empty();
        let share = if strict { 0.5 } else { 1.0 / 3.0 };
        if !unsupported_sentences(source, sentence, share).is_empty() && !carries {
            continue;
        }
        if strict
            && (!fragments(sentence).is_empty() || bare_reference(sentence))
            && !(!new_citations(sentence, &rest).is_empty()
                || !missing_facts(sentence, &rest).is_empty())
        {
            continue;
        }
        if filler_sentences(&joined_all).contains(sentence)
            && missing_hedges(&extract_hedges(sentence), &rest).is_empty()
        {
            continue;
        }
        if !kept.is_empty() {
            let kept_text = kept.join(" ");
            let unique = !new_citations(sentence, &kept_text).is_empty()
                || !missing_facts(sentence, &rest).is_empty();
            if !unique {
                let mut with = kept.clone();
                with.push(sentence.clone());
                let masked = _mask(sentence);
                let masked = py::strip(&masked).to_string();
                if (repeated_sentences(&with.join(" ")).contains(&masked)
                    || covered_by_rest(sentence, &kept_text, 0.8))
                    && missing_hedges(&extract_hedges(sentence), &rest).is_empty()
                    && added_negations(&kept_text, sentence).is_empty()
                {
                    continue;
                }
            }
        }
        kept.push(sentence.clone());
    }
    if kept.is_empty() {
        parts.iter().take(1).cloned().collect()
    } else {
        kept
    }
}

pub fn statement_stems(sentence: &str) -> Stems {
    let mut low = py::lower(sentence);
    for tell in AI_TELLS {
        low = low.replace(tell, " ");
    }
    core_stems(&low)
        .into_iter()
        .filter(|w| {
            !VERDICT_STEMS
                .iter()
                .chain(STOCK_STEMS.iter())
                .any(|p| w.starts_with(p))
        })
        .collect()
}

pub fn unsupported_clauses(source: &str, result: &str) -> Vec<String> {
    let have = core_stems(&py::lower(source));
    let mut found = Vec::new();
    for sentence in raw_sentences(result) {
        let cleaned = CITATION.sub(&PLACEHOLDER.sub(&sentence, " "), " ");
        for clause in CLAUSE_SPLIT.split(&cleaned) {
            let stems: Stems = core_stems(&py::lower(&clause))
                .into_iter()
                .filter(|w| !STOCK_STEMS.iter().any(|p| w.starts_with(p)))
                .collect();
            if wc(&clause) >= 4 && stems.len() >= 2 && div(inter(&stems, &have), stems.len()) < 0.34
            {
                found.push(py::strip_chars(&WS.sub(&clause, " "), " .!?").to_string());
            }
        }
    }
    found
}

pub fn added_negations(source: &str, result: &str) -> Vec<String> {
    let originals = raw_sentences(source);
    let mut found = Vec::new();
    for sentence in raw_sentences(result) {
        if _negations(&sentence) == 0 || originals.is_empty() {
            continue;
        }
        let best = py::argmax_first(&originals, |o| overlap(&sentence, o)).unwrap();
        if _negations(&originals[best]) == 0 {
            found.push(sentence);
        }
    }
    found
}

pub fn keeps_statement(old: &str, new: &str) -> bool {
    let stems = statement_stems(old);
    stems.len() < 3 || div(inter(&stems, &core_stems(&py::lower(new))), stems.len()) >= 0.5
}

crate::re!(UND_SPLIT, r#",? und "#);

pub fn doubled_clauses(sentence: &str) -> Option<(String, String)> {
    for m in UND_SPLIT.find_iter(sentence) {
        let (first, second) = (&sentence[..m.start()], &sentence[m.end()..]);
        let a = core_stems(&CITATION.sub(first, " "));
        let b = core_stems(&CITATION.sub(second, " "));
        let fa: BTreeSet<String> = facts(first).into_iter().map(|f| f.1).collect();
        let fb: BTreeSet<String> = facts(second).into_iter().map(|f| f.1).collect();
        let same_fact = fa.intersection(&fb).next().is_some();
        let ab = inter(&a, &b);
        if (ab >= 4 && div(ab, a.len().min(b.len())) >= 0.5) || (same_fact && ab >= 2) {
            return Some((first.to_string(), second.to_string()));
        }
    }
    None
}

pub fn merge_doubled(sentence: &str) -> String {
    let Some((first, second)) = doubled_clauses(sentence) else {
        return sentence.to_string();
    };
    if !missing_facts(&second, &first).is_empty() {
        return sentence.to_string();
    }
    let citations: Vec<String> = CITATION
        .findall(&second)
        .into_iter()
        .filter(|c| !first.contains(c.as_str()))
        .collect();
    let first = py::rstrip_chars(&first, " .,;");
    let extra = if citations.is_empty() {
        String::new()
    } else {
        format!(" {}", citations.join(" "))
    };
    format!("{first}{extra}.")
}

pub fn strip_stray_parens(source: &str, text: &str) -> String {
    let text = STRAY_PAREN.sub_fn(text, |m| {
        if source.contains(py::strip(m.as_str())) {
            m.as_str().to_string()
        } else {
            String::new()
        }
    });
    ECHO_PAREN.sub_fn(&text, |m| {
        let inner = core_stems(m.g(1));
        let rest = core_stems(&text.replace(m.as_str(), " "));
        if !source.contains(py::strip(m.as_str()))
            && !inner.is_empty()
            && div(inter(&inner, &rest), inner.len()) >= 0.6
        {
            String::new()
        } else {
            m.as_str().to_string()
        }
    })
}

pub fn drop_repeats(parts: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for sentence in parts {
        let rest = kept.join(" ");
        let unique = !missing_facts(sentence, &rest).is_empty()
            || !new_citations(sentence, &rest).is_empty()
            || !missing_hedges(&extract_hedges(sentence), &rest).is_empty()
            || _negations(sentence) > _negations(&rest);
        if !kept.is_empty() && !unique {
            let mut with = kept.clone();
            with.push(sentence.clone());
            let masked = _mask(sentence);
            if repeated_sentences(&with.join(" "))
                .iter()
                .any(|r| r == py::strip(&masked))
                || covered_by_rest(sentence, &rest, 0.8)
            {
                continue;
            }
        }
        kept.push(sentence.clone());
    }
    kept
}

crate::re!(SPACE_PUNCT6, r#"\s+([.,;:!?])"#);
crate::re!(WORDCHAR, r#"\w"#);

// Nach diesen Wörtern (oder einem Doppelpunkt) fehlt etwas, wenn das Zitat dahinter gestrichen wird.
crate::re!(
    NEEDS_QUOTE,
    r#"(?::|\b(?:der|die|das|dem|den|des|ein|eine|einem|einen|einer|eines|als|wie|in|im|von|vom|mit|für|zu|zum|zur|durch|unter|titel|begriff|name|namen|wort|satz|ist|sind|war|heißt|hieß|heißen|lautet|lautete|nennt|nannte|nennen|sagt|sagte|sagen|schreibt|schrieb|schreiben|betont|betonte|betonen|erklärt|erklärte|meint|meinte|spricht|sprach|bezeichnet|bezeichnete))\s*$"#,
    i
);
crate::re!(STARTS_WORD, r#"^\w"#);

/// Streicht einen schon gesetzten Platzhalter. Ein Zitat bleibt stehen, wenn der Satz ohne es eine Lücke hätte.
pub fn _drop_token(sentence: &str, token: &str) -> String {
    let pat = format!(
        r"(?:\s*,)?(?:\s+(?:und|sowie|bzw\.|oder))?\s*\[?\s*{}\s*\]?\s*",
        rx::escape(token)
    );
    rx::dynamic(&pat, false).sub_fn(sentence, |m| {
        let after = &sentence[m.end()..];
        let inside = STARTS_WORD.is_match(after);
        if token.starts_with("⟦Z") && (inside || NEEDS_QUOTE.is_match(&sentence[..m.start()])) {
            m.as_str().to_string()
        } else if inside || after.starts_with('⟦') {
            " ".to_string()
        } else {
            String::new()
        }
    })
}

pub fn dedupe_tokens(parts: &[String]) -> Vec<String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();
    for sentence in parts {
        let mut sentence = sentence.clone();
        for token in py::unique(TOKEN.findall(&sentence)) {
            if seen.contains(&token) {
                sentence = _drop_token(&sentence, &token);
            }
            seen.insert(token);
        }
        let sentence = py::strip(&SPACE_PUNCT6.sub(&sentence, r"\1")).to_string();
        if WORDCHAR.is_match(&sentence) {
            out.push(sentence);
        }
    }
    out
}

crate::re!(ANY_TOKEN, r#"⟦[QZ][a-z]+⟧"#);
crate::re!(TOKEN_DEBRIS, r#"[⟦⟧][QZ]?[a-z]*[⟦⟧]?"#);
crate::re!(BRACKET_DEBRIS, r#"\[([^\s\].,;:!?]*)\]?"#);
crate::re!(HIDDEN, r#"\x01(\d+)\x02"#);
crate::re!(DOUBLE_SPACE, r#"  +"#);

pub fn strip_token_debris(source: &str, text: &str, mapping: &Mapping) -> String {
    let mut keep: Vec<String> = Vec::new();
    let text = ANY_TOKEN.sub_fn(text, |m| {
        if map_get(mapping, m.as_str()).is_none() {
            return String::new();
        }
        keep.push(m.as_str().to_string());
        format!("\x01{}\x02", keep.len() - 1)
    });
    let mut text = TOKEN_DEBRIS.sub(&text, "");
    if !source.contains('[') {
        text = BRACKET_DEBRIS.sub_fn(&text, |m| {
            if m.g(1).starts_with('\x01') {
                m.g(1).to_string()
            } else {
                String::new()
            }
        });
    }
    let text = HIDDEN.sub_fn(&text, |m| keep[m.g(1).parse::<usize>().unwrap()].clone());
    SPACE_PUNCT6.sub(&DOUBLE_SPACE.sub(&text, " "), r"\1")
}

crate::re!(CLUMP, r#"⟦Q[a-z]+⟧(?:\s*⟦Q[a-z]+⟧)+"#);

pub fn clumped_citations(source: &str, sentence: &str) -> bool {
    let src = WS.sub(source, " ");
    CLUMP
        .findall(sentence)
        .iter()
        .any(|run| !src.contains(WS.sub(run, " ").as_str()))
}

crate::re!(COMMA_WS, r#",\s+"#);

pub fn strip_quote_echo(parts: &[String], mapping: &Mapping) -> Vec<String> {
    let quotes: Vec<Stems> = mapping
        .iter()
        .filter(|(t, o)| t.starts_with("⟦Z") && core_stems(o).len() >= 3)
        .map(|(_, o)| core_stems(o))
        .collect();
    let mut out = Vec::new();
    for sentence in parts {
        let mut sentence = sentence.clone();
        for (token, original) in mapping {
            let n = py::clen(original);
            let inner = if n >= 2 {
                py::strip(py::slice(original, 1, n - 1))
            } else {
                ""
            };
            if token.starts_with("⟦Z") && !inner.is_empty() {
                let pat = format!(r"(?<!\w){}\s+{}", rx::escape(inner), rx::escape(token));
                let t = token.clone();
                sentence = rx::dynamic(&pat, true).sub_fn(&sentence, |_| t.clone());
            }
        }
        let end = match py::last_char(&sentence) {
            Some(c) if ".!?".contains(c) => c.to_string(),
            _ => String::new(),
        };
        let body = if end.is_empty() {
            sentence.as_str()
        } else {
            py::drop_last(&sentence)
        };
        let clauses = COMMA_WS.split(body);
        let mut kept: Vec<String> = clauses.iter().take(1).cloned().collect();
        for c in clauses.iter().skip(1) {
            let cs = core_stems(c);
            let echo = quotes
                .iter()
                .any(|q| div(inter(&cs, q), q.len()) >= 0.7 && cs.difference(q).count() <= 2);
            if TOKEN.is_match(c) || !echo {
                kept.push(c.clone());
            }
        }
        out.push(if kept.len() < clauses.len() {
            format!("{}{}", kept.join(", "), end)
        } else {
            sentence
        });
    }
    out
}

pub fn dropped_statements(source: &str, result: &str) -> Vec<String> {
    let have = core_stems(&py::lower(result));
    raw_sentences(source)
        .into_iter()
        .filter(|o| {
            let ss = statement_stems(o);
            ss.len() >= 3 && div(inter(&ss, &have), ss.len()) < 0.25
        })
        .collect()
}

pub fn overlap(a: &str, b: &str) -> f64 {
    let stems = core_stems(a);
    if stems.is_empty() {
        0.0
    } else {
        div(inter(&stems, &core_stems(b)), stems.len())
    }
}

pub fn restore_facts(source: &str, parts: &[String], complete: bool) -> (Vec<String>, usize) {
    let originals = raw_sentences(source);
    let mut parts = parts.to_vec();
    let mut changes = 0usize;

    fn put(
        parts: &mut Vec<String>,
        changes: &mut usize,
        originals: &[String],
        original: &str,
        at: Option<usize>,
    ) {
        *changes += 1;
        if parts.iter().any(|p| p == original) {
            return;
        }
        let mut at = at;
        if at.is_none() {
            let scores: Vec<f64> = parts.iter().map(|p| overlap(original, p)).collect();
            if let Some(best) = py::argmax_first(&scores, |s| *s) {
                if scores[best] >= 0.5 {
                    at = Some(best);
                }
            }
        }
        if let Some(i) = at {
            parts[i] = original.to_string();
        } else {
            let idx = originals.iter().position(|o| o == original).unwrap();
            let position =
                py::round(idx as f64 * parts.len() as f64 / originals.len().max(1) as f64) as usize;
            let position = position.min(parts.len());
            parts.insert(position, original.to_string());
        }
    }
    let closest = |parts: &Vec<String>, i: usize| -> usize {
        py::argmax_first(&originals, |o| overlap(o, &parts[i])).unwrap()
    };

    for _ in 0..(3 * originals.len() + 3) {
        let text = parts.join(" ");
        if let Some(invented) = parts
            .iter()
            .position(|p| !added_facts(source, p).is_empty())
        {
            let best = closest(&parts, invented);
            if overlap(&originals[best], &parts[invented]) >= 0.3 {
                let o = originals[best].clone();
                put(&mut parts, &mut changes, &originals, &o, Some(invented));
            } else {
                parts.remove(invented);
                changes += 1;
            }
            continue;
        }
        if let Some(clumped) = parts.iter().position(|p| clumped_citations(source, p)) {
            let o = originals[closest(&parts, clumped)].clone();
            put(&mut parts, &mut changes, &originals, &o, Some(clumped));
            continue;
        }
        let moved = misplaced_citations(source, &text);
        if let Some((citation, _)) = moved.first() {
            let at = parts.iter().position(|p| p.contains(citation.as_str()));
            let o = originals
                .iter()
                .find(|o| o.contains(citation.as_str()))
                .expect("StopIteration")
                .clone();
            put(&mut parts, &mut changes, &originals, &o, at);
            continue;
        }
        let mut missing = missing_citations(source, &text);
        missing.extend(missing_facts(source, &text));
        if let Some(first) = missing.first() {
            match originals.iter().find(|o| o.contains(first.as_str())) {
                None => break,
                Some(o) if parts.contains(o) => break,
                Some(o) => {
                    let o = o.clone();
                    put(&mut parts, &mut changes, &originals, &o, None);
                }
            }
            continue;
        }
        if !complete {
            break;
        }
        if let Some(linked) = parts.iter().position(|p| {
            !originals.contains(p) && !sentence_issues(source, p).verknuepfung.is_empty()
        }) {
            let o = originals[closest(&parts, linked)].clone();
            put(&mut parts, &mut changes, &originals, &o, Some(linked));
            continue;
        }
        let mut lost: Vec<String> = Vec::new();
        for o in dropped_statements(source, &text)
            .into_iter()
            .chain(missing_negations(source, &text))
            .chain(missing_attributions(source, &text, None))
            .chain(missing_subjunctive(source, &text))
        {
            if !parts.contains(&o) {
                lost.push(o);
            }
        }
        let bad = parts.iter().position(|p| {
            !originals.contains(p)
                && (!added_negations(source, p).is_empty()
                    || !invented_citations(source, p).is_empty()
                    || !meta_talk(source, p).is_empty())
        });
        if let Some(bad) = bad {
            if lost.is_empty() {
                let o = originals[closest(&parts, bad)].clone();
                put(&mut parts, &mut changes, &originals, &o, Some(bad));
                continue;
            }
        }
        for hedge in missing_hedges(&extract_hedges(source), &text) {
            if let Some(o) = originals
                .iter()
                .find(|o| extract_hedges(o).contains(&hedge) && !parts.contains(o))
            {
                lost.push(o.clone());
            }
        }
        let Some(first) = lost.first().cloned() else {
            break;
        };
        put(&mut parts, &mut changes, &originals, &first, None);
    }
    (parts, changes)
}

pub fn chunks(paragraph: &str) -> Vec<String> {
    let (masked, mapping) = protect(paragraph);
    let parts = raw_sentences(&masked);
    let count = 1.max(py::round(parts.len() as f64 / 3.5)) as usize;
    if count == 1 {
        return vec![paragraph.to_string()];
    }
    let (size, extra) = (parts.len() / count, parts.len() % count);
    let mut out = Vec::new();
    let mut start = 0;
    for k in 0..count {
        let end = start + size + usize::from(k < extra);
        out.push(unprotect(&parts[start..end].join(" "), &mapping));
        start = end;
    }
    out
}

pub fn needs_rewrite(paragraph: &str) -> bool {
    wc(paragraph) >= 12 && sentences(paragraph).len() >= 2
}

crate::re!(
    BESCHRIFTUNG,
    r#"^(?:Abb(?:ildung)?|Tab(?:elle)?|Quelle|Bild|Formel|Anm(?:erkung)?|Hinweis|Fig(?:ure)?)\b[^A-Za-zÄÖÜäöü]*[\d.:]|^[A-ZÄÖÜ][a-zäöüß]+\s+\d+(?:\.\d+)*\s*:|^(?:Eigene|Quelle der|Darstellung nach)\s+(?:Darstellung|Abbildung|Aufnahme|Foto)|^(?:\(?[A-Za-z]\)|\(?\d+[.)]|[IVXLC]+\.)\s"#
);

// "Müller, A. (2001). Bühnentechnik. Berlin." oder "Vgl. Müller 2001, S. 12."
crate::re!(
    NACHWEIS,
    r#"^(?:[A-ZÄÖÜ][\w'’-]+,\s+[A-ZÄÖÜ]|(?:Vgl|Ebd|Siehe|Zit|So auch|Dazu auch|Näher dazu|Ausführlich dazu|DIN|EN|ISO|VDI|DGUV|ÖNORM)\b|[A-ZÄÖÜ][\w'’-]+(?:\s?/\s?[A-ZÄÖÜ][\w'’-]+)*\s*\(?(?:1[4-9]|20)\d\d[a-z]?\)?\s*[,:.])"#
);
// "Friedrich Muster: Handbuch der Riemen, Band 1, Beispiel Verlag, Berlin 1929."
crate::re!(
    BUCHTITEL,
    r#"\b(?:Verlag|Hrsg|Aufl(?:age)?|Bd|Band|ISBN|DOI)\b[^()]*\b(?:1[4-9]|20)\d\d\b|^[^.!?()]{3,60}:\s[^()]*,\s[^(),]*\b(?:1[4-9]|20)\d\d\.$"#
);
// "Ich erkläre hiermit, dass ich die Arbeit selbstständig verfasst habe."
crate::re!(
    ERKLAERUNG,
    r#"\b(?:erkläre|versichere|bestätige)\b[^.]*\b(?:ich|hiermit|eidesstattlich)\b|\b(?:[Ii]ch|[Hh]iermit)\b[^.]*\b(?:erkläre|versichere|bestätige)\b"#
);

/// Ein Absatz aus einem einzigen richtigen Satz. Satz für Satz geht auch der, ein ganzer Absatz braucht mindestens zwei.
/// Bildunterschriften, Literaturangaben, Stichpunkte und Überschriften bleiben.
pub fn einzelner_satz(paragraph: &str) -> bool {
    let text = py::strip(paragraph);
    wc(text) >= 8
        && text.ends_with(['.', '!'])
        && py::first_char(text).is_some_and(|c| c.is_uppercase())
        && sentences(text).len() == 1
        && !BUCHTITEL.is_match(text)
        && !ERKLAERUNG.is_match(text)
        && !BESCHRIFTUNG.is_match(text)
        && !NACHWEIS.is_match(text)
}

#[cfg(test)]
mod einzelsatz_tests {
    use super::einzelner_satz;

    #[test]
    fn nur_richtige_saetze() {
        assert!(einzelner_satz(
            "Der Motor treibt über einen langen Riemen die schwere Scheibe an."
        ));
        for bleibt in [
            "Der Motor treibt die Scheibe an.",
            "Abbildung 3: Der Motor treibt über einen langen Riemen die schwere Scheibe an.",
            "Tabelle 1 zeigt den Aufbau der Anlage mit allen Motoren und Riemen.",
            "Aufbau und Funktion der Anlage mit allen Motoren und Riemen",
            "- der Motor treibt über einen langen Riemen die schwere Scheibe an.",
            "Müller, Anton (2001), Handbuch der Riemen und Scheiben für den Alltag, Berlin.",
            "Vgl. Müller und Maier 2001 zum Aufbau der Riemen und Scheiben.",
            "Der Motor treibt den Riemen an. Der Riemen bewegt danach die schwere Scheibe.",
            "Friedrich Muster: Handbuch der Riemen, Band 1, Beispiel Verlag, München und Berlin 1929.",
            "Müller/Maier (2001), Handbuch der Riemen und Scheiben für den Alltag, Berlin.",
            "DIN EN 1234-1 (2010-12), Riemen und Scheiben, Teil 1: Grundlagen, Berlin.",
            "So auch Müller 2001, S. 45, mit weiteren Angaben zum Aufbau der Riemen.",
            "Schaubild 2: Der Motor treibt über einen langen Riemen die schwere Scheibe an.",
            "Eigene Darstellung nach den Angaben des Herstellers der Riemen und Scheiben.",
            "A) Der Motor treibt über einen langen Riemen die schwere Scheibe an.",
            "II. Der Motor treibt über einen langen Riemen die schwere Scheibe an.",
            "Welche Rolle spielt der lange Riemen für den Antrieb der schweren Scheibe?",
            "Ich erkläre hiermit, dass ich die vorliegende Arbeit selbstständig verfasst habe.",
        ] {
            assert!(!einzelner_satz(bleibt), "{bleibt}");
        }
    }
}

// --- Zahlen, Stämme, Verknüpfungen -------------------------------------------------------------------------------

pub fn facts(text: &str) -> Vec<Fact> {
    let mut found = Vec::new();
    for m in FACT_WITH_UNIT.find_iter(text) {
        let raw = m.g(2);
        let unit = match SAME_UNIT.iter().find(|(k, _)| *k == raw) {
            Some((_, v)) => v.to_string(),
            None => {
                let alpha = py::first_char(raw).is_some_and(|c| c.is_alphabetic());
                if !alpha || raw == "dB(A)" || raw == "km/h" {
                    raw.to_string()
                } else {
                    py::head(&py::lower(raw), 3).to_string()
                }
            }
        };
        found.push((m.g(1).to_string(), unit, m.as_str().to_string()));
    }
    found
}

fn number_word(n: &str) -> Option<&'static str> {
    NUMBER_WORDS.iter().find(|(k, _)| *k == n).map(|(_, v)| *v)
}

pub fn missing_facts(source: &str, result: &str) -> Vec<String> {
    let have: BTreeSet<(String, String)> =
        facts(result).into_iter().map(|(n, u, _)| (n, u)).collect();
    let numbers: BTreeSet<&String> = have.iter().map(|(n, _)| n).collect();
    let mut missing: Vec<String> = Vec::new();
    for (number, unit, surface) in facts(&CITATION.sub(source, " ")) {
        let mut spelled = match number_word(&number) {
            Some(w) => rx::dynamic(&format!(r"\b{w}\b"), true).is_match(result),
            None => false,
        };
        if number == "1" {
            let after = if surface.contains(' ') {
                rx::escape(py::head(py::split1(&surface)[1], 4))
            } else {
                String::new()
            };
            spelled = !after.is_empty()
                && rx::dynamic(&format!(r"\bein(?:e[nmrs]?)?\s+{after}"), true).is_match(result);
        }
        let present = if !unit.is_empty() {
            have.contains(&(number.clone(), unit.clone()))
        } else {
            numbers.contains(&number)
        };
        if !present && !spelled && !missing.contains(&surface) {
            missing.push(surface);
        }
    }
    missing
}

pub fn added_facts(source: &str, result: &str) -> Vec<String> {
    let mut have: BTreeSet<String> = FACT
        .findall(&CITATION.sub(source, " "))
        .into_iter()
        .collect();
    for citation in CITATION.findall(source) {
        if !result.contains(citation.as_str()) && narrative_citation(&citation, result) {
            have.extend(citation_parts(&citation).1);
        }
    }
    let mut added: Vec<String> = Vec::new();
    for fact in FACT.findall(&CITATION.sub(result, " ")) {
        if !have.contains(&fact) && !added.contains(&fact) {
            added.push(fact);
        }
    }
    added
}

crate::re!(STEM_WORD, r#"[A-Za-zÄÖÜäöüß]{4,}"#);

pub fn core_stems(text: &str) -> Stems {
    let cleaned = CITATION.sub(text, " ");
    let mut out = BTreeSet::new();
    for m in STEM_WORD.find_iter(&cleaned) {
        let low = py::lower(m.as_str());
        if STOPWORDS.binary_search(&low.as_str()).is_err() {
            out.insert(py::head(&low, 6).to_string());
        }
    }
    out
}

crate::re!(PAREN_GROUP, r#"\(.*?\)"#);

pub fn connector_name(pattern: &str) -> String {
    PAREN_GROUP.sub(pattern, "")
}

pub fn new_connectors(source: &str, result: &str) -> Vec<(String, usize, Vec<String>)> {
    let mut found = Vec::new();
    for (_, words) in CONNECTORS {
        for word in *words {
            let pattern = connector_re(word);
            let extra = pattern.count(result) as i64 - pattern.count(source) as i64;
            if extra > 0 {
                let where_ = sentences(result)
                    .into_iter()
                    .filter(|s| pattern.is_match(s))
                    .collect();
                found.push((connector_name(word), extra as usize, where_));
            }
        }
    }
    found
}

pub fn unsupported_sentences(source: &str, result: &str, share: f64) -> Vec<String> {
    let text = py::lower(&_mask(source));
    let numbers: BTreeSet<String> = facts(source).into_iter().map(|f| f.0).collect();
    let mut found = Vec::new();
    for sentence in sentences(result) {
        let stems = core_stems(&sentence);
        if facts(&sentence).iter().any(|f| numbers.contains(&f.0)) {
            continue;
        }
        if stems.len() >= 2
            && div(
                stems.iter().filter(|st| text.contains(st.as_str())).count(),
                stems.len(),
            ) < share
        {
            found.push(sentence);
        }
    }
    found
}

pub fn year_as_publication(source: &str, result: &str) -> Vec<String> {
    let have: BTreeSet<String> = PUBLICATION_YEAR
        .find_iter(source)
        .iter()
        .map(|m| py::lower(m.as_str()))
        .collect();
    py::unique(
        PUBLICATION_YEAR
            .find_iter(result)
            .iter()
            .filter(|m| !have.contains(&py::lower(m.as_str())))
            .map(|m| m.as_str().to_string()),
    )
}

pub fn misplaced_citations(source: &str, result: &str) -> Vec<(String, String)> {
    let (src, out) = (sentences(source), sentences(result));
    let mut found = Vec::new();
    for citation in py::unique(CITATION.findall(source)) {
        let masked = _mask(&citation);
        let before = src.iter().find(|s| s.contains(masked.as_str()));
        let after = out.iter().find(|s| s.contains(masked.as_str()));
        let (Some(before), Some(after)) = (before, after) else {
            continue;
        };
        let stems = core_stems(before);
        if !stems.is_empty() && div(inter(&stems, &core_stems(after)), stems.len()) < 0.4 {
            let claim = CITATION.sub(&before.replace(masked.as_str(), ""), "");
            found.push((citation.clone(), py::strip(&claim).to_string()));
        }
    }
    found
}

pub fn repeated_sentences(result: &str) -> Vec<String> {
    let mut seen: Vec<Stems> = Vec::new();
    let mut repeated = Vec::new();
    for sentence in sentences(result) {
        let stems = core_stems(&sentence);
        if stems.len() >= 4
            && seen
                .iter()
                .any(|s| div(inter(&stems, s), stems.len().min(s.len())) >= 0.6)
        {
            repeated.push(sentence.clone());
        }
        if stems.len() >= 4 {
            seen.push(stems);
        }
    }
    repeated
}

crate::re!(PAREN_NAME, r#"\([A-ZÄÖÜ][\wäöüß-]{3,}\)"#);

pub fn extract_qualifiers(paragraph: &str) -> Vec<String> {
    let mut found: Vec<String> = QUALIFIER_PP
        .find_iter(paragraph)
        .iter()
        .map(|m| m.as_str().to_string())
        .collect();
    found.extend(
        QUALIFIER_ADJ
            .find_iter(paragraph)
            .iter()
            .map(|m| m.as_str().to_string()),
    );
    found.extend(
        PAREN_NAME
            .find_iter(paragraph)
            .iter()
            .map(|m| m.as_str().to_string()),
    );
    let mut kept = Vec::new();
    let mut stems: Vec<Stems> = Vec::new();
    for item in found {
        let core = core_stems(&item);
        let last = py::lower(py::split(&item).last().copied().unwrap_or(""));
        if GENERIC_NOUNS.contains(&last.as_str())
            || core.is_empty()
            || stems.iter().any(|o| core.is_subset(o))
        {
            continue;
        }
        kept.push(item);
        stems.push(core);
    }
    kept
}

pub fn missing_qualifiers(qualifiers: &[String], result: &str) -> Vec<String> {
    let have = core_stems(result);
    qualifiers
        .iter()
        .filter(|q| !core_stems(q).is_subset(&have))
        .cloned()
        .collect()
}

fn hedge_words(name: &str) -> &'static [&'static str] {
    HEDGE_GROUPS
        .iter()
        .find(|(k, _)| *k == name)
        .map(|(_, v)| *v)
        .unwrap()
}

pub fn _has_any(words: &[&str], text: &str) -> bool {
    words.iter().any(|w| {
        let pat = if !w.ends_with("ermöglich") {
            format!(r"(?<![\wäöüß]){}(?![äöüß]|\w)", rx::escape(w))
        } else {
            rx::escape(w)
        };
        rx::dynamic(&pat, true).is_match(text)
    })
}

pub fn extract_hedges(paragraph: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (name, words) in HEDGE_GROUPS {
        let take = if ["muss", "kann", "soll", "darf"].contains(name) {
            4
        } else {
            1
        };
        if _has_any(&words[..take.min(words.len())], paragraph) {
            found.push(name.to_string());
        }
    }
    found
}

pub fn missing_hedges(hedges: &[String], result: &str) -> Vec<String> {
    hedges
        .iter()
        .filter(|h| !_has_any(hedge_words(h), result))
        .cloned()
        .collect()
}

pub fn _negations(text: &str) -> usize {
    NEGATION.count(&NEGATION_IDIOMS.sub(text, " "))
}

crate::re!(
    NEG_PHRASE,
    r#"\b(?:nicht|kein\w*|nie|weder)\s+(?:\w+\s+){0,1}\w+"#,
    i
);

pub fn missing_negations(source: &str, result: &str) -> Vec<String> {
    let outs = raw_sentences(result);
    let mut lost = Vec::new();
    for original in raw_sentences(source) {
        if _negations(&original) == 0 {
            continue;
        }
        let near: Vec<&String> = outs
            .iter()
            .filter(|s| overlap(&original, s) >= 0.3)
            .collect();
        if near.iter().any(|s| _negations(s) > 0) {
            continue;
        }
        let phrases: Vec<String> = NEG_PHRASE
            .find_iter(&original)
            .iter()
            .map(|m| m.as_str().to_string())
            .collect();
        let kept = phrases.iter().any(|p| {
            let tail = py::split(p)[1..].join(" ");
            let ps = core_stems(&tail);
            outs.iter()
                .any(|s| _negations(s) > 0 && !ps.is_empty() && ps.is_subset(&core_stems(s)))
        });
        if !kept {
            lost.push(original);
        }
    }
    lost
}

pub fn filler_sentences(result: &str) -> Vec<String> {
    let mut found = Vec::new();
    for paragraph in paragraphs(result) {
        let parts = raw_sentences(&paragraph);
        for (i, sentence) in parts.iter().enumerate() {
            let n = wc(sentence);
            if !(3..=12).contains(&n)
                || !sentence.ends_with('.')
                || !facts(sentence).is_empty()
                || CITATION.is_match(sentence)
            {
                continue;
            }
            let content: Stems = core_stems(sentence)
                .into_iter()
                .filter(|w| !VERDICT_STEMS.iter().any(|p| w.starts_with(p)))
                .collect();
            let neighbours: Vec<&String> = [i.checked_sub(1), Some(i + 1)]
                .into_iter()
                .flatten()
                .filter(|&j| j < parts.len())
                .map(|j| &parts[j])
                .collect();
            if neighbours.is_empty() {
                continue;
            }
            if content.is_empty() || neighbours.iter().any(|n| content.is_subset(&core_stems(n))) {
                found.push(sentence.clone());
            }
        }
    }
    found
}

pub fn echo_pairs(result: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for paragraph in paragraphs(result) {
        let parts = raw_sentences(&paragraph);
        for w in parts.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if wc(a) <= 12 && wc(b) <= 12 && inter(&core_stems(a), &core_stems(b)) >= 2 {
                pairs.push((a.clone(), b.clone()));
            }
        }
    }
    pairs
}

// --- Absätze und Struktur ----------------------------------------------------------------------------------------

crate::re!(ENDS_SENTENCE, r#"[.!?]\s*$"#);

pub fn is_heading(line: &str) -> bool {
    let line = py::strip(line);
    !line.is_empty()
        && wc(line) <= 14
        && !ENDS_SENTENCE.is_match(line)
        && HEADING.matches_start(line)
}

pub fn is_structural(line: &str) -> bool {
    let line = py::strip(line);
    !line.is_empty()
        && (ZONE_HEAD.matches_start(line)
            || ENTRY.matches_start(line)
            || line.starts_with('[')
            || (BRACKETS.is_match(line) && wc(&BRACKETS.sub(line, "")) <= 8))
}

crate::re!(LINE_SPLIT, r#"(\n\s*)"#);
crate::re!(STARTS_NEW, r#"\s*[A-ZÄÖÜ0-9„\"»(]"#);
crate::re!(LINE_ENDS, r#"[.!?:“”\")»«]\s*$"#);

pub fn split_blocks(text: &str) -> (Vec<String>, Vec<String>) {
    let parts = LINE_SPLIT.split(py::strip(text));
    let (mut blocks, mut seps) = (Vec::new(), Vec::new());
    let mut current = String::new();
    let mut i = 0;
    while i < parts.len() {
        let line = &parts[i];
        let sep = parts.get(i + 1).map(|s| s.as_str()).unwrap_or("");
        current = if !current.is_empty() {
            py::strip(&format!("{current} {}", py::strip(line))).to_string()
        } else {
            py::strip(line).to_string()
        };
        let nxt = parts.get(i + 2).map(|s| s.as_str()).unwrap_or("");
        let starts_new = STARTS_NEW.matches_start(nxt);
        let ends = LINE_ENDS.is_match(line) || (is_heading(line) && starts_new);
        let newlines = sep.matches('\n').count();
        if sep.is_empty()
            || newlines > 1
            || ends
            || is_heading(nxt)
            || is_structural(nxt)
            || is_structural(line)
        {
            if !current.is_empty() {
                blocks.push(current.clone());
                seps.push(
                    if newlines > 1 {
                        "\n\n"
                    } else if !sep.is_empty() {
                        "\n"
                    } else {
                        ""
                    }
                    .to_string(),
                );
            }
            current.clear();
        }
        i += 2;
    }
    (blocks, seps)
}

crate::re!(CHAPTER, r#"\d+(?:\.\d+)*\s+\S"#);

pub fn protected_blocks(blocks: &[String]) -> BTreeSet<usize> {
    let mut protected = BTreeSet::new();
    if let Some(toc) = blocks
        .iter()
        .position(|b| TOC_HEAD.matches_start(py::strip(b)))
    {
        protected.extend(0..toc);
    }
    let mut zone: Option<&str> = None;
    for (i, block) in blocks.iter().enumerate() {
        let text = py::strip(block);
        if zone == Some("toc") && needs_rewrite(block) {
            zone = None;
        }
        if zone == Some("end") && CHAPTER.matches_start(text) && !ZONE_HEAD.matches_start(text) {
            zone = None;
        }
        if zone.is_none() && ZONE_HEAD.matches_start(text) {
            zone = Some(if TOC_HEAD.matches_start(text) {
                "toc"
            } else {
                "end"
            });
        }
        if zone.is_some() {
            protected.insert(i);
            continue;
        }
        let placeholder = BRACKETS.is_match(text) && wc(&BRACKETS.sub(text, "")) <= 8;
        if placeholder || ENTRY.is_match(text) || URL.is_match(text) {
            protected.insert(i);
        }
    }
    protected
}

pub fn paragraphs(text: &str) -> Vec<String> {
    split_blocks(text).0
}

crate::re!(BLANK_LINE, r#"\n\s*\n"#);

pub fn raw_paragraphs(text: &str) -> Vec<String> {
    BLANK_LINE
        .split(text)
        .iter()
        .map(|p| py::strip(p))
        .filter(|p| !p.is_empty())
        .map(|p| p.to_string())
        .collect()
}

pub fn shrinkage(source: &str, result: &str) -> i64 {
    let before = wc(source);
    if before == 0 {
        return 0;
    }
    py::round(100.0 * (before as f64 - wc(result) as f64) / before as f64)
}

pub fn aligned_blocks(source: &str, result: &str) -> Vec<(usize, String, String)> {
    let old = split_blocks(source).0;
    let new = split_blocks(result).0;
    if old.len() == new.len() {
        return old
            .into_iter()
            .zip(new)
            .enumerate()
            .map(|(i, (a, b))| (i, a, b))
            .collect();
    }
    let mut out = Vec::new();
    let mut j = 0;
    for (i, a) in old.iter().enumerate() {
        if j < new.len() && new[j] == *a {
            out.push((i, a.clone(), new[j].clone()));
            j += 1;
            continue;
        }
        let window: Vec<usize> = (j..(j + 3).min(new.len())).collect();
        if let Some(k) = py::argmax_first(&window, |&k| overlap(a, &new[k])) {
            let best = window[k];
            if overlap(a, &new[best]) >= 0.3 {
                out.push((i, a.clone(), new[best].clone()));
                j = best + 1;
            }
        }
    }
    out
}

pub fn rewritten_pairs(source: &str, result: &str) -> Vec<(String, String)> {
    paare(source, result, |a, _| needs_rewrite(a))
}

/// Wie [`rewritten_pairs`], dazu die Absätze aus einem einzigen Satz, die sich geändert haben.
pub fn geaenderte_paare(source: &str, result: &str) -> Vec<(String, String)> {
    paare(source, result, |a, b| {
        needs_rewrite(a) || einzelner_satz(a) && a != b
    })
}

fn paare(source: &str, result: &str, zaehlt: impl Fn(&str, &str) -> bool) -> Vec<(String, String)> {
    let skip = protected_blocks(&split_blocks(source).0);
    aligned_blocks(source, result)
        .into_iter()
        .filter(|(i, a, b)| !skip.contains(i) && zaehlt(a, b))
        .map(|(_, a, b)| (a, b))
        .collect()
}

pub fn warnings(source: &str, result: &str, qualifiers: Option<&[String]>, strict: bool) -> String {
    let mut parts: Vec<String> = Vec::new();
    let hints = original_hints(source);
    if !hints.is_empty() {
        parts.push(format!("Im Original gefunden: {}", hints.join("; ")));
    }
    let mut pairs = geaenderte_paare(source, result);
    if pairs.is_empty() {
        pairs = paragraphs(source)
            .into_iter()
            .zip(paragraphs(result))
            .collect();
    }
    let body = pairs
        .iter()
        .map(|(_, b)| b.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let fragmentary: Vec<String> = pairs.iter().flat_map(|(_, b)| fragments(b)).collect();
    if strict && !fragmentary.is_empty() {
        let f: Vec<String> = fragmentary.iter().map(|f| format!("\"{f}\"")).collect();
        parts.push(format!("Satzfragment: {}", f.join(" / ")));
    }
    let left = habits(&body);
    if !left.is_empty() {
        parts.push(format!("Floskel: {}", left.join(", ")));
    }
    let lost = missing_qualifiers(qualifiers.unwrap_or(&[]), result);
    if !lost.is_empty() {
        parts.push(format!("Einschränkung fehlt: {}", lost.join("; ")));
    }
    let weaker: Vec<String> = pairs
        .iter()
        .flat_map(|(a, b)| missing_hedges(&extract_hedges(a), b))
        .collect();
    if !weaker.is_empty() {
        parts.push(format!(
            "Abschwächung fehlt, Aussage jetzt absoluter: {}",
            py::unique(weaker).join(", ")
        ));
    }
    for s in pairs
        .iter()
        .flat_map(|(a, b)| missing_attributions(a, b, None))
    {
        parts.push(format!(
            "Autor nicht mehr genannt, jetzt eigene Behauptung: \"{}\"",
            py::head(&s, 60)
        ));
    }
    for s in pairs.iter().flat_map(|(a, b)| missing_subjunctive(a, b)) {
        parts.push(format!(
            "Konjunktiv der Wiedergabe fehlt: \"{}\"",
            py::head(&s, 60)
        ));
    }
    let changed: Vec<String> = QUOTE
        .findall(source)
        .into_iter()
        .filter(|q| !result.contains(q.as_str()))
        .collect();
    if !changed.is_empty() {
        parts.push(format!(
            "Zitat verändert oder fehlt: {}",
            changed
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(" / ")
        ));
    }
    for s in pairs.iter().flat_map(|(a, b)| missing_negations(a, b)) {
        parts.push(format!("Verneinung fehlt: \"{}\"", py::head(&s, 60)));
    }
    for s in pairs.iter().flat_map(|(a, b)| dropped_statements(a, b)) {
        parts.push(format!("Aussage fehlt: \"{}\"", py::head(&s, 60)));
    }
    for c in pairs.iter().flat_map(|(a, b)| unsupported_clauses(a, b)) {
        parts.push(format!(
            "Teilsatz ohne Grundlage, prüfen: \"{}\"",
            py::head(&c, 60)
        ));
    }
    for s in pairs.iter().flat_map(|(a, b)| added_negations(a, b)) {
        parts.push(format!("Verneinung dazugekommen: \"{}\"", py::head(&s, 60)));
    }
    let invented = invented_citations(source, result);
    if !invented.is_empty() {
        parts.push(format!("Quelle erfunden: {}", invented.join(", ")));
    }
    for s in pairs.iter().flat_map(|(_, b)| filler_sentences(b)) {
        parts.push(format!("Füllsatz: \"{s}\""));
    }
    for t in year_as_publication(source, result) {
        parts.push(format!("Jahr jetzt als Erscheinungsjahr, prüfen: \"{t}\""));
    }
    for (citation, _) in misplaced_citations(source, result) {
        parts.push(format!("Quelle verrutscht: {citation}"));
    }
    for s in pairs.iter().flat_map(|(_, b)| raw_sentences(b)) {
        if doubled_clauses(&s).is_some() {
            parts.push(format!("Aussage doppelt im Satz: \"{}\"", py::head(&s, 60)));
        }
    }
    let rep = repeated_sentences(&body);
    if !rep.is_empty() {
        parts.push(format!("{} Satz/Sätze wiederholt", rep.len()));
    }
    let links = new_connectors(source, result);
    if !links.is_empty() {
        let l: Vec<String> = links
            .iter()
            .map(|(w, e, _)| format!("{w} ({e}×)"))
            .collect();
        parts.push(format!(
            "neue Begründung oder Gegensatz, prüfen: {}",
            l.join(", ")
        ));
    }
    let unsup = unsupported_sentences(source, result, 1.0 / 3.0);
    if !unsup.is_empty() {
        let l: Vec<String> = unsup
            .iter()
            .map(|s| format!("\"{}\"", py::head(s, 50)))
            .collect();
        parts.push(format!("ohne Grundlage im Original: {}", l.join(" / ")));
    }
    let gone = missing_facts(source, result);
    if !gone.is_empty() {
        parts.push(format!("fehlt in der Ausgabe: {}", gone.join(", ")));
    }
    let added = added_facts(source, result);
    if !added.is_empty() {
        parts.push(format!(
            "neu, steht nicht im Original: {}",
            added.join(", ")
        ));
    }
    let shorter = shrinkage(source, result);
    if shorter > 30 {
        parts.push(format!("Ausgabe ist {shorter} % kürzer als das Original"));
    }
    let same: usize = pairs
        .iter()
        .map(|(a, b)| unchanged_sentences(a, b, 0.8).len())
        .sum();
    if same > 1 {
        parts.push(format!("{same} Sätze kaum verändert"));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(
            "Achtung: {}. Gegenlesen oder noch einmal umschreiben.",
            parts.join("  ·  ")
        )
    }
}

// --- Quellen-Check -----------------------------------------------------------------------------------------------

crate::re!(HYPHEN_BREAK, r#"(\w)-\s*\n\s*(\w)"#);
crate::re!(QUOTE_MARKS, r#"[„“”\"»«‚‘’']"#);
crate::re!(DASHES, r#"[‐‑‒–—]"#);

pub fn _searchable(text: &str) -> String {
    let t = text.replace('\u{00ad}', "");
    let t = HYPHEN_BREAK.sub(&t, r"\1\2");
    let t = QUOTE_MARKS.sub(&t, "");
    let t = DASHES.sub(&t, "-");
    py::lower(py::strip(&WS.sub(&t, " ")))
}

pub fn quotes_not_in_sources(text: &str, sources: &[String]) -> Vec<String> {
    let haystack = sources
        .iter()
        .map(|s| _searchable(s))
        .collect::<Vec<_>>()
        .join(" ");
    let mut missing = Vec::new();
    for quote in py::unique(QUOTE.findall(text)) {
        let needle = _searchable(&quote);
        let needle = py::rstrip_chars(&needle, ".,;:");
        if wc(needle) >= 2 && !haystack.contains(needle) {
            missing.push(quote);
        }
    }
    missing
}

crate::re!(YEAR, r#"\b1[4-9]\d\d\b|\b20\d\d\b"#);

pub fn citations_not_in_sources(text: &str, sources: &[String]) -> Vec<String> {
    let haystack = sources.join(" ");
    let mut missing = Vec::new();
    for citation in py::unique(CITATION.findall(text)) {
        if TOKEN.fullmatch(&citation) {
            continue;
        }
        for part in py::strip_chars(&citation, "()").split(';') {
            let authors: Vec<String> = citation_parts(&format!("({part})"))
                .0
                .into_iter()
                .filter(|a| !["S", "Vgl", "Editors"].contains(&a.as_str()))
                .collect();
            let years = YEAR.findall(part);
            if authors.iter().any(|a| {
                !rx::dynamic(&format!(r"\b{}\b", rx::escape(a)), false).is_match(&haystack)
            }) || years.iter().any(|y| !haystack.contains(y.as_str()))
            {
                missing.push(py::strip(part).to_string());
            }
        }
    }
    py::unique(missing)
}

pub fn source_hints(text: &str, sources: &[String]) -> String {
    if sources.is_empty() {
        return String::new();
    }
    let mut hints = Vec::new();
    let quotes = quotes_not_in_sources(text, sources);
    if !quotes.is_empty() {
        let q: Vec<&str> = quotes.iter().map(|q| py::head(q, 70)).collect();
        hints.push(format!(
            "Zitat nicht in den Quellen gefunden: {}",
            q.join(" / ")
        ));
    }
    let citations = citations_not_in_sources(text, sources);
    if !citations.is_empty() {
        hints.push(format!(
            "Quelle nicht in den geladenen Dateien: {}",
            citations.join("; ")
        ));
    }
    if hints.is_empty() {
        "Quellen-Check: alle Zitate und Angaben gefunden.".to_string()
    } else {
        format!("Quellen-Check: {}", hints.join("  ·  "))
    }
}

// --- Rechner -----------------------------------------------------------------------------------------------------

pub fn verdict(need_vram: f64, need_ram: f64, ram: Option<f64>, vram: Option<f64>) -> String {
    if let Some(v) = vram {
        if py::round(v) as f64 >= need_vram {
            return "läuft flüssig".into();
        }
    }
    let Some(ram) = ram else { return String::new() };
    if py::round(ram) as f64 >= need_ram {
        "läuft, aber langsamer"
    } else {
        "zu groß für diesen Rechner"
    }
    .into()
}

pub fn backup_path(executable: &str) -> String {
    let p = std::path::Path::new(executable);
    match (p.extension(), p.file_stem()) {
        (Some(ext), Some(_)) => {
            let ext = ext.to_string_lossy();
            format!(
                "{}.old.{}",
                &executable[..executable.len() - ext.len() - 1],
                ext
            )
        }
        _ => format!("{executable}.old"),
    }
}
