//! Schritt 5 des Trainings: Bringt das eigene Modell etwas? Vergleich mit dem Basismodell auf ungesehenen Absätzen.
//!
//! Nimmt KI-Fassungen aus `paare_pruef.jsonl` (Dokumente, die nie im Training waren), lässt beide Modelle sie mit dem
//! echten Humanizer umschreiben und misst Nähe zum menschlichen Original, KI-Floskeln, Satzlängen-Streuung und
//! Warnungen der App.

use std::path::Path;
use std::time::Duration;

use humanizer_core::py;
use serde_json::{json, Map, Value};

use crate::angaben::{datei_fehler, Angaben, Fehler};
use crate::paare_bauen::{naehe, zaehle_floskeln};
use crate::programm::{ausfuehren, humanizer, privat, wurzel, TempDatei};
use crate::python;

pub const HILFE: &str = "Training, Schritt 5: eigenes Modell gegen das Basismodell messen
Aufruf: werkzeuge abnahme [--neu emils-stil] [--basis gemma3:12b] [--anzahl 40] [--ziel training/privat]

Ollama muss laufen und beide Modelle haben. Gemessen wird an ungesehenen Absätzen aus paare_pruef.jsonl:
- Nähe zum menschlichen Original (Wortfolgen-Ähnlichkeit, höher = besser)
- KI-Floskeln im Ergebnis (weniger = besser) und Satzlängen-Streuung (Menschen ≈ 0,5 und mehr)
- Warnungen der App (weniger = besser): veränderte Zahlen, fehlende Quellen, kaum veränderte Sätze
Das Ergebnis steht in bericht_abnahme.json. Das neue Modell nur nehmen, wenn es bei Nähe und Warnungen nicht schlechter
ist als die Basis.";

const FLOSKELN: [&str; 12] = [
    "darüber hinaus",
    "zudem",
    "des weiteren",
    "insgesamt",
    "zentrale rolle",
    "von großer bedeutung",
    "ferner",
    "somit",
    "maßgeblich",
    "zusammenfassend",
    "nicht zuletzt",
    "letztendlich",
];

humanizer_core::re!(SATZENDE, r"(?<=[.!?])\s+");

/// Standardabweichung der Satzlängen geteilt durch ihren Mittelwert.
fn streuung(text: &str) -> f64 {
    let laengen: Vec<usize> = SATZENDE
        .split(py::strip(text))
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| py::wc(s))
        .collect();
    if laengen.len() < 2 {
        return 0.0;
    }
    // In ganzen Zahlen gerechnet, damit wie in Python nur Wurzel und Teilung runden.
    let n = laengen.len();
    let summe: usize = laengen.iter().sum();
    let quadrate: usize = laengen.iter().map(|l| l * l).sum();
    let varianz = (n * quadrate - summe * summe) as f64 / (n * n) as f64;
    varianz.sqrt() / (summe as f64 / n as f64)
}

fn umschreiben(modell: &str, text: &str) -> Result<(String, usize), Fehler> {
    let datei = TempDatei::neu(text)?;
    let lauf = ausfuehren(
        humanizer()
            .arg("umschreiben")
            .arg(&datei.0)
            .args(["--modell", modell, "--stil", "Akademisch"])
            .args(["--vorlage", "Aus"])
            .current_dir(wurzel()),
        Some(Duration::from_secs(1800)),
    )?;
    if !lauf.ok() {
        return Err(lauf.stderr.into());
    }
    let warnungen = lauf
        .stderr
        .lines()
        .filter(|z| z.starts_with("Achtung"))
        .count();
    Ok((py::strip(&lauf.stdout).to_string(), warnungen))
}

struct Wert {
    naehe: f64,
    floskeln: usize,
    streuung: f64,
    warnungen: usize,
}

/// `round(statistics.mean(...), 3)`.
fn mittel(werte: impl Iterator<Item = f64> + Clone) -> f64 {
    let n = werte.clone().count() as f64;
    format!("{:.3}", py::sum(werte) / n).parse().unwrap_or(0.0)
}

/// Mittel ganzer Zahlen: Geht es auf, bleibt es wie in Python eine ganze Zahl.
fn mittel_ganz(werte: impl Iterator<Item = usize> + Clone) -> Value {
    let (summe, n) = (werte.clone().sum::<usize>(), werte.clone().count());
    if n > 0 && summe % n == 0 {
        json!(summe / n)
    } else {
        json!(mittel(werte.map(|w| w as f64)))
    }
}

