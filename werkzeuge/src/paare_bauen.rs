//! Schritt 2 des Trainings: zu jedem echten Absatz eine absichtlich KI-typische Fassung erzeugen, mit dem lokalen
//! Ollama.
//!
//! Das Training lernt daraus die Rückrichtung: KI-Fassung rein, menschlicher Absatz raus. Quellenangaben, Zitate,
//! Zahlen und Namen müssen in der KI-Fassung exakt erhalten bleiben, sonst wird das Paar später verworfen (die App
//! prüft das beim Umwandeln in Trainingsbeispiele).
//!
//! Der Lauf ist fortsetzbar: Bereits erzeugte Paare werden übersprungen. Den Weg ohne Ollama, mit dem Modell direkt auf
//! der Grafikkarte (`--hf`, für Kaggle und Colab), gibt es nur in `training/paare_bauen.py`: Er braucht PyTorch.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use humanizer_core::difflib::SequenceMatcher;
use humanizer_core::mt::PyRandom;
use humanizer_core::{net, py};
use serde_json::{json, Value};

use crate::angaben::{datei_fehler, Angaben, Fehler};
use crate::programm::privat;
use crate::python;

pub const HILFE: &str = "Training, Schritt 2: KI-typische Fassungen mit dem lokalen Ollama erzeugen
Aufruf: werkzeuge paare-bauen [--modell gemma3:4b] [--anzahl 3000] [--pruefanzahl 150] [--ziel training/privat]
                              [--seed 11] [--teil 0/1] [--zusammenfuehren]

Liest korpus_train.jsonl und korpus_pruef.jsonl aus --ziel und schreibt paare_train.jsonl und paare_pruef.jsonl:
je Zeile {\"ki\": KI-Fassung, \"original\": echter Absatz, \"stil\": \"Akademisch\", \"beispiel\": anderer Absatz oder fehlt}.
Fortsetzbar, Abbrechen mit Strg+C ist jederzeit möglich. Die Anfragen gehen nur an Ollama auf diesem Rechner.
  --anzahl            höchstens so viele Trainingspaare
  --pruefanzahl       höchstens so viele Prüfpaare
  --teil i/k          dieser Prozess nimmt jeden k-ten Absatz ab i und schreibt eine eigene Datei
  --zusammenfuehren   Dateien paralleler Prozesse zusammenführen, dann Ende
Ohne Ollama direkt auf der Grafikkarte (--hf): training/paare_bauen.py";

const AUFTRAG: &str = "Formuliere den folgenden Absatz so um, wie ihn ein typischer KI-Assistent schreiben würde: \
glatte, ähnlich lange Sätze, Überleitungen wie \"Darüber hinaus\", \"Zudem\", \"Des Weiteren\", \"Insgesamt\", Wendungen \
wie \"spielt eine zentrale Rolle\", \"ist von großer Bedeutung\", \"stellt einen wesentlichen Aspekt dar\". Inhalt, Zahlen, \
Namen, Fachbegriffe, Quellenangaben in Klammern und wörtliche Zitate in Anführungszeichen bleiben exakt gleich. Gib nur \
den umformulierten Absatz aus, ohne Einleitung.\n\nAbsatz:\n";

const FLOSKELN: [&str; 12] = [
    "darüber hinaus",
    "zudem",
    "des weiteren",
    "insgesamt",
    "zentrale rolle",
    "von großer bedeutung",
    "wesentlich",
    "ferner",
    "somit",
    "maßgeblich",
    "entscheidend",
    "zusammenfassend",
];

fn nur_lokal(url: &str) -> Result<(), Fehler> {
    let host = url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default();
    if matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]") {
        return Ok(());
    }
    Err(format!(
        "OLLAMA_URL zeigt auf {host}. Die Paare werden nur mit einem Ollama auf diesem Rechner gebaut."
    )
    .into())
}

fn chat(ollama: &str, modell: &str, text: &str) -> Result<String, String> {
    let anfrage = json!({
        "model": modell, "stream": false, "options": {"temperature": 0.7, "num_ctx": 4096},
        "messages": [{"role": "user", "content": format!("{AUFTRAG}{text}")}],
    });
    let antwort = net::request(
        "POST",
        &format!("{ollama}/api/chat"),
        &[("Content-Type", "application/json")],
        Some(&anfrage),
        Duration::from_secs(600),
        "Paare bauen",
    )
    .and_then(|r| r.into_string())
    .map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&antwort).map_err(|e| e.to_string())?;
    v["message"]["content"]
        .as_str()
        .map(|c| py::strip(c).to_string())
        .ok_or_else(|| "Antwort ohne Text".into())
}

