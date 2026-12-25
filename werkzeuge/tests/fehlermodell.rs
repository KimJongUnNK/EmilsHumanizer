//! Das Fehlermodell muss auf jede Anfrage, die `core/tests/fixtures/pipeline.json.gz` enthält, dieselbe Antwort geben
//! wie die Python-Fassung, mit der die Aufnahmen entstanden sind.

use std::path::Path;

use humanizer_core::pipeline::Msg;
use humanizer_werkzeuge::fehlermodell;
use serde_json::Value;

#[test]
fn antworten_wie_aufgezeichnet() {
    let pfad =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/pipeline.json.gz");
    let roh = std::fs::read(pfad).unwrap();
    let laeufe: Vec<Value> =
        serde_json::from_reader(flate2::read::GzDecoder::new(&roh[..])).unwrap();
    let mut n = 0;
    for lauf in &laeufe {
        for aufruf in lauf["calls"].as_array().unwrap() {
            let messages: Vec<Msg> = serde_json::from_value(aufruf["messages"].clone()).unwrap();
            assert_eq!(
                fehlermodell::antwort(&messages),
                aufruf["reply"].as_str().unwrap(),
                "{} {} {}, Aufruf {n}",
                lauf["name"],
                lauf["style"],
                lauf["seed"]
            );
            n += 1;
        }
    }
    eprintln!("{n} Antworten gleich");
    assert!(n > 1000, "nur {n} Aufrufe in der Aufnahme");
}
