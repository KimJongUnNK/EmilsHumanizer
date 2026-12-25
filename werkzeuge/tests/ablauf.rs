//! Die Werkzeuge im Zusammenspiel: gegen die eigene Ollama-Attrappe und gegen einen Schein-Server statt Wikisource.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use humanizer_core::ollama::Ollama;
use humanizer_core::pipeline::Msg;
use humanizer_werkzeuge::{attrappe, aufbereiten, auswertung, http, testreihe, wikisource};
use serde_json::Value;

struct Ordner(PathBuf);

impl Ordner {
    fn neu(name: &str) -> Ordner {
        let p =
            std::env::temp_dir().join(format!("humanizer-werkzeuge-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Ordner(p)
    }

    fn pfad(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }
}

impl Drop for Ordner {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[test]
fn attrappe_spricht_wie_ollama() {
    let o = Ollama::new(&attrappe::nebenher().unwrap());
    assert_eq!(o.list_models().unwrap(), ["gemma3:12b", "gemma3:4b"]);
    let mut prozent = Vec::new();
    o.pull_model(
        "neu:1b",
        &mut |p, _| prozent.push(p),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!((prozent[0], prozent.last()), (0, Some(&100)));
    o.delete_model("gemma3:4b").unwrap();
    assert!(o.delete_model("gemma3:4b").is_err());
    assert_eq!(o.list_models().unwrap(), ["gemma3:12b", "neu:1b"]);
    let frage = [Msg::new("user", "Satz: Die Bühne ist groß.")];
    assert_eq!(
        o.chat("gemma3:12b", &frage).unwrap(),
        o.chat("neu:1b", &frage).unwrap()
    );
}

#[test]
fn testreihe_und_auswertung() {
    let dir = Ordner::neu("testreihe");
    let ziel = dir.pfad("ergebnis_absatzweise_5.json");
    let url = attrappe::nebenher().unwrap();
    testreihe::befehl(&args(&[
        "--url", &url, "--only", "5_kaffee", "--out", &ziel,
    ]))
    .unwrap();
    let e: Value = serde_json::from_str(&std::fs::read_to_string(&ziel).unwrap()).unwrap();
    let lauf = &e["5_kaffee#0"];
    assert_eq!(lauf["kriterien"].as_object().unwrap().len(), 28);
    let durchgefallen = lauf["durchgefallen"].as_array().unwrap();
    assert_eq!(lauf["bestanden"] == true, durchgefallen.is_empty());

    std::fs::write(
        dir.pfad("ergebnis_rust_5.json"),
        r#"{"5_kaffee#0": {"bestanden": true, "durchgefallen": []}}"#,
    )
    .unwrap();
    let (tabelle, alle, quote) = auswertung::auswerten(&dir.0, "absatzweise").unwrap();
    assert!(tabelle.contains("| Lauf | Rust | Absatzweise |\n"));
    assert!(tabelle.contains("| 5_kaffee#0 | bestanden | "));
    assert!(quote.starts_with("1 1 ") && quote.ends_with(" 1\n"));
    let alle: Value = serde_json::from_str(&alle).unwrap();
    assert_eq!(&alle["absatzweise"]["5_kaffee#0"], lauf);
    assert!(auswertung::auswerten(&dir.0, "python").is_err());
}

/// Zwei Texte: einer steht direkt auf der Seite, einer ist aus zwei Scan-Seiten eingebunden.
#[test]
fn beispieltexte_in_drei_schritten() {
    let satz = "Die Leute kamen am Abend in die Halle, und das Licht war noch nicht an. ";
    let anderer =
        "Am Morgen ging der Meister mit dem Lehrling durch die Werkstatt und sah nach den Lampen. ";
    let (direkt, scan) = (satz.repeat(12), anderer.repeat(6));
    let url = http::nebenher(move |a, s| {
        let titel = a.pfad.rsplit_once("title=").map_or("", |(_, t)| t);
        let text = match titel {
            _ if a.pfad.starts_with("/wiki/Kategorie:Technik") => {
                "<div id=\"mw-pages\"><li><a href=\"/wiki/A\" title=\"Die Halle\">x</a></li>\
                 <li><a href=\"/wiki/B\" title=\"A &amp; B\">x</a></li><li><a href=\"/wiki/C\" title=\"Fehlt\">x</a></li>"
                    .into()
            }
            "Die_Halle" => format!("== Titel ==\n'''Daß''' sie kamen, war klar. {direkt}"),
            "A_%26_B" => "<pages index=\"Buch.djvu\" from=\"1\" to=\"9\" />".into(),
            "Seite%3ABuch.djvu/1" => format!("<noinclude>Kopf</noinclude>{scan}Telegra-\n"),
            "Seite%3ABuch.djvu/2" => format!("phen gab es da noch nicht. {scan}"),
            _ => return http::antwort(s, 404, "text/plain", b""),
        };
        http::antwort(s, 200, "text/plain", text.as_bytes())
    })
    .unwrap();
    std::env::set_var("WIKISOURCE_URL", url);
    let dir = Ordner::neu("wikisource");
    let (roh, cache, ziel) = (dir.pfad("roh"), dir.pfad("cache"), dir.pfad("ziel"));
    wikisource::befehl_holen(&args(&[&roh, "sachlich:Technik"])).unwrap();
    wikisource::befehl_seiten(&args(&[&roh, &cache])).unwrap();
    aufbereiten::befehl(&args(&[&roh, &ziel])).unwrap();

    let lesen = |name: &str| std::fs::read_to_string(dir.0.join("ziel/sachlich").join(name));
    let halle = lesen("Technik__Die_Halle__1.txt").unwrap();
    assert!(halle.starts_with("Dass sie kamen, war klar. Die Leute"));
    assert!(lesen("Technik__A_B__1.txt")
        .unwrap()
        .contains(" Telegraphen gab es"));
    assert_eq!(
        std::fs::read_dir(dir.0.join("ziel/sachlich"))
            .unwrap()
            .count(),
        2
    );
}