/// Wortfolgen-Ähnlichkeit zweier Texte, 0 bis 1.
pub fn naehe(a: &str, b: &str) -> f64 {
    SequenceMatcher::new(&py::split(a), &py::split(b), false).ratio()
}

/// Wie oft die Wendungen im Text vorkommen.
pub fn zaehle_floskeln(text: &str, floskeln: &[&str]) -> usize {
    let klein = py::lower(text);
    floskeln.iter().map(|f| klein.matches(f).count()).sum()
}

/// Deutlich umformuliert, aber nicht neu erfunden, und wirklich KI-typischer als das Original.
fn brauchbar(ki: &str, original: &str) -> bool {
    if ki.is_empty() || py::strip(ki).contains("\n\n") {
        return false;
    }
    let laenge = py::wc(ki) as f64 / py::wc(original).max(1) as f64;
    (0.25..=0.92).contains(&naehe(ki, original))
        && zaehle_floskeln(ki, &FLOSKELN) > zaehle_floskeln(original, &FLOSKELN)
        && (0.7..=1.5).contains(&laenge)
}

/// Hauptdatei plus die Dateien paralleler Prozesse (paare_train.0.jsonl, paare_train.1.jsonl, ...).
fn teildateien(ordner: &Path, teil: &str) -> Vec<PathBuf> {
    let vorn = format!("paare_{teil}.");
    let mut teile: Vec<String> = std::fs::read_dir(ordner)
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| {
                    n.strip_prefix(&vorn)
                        .and_then(|r| r.strip_suffix(".jsonl"))
                        .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
                })
                .collect()
        })
        .unwrap_or_default();
    teile.sort();
    std::iter::once(format!("paare_{teil}.jsonl"))
        .chain(teile)
        .map(|n| ordner.join(n))
        .collect()
}

fn zeilen(pfad: &Path) -> Result<Vec<String>, Fehler> {
    if !pfad.exists() {
        return Ok(Vec::new());
    }
    let text = python::lesen(pfad).map_err(datei_fehler(pfad))?;
    Ok(text
        .split('\n')
        .filter(|z| !z.trim().is_empty())
        .map(str::to_string)
        .collect())
}

fn zaehlen(dateien: &[PathBuf]) -> Result<usize, Fehler> {
    dateien.iter().try_fold(0, |n, d| Ok(n + zeilen(d)?.len()))
}

fn anhaengen(pfad: &Path) -> Result<std::fs::File, Fehler> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(pfad)
        .map_err(datei_fehler(pfad))
}

/// Hängt die Dateien paralleler Prozesse an die Hauptdatei an und löscht sie.
fn zusammenfuehren(ordner: &Path) -> Result<(), Fehler> {
    for teil in ["pruef", "train"] {
        let dateien = teildateien(ordner, teil);
        let haupt = &dateien[0];
        let mut aus = anhaengen(haupt)?;
        for d in &dateien[1..] {
            let mut text = zeilen(d)?.join("\n");
            if !text.is_empty() {
                text.push('\n');
            }
            // Erst wenn alles sicher in der Hauptdatei steht, verschwindet das Teil.
            aus.write_all(text.as_bytes())
                .and_then(|_| aus.sync_all())
                .map_err(datei_fehler(haupt))?;
            std::fs::remove_file(d).map_err(datei_fehler(d))?;
        }
        println!(
            "{teil}: {} Paare in {}",
            zaehlen(&dateien[..1])?,
            haupt.display()
        );
    }
    Ok(())
}

fn dauer(sekunden: f64) -> String {
    let m = (sekunden / 60.0).floor() as i64;
    if m >= 60 {
        format!("{} h {:02} min", m / 60, m % 60)
    } else {
        format!("{m} min")
    }
}

pub struct Auftrag {
    pub ziel: PathBuf,
    pub anzahl: usize,
    pub pruefanzahl: usize,
    pub seed: u64,
    /// Dieser Prozess (ab 0) von so vielen.
    pub teil: (usize, usize),
}

struct Absatz {
    datei: String,
    text: String,
}

