//! Trainingspaare für ein eigenes Stilmodell: "KI-Fassung → echter Absatz" im genauen Anfrageformat der App.
//!
//! Ein Paar entsteht aus einem echten Absatz (Original) und einer absichtlich KI-typisch umformulierten Fassung
//! davon. Das Modell sieht die KI-Fassung so, wie die App einen Absatz schickt (maskierte Quellen und Zitate, Legende,
//! Satzbauplan), und lernt als Antwort das Original. Der Bauplan ist genau der Satzbau des Originals: So lernt das
//! Modell zugleich, Baupläne einzuhalten.

use serde_json::{json, Value};

use crate::consts::HABIT_NAMES;
use crate::pipeline::{first_request, legend_for, Msg};
use crate::satzweise::{
    abweichungen, anfrage_bauplan, anfrage_kurz, eigene_zeichen, ist_stoppwort, saetze, stamm,
    woerter,
};
use crate::text::{extract_qualifiers, protect, sentence_issues, sentences, Mapping};

/// Maskiert das Original mit den Platzhaltern der KI-Fassung. Geht nur, wenn beide genau dieselben Quellenangaben
/// und Zitate enthalten; sonst hat die KI-Fassung etwas verändert, und das Paar taugt nicht.
fn mask_like(original: &str, mapping: &Mapping) -> Option<String> {
    let (_, own) = protect(original);
    let mut a: Vec<&String> = own.iter().map(|(_, o)| o).collect();
    let mut b: Vec<&String> = mapping.iter().map(|(_, o)| o).collect();
    a.sort();
    b.sort();
    if a != b {
        return None;
    }
    let mut masked = original.to_string();
    // Längste zuerst, damit kein kürzeres Stück in einem längeren ersetzt wird.
    let mut pairs: Vec<&(String, String)> = mapping.iter().collect();
    pairs.sort_by_key(|(_, o)| std::cmp::Reverse(o.len()));
    for (token, text) in pairs {
        if masked.matches(text.as_str()).count() != 1 {
            return None;
        }
        masked = masked.replacen(text.as_str(), token, 1);
    }
    Some(masked)
}

/// Ein Trainingsbeispiel als Chat-Nachrichten (system, user, assistant), oder `None`, wenn das Paar nicht taugt.
pub fn pair_messages(
    ai: &str,
    original: &str,
    style: &str,
    example: Option<&str>,
) -> Option<Vec<Msg>> {
    let (masked_ai, mapping) = protect(ai);
    let target = mask_like(original, &mapping)?;
    let plan: Vec<i64> = sentences(&target)
        .iter()
        .map(|s| crate::py::wc(s) as i64)
        .collect();
    if plan.len() < 2 {
        return None;
    }
    let examples: Vec<String> = example.map(|e| vec![e.to_string()]).unwrap_or_default();
    let avoid: Vec<String> = HABIT_NAMES.iter().map(|s| s.to_string()).collect();
    let qualifiers = extract_qualifiers(&masked_ai);
    let mut messages = first_request(
        &masked_ai,
        &legend_for(&mapping),
        style,
        &plan,
        &examples,
        &avoid,
        &qualifiers,
    );
    messages.push(Msg::new("assistant", target));
    Some(messages)
}

/// Eine Zeile `{"ki", "original", "stil"?, "beispiel"?}` → `{"messages": [...]}`.
pub fn pair_line(line: &Value) -> Option<Value> {
    let ai = line["ki"].as_str()?;
    let original = line["original"].as_str()?;
    let style = line["stil"].as_str().unwrap_or("Akademisch");
    let messages = pair_messages(ai, original, style, line["beispiel"].as_str())?;
    Some(json!({ "messages": messages }))
}

/// Anteil gemeinsamer Wortstämme zweier Sätze, 0 bis 1.
fn naehe(a: &str, b: &str) -> f64 {
    let staemme = |t: &str| -> std::collections::BTreeSet<String> {
        woerter(t)
            .into_iter()
            .filter(|(w, _)| !ist_stoppwort(&crate::py::lower(w)))
            .map(|(w, _)| stamm(&w))
            .collect()
    };
    let (a, b) = (staemme(a), staemme(b));
    2.0 * a.intersection(&b).count() as f64 / (a.len() + b.len()).max(1) as f64
}

/// Jedes wievielte Satzpaar die lange Anfrage mit Bauplan bekommt.
const BAUPLAN_JEDES: usize = 7;

