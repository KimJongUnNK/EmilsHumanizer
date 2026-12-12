//! Eigene Stilvorlagen aus PDF, Word und Text: bereinigen, in Absätze zerlegen, thematisch durchsuchbar machen.
//!
//! Aus einem PDF kommt Fließtext mit Seitenballast: Kopf- und Fußzeilen, Seitenzahlen, Trennstriche am Zeilenende,
//! Fußnoten, Verzeichnisse, Abbildungsunterschriften und am Ende das Literaturverzeichnis. Für Satzbaupläne und
//! Stilbeispiele taugen nur echte Fließtext-Absätze. [`clean_pages`] holt genau die heraus.
//!
//! [`Bm25`] findet zu einem Absatz die thematisch ähnlichsten Vorlagen. Die App nimmt damit bei eigenen Texten
//! nicht irgendeinen Absatz passender Länge als Vorbild, sondern einen über dasselbe Thema.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use crate::consts::STOPWORDS;
use crate::py;
use crate::text::{sentences, PoolEntry};

crate::re!(
    PAGE_NUMBER,
    r"^(?:Seite\s+)?[-–—]?\s*(?:\d{1,4}|[ivxlcdm]{1,7})\s*[-–—]?(?:\s*(?:von|/)\s*\d{1,4})?$",
    i
);
crate::re!(TOC_LINE, r"(?:\.\s?){4,}\s*\d{1,4}$|\s\d{1,4}$");
crate::re!(
    CAPTION,
    r"^(?:Abb\.|Abbildung|Tab\.|Tabelle|Grafik|Quelle|Foto|Bild|Fig\.|Figure|Table)\s*\d*[\s.:]",
    i
);
crate::re!(
    BIBLIOGRAPHY,
    r"^(?:\d+(?:\.\d+)*\.?\s+)?(?:Literatur(?:verzeichnis|liste)?|Quellen(?:verzeichnis|angaben)?|Bibliogra(?:ph|f)ie|Literatur-\s*und\s*Quellenverzeichnis|Verwendete\s+Literatur|References|Bibliography)\s*$",
    i
);
crate::re!(
    TOC_HEADING,
    r"^(?:Inhalt|Inhaltsverzeichnis|Abbildungsverzeichnis|Tabellenverzeichnis|Abkürzungsverzeichnis|Table of Contents)\s*$",
    i
);
crate::re!(FOOTNOTE, r"^\d{1,3}\s{1,3}\S");
crate::re!(URL, r"https?://|www\.");
crate::re!(NOTE_MARK, r#"(?<=[\p{Ll}.,;:“”"'\)])\d{1,3}(?=\s|$)"#);
crate::re!(TRAILING_PAGE, r"(?<=\p{Ll}) \d{1,3}$");
crate::re!(WORD, r"[\p{L}]+");
// Interview-Abschriften ("P3: Mir ham ..."): gesprochene Sprache, kein Vorbild für geschriebene Texte.
crate::re!(
    SPEAKER,
    r"^(?:[A-Z]{1,3}\d{0,2}|Interviewer(?:in)?|Befragte[rn]?)\s?:\s"
);

fn letters_share(s: &str) -> f64 {
    let total = s.chars().filter(|c| !c.is_whitespace()).count();
    if total == 0 {
        return 0.0;
    }
    s.chars().filter(|c| c.is_alphabetic()).count() as f64 / total as f64
}

/// Grob: Ist der Absatz deutsch? Anteil deutscher Funktionswörter an allen Wörtern.
pub fn is_german(p: &str) -> bool {
    let words: Vec<String> = WORD.findall(p).iter().map(|w| py::lower(w)).collect();
    if words.len() < 8 {
        return false;
    }
    let stop: BTreeSet<&str> = STOPWORDS.iter().copied().collect();
    let extra = [
        "der", "die", "das", "und", "ist", "nicht", "sich", "ein", "eine", "zu", "von", "mit",
        "den", "im",
    ];
    let hits = words
        .iter()
        .filter(|w| stop.contains(w.as_str()) || extra.contains(&w.as_str()))
        .count();
    hits as f64 / words.len() as f64 >= 0.12
}

/// Zeilen, die auf vielen Seiten oben oder unten gleich wiederkehren (Ziffern egal): Kopf- und Fußzeilen.
fn running_lines(pages: &[Vec<String>]) -> BTreeSet<String> {
    let key = |l: &str| -> String {
        py::strip(l)
            .chars()
            .map(|c| if c.is_ascii_digit() { '#' } else { c })
            .collect::<String>()
            .to_lowercase()
    };
    let mut counts: HashMap<String, usize> = HashMap::new();
    for page in pages {
        let lines: Vec<&String> = page.iter().filter(|l| !py::strip(l).is_empty()).collect();
        let edge: BTreeSet<String> = lines
            .iter()
            .take(2)
            .chain(lines.iter().rev().take(2))
            .map(|l| key(l))
            .collect();
        for k in edge {
            *counts.entry(k).or_default() += 1;
        }
    }
    let need = (pages.len() as f64 * 0.3).ceil().max(3.0) as usize;
    counts
        .into_iter()
        .filter(|(k, n)| *n >= need && !k.is_empty())
        .map(|(k, _)| k)
        .collect()
}

/// Bereinigte Fließtext-Absätze aus den Seiten eines Dokuments (bei Word und Text: eine einzige "Seite").
pub fn clean_pages(pages: &[String]) -> Vec<String> {
    let split: Vec<Vec<String>> = pages
        .iter()
        .map(|p| {
            p.replace(['\r', '\u{ad}'], "")
                .split('\n')
                .map(str::to_string)
                .collect()
        })
        .collect();
    let running = if split.len() >= 3 {
        running_lines(&split)
    } else {
        BTreeSet::new()
    };
    let key = |l: &str| -> String {
        py::strip(l)
            .chars()
            .map(|c| if c.is_ascii_digit() { '#' } else { c })
            .collect::<String>()
            .to_lowercase()
    };

    // Erst Zeilen aussortieren, dann zu Absätzen zusammenfügen. Leere String = Absatzgrenze.
    let mut lines: Vec<String> = Vec::new();
    let mut in_toc = false;
    'pages: for (page_no, page) in split.iter().enumerate() {
        let content: Vec<&String> = page.iter().filter(|l| !py::strip(l).is_empty()).collect();
        let bottom = content.len().saturating_sub(content.len() / 5 + 1);
        for (i, raw) in page.iter().enumerate() {
            let line = py::strip(raw);
            if line.is_empty() {
                lines.push(String::new());
                continue;
            }
            // Ab dem Literaturverzeichnis kommt nichts mehr, was nach Fließtext klingt. Nur im hinteren Teil, sonst
            // würde schon der Eintrag im Inhaltsverzeichnis alles abschneiden.
            let late = if split.len() > 1 {
                page_no * 10 >= split.len() * 4
            } else {
                lines.len() > 20
            };
            if late && BIBLIOGRAPHY.is_match(line) {
                break 'pages;
            }
            if TOC_HEADING.is_match(line) {
                in_toc = true;
                lines.push(String::new());
                continue;
            }
            if in_toc {
                if TOC_LINE.is_match(line) || wc_le(line, 12) {
                    continue;
                }
                in_toc = false;
            }
            if running.contains(&key(line))
                || PAGE_NUMBER.is_match(line)
                || CAPTION.match_start(line).is_some()
            {
                lines.push(String::new());
                continue;
            }
            // Fußnoten: am Seitenende, beginnen mit einer kleinen Zahl.
            let index = content
                .iter()
                .position(|l| std::ptr::eq(*l, raw))
                .unwrap_or(0);
            if index >= bottom && FOOTNOTE.match_start(line).is_some() && i > 0 {
                lines.push(String::new());
                continue;
            }
            // Fußnotenzeichen am Wort ("beschäftigten.8 So") und Seitenzahlen, die beim Auslesen ans Zeilenende
            // gerutscht sind ("einfließen 6" vor "werden").
            let next_lower = page
                .get(i + 1)
                .and_then(|n| py::strip(n).chars().next())
                .is_some_and(|c| c.is_lowercase());
            let mut fixed = NOTE_MARK.sub(line, "");
            if next_lower {
                fixed = TRAILING_PAGE.sub(&fixed, "");
            }
            lines.push(fixed);
        }
        lines.push(String::new());
    }

    // Zeilen zu Absätzen. Kurze Zeile mit Satzende = Absatzende; Trennstrich vor Kleinbuchstabe = Silbentrennung.
    let widths: Vec<usize> = lines
        .iter()
        .filter(|l| !l.is_empty())
        .map(|l| l.chars().count())
        .collect();
    let typical = {
        let mut w = widths.clone();
        w.sort_unstable();
        w.get(w.len() * 3 / 4).copied().unwrap_or(80).max(30)
    };
    let mut paragraphs = Vec::new();
    let mut current = String::new();
    for line in lines {
        if line.is_empty() {
            if !current.is_empty() {
                paragraphs.push(std::mem::take(&mut current));
            }
            continue;
        }
        if current.ends_with('-')
            && !current.ends_with(" -")
            && line.chars().next().is_some_and(|c| c.is_lowercase())
        {
            current.pop();
            current.push_str(&line);
        } else {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(&line);
        }
        let short = line.chars().count() < typical * 7 / 10;
        if short && line.ends_with(['.', '!', '?', ':', '"', '“']) {
            paragraphs.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        paragraphs.push(current);
    }
    paragraphs
        .into_iter()
        .map(|p| {
            py::strip(&p)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|p| usable_paragraph(p))
        .collect()
}

fn wc_le(line: &str, n: usize) -> bool {
    py::wc(line) <= n
}

/// Taugt der Absatz als Vorlage: Fließtext, deutsch, zwei bis neun Sätze, nicht vor allem Zahlen oder Links.
pub fn usable_paragraph(p: &str) -> bool {
    let words = py::wc(p);
    if !(25..=350).contains(&words)
        || URL.count(p) > 1
        || letters_share(p) < 0.75
        || SPEAKER.match_start(p).is_some()
    {
        return false;
    }
    let count = sentences(p).len();
    (2..=9).contains(&count) && is_german(p)
}

/// Text einer Datei als bereinigte Absätze, durch Leerzeilen getrennt. `None`, wenn sich nichts Brauchbares findet.
pub fn read_corpus_file(path: &Path) -> Option<String> {
    read_corpus_file_as(path, false)
}

/// Wie [`read_corpus_file`]; mit `raw_text` gelten .txt-Dateien als roher PDF-Auszug (Seiten durch Seitenvorschub
/// getrennt) und werden ebenfalls bereinigt.
pub fn read_corpus_file_as(path: &Path, raw_text: bool) -> Option<String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let pages = match ext.as_str() {
        "pdf" => {
            let bytes = std::fs::read(path).ok()?;
            crate::docs::read_pdf_pages(&bytes).ok()?.0
        }
        "docx" => vec![crate::docs::read_docx(path).ok()?],
        "txt" | "md" if raw_text => {
            let raw = std::fs::read(path).ok()?;
            crate::store::decode_text(&raw)
                .split('\u{c}')
                .map(str::to_string)
                .collect()
        }
        "txt" | "md" => {
            // Eigene .txt-Dateien bleiben, wie sie sind: Die hat der Mensch selbst so abgelegt.
            let raw = std::fs::read(path).ok()?;
            let text = py::strip(&crate::store::decode_text(&raw)).to_string();
            return (!text.is_empty()).then_some(text);
        }
        _ => return None,
    };
    let paragraphs = clean_pages(&pages);
    (!paragraphs.is_empty()).then(|| paragraphs.join("\n\n"))
}

/// Alle Vorlagen eines Ordners (.txt, .docx, .pdf), alphabetisch, mit Dateinamen.
///
/// PDF und Word werden nur beim ersten Mal gelesen und bereinigt; das Ergebnis liegt danach im Unterordner
/// `.bereinigt` (Schlüssel: Name, Größe, Änderungszeit). Ein Ordner mit vierzig Diplomarbeiten lädt so in Sekunden.
pub fn load_corpus(folder: &Path) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| {
            let low = n.to_lowercase();
            low.ends_with(".txt") || low.ends_with(".docx") || low.ends_with(".pdf")
        })
        .collect();
    names.sort();
    let cache = folder.join(".bereinigt");
    names
        .into_iter()
        .filter_map(|n| {
            let path = folder.join(&n);
            if n.to_lowercase().ends_with(".txt") {
                return read_corpus_file(&path).map(|t| (n, t));
            }
            let meta = std::fs::metadata(&path).ok()?;
            let stamp = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let cached = cache.join(format!("{n}.{}.{stamp}.txt", meta.len()));
            if let Ok(t) = std::fs::read_to_string(&cached) {
                return (!t.is_empty()).then_some((n, t));
            }
            let text = read_corpus_file(&path);
            let _ = std::fs::create_dir_all(&cache);
            let _ = std::fs::write(&cached, text.as_deref().unwrap_or(""));
            text.map(|t| (n, t))
        })
        .collect()
}