fn absaetze_lesen(pfad: &Path) -> Result<Vec<Absatz>, Fehler> {
    python::json_zeilen(pfad)?
        .iter()
        .map(|v| match (v["datei"].as_str(), v["absatz"].as_str()) {
            (Some(d), Some(a)) => Ok(Absatz {
                datei: d.to_string(),
                text: a.to_string(),
            }),
            _ => Err(format!("{}: Zeile ohne \"datei\" oder \"absatz\"", pfad.display()).into()),
        })
        .collect()
}

/// Erzeugt die Paare. `erzeugen` macht aus einem Absatz seine KI-Fassung.
pub fn bauen(
    auftrag: &Auftrag,
    erzeugen: &mut dyn FnMut(&str) -> Result<String, Fehler>,
) -> Result<(), Fehler> {
    let (nr, von) = auftrag.teil;
    let name = if von > 1 {
        format!("[{}/{von}] ", nr + 1)
    } else {
        String::new()
    };
    for (teil, anzahl) in [("pruef", auftrag.pruefanzahl), ("train", auftrag.anzahl)] {
        let mut dateien = teildateien(&auftrag.ziel, teil);
        // Ohne --teil die Hauptdatei wie bisher, sonst eine eigene Datei je Prozess (kein gleichzeitiges Schreiben).
        let ziel = if von == 1 {
            dateien[0].clone()
        } else {
            auftrag.ziel.join(format!("paare_{teil}.{nr}.jsonl"))
        };
        if !dateien.contains(&ziel) {
            dateien.push(ziel.clone());
        }
        let mut absaetze = absaetze_lesen(&auftrag.ziel.join(format!("korpus_{teil}.jsonl")))?;
        let mut rng = PyRandom::new(auftrag.seed);
        rng.shuffle(&mut absaetze);
        let mut nach_datei: HashMap<&str, Vec<&str>> = HashMap::new();
        for a in &absaetze {
            nach_datei.entry(&a.datei).or_default().push(&a.text);
        }
        let mut fertig: HashSet<String> = HashSet::new();
        for d in dateien.iter().filter(|d| d.exists()) {
            for v in python::json_zeilen(d)? {
                let original = v["original"]
                    .as_str()
                    .ok_or_else(|| format!("{}: Zeile ohne \"original\"", d.display()))?;
                fertig.insert(original.to_string());
            }
        }
        let (mut n, mut verworfen) = (fertig.len(), 0);
        let mein_anteil: Vec<&Absatz> = absaetze.iter().skip(nr).step_by(von).collect();
        // Beim Fortsetzen zuerst die noch nie probierten Absätze: Vor dem letzten fertigen Paar liegen sonst nur
        // Absätze, die schon einmal verworfen wurden. Die kommen erst dran, wenn der Rest nicht reicht.
        let weiter = mein_anteil
            .iter()
            .rposition(|a| fertig.contains(&a.text))
            .map_or(0, |i| i + 1);
        let offen: Vec<&Absatz> = mein_anteil[weiter..]
            .iter()
            .chain(&mein_anteil[..weiter])
            .filter(|a| !fertig.contains(&a.text))
            .copied()
            .collect();
        // Die Paare aller Prozesse; allein genügt der eigene Zähler.
        let alle = |n: usize| {
            if von > 1 {
                zaehlen(&teildateien(&auftrag.ziel, teil))
            } else {
                Ok(n)
            }
        };
        let (beginn, n_beginn) = (Instant::now(), n);
        let n_alle_beginn = zaehlen(&teildateien(&auftrag.ziel, teil))?;
        if n >= anzahl {
            println!("{name}{teil}: schon fertig, {n} Paare");
            continue;
        }
        let mut aus = anhaengen(&ziel)?;
        for a in offen {
            if alle(n)? >= anzahl {
                break;
            }
            let ki = erzeugen(&a.text)?;
            if brauchbar(&ki, &a.text) {
                let mut zeile =
                    json!({"ki": ki, "original": a.text, "stil": "Akademisch", "datei": a.datei});
                // Wie in der App: meist ein Vorbild-Absatz im Systemtext, manchmal keiner.
                let andere: Vec<&str> = nach_datei[a.datei.as_str()]
                    .iter()
                    .filter(|x| **x != a.text)
                    .copied()
                    .collect();
                if !andere.is_empty() && python::random(&mut rng) < 0.7 {
                    zeile["beispiel"] = json!(python::choice(&mut rng, &andere));
                }
                aus.write_all((python::json(&zeile) + "\n").as_bytes())
                    .map_err(datei_fehler(&ziel))?;
                n += 1;
            } else {
                verworfen += 1;
            }
            let n_alle = alle(n)?;
            let vergangen = beginn.elapsed().as_secs_f64().max(1.0);
            // Paare pro Minute, alle Prozesse zusammen.
            let tempo = (n_alle as f64 - n_alle_beginn as f64) / vergangen * 60.0;
            let rest = if tempo > 0.0 && n_alle < anzahl {
                format!(
                    ", noch etwa {}",
                    dauer((anzahl - n_alle) as f64 / tempo * 60.0)
                )
            } else {
                String::new()
            };
            println!(
                "{name}{teil}: {}/{anzahl} Paare, {verworfen} verworfen, {tempo:.1} Paare/min{rest}",
                n_alle.min(anzahl)
            );
        }
        println!(
            "{name}{teil}: fertig, {} neue Paare in {} ({verworfen} verworfen)",
            n - n_beginn,
            ziel.display()
        );
    }
    Ok(())
}

