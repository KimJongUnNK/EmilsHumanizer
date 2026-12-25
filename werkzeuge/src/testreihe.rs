//! Testreihe: schreibt feste Testtexte mit einem echten Modell um und prüft jede Ausgabe gegen feste Kriterien.
//!
//! Mit `--exe` schreibt die App um, so wie Nutzer sie bekommen. Ohne `--exe` läuft hier das frühere Umschreiben ganzer
//! Absätze aus dem Kern, das nachweislich dieselben Anfragen stellt wie das Python-Original
//! (`core/tests/wiedergabe.rs`). So bleibt der Vergleich mit dem Original auch ohne Python möglich.
//! Die Quellenangaben in den Testtexten sind erfunden.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use humanizer_core::consts::{CITATION, PREFERRED_MODEL, QUOTE};
use humanizer_core::mt::PyRandom;
use humanizer_core::ollama::{default_url, Ollama, OllamaModel};
use humanizer_core::pipeline::{self, ModelError, Run};
use humanizer_core::text::{self as h, PoolEntry};
use humanizer_core::{py, store};
use serde_json::{json, Map, Value};

use crate::angaben::{datei_fehler, Angaben, Fehler};
use crate::programm::{ausfuehren, wurzel, TempDatei};
use crate::python;

pub const HILFE: &str = "Testtexte mit einem echten Modell umschreiben und prüfen
Aufruf: werkzeuge testreihe [--exe target/release/Humanizer] [--url http://localhost:11434] [--model gemma3:12b]
                            [--runs 1] [--only TEXT] [--out datei.json]

  --exe    Pfad zur App; ohne: das frühere Umschreiben ganzer Absätze (wie das Python-Original), hier im Programm
  --runs   Läufe je Text, der Zufall ist mit der Nummer des Laufs festgelegt
  --only   nur Texte, deren Name das enthält
  --out    alle Messwerte und Texte als JSON";

humanizer_core::re!(DOPPELKLAMMER, r"\(vgl\.\s*\(");
humanizer_core::re!(PAAR, r"\b([A-ZÄÖÜ][\wäöüß-]+) und ([A-ZÄÖÜ][\wäöüß-]+)\b");

/// Name, Messwert, bestanden.
type Kriterium = (&'static str, Value, bool);

fn leer(name: &'static str, liste: Vec<String>) -> Kriterium {
    hoechstens(name, liste, 0)
}

fn hoechstens(name: &'static str, liste: Vec<String>, n: usize) -> Kriterium {
    let ok = liste.len() <= n;
    (name, json!(liste), ok)
}

/// Jedes Kriterium mit Messwert.
pub fn pruefen(source: &str, out: &str, style: &str) -> Vec<Kriterium> {
    let strict = style == "Akademisch";
    // Zusammengehörige Absätze; Überschriften, Einzeiler, Deckblatt, Verzeichnisse und Platzhalter bleiben außen vor.
    let paare = h::geaenderte_paare(source, out);
    let je_paar = |f: &dyn Fn(&str, &str) -> Vec<String>| -> Vec<String> {
        paare.iter().flat_map(|(a, b)| f(a, b)).collect()
    };
    let kurz = |v: Vec<String>, n: usize| -> Vec<String> {
        v.iter().map(|s| py::head(s, n).to_string()).collect()
    };
    let einschraenkungen = je_paar(&|a, _| h::extract_qualifiers(a));
    // nur der umgeschriebene Text, ohne Verzeichnisse und Überschriften
    let mut text = paare
        .iter()
        .map(|(_, b)| b.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty() {
        text = out.to_string();
    }
    let anzahl = h::sentences(&text).len().max(1);
    let laenge = py::wc(out) as f64 / py::wc(source).max(1) as f64;

    let mut wiederholt = h::repeated_sentences(&text);
    wiederholt.extend(je_paar(&|_, b| {
        h::raw_sentences(b)
            .into_iter()
            .filter(|s| h::doubled_clauses(s).is_some())
            .collect()
    }));
    let bloecke = h::split_blocks(source).0;
    let verzeichnisse = h::protected_blocks(&bloecke)
        .into_iter()
        .map(|i| &bloecke[i])
        .filter(|b| !out.contains(b.as_str()))
        .map(|b| py::head(b, 50).to_string())
        .collect();
    let namen = h::author_names(source);
    let getrennt = PAAR
        .find_iter(&CITATION.sub(source, " "))
        .iter()
        .filter(|m| namen.contains(m.g(1)) && namen.contains(m.g(2)))
        .map(|m| format!("{} und {}", m.g(1), m.g(2)))
        .filter(|p| !out.contains(p))
        .collect();
    let absaetze: BTreeSet<String> = h::paragraphs(out).into_iter().collect();
    let ueberschriften = h::paragraphs(source)
        .into_iter()
        .filter(|p| h::is_heading(p) && !absaetze.contains(p))
        .collect();
    let verknuepfungen: usize = paare
        .iter()
        .flat_map(|(a, b)| h::new_connectors(a, b))
        .map(|(_, n, _)| n)
        .sum();
    let mut fuellsaetze = h::filler_sentences(&text);
    fuellsaetze.extend(h::echo_pairs(&text).into_iter().map(|(_, b)| b));
    let floskeln = h::tell_count(&text) + h::habits(&text).len();
    let streuung = h::burstiness(&text);
    let unveraendert = je_paar(&|a, b| h::unchanged_sentences(a, b, 0.8)).len();
    let verrutscht = h::misplaced_citations(source, out)
        .into_iter()
        .map(|(c, _)| c)
        .collect();
    let fehlt = |re: &humanizer_core::rx::Re| -> Vec<String> {
        re.findall(source)
            .into_iter()
            .filter(|x| !out.contains(x.as_str()))
            .collect()
    };
    let fragmente = if strict {
        je_paar(&|_, b| h::fragments(b))
    } else {
        Vec::new()
    };
    vec![
        leer("Zahlen fehlen", h::missing_facts(source, out)),
        leer("Zahlen erfunden", h::added_facts(source, out)),
        leer("Quellen fehlen", h::missing_citations(source, out)),
        leer("Quellen verrutscht", verrutscht),
        hoechstens(
            "Einschränkungen fehlen",
            h::missing_qualifiers(&einschraenkungen, out),
            1,
        ),
        (
            "neue Verknüpfungen",
            json!(verknuepfungen),
            verknuepfungen <= 1,
        ),
        hoechstens(
            "Sätze ohne Grundlage",
            kurz(
                je_paar(&|a, b| h::unsupported_sentences(a, b, 1.0 / 3.0)),
                60,
            ),
            1,
        ),
        leer("Fragmente", fragmente),
        hoechstens(
            "Abschwächungen fehlen",
            je_paar(&|a, b| h::missing_hedges(&h::extract_hedges(a), b)),
            1,
        ),
        leer(
            "Verneinungen fehlen",
            kurz(je_paar(&|a, b| h::missing_negations(a, b)), 60),
        ),
        leer("Quellen erfunden", h::invented_citations(source, out)),
        hoechstens(
            "Teilsätze ohne Grundlage",
            kurz(je_paar(&|a, b| h::unsupported_clauses(a, b)), 60),
            1,
        ),
        leer(
            "Verneinungen erfunden",
            kurz(je_paar(&|a, b| h::added_negations(a, b)), 60),
        ),
        leer("Wiederholungen", wiederholt),
        leer("Zitate verändert", fehlt(&QUOTE)),
        leer("Quellenangaben verändert", fehlt(&CITATION)),
        leer(
            "Zuschreibungen fehlen",
            kurz(je_paar(&|a, b| h::missing_attributions(a, b, None)), 60),
        ),
        hoechstens(
            "Konjunktiv verloren",
            kurz(je_paar(&|a, b| h::missing_subjunctive(a, b)), 60),
            1,
        ),
        leer("Verzeichnisse und Platzhalter verändert", verzeichnisse),
        leer("Verschachtelte Quellenklammern", DOPPELKLAMMER.findall(out)),
        leer("Autorenpaar getrennt", getrennt),
        leer("Überschriften verändert", ueberschriften),
        leer(
            "Aussagen fehlen",
            kurz(je_paar(&|a, b| h::dropped_statements(a, b)), 60),
        ),
        // In 98 % der Menschentexte höchstens einer.
        hoechstens("Füllsätze und Satzmuster-Echos", fuellsaetze, 1),
        // An 900 mitgelieferten Menschentexten geeicht: 80 % von ihnen haben höchstens 2, und 80 % der sachlichen
        // eine Streuung ab 0,45.
        ("Floskeln", json!(floskeln), floskeln <= 2),
        ("Streuung", json!(streuung), streuung >= 0.45),
        (
            "kaum verändert",
            json!(unveraendert),
            unveraendert as f64 <= 0.2 * anzahl as f64,
        ),
        // Kürzer ist in Ordnung, solange nichts verloren geht; das prüfen die Kriterien oben.
        (
            "Länge",
            json!(py::round2(laenge)),
            (0.7..=1.2).contains(&laenge),
        ),
    ]
}

/// Schreibt mit der App um, wie ein Nutzer sie startet.
fn mit_app(
    exe: &str,
    url: &str,
    model: &str,
    source: &str,
    style: &str,
    seed: u64,
) -> Result<String, Fehler> {
    let datei = TempDatei::neu(source)?;
    let lauf = ausfuehren(
        Command::new(exe)
            .arg("umschreiben")
            .arg(&datei.0)
            .args(["--stil", style, "--modell", model, "--vorlage"])
            .args(["Mitgeliefert", "--seed", &seed.to_string()])
            .env("OLLAMA_URL", url),
        None,
    )?;
    if !lauf.ok() {
        return Err(lauf.stderr.into());
    }
    Ok(py::strip(&lauf.stdout).to_string())
}

/// Schreibt ganze Absätze um wie das Python-Original; liefert auch die Zahl der Durchgänge.
fn absatzweise(
    url: &str,
    model: &str,
    pool: &[PoolEntry],
    source: &str,
    style: &str,
    seed: u64,
) -> Result<(String, usize), Fehler> {
    let mut modell = OllamaModel {
        ollama: Ollama::new(url),
        model: model.to_string(),
        satzweise: false,
    };
    let mut run = Run {
        model: &mut modell,
        rng: PyRandom::new(seed),
        cancel: Arc::new(AtomicBool::new(false)),
        index: None,
        satzweise: false,
        pruefer: None,
    };
    pipeline::humanize_checked(&mut run, source, style, pool, 1, &mut |_, _| {})
        .map(|r| (r.text, r.passes))
        .map_err(|e| match e {
            ModelError::Failed(m) => m.into(),
            ModelError::Cancelled => "Abgebrochen.".into(),
        })
}

/// Stil und Text eines Testtexts; die erste Zeile lautet "Stil: Akademisch".
fn testtext(pfad: &Path) -> Result<(String, String), Fehler> {
    let text = python::lesen(pfad).map_err(datei_fehler(pfad))?;
    text.split_once('\n')
        .and_then(|(kopf, rest)| {
            let stil = py::strip(kopf.split_once(':')?.1);
            Some((stil.to_string(), py::strip(rest).to_string()))
        })
        .ok_or_else(|| {
            format!(
                "{}: Die erste Zeile muss \"Stil: …\" lauten",
                pfad.display()
            )
            .into()
        })
}

fn testtexte(ordner: &Path) -> Result<Vec<PathBuf>, Fehler> {
    let mut alle: Vec<PathBuf> = std::fs::read_dir(ordner)
        .map_err(datei_fehler(ordner))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "txt"))
        .collect();
    alle.sort();
    Ok(alle)
}

pub fn befehl(args: &[String]) -> Result<(), Fehler> {
    let a = Angaben::lesen(args, &["url", "model", "runs", "out", "only", "exe"], &[])?;
    a.nichts_frei()?;
    let (url, model) = (
        a.text("url", &default_url()),
        a.text("model", PREFERRED_MODEL),
    );
    let (exe, only, ziel) = (a.text("exe", ""), a.text("only", ""), a.text("out", ""));
    let runs: u64 = a.zahl("runs", 1)?;
    let wurzel = wurzel();
    let mitgeliefert = |gruppe: &str| {
        let texte = store::load_texts(&wurzel.join("beispieltexte").join(gruppe));
        Arc::new(h::paragraph_pool(&texte))
    };
    let mut ergebnisse = Map::new();
    let (mut bestanden, mut laeufe) = (0, 0);
    for pfad in testtexte(&wurzel.join("werkzeuge").join("testtexte"))? {
        let name = pfad
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if !name.contains(&only) {
            continue;
        }
        let (style, source) = testtext(&pfad)?;
        let pool = if exe.is_empty() {
            pipeline::plan_pool("Mitgeliefert", &style, &[], &mitgeliefert).0
        } else {
            Vec::new()
        };
        for run in 0..runs {
            let beginn = Instant::now();
            let (out, durchgaenge) = if exe.is_empty() {
                absatzweise(&url, &model, &pool, &source, &style, run)?
            } else {
                (mit_app(&exe, &url, &model, &source, &style, run)?, 0)
            };
            let kriterien = pruefen(&source, &out, &style);
            let durchgefallen: Vec<&Kriterium> =
                kriterien.iter().filter(|(_, _, ok)| !ok).collect();
            let urteil = if durchgefallen.is_empty() {
                "BESTANDEN".to_string()
            } else {
                let gruende: Vec<String> = durchgefallen
                    .iter()
                    .map(|(k, wert, _)| format!("{k} = {}", python::repr_wert(wert)))
                    .collect();
                format!("durchgefallen: {}", gruende.join(", "))
            };
            println!("{name}#{run}: {urteil}");
            laeufe += 1;
            bestanden += usize::from(durchgefallen.is_empty());
            let namen: Vec<&str> = durchgefallen.iter().map(|(k, _, _)| *k).collect();
            let werte: Map<String, Value> = kriterien
                .iter()
                .map(|(k, wert, ok)| (k.to_string(), json!({"wert": wert, "ok": ok})))
                .collect();
            ergebnisse.insert(
                format!("{name}#{run}"),
                json!({
                    "bestanden": durchgefallen.is_empty(), "durchgefallen": namen, "kriterien": werte,
                    "sekunden": py::round(beginn.elapsed().as_secs_f64()), "durchgaenge": durchgaenge, "text": out,
                }),
            );
            // Nach jedem Lauf sichern: Ein Abbruch nach Stunden soll nicht alles kosten.
            if !ziel.is_empty() {
                let text = python::json_eingerueckt(&Value::Object(ergebnisse.clone()), 1);
                std::fs::write(&ziel, text).map_err(datei_fehler(Path::new(&ziel)))?;
            }
        }
    }
    println!("\n{bestanden} von {laeufe} Läufen bestanden");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUELLE: &str =
        "Am Abend kamen 150 Leute in die Halle (vgl. Berger 2021, S. 45). Sie blieben nicht lange.";

    fn durchgefallen(out: &str) -> Vec<&'static str> {
        pruefen(QUELLE, out, "Akademisch")
            .into_iter()
            .filter(|(_, _, ok)| !ok)
            .map(|(k, _, _)| k)
            .collect()
    }

    #[test]
    fn kriterien_schlagen_an() {
        let k = pruefen(QUELLE, QUELLE, "Akademisch");
        assert_eq!(k.len(), 28);
        assert_eq!(durchgefallen(QUELLE), ["kaum verändert"]);
        let schlecht = durchgefallen("Am Abend kamen 90 Leute in die Halle. Sie blieben lange.");
        for k in [
            "Zahlen fehlen",
            "Zahlen erfunden",
            "Quellen fehlen",
            "Verneinungen fehlen",
        ] {
            assert!(schlecht.contains(&k), "{k} fehlt in {schlecht:?}");
        }
    }

    #[test]
    fn testtexte_lesbar() {
        let alle = testtexte(&wurzel().join("werkzeuge/testtexte")).unwrap();
        assert_eq!(alle.len(), 7);
        for p in alle {
            let (stil, text) = testtext(&p).unwrap();
            assert!(humanizer_core::consts::STYLES
                .iter()
                .any(|(n, _)| *n == stil));
            assert!(py::wc(&text) > 50);
        }
    }
}