fn zusammenfassen(werte: &[Wert]) -> Value {
    json!({
        "naehe": mittel(werte.iter().map(|w| w.naehe)),
        "floskeln": mittel_ganz(werte.iter().map(|w| w.floskeln)),
        "streuung": mittel(werte.iter().map(|w| w.streuung)),
        "warnungen": mittel_ganz(werte.iter().map(|w| w.warnungen)),
    })
}

fn empfehlen<'a>(bericht: &Map<String, Value>, basis: &'a str, neu: &'a str) -> &'a str {
    let wert = |modell: &str, k: &str| bericht[modell][k].as_f64().unwrap_or(0.0);
    let besser = wert(neu, "naehe") >= wert(basis, "naehe")
        && wert(neu, "warnungen") <= wert(basis, "warnungen");
    if besser {
        neu
    } else {
        basis
    }
}

pub fn befehl(args: &[String]) -> Result<(), Fehler> {
    let a = Angaben::lesen(args, &["neu", "basis", "anzahl", "ziel"], &[])?;
    a.nichts_frei()?;
    let (neu, basis) = (a.text("neu", "emils-stil"), a.text("basis", "gemma3:12b"));
    let ziel = a.text("ziel", &privat());
    let mut paare = python::json_zeilen(&Path::new(&ziel).join("paare_pruef.jsonl"))?;
    paare.truncate(a.zahl("anzahl", 40)?);
    if paare.is_empty() {
        return Err("Keine Prüfpaare in paare_pruef.jsonl.".into());
    }
    let mut modelle = vec![(basis.clone(), Vec::new())];
    if neu != basis {
        modelle.push((neu.clone(), Vec::new()));
    }
    for (i, p) in paare.iter().enumerate() {
        let feld = |k: &str| {
            p[k].as_str()
                .ok_or_else(|| Fehler::Lauf(format!("Prüfpaar {} ohne \"{k}\"", i + 1)))
        };
        let (ki, original) = (feld("ki")?, feld("original")?);
        for (modell, werte) in &mut modelle {
            let (text, warnungen) = umschreiben(modell, ki)?;
            werte.push(Wert {
                naehe: naehe(&text, original),
                floskeln: zaehle_floskeln(&text, &FLOSKELN),
                streuung: streuung(&text),
                warnungen,
            });
        }
        println!("{}/{}", i + 1, paare.len());
    }

    let mut bericht: Map<String, Value> = modelle
        .iter()
        .map(|(m, werte)| (m.clone(), zusammenfassen(werte)))
        .collect();
    let empfehlung = empfehlen(&bericht, &basis, &neu).to_string();
    bericht.insert("empfehlung".into(), json!(empfehlung));
    let text = python::json_eingerueckt(&Value::Object(bericht), 2);
    let pfad = Path::new(&ziel).join("bericht_abnahme.json");
    std::fs::write(&pfad, &text).map_err(datei_fehler(&pfad))?;
    println!("{text}\n\nEmpfehlung: {empfehlung}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streuung_wie_statistics() {
        assert_eq!(streuung("Nur ein Satz."), 0.0);
        assert_eq!(streuung(""), 0.0);
        // statistics.pstdev([2, 6]) / statistics.mean([2, 6])
        assert_eq!(streuung("Eins zwei. Eins zwei drei vier fünf sechs!"), 0.5);
    }

    #[test]
    fn bericht_und_empfehlung() {
        let w = |naehe, floskeln, warnungen| Wert {
            naehe,
            floskeln,
            streuung: 0.5,
            warnungen,
        };
        let basis = zusammenfassen(&[w(0.5, 1, 1), w(0.25, 2, 1)]);
        assert_eq!(
            python::json(&basis),
            r#"{"naehe": 0.375, "floskeln": 1.5, "streuung": 0.5, "warnungen": 1}"#
        );
        let mut bericht = Map::new();
        bericht.insert("basis".into(), basis);
        bericht.insert("neu".into(), zusammenfassen(&[w(0.4, 9, 1)]));
        assert_eq!(empfehlen(&bericht, "basis", "neu"), "neu");
        bericht.insert("neu".into(), zusammenfassen(&[w(0.9, 0, 2)]));
        assert_eq!(empfehlen(&bericht, "basis", "neu"), "basis");
    }
}