fn teil_lesen(s: &str) -> Result<(usize, usize), Fehler> {
    s.split_once('/')
        .and_then(|(i, k)| Some((i.trim().parse().ok()?, k.trim().parse().ok()?)))
        .filter(|(i, k)| i < k)
        .ok_or_else(|| Fehler::Lauf(format!("--teil {s}: erwartet i/k mit 0 <= i < k")))
}

pub fn befehl(args: &[String]) -> Result<(), Fehler> {
    if args.iter().any(|a| a == "--hf" || a.starts_with("--hf=")) {
        return Err(
            "--hf braucht PyTorch und eine Grafikkarte. Das geht nur mit training/paare_bauen.py."
                .into(),
        );
    }
    let a = Angaben::lesen(
        args,
        &["modell", "anzahl", "pruefanzahl", "ziel", "seed", "teil"],
        &["zusammenfuehren"],
    )?;
    a.nichts_frei()?;
    let ziel = PathBuf::from(a.text("ziel", &privat()));
    if a.ist("zusammenfuehren") {
        return zusammenfuehren(&ziel);
    }
    let seed: i64 = a.zahl("seed", 11)?;
    let auftrag = Auftrag {
        ziel,
        anzahl: a.zahl("anzahl", 3000)?,
        pruefanzahl: a.zahl("pruefanzahl", 150)?,
        seed: seed.unsigned_abs(),
        teil: teil_lesen(&a.text("teil", "0/1"))?,
    };
    let modell = a.text("modell", "gemma3:4b");
    let ollama = std::env::var("OLLAMA_URL").unwrap_or_else(|_| "http://127.0.0.1:11434".into());
    let ollama = ollama.trim_end_matches('/').to_string();
    nur_lokal(&ollama)?;
    bauen(&auftrag, &mut |text| {
        chat(&ollama, &modell, text).map_err(|e| {
            format!("Ollama antwortet nicht ({e}). Läuft Ollama, und ist {modell} geladen?").into()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_dieser_rechner() {
        for gut in [
            "http://127.0.0.1:11434",
            "http://localhost:1",
            "http://[::1]:11434",
        ] {
            assert_eq!(nur_lokal(gut), Ok(()));
        }
        for schlecht in ["http://192.168.0.5:11434", "http://example.org", "quatsch"] {
            assert!(nur_lokal(schlecht).is_err());
        }
    }

    #[test]
    fn brauchbare_paare() {
        let original = "Die Halle öffnet am Abend ihre Türen und die Gäste suchen ihre Plätze.";
        let ki =
            "Darüber hinaus öffnet die Halle am Abend ihre Türen und die Gäste suchen ihre Plätze.";
        assert!(brauchbar(ki, original));
        assert!(!brauchbar("", original));
        assert!(!brauchbar(original, original), "nicht KI-typischer");
        assert!(!brauchbar(&format!("Gern:\n\n{ki}"), original));
        assert!(!brauchbar("Zudem ist es ganz anders gekommen.", original));
        assert!(!brauchbar(&format!("{ki} {ki}"), original), "zu lang");
    }

    #[test]
    fn dauer_und_teil() {
        assert_eq!(dauer(59.0), "0 min");
        assert_eq!(dauer(3599.0), "59 min");
        assert_eq!(dauer(7380.0), "2 h 03 min");
        assert_eq!(teil_lesen("1/2"), Ok((1, 2)));
        for f in ["2/2", "1", "a/b", "-1/2", "0/0"] {
            assert!(teil_lesen(f).is_err());
        }
    }
}
