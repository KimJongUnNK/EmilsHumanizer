//! Fasst die Ergebnisse der Testreihe zusammen (letzter Schritt in `.github/workflows/testreihe.yml`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::angaben::{datei_fehler, Angaben, Fehler};
use crate::python;

pub const HILFE: &str = "Ergebnisse der Testreihe zu einer Tabelle zusammenfassen
Aufruf: werkzeuge auswertung [ORDNER] [--gegen python]   (Standard: ergebnisse)

Liest ORDNER/ergebnis_VARIANTE_TEXT.json und vergleicht die Variante \"rust\" mit der aus --gegen.
Gibt eine Markdown-Tabelle aus und schreibt in den aktuellen Ordner:
  testreihe.json   alle Läufe beider Varianten
  quote.txt        \"rust bestanden, rust Läufe, andere bestanden, andere Läufe\"";

fn bestanden(r: &Value) -> bool {
    r["bestanden"] == true
}

fn quote(laeufe: &Map<String, Value>) -> (usize, usize) {
    (
        laeufe.values().filter(|r| bestanden(r)).count(),
        laeufe.len(),
    )
}

fn zeigen(r: Option<&Value>) -> String {
    match r {
        None => "–".into(),
        Some(r) if bestanden(r) => "bestanden".into(),
        Some(r) => r["durchgefallen"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>())
            .unwrap_or_default()
            .join(", "),
    }
}

/// "python" → "Python"
fn titel(variante: &str) -> String {
    let mut c = variante.chars();
    c.next()
        .map(|e| e.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Tabelle, Inhalt von `testreihe.json` und von `quote.txt`.
pub fn auswerten(ordner: &Path, gegen: &str) -> Result<(String, String, String), Fehler> {
    let mut dateien: Vec<PathBuf> = std::fs::read_dir(ordner)
        .map_err(datei_fehler(ordner))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    dateien.sort();
    let (mut rust, mut andere) = (Map::new(), Map::new());
    for pfad in dateien {
        let name = pfad
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let ziel = match name.split('_').nth(1) {
            Some("rust") => &mut rust,
            Some(v) if v == gegen => &mut andere,
            _ => return Err(format!("{name}: weder \"rust\" noch \"{gegen}\"").into()),
        };
        let text = python::lesen(&pfad).map_err(datei_fehler(&pfad))?;
        let laeufe: Map<String, Value> =
            serde_json::from_str(&text).map_err(|e| format!("{name}: {e}"))?;
        ziel.extend(laeufe);
    }
    let (r, a) = (quote(&rust), quote(&andere));
    let mut tabelle = String::new();
    for (v, (ok, n)) in [("rust", r), (gegen, a)] {
        tabelle += &format!("## {v}: {ok} von {n} Läufen bestanden (gemma3:12b)\n\n");
    }
    tabelle += &format!("| Lauf | Rust | {} |\n|---|---|---|\n", titel(gegen));
    let namen: BTreeSet<&String> = rust.keys().chain(andere.keys()).collect();
    for k in namen {
        tabelle += &format!(
            "| {k} | {} | {} |\n",
            zeigen(rust.get(k)),
            zeigen(andere.get(k))
        );
    }
    let mut alle = Map::new();
    alle.insert("rust".into(), Value::Object(rust));
    alle.insert(gegen.into(), Value::Object(andere));
    Ok((
        tabelle,
        python::json_eingerueckt(&Value::Object(alle), 1),
        format!("{} {} {} {}\n", r.0, r.1, a.0, a.1),
    ))
}

pub fn befehl(args: &[String]) -> Result<(), Fehler> {
    let a = Angaben::lesen(args, &["gegen"], &[])?;
    let ordner = match a.frei.as_slice() {
        [] => "ergebnisse",
        [o] => o,
        _ => return Err(Fehler::Angabe("Nur ein Ordner, bitte".into())),
    };
    let (tabelle, alle, quote) = auswerten(Path::new(ordner), &a.text("gegen", "python"))?;
    for (name, inhalt) in [("testreihe.json", alle), ("quote.txt", quote)] {
        std::fs::write(name, inhalt).map_err(datei_fehler(Path::new(name)))?;
    }
    print!("{tabelle}");
    Ok(())
}
