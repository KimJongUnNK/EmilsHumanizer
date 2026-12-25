//! Schritt 1 des Trainings: aus PDFs, Word-Dateien und Texten einen bereinigten Absatz-Korpus bauen.
//!
//! Die Bereinigung ist dieselbe wie bei "Meine Texte" in der App ([`humanizer_core::korpus`]): Kopf- und Fußzeilen,
//! Seitenzahlen, Silbentrennung, Fußnoten, Verzeichnisse, Abbildungen, Literaturverzeichnis und Interview-Abschriften
//! fallen weg, nur deutsche Fließtext-Absätze bleiben.
//!
//! Der Prüfteil wird nach Dokumenten getrennt, nicht nach Absätzen: Sonst sähe das Modell beim Prüfen Absätze aus
//! Arbeiten, die es beim Lernen schon kannte, und die Prüfung wäre geschönt.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use humanizer_core::mt::PyRandom;
use humanizer_core::{korpus, py, text};
use serde_json::json;

use crate::angaben::{datei_fehler, Angaben, Fehler};
use crate::programm::privat;
use crate::python;

pub const HILFE: &str = "Training, Schritt 1: Absätze aus PDF, Word und Text sammeln
Aufruf: werkzeuge korpus-bauen QUELLE [QUELLE ...] [--ziel training/privat] [--pruefteil 0.08] [--roh] [--seed 7]

QUELLE sind Dateien oder Ordner (.pdf, .docx, .txt).
  --ziel        Ordner für korpus_train.jsonl (zum Lernen) und korpus_pruef.jsonl (ganze Dokumente, nur zum Prüfen)
  --pruefteil   Anteil der Absätze, der zurückgehalten wird, immer in ganzen Dokumenten
  --roh         .txt-Dateien sind rohe PDF-Auszüge (Seiten durch Seitenvorschub getrennt)
  --seed        Startwert für die Auswahl der Prüfdokumente";

/// Dateiname und Absätze, alphabetisch nach Dateiname, ohne Dubletten.
type Dokumente = BTreeMap<String, Vec<String>>;

/// Für den Dublettenfilter: nur Buchstaben, klein.
fn schluessel(absatz: &str) -> String {
    py::lower(absatz)
        .chars()
        .filter(|c| matches!(c, 'a'..='z' | 'ä' | 'ö' | 'ü' | 'ß'))
        .collect()
}

fn dateien(quellen: &[String]) -> Vec<PathBuf> {
    let mut alle = Vec::new();
    for q in quellen {
        let p = PathBuf::from(q);
        if p.is_dir() {
            let mut innen: Vec<PathBuf> = std::fs::read_dir(&p)
                .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect())
                .unwrap_or_default();
            innen.sort();
            alle.extend(innen);
        } else {
            alle.push(p);
        }
    }
    alle
}

fn sammeln(quellen: &[String], roh: bool) -> Dokumente {
    let mut gesehen = HashSet::new();
    let mut dokumente = Dokumente::new();
    for f in dateien(quellen) {
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let Some(inhalt) = korpus::read_corpus_file_as(&f, roh) else {
            eprintln!("{name}: nichts Brauchbares");
            continue;
        };
        let absaetze = text::raw_paragraphs(&inhalt);
        eprintln!("{name}: {} Absätze", absaetze.len());
        for a in absaetze {
            if gesehen.insert(schluessel(&a)) {
                dokumente.entry(name.clone()).or_default().push(a);
            }
        }
    }
    dokumente
}

/// Ganze Dokumente in zufälliger Reihenfolge, bis der Anteil erreicht ist.
fn pruefdokumente(dokumente: &Dokumente, anteil: f64, seed: u64) -> BTreeSet<&str> {
    let gesamt: usize = dokumente.values().map(Vec::len).sum();
    let mut namen: Vec<&str> = dokumente.keys().map(String::as_str).collect();
    PyRandom::new(seed).shuffle(&mut namen);
    let (mut pruef, mut n) = (BTreeSet::new(), 0);
    for name in namen {
        if n as f64 >= gesamt as f64 * anteil {
            break;
        }
        pruef.insert(name);
        n += dokumente[name].len();
    }
    pruef
}

/// Baut beide Dateien und liefert die Zusammenfassung.
pub fn bauen(
    quellen: &[String],
    roh: bool,
    ziel: &str,
    pruefteil: f64,
    seed: u64,
) -> Result<String, Fehler> {
    let dokumente = sammeln(quellen, roh);
    let pruef = pruefdokumente(&dokumente, pruefteil, seed);
    std::fs::create_dir_all(ziel).map_err(datei_fehler(Path::new(ziel)))?;
    let mut zaehler = [0, 0];
    for (i, teil) in ["train", "pruef"].iter().enumerate() {
        let pfad = Path::new(ziel).join(format!("korpus_{teil}.jsonl"));
        let datei = std::fs::File::create(&pfad).map_err(datei_fehler(&pfad))?;
        let mut aus = std::io::BufWriter::new(datei);
        for (name, absaetze) in &dokumente {
            if pruef.contains(name.as_str()) != (i == 1) {
                continue;
            }
            for a in absaetze {
                let zeile = python::json(&json!({"datei": name, "absatz": a}));
                writeln!(aus, "{zeile}").map_err(datei_fehler(&pfad))?;
                zaehler[i] += 1;
            }
        }
        aus.flush().map_err(datei_fehler(&pfad))?;
    }
    let worte: usize = dokumente.values().flatten().map(|a| py::wc(a)).sum();
    Ok(format!(
        "{} Dokumente, {} Absätze ({worte} Wörter) nach Dublettenfilter.\n\
         Training: {} Absätze, Prüfteil: {} Absätze aus {} Dokumenten.\n\
         Gespeichert in {ziel}",
        dokumente.len(),
        zaehler[0] + zaehler[1],
        zaehler[0],
        zaehler[1],
        pruef.len()
    ))
}

pub fn befehl(args: &[String]) -> Result<(), Fehler> {
    let a = Angaben::lesen(args, &["ziel", "pruefteil", "seed"], &["roh"])?;
    if a.frei.is_empty() {
        return Err(Fehler::Angabe(
            "Welche Dateien oder Ordner sollen hinein?".into(),
        ));
    }
    let seed: i64 = a.zahl("seed", 7)?;
    let bericht = bauen(
        &a.frei,
        a.ist("roh"),
        &a.text("ziel", &privat()),
        a.zahl("pruefteil", 0.08)?,
        seed.unsigned_abs(),
    )?;
    println!("{bericht}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dubletten_und_pruefteil() {
        assert_eq!(schluessel("Größe, 12 m²: É ok"), "größemok");
        let dokumente: Dokumente = [("a", 3), ("b", 1), ("c", 4), ("d", 2)]
            .iter()
            .map(|(n, k)| (n.to_string(), vec!["x".to_string(); *k]))
            .collect();
        // l = list("abcd"); random.Random(7).shuffle(l) ergibt d, b, a, c
        assert_eq!(
            pruefdokumente(&dokumente, 0.25, 7),
            BTreeSet::from(["b", "d"])
        );
        assert_eq!(pruefdokumente(&dokumente, 0.0, 7), BTreeSet::new());
        assert_eq!(pruefdokumente(&dokumente, 1.0, 7).len(), 4);
    }
}
