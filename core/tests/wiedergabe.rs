//! Spielt die Aufnahmen der ganzen Pipeline ab (vom Python-Original, mit dem Fehlermodell): Rust muss dieselben
//! Anfragen in derselben Reihenfolge an das Modell schicken und am Ende denselben Text und dieselben Warnungen liefern.

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use humanizer_core::mt::PyRandom;
use humanizer_core::pipeline::{self, Model, ModelError, Msg, Run};
use humanizer_core::py;
use humanizer_core::text::{self as h, PoolEntry};
use serde_json::Value;

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

struct Replay {
    calls: Vec<(Vec<Msg>, String)>,
    next: usize,
    name: String,
}

impl Model for Replay {
    fn chat(&mut self, messages: &[Msg]) -> Result<String, ModelError> {
        let Some((want, reply)) = self.calls.get(self.next) else {
            panic!(
                "{}: Rust stellt mehr Anfragen als Python ({} aufgezeichnet)",
                self.name,
                self.calls.len()
            );
        };
        if want.as_slice() != messages {
            for (i, (a, b)) in want.iter().zip(messages.iter()).enumerate() {
                if a != b {
                    let pos = a
                        .content
                        .chars()
                        .zip(b.content.chars())
                        .position(|(x, y)| x != y)
                        .unwrap_or(0);
                    panic!(
                        "{}: Anfrage {} weicht in Nachricht {i} ({}) ab ab Zeichen {pos}:\nPython: {}\nRust:   {}",
                        self.name,
                        self.next,
                        a.role,
                        a.content.chars().skip(pos.saturating_sub(80)).take(300).collect::<String>(),
                        b.content.chars().skip(pos.saturating_sub(80)).take(300).collect::<String>()
                    );
                }
            }
            panic!(
                "{}: Anfrage {} hat {} statt {} Nachrichten",
                self.name,
                self.next,
                messages.len(),
                want.len()
            );
        }
        self.next += 1;
        Ok(py::strip(reply).to_string())
    }
}

#[test]
fn pipeline_wie_python() {
    let raw = std::fs::read(root().join("core/tests/fixtures/pipeline.json.gz")).unwrap();
    let mut s = String::new();
    std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&raw[..]), &mut s).unwrap();
    let runs: Vec<Value> = serde_json::from_str(&s).unwrap();
    let cache: Mutex<BTreeMap<String, Arc<Vec<PoolEntry>>>> = Mutex::new(BTreeMap::new());
    let pool_of = |g: &str| -> Arc<Vec<PoolEntry>> {
        cache
            .lock()
            .unwrap()
            .entry(g.to_string())
            .or_insert_with(|| {
                Arc::new(h::paragraph_pool(&humanizer_core::store::load_texts(
                    &root().join("beispieltexte").join(g),
                )))
            })
            .clone()
    };
    let mut checked = 0;
    for r in &runs {
        let name = format!(
            "{} {} {}",
            r["name"].as_str().unwrap(),
            r["style"].as_str().unwrap(),
            r["seed"]
        );
        let calls = r["calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let msgs: Vec<Msg> = serde_json::from_value(c["messages"].clone()).unwrap();
                (msgs, c["reply"].as_str().unwrap().to_string())
            })
            .collect();
        let mut model = Replay {
            calls,
            next: 0,
            name: name.clone(),
        };
        let style = r["style"].as_str().unwrap();
        let text = r["text"].as_str().unwrap();
        let (pool, _) = pipeline::plan_pool("Mitgeliefert", style, &[], &pool_of);
        let mut run = Run {
            model: &mut model,
            rng: PyRandom::new(r["seed"].as_u64().unwrap()),
            cancel: Arc::new(AtomicBool::new(false)),
            index: None,
            satzweise: false,
            pruefer: None,
        };
        let out =
            pipeline::humanize_checked(&mut run, text, style, &pool, 1, &mut |_, _| {}).unwrap();
        assert_eq!(
            model.next,
            model.calls.len(),
            "{name}: Rust stellt weniger Anfragen als Python"
        );
        assert_eq!(out.text, r["result"].as_str().unwrap(), "{name}: Ergebnis");
        assert_eq!(
            out.passes as u64,
            r["passes"].as_u64().unwrap(),
            "{name}: Nachbesserungen"
        );
        let q: Vec<String> = serde_json::from_value(r["qualifiers"].clone()).unwrap();
        assert_eq!(out.qualifiers, q, "{name}: Einschränkungen");
        let w = h::warnings(text, &out.text, Some(&q), style == "Akademisch");
        assert_eq!(w, r["warnings"].as_str().unwrap(), "{name}: Warnungen");
        let d = h::diff_spans(text, &out.text);
        assert_eq!(serde_json::json!(d), r["diff"], "{name}: Markierungen");
        checked += 1;
    }
    eprintln!("{checked} Pipeline-Läufe identisch");
    assert_eq!(checked, runs.len());
}