/// Nur die Texte von [`load_corpus`].
pub fn corpus_texts(folder: &Path) -> Vec<String> {
    load_corpus(folder).into_iter().map(|(_, t)| t).collect()
}

/// Wortstämme für die Suche: klein, ohne Funktionswörter, grob gekürzt (Veranstaltungen → veranstaltung).
pub fn terms(text: &str) -> Vec<String> {
    let stop: BTreeSet<&str> = STOPWORDS.iter().copied().collect();
    WORD.findall(text)
        .iter()
        .map(|w| py::lower(w))
        .filter(|w| w.chars().count() >= 3 && !stop.contains(w.as_str()))
        .map(|w| {
            let mut s = w;
            for suffix in [
                "ungen", "heiten", "keiten", "en", "er", "es", "em", "e", "n", "s",
            ] {
                if s.chars().count() > suffix.len() + 3 && s.ends_with(suffix) {
                    s.truncate(s.len() - suffix.len());
                    break;
                }
            }
            s
        })
        .collect()
}

/// Okapi BM25 über die Absätze eines Pools.
pub struct Bm25 {
    docs: Vec<HashMap<String, u32>>,
    lengths: Vec<f64>,
    idf: HashMap<String, f64>,
    average: f64,
}

impl Bm25 {
    pub fn new<'a>(texts: impl IntoIterator<Item = &'a str>) -> Bm25 {
        let mut docs = Vec::new();
        let mut lengths = Vec::new();
        let mut df: HashMap<String, u32> = HashMap::new();
        for t in texts {
            let mut tf: HashMap<String, u32> = HashMap::new();
            let ts = terms(t);
            lengths.push(ts.len() as f64);
            for term in ts {
                *tf.entry(term).or_default() += 1;
            }
            for term in tf.keys() {
                *df.entry(term.clone()).or_default() += 1;
            }
            docs.push(tf);
        }
        let n = docs.len() as f64;
        let idf = df
            .into_iter()
            .map(|(t, d)| (t, ((n - d as f64 + 0.5) / (d as f64 + 0.5) + 1.0).ln()))
            .collect();
        let average = if lengths.is_empty() {
            1.0
        } else {
            lengths.iter().sum::<f64>() / n
        }
        .max(1.0);
        Bm25 {
            docs,
            lengths,
            idf,
            average,
        }
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    pub fn score(&self, query: &[String], doc: usize) -> f64 {
        let (k1, b) = (1.2, 0.75);
        let tf = &self.docs[doc];
        let norm = k1 * (1.0 - b + b * self.lengths[doc] / self.average);
        let unique: BTreeSet<&String> = query.iter().collect();
        unique
            .into_iter()
            .filter_map(|t| {
                let f = *tf.get(t)? as f64;
                Some(self.idf.get(t).copied().unwrap_or(0.0) * f * (k1 + 1.0) / (f + norm))
            })
            .sum()
    }
}