/// Schneidet aus einem Absatz-Paar einzelne Satz-Paare. Behalten werden nur Sätze, die sich eindeutig entsprechen, sich
/// im Wortlaut unterscheiden und die Kontrolle der App bestehen: Der menschliche Satz lässt nichts weg und fügt nichts
/// hinzu. `nummer` wechselt zwischen den beiden Anfrageformen der App. Die lange mit Bauplan kommt seltener vor: Sie ist
/// fünfmal so lang und lehrt denselben Satz, das Training würde sonst vor allem Anweisungen lesen.
pub fn satz_zeilen(line: &Value, nummer: &mut usize) -> Vec<Value> {
    let mut out = Vec::new();
    let (Some(ai), Some(original)) = (line["ki"].as_str(), line["original"].as_str()) else {
        return out;
    };
    let style = line["stil"].as_str().unwrap_or("Akademisch");
    let (masked_ai, mapping) = protect(ai);
    let Some(target) = mask_like(original, &mapping) else {
        return out;
    };
    let (ki, echt) = (saetze(&masked_ai), saetze(&target));
    let bester = |satz: &str, liste: &[String]| -> Option<usize> {
        let werte: Vec<f64> = liste.iter().map(|s| naehe(satz, s)).collect();
        (0..liste.len())
            .filter(|i| werte[*i] >= 0.4)
            .max_by(|a, b| werte[*a].total_cmp(&werte[*b]))
    };
    let avoid: Vec<String> = HABIT_NAMES.iter().map(|s| s.to_string()).collect();
    for (i, mensch) in echt.iter().enumerate() {
        let Some(k) = bester(mensch, &ki) else {
            continue;
        };
        let satz = &ki[k];
        let n = crate::py::wc(mensch);
        if bester(satz, &echt) != Some(i)
            || !(6..=45).contains(&n)
            || !sentence_issues(satz, mensch).woertlich.is_empty()
            || !abweichungen(&masked_ai, satz, mensch).is_empty()
        {
            continue;
        }
        let eigene = eigene_zeichen(satz, &mapping);
        let mut messages = if nummer.is_multiple_of(BAUPLAN_JEDES) {
            let vorbild: Vec<String> = line["beispiel"]
                .as_str()
                .map(String::from)
                .into_iter()
                .collect();
            anfrage_bauplan(satz, &eigene, style, &vorbild, &avoid)
        } else {
            anfrage_kurz(satz, &eigene, style, &[])
        };
        *nummer += 1;
        messages.push(Msg::new("assistant", mensch.as_str()));
        out.push(json!({ "messages": messages }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paar_mit_quellen() {
        let original = "Die Drehbühne kam um 1896 nach München (vgl. Unruh 1969, S. 12). Sie veränderte den Szenenwechsel.";
        let ai = "Darüber hinaus wurde die Drehbühne um 1896 in München eingeführt (vgl. Unruh 1969, S. 12). Zudem \
                  veränderte sie den Szenenwechsel grundlegend.";
        let m = pair_messages(ai, original, "Akademisch", None).unwrap();
        assert_eq!(m.len(), 3);
        assert!(m[1].content.contains("⟦Qa⟧"), "{}", m[1].content);
        assert_eq!(
            m[2].content,
            "Die Drehbühne kam um 1896 nach München ⟦Qa⟧. Sie veränderte den Szenenwechsel."
        );
    }

    #[test]
    fn satzpaare_nur_wenn_nichts_fehlt() {
        let v = json!({
            "original": "Um die Achse dreht sich die Scheibe (vgl. Unruh 1969, S. 12). Der Motor steht unten im Keller.",
            "ki": "Die Scheibe dreht sich dabei um die Achse (vgl. Unruh 1969, S. 12). Der leise Motor steht im Dachgeschoss.",
        });
        let mut n = 0;
        let z = satz_zeilen(&v, &mut n);
        assert_eq!(z.len(), 1, "{z:?}");
        assert_eq!(
            z[0]["messages"][2]["content"],
            "Um die Achse dreht sich die Scheibe ⟦Qa⟧."
        );
    }

    #[test]
    fn veraenderte_quelle_wird_verworfen() {
        let original = "Die Drehbühne kam um 1896 nach München (vgl. Unruh 1969, S. 12). Sie veränderte vieles.";
        let ai = "Die Drehbühne kam um 1896 nach München (vgl. Unruh 1970, S. 12). Sie veränderte vieles.";
        assert!(pair_messages(ai, original, "Akademisch", None).is_none());
    }
}