/// Wie [`crate::text::sentence_plan`], aber die Vorbilder kommen zuerst aus den thematisch ähnlichsten Absätzen:
/// Unter den Kandidaten passender Länge entscheidet die BM25-Ähnlichkeit, gezogen wird zufällig aus den besten
/// zwölf, damit nicht jeder Lauf dasselbe Vorbild bekommt.
pub fn sentence_plan_similar(
    paragraph: &str,
    pool: &[PoolEntry],
    index: &Bm25,
    rng: &mut crate::mt::PyRandom,
    strict: bool,
) -> (Vec<i64>, String) {
    let words = py::wc(paragraph);
    let count = sentences(paragraph).len() as i64;
    let query = terms(paragraph);
    let mut candidates: Vec<(f64, usize)> = pool
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            0.75 * words as f64 <= c.0 as f64
                && c.0 as f64 <= 1.25 * words as f64
                && (c.1.len() as i64 - count).abs() <= 2
        })
        .map(|(i, _)| {
            (
                if i < index.len() {
                    index.score(&query, i)
                } else {
                    0.0
                },
                i,
            )
        })
        .collect();
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let (mut best, rest): (Vec<usize>, Vec<usize>) = {
        let ids: Vec<usize> = candidates.iter().map(|c| c.1).collect();
        let cut = ids.len().min(12);
        (ids[..cut].to_vec(), ids[cut..].to_vec())
    };
    rng.shuffle(&mut best);
    for i in best.into_iter().chain(rest).take(60) {
        let c = &pool[i];
        let plan: Vec<i64> =
            c.1.iter()
                .map(|&n| 3.max(py::round((n * words) as f64 / c.0 as f64)))
                .collect();
        if crate::text::usable_plan(&plan, strict) {
            return (plan, c.2.clone());
        }
    }
    (crate::text::fallback_plan(words, strict), String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(lines: &[&str]) -> String {
        lines.join("\n")
    }

    #[test]
    fn seitenballast_faellt_weg() {
        let topics = [
            "Drehbühne",
            "Hubpodien",
            "Schnürboden",
            "Beleuchtungsbrücke",
            "Orchestergraben",
        ];
        let pages: Vec<String> = topics
            .iter()
            .enumerate()
            .map(|(n, t)| {
                page(&[
                    "Theatertechnik im Wandel",
                    &format!(
                        "Die {t} wurde im späten neunzehnten Jahrhundert in Europa eingeführt und"
                    ),
                    "veränderte den Szenenwechsel an vielen Häusern grundlegend. Sie erlaubte es,",
                    "mehrere Bilder vorzubereiten und ohne lange Pausen zu wechseln.",
                    &format!("Abbildung {n}: Ansicht von oben"),
                    "1 Vgl. Müller 2001, S. 12.",
                    &(n + 1).to_string(),
                ])
            })
            .collect();
        let out = clean_pages(&pages);
        assert_eq!(out.len(), 5, "{out:?}");
        for p in &out {
            assert!(!p.contains("Theatertechnik im Wandel"), "{p}");
            assert!(!p.contains("Abbildung"), "{p}");
            assert!(!p.contains("Müller 2001"), "{p}");
        }
    }

    #[test]
    fn silbentrennung_und_literatur() {
        let text = "Die Veranstal-\ntungstechnik hat sich in den letzten Jahrzehnten stark verändert und ist heute ein \
                    eigenes Berufsfeld. Dabei spielen Sicherheit, Licht und Ton eine große Rolle, die man nicht \
                    unterschätzen sollte.\n\nLiteraturverzeichnis\n\nMüller, A. (2001): Bühnentechnik. Berlin: Verlag. \
                    Das ist kein Fließtext mehr und soll nicht vorkommen, auch wenn er lang genug wäre und Sätze hat.";
        let out = clean_pages(&[text.to_string()]);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].starts_with("Die Veranstaltungstechnik hat sich"));
    }

    #[test]
    fn bm25_findet_das_thema() {
        let docs = [
            "Die Drehbühne dreht sich während der Vorstellung und wechselt so die Szenen.",
            "Der Fußball ist rund und das Spiel dauert neunzig Minuten.",
            "Licht und Ton bestimmen die Wirkung einer Bühne im Theater.",
        ];
        let index = Bm25::new(docs);
        let q = terms("Die Drehbühne wechselt die Szenen.");
        let best = (0..3)
            .max_by(|&a, &b| index.score(&q, a).total_cmp(&index.score(&q, b)))
            .unwrap();
        assert_eq!(best, 0);
        assert_eq!(index.score(&q, 1), 0.0);
    }

    #[test]
    fn deutsch_erkannt() {
        assert!(is_german("Die Veranstaltung wurde von der Stadt und dem Land gemeinsam gefördert, weil sie wichtig ist."));
        assert!(!usable_paragraph("P3: Mir ham an Pfarrer und alles dabei, oiso die Weihnachtsfeier is sicher angemessen. Na, na, die wird bei uns a net umrahmt, oiso da bilden Kollegen wieder einen Chor."));
        assert!(!is_german(
            "The event was funded by the city and the state because it was considered important."
        ));
    }
}
