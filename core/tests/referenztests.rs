//! Die Tests des Python-Originals (früher `referenz/test_humanizer.py`), übertragen auf den Rust-Kern. Damit bleibt geprüft,
//! was dort geprüft wurde, auch wenn die Python-Vorlage wegfällt. Namen und Beispiele sind dieselben wie im Original.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use humanizer_core::consts::{
    CATALOG, CITATION, ENTRY, OLLAMA_CONTEXT, PREFERRED_MODEL, QUOTE, REPAIR_SYSTEM, STYLES,
};
use humanizer_core::mt::PyRandom;
use humanizer_core::ollama::{system_memory, Ollama, OllamaError, OllamaModel};
use humanizer_core::pipeline::{self, Model, ModelError, Msg, Run};
use humanizer_core::text::{self as h, Issues, Mapping, PoolEntry};
use humanizer_core::{docs, py, store};
use serde_json::{json, Value};

// --- Hilfen ------------------------------------------------------------------------------------------------------

fn v(x: &[&str]) -> Vec<String> {
    x.iter().map(|s| s.to_string()).collect()
}

fn zuordnung(x: &[(&str, &str)]) -> Mapping {
    x.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn warnungen(source: &str, result: &str) -> String {
    h::warnings(source, result, None, false)
}

fn warnungen_streng(source: &str, result: &str) -> String {
    h::warnings(source, result, None, true)
}

fn probleme(source: &str, result: &str, plan: &[i64]) -> Vec<String> {
    h::paragraph_problems(source, result, plan, None, None, false)
}

fn auftrag(paragraph: &str, plan: &[i64]) -> String {
    h::paragraph_request(paragraph, plan, None, None)
}

fn behaelt(source: &str, old: &str, new: &str) -> bool {
    h::keeps_content(source, old, new, &[], false)
}

fn verknuepfungen(source: &str, result: &str) -> Vec<String> {
    h::new_connectors(source, result)
        .into_iter()
        .map(|(w, _, _)| w)
        .collect()
}

fn ordner(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("humanizer-referenz-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn projekt(pfad: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(pfad)
}

type Aufrufe = Rc<RefCell<Vec<Vec<Msg>>>>;
type Antwort<'a> = Box<dyn FnMut(&[Msg]) -> String + 'a>;

/// Ersetzt das Modell durch eine Funktion und merkt sich alle Aufrufe.
struct Stub<'a> {
    antwort: Antwort<'a>,
    aufrufe: Aufrufe,
}

impl<'a> Stub<'a> {
    fn neu(antwort: impl FnMut(&[Msg]) -> String + 'a) -> Stub<'a> {
        Stub {
            antwort: Box::new(antwort),
            aufrufe: Aufrufe::default(),
        }
    }

    /// Entwürfe nach Stichwort im Absatz, eine Antwort für den zweiten Entwurf, eine Funktion für Satz-Reparaturen.
    fn entwuerfe(
        drafts: &'a [(&'a str, &'a str)],
        retry: &'a str,
        repair: impl Fn(&str) -> String + 'a,
    ) -> Stub<'a> {
        Stub::neu(move |messages| {
            let user = &messages.last().unwrap().content;
            if messages.len() > 2 {
                return retry.to_string();
            }
            if user.contains("Bauplan") {
                let (_, d) = drafts.iter().find(|(k, _)| user.contains(k)).unwrap();
                return d.to_string();
            }
            let marke = if user.contains("Sätze: ") {
                ": "
            } else {
                "Satz: "
            };
            repair(user.split_once(marke).map_or(user.as_str(), |(_, r)| r))
        })
    }

    fn zahl(&self) -> usize {
        self.aufrufe.borrow().len()
    }

    fn lauf<T>(&mut self, seed: u64, f: impl FnOnce(&mut Run) -> Result<T, ModelError>) -> T {
        f(&mut Run {
            model: self,
            rng: PyRandom::new(seed),
            cancel: Arc::new(AtomicBool::new(false)),
            index: None,
            satzweise: false,
            pruefer: None,
        })
        .unwrap()
    }

    fn reparieren(&mut self, source: &str, parts: &[String]) -> (Vec<String>, usize) {
        self.lauf(1, |r| {
            pipeline::repair_sentences(r, source, parts.to_vec(), &[], 2)
        })
    }

    fn rhythmus(&mut self, source: &str, parts: &[String]) -> (Vec<String>, usize) {
        self.lauf(1, |r| pipeline::vary_rhythm(r, source, parts, &[], 3))
    }

    fn absatz(&mut self, para: &str, pool: &[PoolEntry]) -> (String, usize, Vec<String>) {
        self.lauf(1, |r| {
            pipeline::rewrite_paragraph(r, para, "Akademisch", pool, 1, &[])
        })
    }
}

impl Model for Stub<'_> {
    fn chat(&mut self, messages: &[Msg]) -> Result<String, ModelError> {
        self.aufrufe.borrow_mut().push(messages.to_vec());
        Ok((self.antwort)(messages))
    }
}

fn nein(_: &str) -> String {
    "Nein.".into()
}

// --- Schein-Ollama -----------------------------------------------------------------------------------------------

#[derive(Default)]
struct Zustand {
    modelle: Vec<String>,
    geladen: Vec<String>,
    gesehen: Vec<(String, Value)>,
}

fn schein_ollama() -> (Ollama, Arc<Mutex<Zustand>>) {
    let zustand = Arc::new(Mutex::new(Zustand {
        modelle: v(&["llama3.2:3b", "gemma3:12b"]),
        geladen: v(&["gemma3:12b"]),
        gesehen: Vec::new(),
    }));
    let lauscher = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", lauscher.local_addr().unwrap());
    let z = zustand.clone();
    std::thread::spawn(move || {
        for stream in lauscher.incoming() {
            // Bricht die App ab, scheitert das Schreiben; das soll hier nichts umwerfen.
            let _ = bedienen(stream.unwrap(), &z);
        }
    });
    (Ollama::new(&url), zustand)
}

fn bedienen(mut s: std::net::TcpStream, zustand: &Mutex<Zustand>) -> std::io::Result<()> {
    let mut r = BufReader::new(s.try_clone()?);
    let (mut erste, mut laenge) = (String::new(), 0);
    r.read_line(&mut erste)?;
    loop {
        let mut zeile = String::new();
        r.read_line(&mut zeile)?;
        if zeile.trim().is_empty() {
            break;
        }
        if let Some(n) = zeile.to_lowercase().strip_prefix("content-length:") {
            laenge = n.trim().parse().unwrap();
        }
    }
    let mut roh = Vec::new();
    r.take(laenge).read_to_end(&mut roh)?;
    let body: Value = serde_json::from_slice(&roh).unwrap_or(Value::Null);
    let pfad = erste.split(' ').nth(1).unwrap().to_string();
    let modell = body["model"].as_str().unwrap_or("").to_string();
    let mut z = zustand.lock().unwrap();
    z.gesehen.push((pfad.clone(), body));
    let liste = |namen: &[String]| {
        let m: Vec<Value> = namen.iter().map(|n| json!({ "name": n })).collect();
        (200, json!({ "models": m }).to_string())
    };
    let (code, text) = match pfad.as_str() {
        "/api/tags" => liste(&z.modelle),
        "/api/ps" => liste(&z.geladen),
        "/api/delete" if z.modelle.contains(&modell) => {
            z.modelle.retain(|m| *m != modell);
            (200, String::new())
        }
        "/api/delete" => (404, json!({"error": "model not found"}).to_string()),
        "/api/generate" => {
            z.geladen.retain(|m| *m != modell);
            (200, json!({"done": true}).to_string())
        }
        "/api/pull" if modell == "langsam" => {
            drop(z);
            write!(s, "HTTP/1.0 200 OK\r\n\r\n")?;
            for i in 0..200 {
                let zeile =
                    json!({"status": "pulling a", "digest": "a", "total": 200, "completed": i});
                writeln!(s, "{zeile}")?;
                std::thread::sleep(Duration::from_millis(20));
            }
            return Ok(());
        }
        "/api/pull" if modell == "gibtsnicht" => (
            200,
            json!({"error": "pull model manifest: file does not exist"}).to_string(),
        ),
        "/api/pull" => {
            z.modelle.push(modell);
            let zeilen = [
                json!({"status": "pulling manifest"}),
                json!({"status": "pulling a", "digest": "a", "total": 300, "completed": 150}),
                json!({"status": "pulling b", "digest": "b", "total": 100, "completed": 100}),
                json!({"status": "pulling a", "digest": "a", "total": 300, "completed": 300}),
                json!({"status": "success"}),
            ];
            (200, zeilen.map(|z| z.to_string() + "\n").concat())
        }
        "/api/chat" if modell == "kaputt" => (500, json!({"error": "boom"}).to_string()),
        _ => {
            let c = " Kurz. Und dann ein deutlich längerer Satz hinterher. \n";
            (
                200,
                json!({"message": {"role": "assistant", "content": c}}).to_string(),
            )
        }
    };
    write!(
        s,
        "HTTP/1.0 {code} X\r\nContent-Length: {}\r\n\r\n{text}",
        text.len()
    )
}

fn ziehen(o: &Ollama, name: &str) -> Result<Vec<i64>, OllamaError> {
    let mut prozent = Vec::new();
    o.pull_model(name, &mut |p, _| prozent.push(p), &AtomicBool::new(false))?;
    Ok(prozent)
}

#[test]
fn list_models_sortiert() {
    let (o, _) = schein_ollama();
    assert_eq!(o.list_models().unwrap(), ["gemma3:12b", "llama3.2:3b"]);
}

#[test]
fn humanize_anfrage() {
    let (o, z) = schein_ollama();
    let messages = [
        Msg::new("system", h::system_prompt("Locker", &[])),
        Msg::new("user", "Text"),
    ];
    assert_eq!(
        o.chat("gemma3:12b", &messages).unwrap(),
        "Kurz. Und dann ein deutlich längerer Satz hinterher."
    );
    let (pfad, body) = z.lock().unwrap().gesehen.pop().unwrap();
    assert_eq!(pfad, "/api/chat");
    assert_eq!(body["stream"], false);
    assert_eq!(body["options"]["num_ctx"], OLLAMA_CONTEXT);
    let system = body["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains(h::style_text("Locker")));
}

#[test]
fn unload_models() {
    let (o, z) = schein_ollama();
    assert_eq!(o.unload_models(), Ok(1));
    assert_eq!(
        z.lock().unwrap().gesehen.last().unwrap(),
        &(
            "/api/generate".to_string(),
            json!({"model": "gemma3:12b", "keep_alive": 0})
        )
    );
    assert!(z.lock().unwrap().geladen.is_empty());
    assert_eq!(o.unload_models(), Ok(0));
}

#[test]
fn pull_model_meldet_fortschritt() {
    let (o, z) = schein_ollama();
    assert_eq!(ziehen(&o, "gemma3:4b").unwrap(), [0, 50, 62, 100, 100]);
    let z = z.lock().unwrap();
    assert_eq!(
        z.gesehen.last().unwrap(),
        &(
            "/api/pull".to_string(),
            json!({"model": "gemma3:4b", "stream": true})
        )
    );
    assert!(z.modelle.contains(&"gemma3:4b".to_string()));
}

#[test]
fn pull_model_unbekanntes_modell() {
    let (o, _) = schein_ollama();
    match ziehen(&o, "gibtsnicht") {
        Err(OllamaError::Failed(m)) => assert!(m.contains("gibtsnicht"), "{m}"),
        x => panic!("{x:?}"),
    }
}

#[test]
fn pull_model_abbrechen() {
    let (o, z) = schein_ollama();
    let abbruch = AtomicBool::new(false);
    let mut gesehen = 0;
    let r = o.pull_model(
        "langsam",
        &mut |_, _| {
            gesehen += 1;
            abbruch.store(gesehen == 3, Ordering::Relaxed);
        },
        &abbruch,
    );
    assert!(matches!(r, Err(OllamaError::Cancelled(_))), "{r:?}");
    assert_eq!(gesehen, 3);
    assert!(!z.lock().unwrap().modelle.contains(&"langsam".to_string()));
}

#[test]
fn delete_model() {
    let (o, z) = schein_ollama();
    o.delete_model("llama3.2:3b").unwrap();
    assert_eq!(
        z.lock().unwrap().gesehen.last().unwrap(),
        &("/api/delete".to_string(), json!({"model": "llama3.2:3b"}))
    );
    assert_eq!(z.lock().unwrap().modelle, ["gemma3:12b"]);
    let fehler = o.delete_model("llama3.2:3b").unwrap_err();
    assert!(fehler.message().contains("404"), "{fehler}");
}

#[test]
fn fehler_von_ollama() {
    let (o, _) = schein_ollama();
    let fehler = o.chat("kaputt", &[Msg::new("user", "Text")]).unwrap_err();
    assert!(matches!(&fehler, OllamaError::Failed(m) if m.contains("500")));
    let mut modell = OllamaModel {
        ollama: o,
        model: "kaputt".into(),
        satzweise: false,
    };
    let fehler = modell.chat(&[Msg::new("user", "Text")]).unwrap_err();
    assert!(matches!(&fehler, ModelError::Failed(m) if m.contains("500")));
}

#[test]
fn nicht_erreichbar() {
    let r = Ollama::new("http://127.0.0.1:1").list_models();
    assert!(matches!(r, Err(OllamaError::Unreachable(_))), "{r:?}");
}

// --- Kennzahlen, Vorlagen, Einstellungen -------------------------------------------------------------------------

const LONG: &str = "Das Festival beginnt am Abend mit einem kurzen Konzert. Danach spielen mehrere Bands bis tief in \
    die Nacht, während das Publikum tanzt.";

#[test]
fn saetze_und_kennzahlen() {
    let text = "Das gilt z. B. für Kaffee bzw. Tee. Am 28.09.2026 geht es los.";
    assert_eq!(h::sentences(text).len(), 2);
    assert_eq!(h::burstiness("Nur ein Satz."), 0.0);
    assert_eq!(
        h::tell_count("Darüber hinaus spielt das eine entscheidende Rolle – nahtlos."),
        4
    );
}

#[test]
fn diff_spans() {
    let (old, new) = ("Der Kaffee ist sehr gut.", "Der Kaffee schmeckt gut.");
    let (gone, added) = h::diff_spans(old, new);
    let texte = |t: &str, spans: &[(usize, usize)]| -> Vec<String> {
        spans
            .iter()
            .map(|&(a, b)| t.chars().skip(a).take(b - a).collect())
            .collect()
    };
    assert_eq!(texte(old, &gone), ["ist sehr"]);
    assert_eq!(texte(new, &added), ["schmeckt"]);
    assert_eq!(h::diff_spans("gleich", "gleich"), (vec![], vec![]));
    assert_eq!(h::changed_share(new, &added), 25);
    assert_eq!(h::changed_share("", &[]), 0);
}

#[test]
fn verdict() {
    assert_eq!(
        h::verdict(10.0, 16.0, Some(32.0), Some(8.0)),
        "läuft, aber langsamer"
    );
    assert_eq!(
        h::verdict(4.0, 8.0, Some(31.7), Some(7.996)),
        "läuft flüssig"
    );
    assert_eq!(
        h::verdict(20.0, 32.0, Some(16.0), Some(8.0)),
        "zu groß für diesen Rechner"
    );
    assert_eq!(
        h::verdict(4.0, 8.0, Some(16.0), None),
        "läuft, aber langsamer"
    );
    assert_eq!(h::verdict(4.0, 8.0, None, None), "");
}

#[test]
fn katalog_und_speicher() {
    assert!(CATALOG.iter().any(|m| m.0 == PREFERRED_MODEL));
    assert!(CATALOG.iter().all(|m| m.1 > 0.0 && m.2 <= m.3));
    assert!(system_memory().0.is_none_or(|ram| ram > 0.0));
}

#[test]
fn load_texts() {
    let dir = ordner("texte");
    let schreiben = |name: &str, roh: &[u8]| std::fs::write(dir.join(name), roh).unwrap();
    schreiben("b.txt", "Zweiter Text.".as_bytes());
    schreiben("a.txt", b"Gr\xf6\xdfe in cp1252");
    schreiben("c.txt", b"   ");
    schreiben("d.md", b"kein txt");
    schreiben("e.txt", "\u{feff}Mit BOM".as_bytes());
    assert_eq!(
        store::load_texts(&dir),
        ["Größe in cp1252", "Zweiter Text.", "Mit BOM"]
    );
    assert!(store::load_texts(&dir.join("fehlt")).is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn einstellungen_kaputt_oder_fremd() {
    let dir = ordner("einstellungen");
    std::env::set_var("HUMANIZER_USER_DIR", dir.join("texte"));
    let datei = store::settings_path();
    assert_eq!(datei, dir.join("einstellungen.json"));
    assert!(store::load_settings().is_empty());
    for kaputt in ["{kaputt", "[1, 2]"] {
        std::fs::write(&datei, kaputt).unwrap();
        assert!(store::load_settings().is_empty());
    }
    let gut = json!({"stil": "Locker"}).as_object().unwrap().clone();
    store::save_settings(&gut);
    assert_eq!(store::load_settings(), gut);
    std::env::remove_var("HUMANIZER_USER_DIR");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn system_prompt_mit_und_ohne_vorlage() {
    let plain = h::system_prompt("Akademisch", &[]);
    assert!(!plain.contains("<beispiel>"));
    let (_, stil) = STYLES.iter().find(|(n, _)| *n == "Akademisch").unwrap();
    assert!(plain.contains(stil));
    let mit = h::system_prompt("Akademisch", &v(&["Ein echter Satz."]));
    assert!(mit.contains("<beispiel>\nEin echter Satz.\n</beispiel>"));
    assert!(mit.contains("NIE Inhalte"));
}

#[test]
fn missing_facts_und_kuerzung() {
    let source = "Am 28.09.2026 kamen 150 Leute, z. B. 3,5 % mehr als 2025.";
    assert!(h::missing_facts(source, source).is_empty());
    assert_eq!(
        h::missing_facts(
            source,
            "Am 28. September kamen 150 Leute, 3,5 % mehr als 2025."
        ),
        ["28.09.2026"]
    );
    assert_eq!(
        h::missing_facts(source, "Es kamen Leute."),
        ["28.09.2026", "150", "3,5 %", "2025"]
    );
    assert_eq!(h::shrinkage("eins zwei drei vier", "eins zwei"), 50);
    assert_eq!(h::shrinkage("", "x"), 0);
    assert_eq!(warnungen(source, source), "");
    let w = warnungen("a b c d e f g h i j 7", "a b c");
    assert!(w.contains("fehlt in der Ausgabe: 7") && w.contains("73 % kürzer"));
}

#[test]
fn mitgelieferte_texte() {
    for gruppe in ["sachlich", "bericht", "locker"] {
        let texte = store::load_texts(&projekt("beispieltexte").join(gruppe));
        assert!(texte.len() >= 20, "{gruppe}: {}", texte.len());
        for t in texte {
            assert!((100..=450).contains(&py::wc(&t)), "{t}");
            assert!(!["daß", "{{", "[[", "<ref"].iter().any(|x| t.contains(x)));
            let klein = t.to_lowercase();
            assert!(!["neger", "zigeun", "judensau"]
                .iter()
                .any(|x| klein.contains(x)));
        }
    }
}

// --- Sätze, Zahlen, Gewohnheiten ---------------------------------------------------------------------------------

const VARIED: &str = "Kurz. Dieser Satz ist dagegen ziemlich lang, und er hat mehrere Nebensätze, die erklären, warum \
    etwas passiert, obwohl es niemand erwartet hätte, sodass am Ende alle staunen. Na gut. Wer morgens um sechs am \
    Bahnsteig steht und auf einen Zug wartet, der schon zweimal ausgefallen ist, versteht ziemlich schnell, was Geduld \
    bedeutet und wie wenig sie nützt. Stimmt. Als die Halle endlich offen war, drängten sich die Leute an den Kassen, \
    die Musik lief schon, und draußen regnete es so stark, dass niemand mehr an die Zelte denken wollte. Egal. Dass die \
    Technik am Ende hielt, lag weniger am Glück als an den drei Leuten, die die ganze Nacht Kabel geprüft und \
    Scheinwerfer neu ausgerichtet hatten, ohne dass es jemand merkte. Fertig. Obwohl die Kasse am Abend nicht stimmte, \
    ging am nächsten Morgen alles wieder von vorn los, mit neuen Bändchen, neuen Listen und demselben Kaffee aus der \
    Thermoskanne vom Vortag. ";

const SOURCE: &str = "Am 24.07.2010 kamen viele Besucher nach Duisburg. Die Planung der Fluchtwege war mangelhaft.\n\
    Beim Schallschutz gilt ein Richtwert von 100 dB(A) am Mischpult. Anrainer müssen geschützt werden.\n\
    Abschließend zeigt sich: Nachhaltigkeit und Sicherheit bilden gemeinsam das Fundament jeder Veranstaltung.";

const PARA: &str = "Ein zentraler Aspekt ist der Energieverbrauch der Technik. Licht und Ton verursachen bei 50.000 \
    Gästen bis zu 1,2 Gigawattstunden (vgl. Hofer 2019, S. 112). Mit LED sinkt der Verbrauch um etwa 60 %.";

#[test]
fn quellenangaben_trennen_keinen_satz() {
    let text = "Besucher erwarten Planung (vgl. Berger 2021, S. 45). Die Anforderungen steigen. Siehe Kap. 3 und Abs. 2.";
    assert_eq!(h::sentences(text).len(), 3);
}

#[test]
fn added_facts() {
    assert!(h::added_facts(SOURCE, SOURCE).is_empty());
    let mehr = format!("{SOURCE} Dabei starben 21 Menschen, 21 zu viel.");
    assert_eq!(h::added_facts(SOURCE, &mehr), ["21"]);
}

#[test]
fn crutches() {
    let text: Vec<String> = (0..4)
        .map(|i| format!("Das gilt, weil es so ist. Zudem stimmt das {i}."))
        .collect();
    let found = h::crutches(&text.join(" "));
    assert!(found.iter().any(|f| f.contains("4-mal")));
    assert!(found
        .iter()
        .any(|f| f.contains("4 Sätze mit Zudem begonnen")));
    assert!(h::crutches(VARIED).is_empty());
}

#[test]
fn problems_und_warnung_bei_erfundenem_und_fehlendem() {
    let p = h::paragraphs(SOURCE);
    let w = warnungen(
        SOURCE,
        &format!("{} Dabei starben 21 Menschen.\n\n{}", p[0], p[1]),
    );
    assert!(w.contains("neu, steht nicht im Original: 21") && !w.contains("Absatz fehlt"));
}

fn eintrag(woerter: usize, plan: &[usize], text: &str) -> PoolEntry {
    PoolEntry(woerter, plan.to_vec(), text.into())
}

#[test]
fn paragraph_pool_und_quellen() {
    assert_eq!(
        h::paragraph_pool(&v(&[
            "Eins zwei drei. Vier fünf sechs sieben.\n\nNur ein Satz hier.",
            "  "
        ])),
        [eintrag(
            7,
            &[3, 4],
            "Eins zwei drei. Vier fünf sechs sieben."
        )]
    );
    let gruppen = |g: &str| {
        let text = match g {
            "sachlich" => "S",
            "bericht" => "B",
            _ => "L",
        };
        Arc::new(vec![eintrag(5, &[2, 3], text)])
    };
    let plan = |quelle: &str, stil: &str, own: &[&str]| {
        let (pool, note) = pipeline::plan_pool(quelle, stil, &v(own), &gruppen);
        let texte: Vec<String> = pool.into_iter().map(|e| e.2).collect();
        (texte, note)
    };
    assert_eq!(plan("Aus", "Akademisch", &["x"]), (vec![], String::new()));
    assert_eq!(
        plan("Mitgeliefert", "Akademisch", &[]),
        (v(&["S", "B"]), String::new())
    );
    let (texte, note) = plan("Meine Texte", "Locker", &[]);
    assert!(texte == ["L", "B"] && note.contains("noch nichts"));
    let own = "Kurz und gut. Dieser zweite Satz ist deutlich länger als der erste.";
    assert_eq!(plan("Meine Texte", "Locker", &[own]).0[0], own);
}

#[test]
fn sentence_plan() {
    let pool = [
        eintrag(36, &[4, 20, 12], "Vorbild A."),
        eintrag(300, &[100, 200], "zu lang"),
        eintrag(36, &[12, 12, 12], "zu gleichmäßig"),
    ];
    let (plan, example) = h::sentence_plan(PARA, &pool, &mut PyRandom::new(1), false);
    assert!(example == "Vorbild A." && plan.len() == 3);
    let summe: i64 = plan.iter().sum();
    assert!((summe - py::wc(PARA) as i64).abs() <= 3 && h::usable_plan(&plan, false));
    let (plan, example) = h::sentence_plan(PARA, &[], &mut PyRandom::new(1), false);
    assert_eq!(example, "");
    assert_eq!(plan, h::fallback_plan(py::wc(PARA), false));
    assert!(h::usable_plan(&h::fallback_plan(64, false), false));
    for schlecht in [&[58, 3][..], &[3, 4, 30], &[10, 10, 10]] {
        assert!(!h::usable_plan(schlecht, false));
    }
}

#[test]
fn plan_fit() {
    assert_eq!(h::plan_fit(&[2, 3], "Eins zwei. Drei vier fünf."), 0.0);
    assert!(h::plan_fit(&[10, 10], "Eins zwei. Drei vier fünf.") > 0.4);
    assert!(h::plan_fit(&[2, 3, 4, 5], "Eins zwei. Drei vier fünf.") > 0.3);
    assert_eq!(h::plan_fit(&[2], ""), 1.0);
}

#[test]
fn ein_satz_weniger_als_geplant_ist_erlaubt() {
    assert_eq!(
        h::plan_fit(&[5, 2, 3], "Eins zwei drei vier fünf. Eins zwei drei."),
        0.0
    );
    assert_eq!(h::plan_fit(&[5, 3], "Eins zwei drei vier fünf."), 0.0);
    assert!(h::plan_fit(&[5, 3, 4, 6], "Eins zwei drei vier fünf.") > 0.4);
}

#[test]
fn paragraph_request() {
    let r = auftrag(PARA, &[20, 5, 12]);
    for teil in [
        "genau 3 Sätze",
        "Satz 2: etwa 5 Wörter",
        "(vgl. Hofer 2019, S. 112)",
        "50.000",
    ] {
        assert!(r.contains(teil), "{teil}");
    }
    assert!(r.ends_with(PARA));
}

#[test]
fn auftrag_ohne_alte_verbindungsliste() {
    let r = auftrag(PARA, &[10, 10, 10]);
    assert!(!r.contains("mit \"obwohl\", \"während\", \"sodass\""));
    assert!(r.contains("kein \"obwohl\" ohne Gegensatz in der Vorlage"));
}

#[test]
fn missing_citations_und_unchanged() {
    assert!(h::missing_citations(PARA, PARA).is_empty());
    assert_eq!(
        h::missing_citations(PARA, &PARA.replace("S. 112", "S. 121")),
        ["(vgl. Hofer 2019, S. 112)"]
    );
    assert_eq!(h::unchanged_sentences(PARA, PARA, 0.8).len(), 3);
    let anders = "Ganz anders formuliert. Wirklich ganz anders.";
    assert!(h::unchanged_sentences(PARA, anders, 0.8).is_empty());
    assert!(warnungen(PARA, PARA).contains("3 Sätze kaum verändert"));
}

#[test]
fn paragraph_problems() {
    let plan = [12, 14, 9];
    let result = PARA.replace("(vgl. Hofer 2019, S. 112)", "") + " Dazu 21 Tote.";
    let text = probleme(PARA, &result, &plan).join(" ");
    for teil in ["21", "(vgl. Hofer 2019, S. 112)", "fast wörtlich"] {
        assert!(text.contains(teil), "{teil}");
    }
    let ein_satz =
        "Ein einziger Satz mit 1,2 und 50.000 und 60 und 2019 und 112 (vgl. Hofer 2019, S. 112).";
    assert!(probleme(PARA, ein_satz, &plan)
        .join(" ")
        .contains("Bauplan"));
}

#[test]
fn needs_rewrite() {
    assert!(!h::needs_rewrite(
        "Nachhaltigkeit und Sicherheit bei Großveranstaltungen"
    ));
    assert!(!h::needs_rewrite(
        "Ein einziger, recht langer Satz ohne einen zweiten danach und ohne Ende in Sicht."
    ));
    assert!(h::needs_rewrite(PARA));
}

#[test]
fn ausgeschriebene_zahl_zaehlt_als_vorhanden() {
    assert!(h::missing_facts(
        "Maximal 2 Personen pro Quadratmeter.",
        "Höchstens zwei Personen je Quadratmeter."
    )
    .is_empty());
    assert_eq!(
        h::missing_facts("Es kamen 50.000 Gäste.", "Es kamen fünfzigtausend Gäste."),
        ["50.000"]
    );
}

#[test]
fn habits_und_wiederholung_ueber_absaetze() {
    assert_eq!(
        h::habits("Die Technik stellt einen zentralen Aspekt dar."),
        ["\"… stellt … dar\"", "\"zentraler Aspekt/Punkt\""]
    );
    assert!(h::habits("Kurz und klar.").is_empty());
    let found = h::paragraph_problems(
        PARA,
        "Das stellt viel dar. Ganz anders.",
        &[3, 2],
        Some(&v(&["\"… stellt … dar\""])),
        None,
        false,
    );
    assert!(found.iter().any(|f| f.contains("verbotenen Wendungen")));
    let r = h::paragraph_request(PARA, &[10, 10], Some(&v(&["\"somit\""])), None);
    assert!(r.contains("Diese Wendungen sind verboten: \"somit\""));
}

#[test]
fn humanize_checked_gibt_gewohnheiten_weiter() {
    let mut stub = Stub::neu(|_| "Die Lage stellt viel dar. Sonst nichts.".into());
    let text = format!("{PARA}\n\n{LONG}");
    stub.lauf(1, |r| {
        pipeline::humanize_checked(r, &text, "Akademisch", &[], 0, &mut |_, _| {})
    });
    let aufrufe = stub.aufrufe.borrow();
    for i in [0, 1] {
        assert!(aufrufe[i][1].content.contains("\"… stellt … dar\""));
    }
}

#[test]
fn jahreszahl_aus_quellenangabe_im_text_ist_erfunden() {
    let source = "Die Anforderungen stiegen (vgl. Berger 2021, S. 45).";
    assert!(h::added_facts(source, source).is_empty());
    assert_eq!(
        h::added_facts(
            source,
            "Die Anforderungen stiegen seit 2021 (vgl. Berger 2021, S. 45)."
        ),
        ["2021"]
    );
    let doubled = "Erst (vgl. Berger 2021, S. 45), dann nochmal (vgl. Berger 2021, S. 45).";
    assert_eq!(
        h::doubled_citations(source, doubled),
        ["(vgl. Berger 2021, S. 45)"]
    );
    assert!(probleme(source, doubled, &[3, 4])
        .iter()
        .any(|f| f.contains("öfter")));
}

// --- Inhaltstreue ------------------------------------------------------------------------------------------------

#[test]
fn zahlen_mit_einheit() {
    let source =
        "Der Verbrauch sinkt um etwa 60 %, gemessen über 30 Minuten bei 100 dB(A) und maximal 2 Personen.";
    let fehlt = |alt: &str, neu: &str| h::missing_facts(source, &source.replace(alt, neu));
    assert!(h::missing_facts(source, source).is_empty());
    assert!(fehlt("60 %", "60 Prozent").is_empty());
    assert_eq!(fehlt("60 %", "60"), ["60 %"]);
    assert_eq!(fehlt("30 Minuten", "30 Sekunden"), ["30 Minuten"]);
    assert!(fehlt("2 Personen", "zwei Personen").is_empty());
    assert!(h::missing_facts(
        "Im Jahr 2023 stieg es.",
        "Laut Studie von 2023 stieg es um 4 %."
    )
    .is_empty());
    let texte: Vec<String> = h::facts("Es sind 100 dB(A) und 1,2 GWh.")
        .into_iter()
        .map(|f| f.2)
        .collect();
    assert_eq!(texte, ["100 dB(A)", "1,2 GWh"]);
}

#[test]
fn einschraenkungen_finden_und_pruefen() {
    let para = "In Österreich gilt im Freien häufig ein Richtwert von 100 dB(A) am Mischpult, im Bereich der Bühne und \
        in der Regel bei einem mehrtägigen Festival. Laut 38 % der europäischen Festivalveranstalter, aus dem Jahr \
        2023, zwischen Publikumserlebnis und Schutz, durch technische Innovationen.";
    let found = h::extract_qualifiers(para);
    assert_eq!(
        found,
        [
            "In Österreich",
            "im Freien",
            "am Mischpult",
            "bei einem mehrtägigen Festival",
            "europäischen Festivalveranstalter"
        ]
    );
    assert_eq!(
        h::missing_qualifiers(
            &found[..3],
            "Draußen gilt oft ein Richtwert von 100 dB(A) am Mischpult."
        ),
        ["In Österreich", "im Freien"]
    );
    let adjektiv = v(&["europäischen Festivalveranstalter"]);
    assert!(
        h::missing_qualifiers(&adjektiv, "38 % der europäischen Festivalveranstaltern").is_empty()
    );
    assert_eq!(
        h::missing_qualifiers(&adjektiv, "38 % der Veranstalter"),
        adjektiv
    );
}

#[test]
fn einschraenkung_ohne_abgeschnittenes_wort() {
    assert_eq!(
        h::extract_qualifiers(
            "Laut dem Verband für Licht- und Bühnentechnik nutzen in Deutschland 90 % DMX."
        ),
        ["in Deutschland"]
    );
}

#[test]
fn ortsangabe_in_klammern_ist_eine_einschraenkung() {
    let absatz = "Shozo Namiki schuf 1758 in Osaka (Kadoza) einen neuen Typ.";
    assert!(h::extract_qualifiers(absatz).contains(&"(Kadoza)".to_string()));
    assert_eq!(
        h::missing_qualifiers(
            &v(&["(Kadoza)"]),
            "Shozo Namiki schuf 1758 in Osaka einen neuen Typ."
        ),
        ["(Kadoza)"]
    );
}

#[test]
fn verrutschte_quelle() {
    let source = "Digitale Systeme ermöglichen eine präzisere Steuerung von Besucherströmen. Laut einer Studie setzen \
        bereits 38 % der europäischen Festivalveranstalter derartige Systeme ein (vgl. Event Industry Report 2023, S. 9).";
    let moved = "38 % der europäischen Festivalveranstalter setzen solche Systeme ein. Studien zeigen, dass \
        Echtzeit-Monitoring und Prognosemodelle die Steuerung verbessern (vgl. Event Industry Report 2023, S. 9).";
    let kept = "Solche Systeme setzen bereits 38 % der europäischen Festivalveranstalter ein (vgl. Event Industry \
        Report 2023, S. 9). Sie steuern Besucherströme präziser.";
    assert!(h::misplaced_citations(source, source).is_empty());
    assert!(h::misplaced_citations(source, kept).is_empty());
    let found = h::misplaced_citations(source, moved);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "(vgl. Event Industry Report 2023, S. 9)");
    assert!(found[0]
        .1
        .contains("38 % der europäischen Festivalveranstalter"));
    assert!(auftrag(source, &[10, 20]).contains("belegt diese Aussage"));
    assert!(probleme(source, moved, &[12, 15])
        .iter()
        .any(|f| f.contains("falschen Aussage")));
    assert!(warnungen(source, moved)
        .contains("Quelle verrutscht: (vgl. Event Industry Report 2023, S. 9)"));
}

#[test]
fn wiederholung_und_umbrueche() {
    let text = "Nachhaltigkeit und Sicherheit bilden gemeinsam das Fundament zukunftsfähiger Veranstaltungen. Kurz. \
        Gemeinsam bilden Sicherheit und Nachhaltigkeit das Fundament zukunftsfähiger Veranstaltungen.";
    assert_eq!(h::repeated_sentences(text).len(), 1);
    assert!(h::repeated_sentences(VARIED).is_empty());
    assert_eq!(
        h::flatten("Erste Zeile.\nZweite Zeile.\n\n  Dritte."),
        "Erste Zeile. Zweite Zeile. Dritte."
    );
}

#[test]
fn quelle_als_fliesstext_zaehlt() {
    let source =
        "Der Bedarf liegt bei bis zu 1,2 Gigawattstunden (vgl. Hofer/Lindner 2019, S. 112).";
    let narrative =
        "Wie Hofer und Lindner (2019, S. 112) zeigen, liegt der Bedarf bei bis zu 1,2 Gigawattstunden.";
    let quelle = "(vgl. Hofer/Lindner 2019, S. 112)";
    assert_eq!(
        h::citation_parts(quelle),
        (v(&["Hofer", "Lindner"]), v(&["2019", "112"]))
    );
    assert!(h::missing_citations(source, narrative).is_empty());
    assert!(h::added_facts(source, narrative).is_empty());
    let falsche_seite = narrative.replace("S. 112", "S. 113");
    assert_eq!(h::missing_citations(source, &falsche_seite), [quelle]);
    assert_eq!(h::added_facts(source, &falsche_seite), ["2019", "113"]);
}

// --- Verknüpfungen, Sätze ohne Grundlage, Fragmente --------------------------------------------------------------

const SAFETY: &str = "Ein Crowd-Management-Konzept umfasst die Analyse von Besucherströmen und die Schulung des \
    Personals. Gemäß der Versammlungsstättenverordnung sind bei Stehplätzen 2 Personen pro Quadratmeter zulässig.";

#[test]
fn neue_verknuepfungen() {
    let wrong = "Das Personal muss geschult werden, obwohl die Versammlungsstättenverordnung bei Stehplätzen nur 2 \
        Personen pro Quadratmeter zulässt. Die Sicherheit steht vorn, sodass Besucherströme analysiert werden.";
    let found = h::new_connectors(SAFETY, wrong);
    let kurz: Vec<(&str, usize)> = found.iter().map(|(w, n, _)| (w.as_str(), *n)).collect();
    assert_eq!(kurz, [("obwohl", 1), ("sodass", 1)]);
    assert!(found[0].2[0].contains("obwohl"));
    assert!(verknuepfungen(
        "Obwohl es regnet, kommen alle.",
        "Alle kommen, obwohl es regnet."
    )
    .is_empty());
    let text = probleme(SAFETY, wrong, &[14, 13]).join(" ");
    assert!(text.contains("Mit \"obwohl\" behauptest du einen Gegensatz"));
    assert!(text.contains("Mit \"sodass\" behauptest du eine Folge"));
    assert!(warnungen(SAFETY, wrong)
        .contains("neue Begründung oder Gegensatz, prüfen: obwohl (1×), sodass (1×)"));
}

#[test]
fn saetze_ohne_grundlage() {
    let ohne = |s: &str, r: &str| h::unsupported_sentences(s, r, 1.0 / 3.0);
    let filler = format!("{SAFETY} Das gilt für alle Bereiche.");
    assert_eq!(ohne(SAFETY, &filler), ["Das gilt für alle Bereiche."]);
    let reworded = "Das Personal zu schulen und Besucherströme zu analysieren, gehört zu jedem \
        Crowd-Management-Konzept. Bei Stehplätzen erlaubt die Verordnung 2 Personen pro Quadratmeter.";
    assert!(ohne(SAFETY, reworded).is_empty());
    assert!(ohne(
        "Es nutzen 38 % der europäischen Festivalveranstalter solche Systeme.",
        "Viele Veranstalter nutzen sie schon."
    )
    .is_empty());
    assert_eq!(
        ohne(
            SAFETY,
            &format!("{SAFETY} Dabei starben 21 Menschen bei Unfällen.")
        ),
        ["Dabei starben 21 Menschen bei Unfällen."]
    );
    assert!(probleme(SAFETY, &filler, &[14, 13, 5])
        .join(" ")
        .contains("keine Grundlage in der Vorlage, streich ihn: \"Das gilt für alle Bereiche.\""));
    assert!(warnungen(SAFETY, &filler).contains("ohne Grundlage im Original"));
}

#[test]
fn fragmente() {
    assert_eq!(
        h::fragments("38 %. Eine Studie zeigt das deutlich. Kurz und klar. Na gut."),
        ["38 %.", "Na gut."]
    );
    assert!(h::fragments(PARA).is_empty());
    let text = "Systeme steuern Besucherströme präziser als früher. 38 %.";
    let gemeldet = |strict| {
        h::paragraph_problems(text, text, &[6, 2], None, None, strict)
            .iter()
            .any(|f| f.contains("kein vollständiger Satz"))
    };
    assert!(gemeldet(true) && !gemeldet(false));
    assert!(warnungen_streng(text, text).contains("Satzfragment: \"38 %.\""));
    assert!(!warnungen(text, text).contains("Satzfragment"));
    let mangel = |strict| h::paragraph_badness(text, text, &[6, 2], None, None, strict);
    assert!(mangel(true) >= mangel(false) + 25.0);
}

#[test]
fn strenge_bauplaene() {
    assert!(h::usable_plan(&[6, 30, 9], true) && !h::usable_plan(&[3, 30, 9], true));
    assert!(h::usable_plan(&[3, 30, 9], false) && !h::usable_plan(&[6, 7, 30], true));
    assert!(h::fallback_plan(30, true).iter().all(|&n| n >= 5));
    let pool = [eintrag(36, &[17, 2, 13], "Mit Fragment.")];
    let (plan, example) = h::sentence_plan(PARA, &pool, &mut PyRandom::new(1), true);
    assert!(example.is_empty() && plan.iter().all(|&n| n >= 5));
}

// --- Entwurf, dann gezielt reparieren ----------------------------------------------------------------------------

const GOOD: &str = "Bei 50.000 Gästen verursachen Licht und Ton bis zu 1,2 Gigawattstunden (vgl. Hofer 2019, S. 112), \
    was den Energieverbrauch der Technik zum Thema macht. Dank LED fällt der Verbrauch um etwa 60 % geringer aus.";

#[test]
fn rohe_saetze_und_ein_tag() {
    let text = "Das gilt z. B. hier (vgl. Berger 2021, S. 45). Am 28.09.2026 kam es. Kurz!";
    let roh = h::raw_sentences(text);
    assert_eq!(
        roh,
        [
            "Das gilt z. B. hier (vgl. Berger 2021, S. 45).",
            "Am 28.09.2026 kam es.",
            "Kurz!"
        ]
    );
    assert_eq!(roh.join(" "), text);
    let source = "Der Aufbau dauert 1 Tag bei 60 km/h auf 18 Metern (vgl. Bauer 2019, S. 88).";
    assert!(h::missing_facts(
        source,
        "Einen Tag dauert der Aufbau bei 60 km/h auf 18 Meter."
    )
    .is_empty());
    assert_eq!(
        h::missing_facts(source, "Der Aufbau dauert lange bei 60 km/h auf 18 Metern."),
        ["1 Tag"]
    );
}

#[test]
fn humanize_checked_absatzweise() {
    let second = "Mit einem kurzen Konzert beginnt am Abend das Festival. Bis tief in die Nacht spielen danach mehrere \
        Bands, und das Publikum tanzt.";
    let drafts = [("Energieverbrauch", GOOD), ("Festival beginnt", second)];
    let mut stub = Stub::entwuerfe(&drafts, GOOD, nein);
    let text = format!("Überschrift ohne Punkt\n\n{PARA}\n\n{LONG}");
    let mut steps = Vec::new();
    let r = stub.lauf(1, |r| {
        pipeline::humanize_checked(r, &text, "Akademisch", &[], 1, &mut |d, t| {
            steps.push((d, t))
        })
    });
    let parts = h::paragraphs(&r.text);
    assert_eq!(parts[0], "Überschrift ohne Punkt");
    assert!(parts[1].starts_with("Bei 50.000"));
    assert_eq!(parts[2], second);
    assert_eq!(steps, [(1, 2), (2, 2)]);
    assert!(r.passes >= 1);
}

#[test]
fn grober_entwurf_wird_einmal_neu_angesetzt() {
    let kaputt = "Kaputt ohne Zahlen. Wirklich.";
    let drafts = [("Energieverbrauch", kaputt)];
    let mut stub = Stub::entwuerfe(&drafts, GOOD, nein);
    let pool = [eintrag(36, &[17, 6, 13], "Ein echter Absatz als Vorbild.")];
    let (result, extra, _) = stub.absatz(PARA, &pool);
    assert!(result.contains("1,2 Gigawattstunden (vgl. Hofer 2019, S. 112)"));
    assert!(result.contains("60 %") && extra >= 1);
    let calls = stub.aufrufe.borrow();
    assert!(calls[0][0]
        .content
        .contains("<beispiel>\nEin echter Absatz als Vorbild.\n</beispiel>"));
    assert!(calls[0][1].content.contains("Bauplan: genau 3 Sätze"));
    assert_eq!(calls[1][2].content, kaputt);
    assert!(calls[1][3].content.contains("passt noch nicht"));
}

#[test]
fn einschraenkungen_stehen_im_auftrag() {
    let para = "In Österreich gilt bei Konzerten im Freien häufig ein Richtwert von 100 dB(A). Gleichzeitig müssen \
        Anrainer vor Lärm geschützt werden.";
    let draft = "Anrainer brauchen Schutz vor Lärm. Bei Konzerten im Freien gilt in Österreich oft ein Richtwert von \
        100 dB(A).";
    let drafts = [("Österreich", draft)];
    let mut stub = Stub::entwuerfe(&drafts, draft, nein);
    let (result, _, found) = stub.absatz(para, &[]);
    assert_eq!(found, ["In Österreich", "bei Konzerten", "im Freien"]);
    assert!(stub.aufrufe.borrow()[0][1].content.contains(
        "Diese Einschränkungen müssen erhalten bleiben: In Österreich; bei Konzerten; im Freien"
    ));
    assert!(result.contains("100 dB(A)"));
    assert!(h::warnings(para, "Kurz. Anders.", Some(&found), false)
        .contains("Einschränkung fehlt: In Österreich; bei Konzerten; im Freien"));
}

#[test]
fn satz_mit_floskel_wird_einzeln_repariert() {
    let para = "Die Technik hilft den Veranstaltern bei der Planung sehr. Sie senkt außerdem die laufenden Kosten \
        deutlich.";
    let draft = "Die Technik spielt eine zentrale Rolle bei der Planung der Veranstalter. Deutlich niedriger fallen \
        außerdem die laufenden Kosten aus.";
    let drafts = [("Technik", draft)];
    let mut stub = Stub::entwuerfe(&drafts, draft, |_| {
        "Den Veranstaltern nimmt die Technik bei der Planung viel Arbeit ab.".into()
    });
    let (result, extra, _) = stub.absatz(para, &[]);
    assert!(!result.contains("spielt eine") && result.contains("nimmt die Technik") && extra >= 1);
    let calls = stub.aufrufe.borrow();
    let reparatur = calls
        .iter()
        .find(|c| c[0].content == REPAIR_SYSTEM)
        .unwrap();
    assert!(reparatur[1].content.contains("Vermeide diese Wendungen"));
    assert!(reparatur[1].content.contains("spielt eine"));
    assert!(
        warnungen(para, "Das spielt eine große Rolle für alle hier.")
            .contains("Floskel: \"spielt eine … Rolle\"")
    );
}

#[test]
fn reparatur_wird_nur_bei_verbesserung_angenommen() {
    let source = "Es kamen 50.000 Gäste nach Wien (vgl. Hofer 2019, S. 112). Die Stimmung war gut.";
    let sentence = v(&["Somit kamen 50.000 Gäste nach Wien (vgl. Hofer 2019, S. 112)."]);
    for bad in [
        "Viele Gäste kamen nach Wien (vgl. Hofer 2019, S. 112).", // Zahl verloren
        "Es kamen 50.000 Gäste nach Wien.",                       // Quelle verloren
        "Es kamen 50.000 Gäste und 300 Helfer nach Wien (vgl. Hofer 2019, S. 112).", // Zahl erfunden
        "Somit reisten 50.000 Gäste nach Wien an (vgl. Hofer 2019, S. 112).", // Floskel noch da
    ] {
        let mut stub = Stub::neu(|_| bad.into());
        assert_eq!(
            stub.reparieren(source, &sentence),
            (sentence.clone(), 0),
            "{bad}"
        );
    }
    let better = "Nach Wien reisten 50.000 Gäste an (vgl. Hofer 2019, S. 112).";
    assert_eq!(
        Stub::neu(|_| better.into()).reparieren(source, &sentence),
        (v(&[better]), 1)
    );
}

#[test]
fn satz_probleme() {
    let source = "Das Personal wird geschult. Die Verordnung erlaubt 2 Personen pro Quadratmeter.";
    let issues = h::sentence_issues(
        source,
        "Das Personal wird geschult, obwohl das eine entscheidende Rolle spielt.",
    );
    assert_eq!(issues.verknuepfung, ["obwohl"]);
    assert!(issues.floskel.contains(&"entscheidende rolle".to_string()));
    assert_eq!(
        h::sentence_issues(source, "Das Personal wird geschult."),
        Issues {
            woertlich: v(&["Das Personal wird geschult."]),
            ..Default::default()
        }
    );
    assert!(h::sentence_issues(source, "Geschult wird das gesamte Personal.").is_empty());
}

#[test]
fn streichen_ohne_modell() {
    let source = "Die Technik ist entscheidend für den Abend. LED senkt den Verbrauch um 60 %.";
    let streichen = |parts: &[&str], strict| h::drop_unfounded(source, &v(parts), strict);
    let parts = [
        "Entscheidend für den Abend ist die Technik.",
        "Das gilt für alle Bereiche.",
        "60 %.",
        "LED senkt den Verbrauch um 60 %.",
    ];
    assert_eq!(streichen(&parts, true), [parts[0], parts[3]]);
    assert_eq!(streichen(&parts, false), [parts[0], parts[2], parts[3]]);
    // Das Fragment trägt die einzige 60 %.
    let fragment = ["Entscheidend ist die Technik.", "60 %."];
    assert_eq!(streichen(&fragment, true), fragment);
    // Nie alles streichen.
    let fremd = ["Ganz andere Dinge passieren woanders."];
    assert_eq!(streichen(&fremd, true), fremd);
}

#[test]
fn fakten_garantie() {
    let source = "Die Technik ist wichtig für den Abend. Es kamen 50.000 Gäste nach Wien (vgl. Hofer 2019, S. 112). \
        LED senkt den Verbrauch um 60 %.";
    let originals = h::raw_sentences(source);
    let zurueck = |parts: &[&str]| h::restore_facts(source, &v(parts), false);
    let (lost, n) = zurueck(&[
        "Wichtig für den Abend ist die Technik.",
        "Viele Gäste kamen nach Wien.",
        "LED senkt den Verbrauch deutlich.",
    ]);
    assert_eq!(
        lost,
        [
            "Wichtig für den Abend ist die Technik.",
            &originals[1],
            &originals[2]
        ]
    );
    assert_eq!(n, 2);
    let (invented, _) = zurueck(&[
        "Wichtig ist die Technik.",
        "Nach Wien kamen 50.000 Gäste (vgl. Hofer 2019, S. 112).",
        "LED senkt den Verbrauch um 60 %, 21 Menschen starben.",
    ]);
    let text = invented.join(" ");
    assert!(h::added_facts(source, &text).is_empty() && h::missing_facts(source, &text).is_empty());
    let (moved, _) = zurueck(&[
        "Wichtig für den Abend ist die Technik (vgl. Hofer 2019, S. 112).",
        "Nach Wien kamen 50.000 Gäste.",
        "Um 60 % senkt LED den Verbrauch.",
    ]);
    let text = moved.join(" ");
    assert!(h::misplaced_citations(source, &text).is_empty());
    assert!(h::missing_citations(source, &text).is_empty());
    let fine = [
        "Wichtig für den Abend ist die Technik.",
        "Nach Wien kamen 50.000 Gäste (vgl. Hofer 2019, S. 112).",
        "Um 60 % senkt LED den Verbrauch.",
    ];
    assert_eq!(zurueck(&fine), (v(&fine), 0));
}

#[test]
fn garantie_fuer_aussagen_und_verknuepfungen() {
    let source = "Die Halle öffnet am frühen Abend ihre Türen. Die Helfer werden vorher gründlich eingewiesen. Die \
        Verordnung erlaubt 2 Personen pro Quadratmeter.";
    let (out, n) = h::restore_facts(
        source,
        &v(&[
            "Am frühen Abend öffnet die Halle ihre Türen.",
            "Die Verordnung erlaubt 2 Personen pro Quadratmeter.",
        ]),
        true,
    );
    assert!(out.contains(&h::raw_sentences(source)[1]) && n == 1);
    let linked = v(&[
        "Am frühen Abend öffnet die Halle ihre Türen.",
        "Gründlich eingewiesen werden die Helfer vorher, obwohl die Verordnung 2 Personen pro Quadratmeter erlaubt.",
    ]);
    let text = h::restore_facts(source, &linked, true).0.join(" ");
    assert!(!text.contains("obwohl") && h::missing_facts(source, &text).is_empty());
    assert_eq!(h::restore_facts(source, &linked, false), (linked, 0));
}

#[test]
fn ordnungszahl_und_relativsatz() {
    let text = "Die Technik im 20. Jahrhundert war neu. Das stimmt.";
    assert_eq!(h::sentences(text).len(), 2);
    assert_eq!(
        h::extract_qualifiers(
            "Üblich sind Laufzeiten, in denen Leistungen festgelegt werden, in kleinen Gemeinden."
        ),
        ["in kleinen Gemeinden"]
    );
}

#[test]
fn floskelwoerter_regelbasiert() {
    let src = "Des Weiteren spielen Gemeinschaften eine essenzielle Rolle beim Kaffee in Wien.";
    let fixed = h::strip_stock_words(src, src, &[]);
    assert_eq!(
        fixed,
        "Außerdem spielen Gemeinschaften eine große Rolle beim Kaffee in Wien."
    );
    let note = |s: &str| h::issue_score(&h::sentence_issues(src, s));
    assert!(note(&fixed) < note(src));
    // Zahlen und Quellen bleiben unberührt, ein Satz ohne Floskel bleibt gleich.
    let plain = "Der Umsatz stieg 2023 um 12 % (vgl. Berger 2021, S. 45).";
    assert_eq!(h::strip_stock_words(plain, plain, &[]), plain);
}

#[test]
fn floskelsatz_bekommt_zusaetzlichen_lockeren_versuch() {
    let src =
        "Gemeinschaften stellen einen Faktor dar. Kaffee verbindet Menschen in vielen Städten.";
    let sentence = "Gemeinschaften stellen einen Faktor dar.";
    let lang =
        "In vielen Städten sind Gemeinschaften ein Faktor, den Kaffee mit Menschen verbindet.";
    let run = |dritte: &str| {
        let mut n = 0;
        let mut stub = Stub::neu(|_| {
            n += 1;
            if n < 3 { "Nein." } else { dritte }.to_string()
        });
        let r = stub.reparieren(src, &v(&[sentence]));
        (r, stub.zahl())
    };
    let ((parts, done), anfragen) = run(lang);
    assert_eq!(anfragen, 3); // zwei normale Versuche plus ein lockerer für die Floskel
    assert!(!behaelt(src, sentence, lang)); // normal zu lang ...
    assert_eq!((parts, done), (v(&[lang]), 1)); // ... im lockeren Versuch erlaubt

    // Eine neue Verknüpfung ("weil") wird nie gegen eine andere Schwäche eingetauscht.
    let (r, _) =
        run("Gemeinschaften sind ein Faktor, weil Kaffee Menschen in vielen Städten verbindet.");
    assert_eq!(r, (v(&[sentence]), 0));
}

const HALLE: &str = "Die Halle öffnet am frühen Abend ihre Türen. Die Gäste suchen sich dann ihre Plätze. Die Musik \
    beginnt kurz darauf sehr leise. Die Technik prüft dabei noch die Anlage.";

fn halle_umgestellt() -> Vec<String> {
    v(&[
        "Am frühen Abend öffnet die Halle ihre Türen.",
        "Dann suchen sich die Gäste ihre Plätze.",
        "Kurz darauf beginnt sehr leise die Musik.",
        "Dabei prüft die Technik noch die Anlage.",
    ])
}

#[test]
fn rhythmus_schritt() {
    let parts = halle_umgestellt();
    let merged =
        "Kurz darauf beginnt sehr leise die Musik, und die Technik prüft dabei noch die Anlage.";
    let (out, n) = Stub::neu(|_| merged.into()).rhythmus(HALLE, &parts);
    assert!(n == 1 && out.len() == 3 && out.contains(&merged.to_string()));
    let schlecht =
        "Die Musik beginnt, obwohl die Technik noch die Anlage prüft und 40 Leute fehlen.";
    assert_eq!(
        Stub::neu(|_| schlecht.into()).rhythmus(HALLE, &parts),
        (parts, 0)
    );
    let varied = v(&[
        "Kurz gesagt.",
        "Am frühen Abend öffnet die Halle ihre Türen und die Gäste suchen sich in aller Ruhe ihre Plätze.",
        "Dann Musik.",
    ]);
    assert_eq!(
        Stub::neu(|_| schlecht.into()).rhythmus(HALLE, &varied),
        (varied, 0)
    );
}

#[test]
fn grund_verknuepfungen_und_teilen() {
    let source =
        "Das Savoy Theatre führte 1881 elektrisches Licht ein. Das Burgtheater folgte im Jahr 1888.";
    let linked = "Die Bühne wurde heller, da das Savoy Theatre 1881 elektrisches Licht einführte, denn das Burgtheater \
        folgte 1888.";
    assert_eq!(verknuepfungen(source, linked), ["denn", "da"]);
    assert_eq!(
        h::sentence_issues(source, linked).verknuepfung,
        ["denn", "da"]
    );
    assert!(verknuepfungen(
        source,
        "Da ist das Licht, und da war es schon 1881 und 1888."
    )
    .is_empty());
    let parts = v(&[
        "Elektrisches Licht veränderte nach und nach die Arbeit auf den großen Bühnen in ganz Europa sehr stark.",
        "Das Savoy Theatre in London führte 1881 als erstes Haus elektrisches Licht auf der ganzen Bühne ein, und das \
         Burgtheater in Wien folgte diesem Beispiel im Jahr 1888.",
    ]);
    let src =
        format!("{source} Elektrisches Licht veränderte die Arbeit auf den Bühnen in Europa.");
    let pieces = "Das Burgtheater in Wien folgte 1888. Das Savoy Theatre in London führte 1881 als erstes Haus \
        elektrisches Licht auf der ganzen Bühne ein.";
    let (out, n) = Stub::neu(|_| pieces.into()).rhythmus(&src, &parts);
    assert!(n == 1 && out.len() == 3);
    let fragment =
        "1888. Das Savoy Theatre führte 1881 Licht ein und das Burgtheater in Wien folgte.";
    assert_eq!(
        Stub::neu(|_| fragment.into()).rhythmus(&src, &parts),
        (parts, 0)
    );
}

#[test]
fn rhythmus_greift_mit_abstand_zur_schwelle() {
    let parts = v(&[
        "Eins zwei drei vier fünf sechs sieben acht neun zehn.",
        "Eins zwei drei vier fünf sechs sieben acht neun zehn elf.",
        "Eins zwei drei vier fünf sechs sieben acht neun zehn elf zwölf.",
    ]);
    let mut stub = Stub::neu(|_| "Nein.".into());
    stub.rhythmus(&parts.join(" "), &parts);
    assert!(stub.zahl() > 0); // Streuung weit unter 0,50: das Modell wird gefragt
}

#[test]
fn rhythmus_probiert_weiter_wenn_erster_versuch_scheitert() {
    let parts = halle_umgestellt();
    let mut n = 0;
    let mut stub = Stub::neu(|messages| {
        n += 1;
        if n == 1 {
            return "Die Musik beginnt, obwohl die Technik prüft.".into();
        }
        // die angefragten zwei Sätze, neutral verbunden
        let paar = &messages.last().unwrap().content;
        let s = h::raw_sentences(paar.split_once("Sätze: ").map_or(paar.as_str(), |(_, p)| p));
        let mut zweiter = s[1].chars();
        let anfang = zweiter.next().unwrap().to_lowercase();
        format!(
            "{}, und {anfang}{}",
            s[0].trim_end_matches('.'),
            zweiter.as_str()
        )
    });
    let (out, done) = stub.rhythmus(HALLE, &parts);
    assert!(done == 1 && stub.zahl() >= 2);
    assert!(out.len() == 3 && !out.iter().any(|p| p.contains("obwohl")));
    // Mehr als drei Anfragen gibt es nie.
    let mut stub = Stub::neu(|_| "Nein.".into());
    assert_eq!(stub.rhythmus(HALLE, &parts), (parts, 0));
    assert!(stub.zahl() <= 3);
}

// --- Emils Lauf vom 18.11.: faktisch sauber, aber Füllsätze, verlorene Abschwächungen und Verneinungen -----------

#[test]
fn emils_lauf_wird_erkannt() {
    let lesen = |p: &str| {
        let t = std::fs::read_to_string(projekt("werkzeuge").join(p)).unwrap();
        t.replace("\r\n", "\n")
    };
    let src = lesen("testtexte/1_nachhaltigkeit.txt");
    let src = src.split_once('\n').unwrap().1.trim();
    let out = lesen("pruefaelle/1_nachhaltigkeit_emil.txt");
    let out = out.trim();
    let (a, b) = (h::paragraphs(src), h::paragraphs(out));
    let alle = |f: &dyn Fn(&str, &str) -> Vec<String>| -> Vec<String> {
        a.iter().zip(&b).flat_map(|(a, b)| f(a, b)).collect()
    };
    assert_eq!(
        alle(&|a, b| h::missing_hedges(&h::extract_hedges(a), b)),
        ["deutlich", "häufig", "muss"]
    );
    assert!(alle(&h::missing_negations)[0].starts_with("Letztendlich zeigt sich"));
    assert!(
        alle(&h::dropped_statements)[0].starts_with("Wer Großveranstaltungen erfolgreich plant")
    );
    assert_eq!(h::filler_sentences(out), ["Sicherheit ist entscheidend."]);
    assert_eq!(
        h::echo_pairs(out),
        [(
            "Die Veranstaltungstechnik verbraucht viel Energie.".to_string(),
            "Licht-, Ton- und Videosysteme verbrauchen viel Strom.".to_string()
        )]
    );
    let habits = h::habits(out);
    for g in [
        "\"ein weiterer Punkt\"",
        "\"von großer Wichtigkeit\"",
        "zwei Hauptsätze nur mit Komma verbunden",
    ] {
        assert!(habits.contains(&g.to_string()), "{g}");
    }
    let warn = warnungen_streng(src, out);
    for teil in [
        "Abschwächung fehlt",
        "Verneinung fehlt",
        "Aussage fehlt",
        "Füllsatz",
    ] {
        assert!(warn.contains(teil), "{teil}");
    }
}

#[test]
fn abschwaechungen_und_modalverben() {
    assert_eq!(
        h::extract_hedges("In Österreich gilt häufig ein Richtwert. Wer plant, muss auswählen."),
        ["häufig", "muss"]
    );
    let fehlt = |hedge: &str, result: &str| h::missing_hedges(&v(&[hedge]), result);
    assert!(fehlt("häufig", "Oft gilt ein Richtwert.").is_empty()); // Synonym genügt
    assert!(fehlt("etwa", "rund 50.000 Gäste").is_empty());
    assert_eq!(
        fehlt("muss", "Man sollte Partner sorgfältig auswählen."),
        ["muss"]
    );
    assert_eq!(
        fehlt("häufig", "In Österreich liegt der Richtwert bei 100 dB(A)."),
        ["häufig"]
    );
    // Eine Reparatur, die "häufig" verliert, zählt nicht.
    let old = "In Österreich gilt häufig ein Richtwert von 100 dB(A) am Mischpult.";
    assert!(!behaelt(
        old,
        old,
        "In Österreich liegt der Richtwert am Mischpult bei 100 dB(A)."
    ));
    assert!(behaelt(
        old,
        old,
        "In Österreich liegt der Richtwert am Mischpult oft bei 100 dB(A)."
    ));
}

#[test]
fn verneinungen() {
    let src =
        "Gute Planung ersetzt keine Flexibilität. Professionelle Technik ist nicht mehr wegzudenken.";
    let keine = "Gute Planung ersetzt keine Flexibilität.";
    // Die Redewendung darf positiv umschrieben werden.
    assert_eq!(
        h::missing_negations(
            src,
            "Gute Planung ersetzt Flexibilität. Professionelle Technik gehört dazu."
        ),
        [keine]
    );
    assert!(h::missing_negations(
        src,
        "Flexibilität ersetzt gute Planung nicht. Technik gehört dazu."
    )
    .is_empty());
    assert!(!behaelt(src, keine, "Gute Planung ersetzt Flexibilität."));
}

#[test]
fn fuellsaetze_und_echos() {
    let text = "Die Sicherheit der Gäste hat Vorrang. Sicherheit ist entscheidend. Ein Konzept plant Fluchtwege.\n\n\
        Kurz gesagt: Das Konzept steht seit Mai. Die Halle fasst 2.000 Gäste.";
    assert_eq!(h::filler_sentences(text), ["Sicherheit ist entscheidend."]);
    assert!(!h::echo_pairs(
        "Die Technik verbraucht viel Energie. Die Systeme verbrauchen viel Strom."
    )
    .is_empty());
    assert!(
        h::echo_pairs("Die Technik verbraucht viel Energie. Die Halle fasst 2.000 Gäste.")
            .is_empty()
    );
    let parts = v(&[
        "Die Sicherheit der Gäste hat Vorrang.",
        "Sicherheit ist entscheidend.",
        "Ein Konzept plant Fluchtwege.",
    ]);
    assert_eq!(
        h::drop_unfounded(&parts.join(" "), &parts, true),
        [&*parts[0], &*parts[2]]
    );
}

#[test]
fn kommasatz() {
    assert!(h::comma_splice(
        "LED senkt den Verbrauch um etwa 60 %, technische Innovationen können Emissionen senken."
    ));
    assert!(!h::comma_splice(
        "Diese weite, blühende Natur ist der rechte Tempel."
    ));
    assert!(!h::comma_splice(
        "Die Gäste, die Tickets haben, dürfen hinein."
    ));
}

#[test]
fn fehlende_aussage_abschwaechung_und_verneinung_kommen_zurueck() {
    let src = "In Österreich gilt häufig ein Richtwert von 100 dB(A). Wer Festivals plant, muss sich intensiv mit \
        Lärmschutz auseinandersetzen. Gute Planung ersetzt keine Flexibilität.";
    let parts = v(&[
        "In Österreich liegt der Richtwert bei 100 dB(A).",
        "Gute Planung ersetzt Flexibilität.",
    ]);
    let (out, n) = h::restore_facts(src, &parts, true);
    let text = out.join(" ");
    assert!(n >= 3);
    for teil in ["häufig", "auseinandersetzen", "keine Flexibilität"] {
        assert!(text.contains(teil), "{teil}");
    }
    assert!(h::missing_facts(src, &text).is_empty());
}

#[test]
fn erfundene_quellen_teilsaetze_und_verneinungen() {
    let src =
        "Die Anforderungen haben sich in den letzten Jahren deutlich verschärft (vgl. Berger 2021, S. 45).";
    let out = "Die Anforderungen haben sich zuletzt merklich verschärft (vgl. Berger 2021, S. 45), und es gibt keine \
        Belege für einen Zusammenhang (vgl. [Smith, 2020]).";
    assert_eq!(h::invented_citations(src, out), ["(vgl. [Smith, 2020])"]);
    assert!(h::strip_placeholders(out).ends_with("Zusammenhang."));
    assert_eq!(
        h::unsupported_clauses(src, out),
        ["und es gibt keine Belege für einen Zusammenhang"]
    );
    assert_eq!(h::added_negations(src, out), [out]);
    let issues = h::sentence_issues(src, out);
    assert!(!issues.unbelegt.is_empty() && h::issue_score(&issues) >= 6);
    assert!(h::repair_request(out, &issues).contains("lass sie weg"));
    // Eine Reparatur darf keine Quelle und keine Verneinung erfinden.
    assert!(!behaelt(
        src,
        src,
        "Die Anforderungen sind nicht mehr dieselben (vgl. Berger 2021, S. 45)."
    ));
    // "weder … noch" für "nicht mehr" ist keine neue Verneinung.
    assert!(h::added_negations(
        "Fördermittel reichen in Städten nicht mehr aus.",
        "Fördermittel reichen nicht, weder in Städten noch auf dem Land."
    )
    .is_empty());
    let warn = warnungen_streng(src, out);
    for teil in [
        "Quelle erfunden",
        "Teilsatz ohne Grundlage",
        "Verneinung dazugekommen",
    ] {
        assert!(warn.contains(teil), "{teil}");
    }
}

#[test]
fn doppelte_haelfte_und_klammerreste() {
    let sentence = "Welche Folgen eine unzureichende Planung haben kann, wurde durch die Ereignisse bei der Loveparade \
        am 24.07.2010 in Duisburg deutlich und die Ereignisse bei der Loveparade am 24.07.2010 in Duisburg zeigten die \
        Konsequenzen mangelnder Planung (vgl. Schmidt 2015, S. 78).";
    let merged = h::merge_doubled(sentence);
    assert!(merged.ends_with("in Duisburg deutlich (vgl. Schmidt 2015, S. 78)."));
    assert_eq!(merged.matches("Loveparade").count(), 1);
    let plain = "Die Halle öffnet um 18 Uhr und die Band spielt ab 20 Uhr.";
    assert_eq!(h::merge_doubled(plain), plain);
    assert_eq!(
        h::strip_stray_parens("Balance finden.", "eine Balance (die) zu finden."),
        "eine Balance zu finden."
    );
    let led = "Licht (LED) spart.";
    assert_eq!(h::strip_stray_parens(led, led), led);
}

#[test]
fn reparatur_behaelt_die_aussage() {
    let source = "Veranstalter stehen nicht nur vor ökonomischen, sondern auch vor ökologischen und sozialen \
        Herausforderungen. Besucher erwarten zunehmend verantwortungsvolle Events. Ein Festival hat 50.000 Gäste.";
    let old = &h::raw_sentences(source)[0];
    let besucher = "Besucher erwarten zunehmend verantwortungsvolle Events.";
    // Ein anderer Satz desselben Absatzes ist keine Reparatur.
    assert!(!behaelt(source, old, besucher));
    // Zahlen aus anderen Sätzen dürfen nicht hereinwandern.
    assert!(!behaelt(
        source,
        besucher,
        "Bei 50.000 Gästen erwarten Besucher zunehmend verantwortungsvolle Events."
    ));
    assert!(behaelt(
        source,
        old,
        "Ökonomische, ökologische und soziale Herausforderungen kommen auf Veranstalter zu."
    ));
}

#[test]
fn reparaturauftrag_und_wiederholungen() {
    let s = "Die Technik eröffnete neue Möglichkeiten (vgl. Huber 2015, S. 67).";
    let woertlich = Issues {
        woertlich: v(&[s]),
        ..Default::default()
    };
    let r = h::repair_request(s, &woertlich);
    assert!(r.contains("Diese Angaben bleiben wörtlich: (vgl. Huber 2015, S. 67)\n"));
    assert!(!r.contains("; 2015"));
    assert_eq!(
        h::strip_placeholders("Das prägte das Festivalformat (mit [Name])."),
        "Das prägte das Festivalformat."
    );
    let first = "Heute nutzen über 90 % der Bühnen in Deutschland und Österreich DMX-basierte Systeme (vgl. VLB 2022, \
        S. 14).";
    let echo = "Diese Systeme werden heutzutage in Deutschland und Österreich verwendet.";
    assert_eq!(h::drop_unfounded(first, &v(&[first, echo]), true), [first]);
}

#[test]
fn pflichtliste_als_anhaengsel() {
    assert_eq!(
        h::strip_list_echo(
            "Technik und Gesellschaft hingen zusammen (vgl. Müller 2018, S. 23); 20."
        ),
        "Technik und Gesellschaft hingen zusammen (vgl. Müller 2018, S. 23)."
    );
    assert_eq!(
        h::strip_list_echo(
            "Die Technik eröffnete Möglichkeiten (vgl. Huber 2015, S. 67); 2015; 67."
        ),
        "Die Technik eröffnete Möglichkeiten (vgl. Huber 2015, S. 67)."
    );
    let real = "Die Halle war voll; die Gäste tanzten bis zum Morgen.";
    assert_eq!(h::strip_list_echo(real), real);
    assert_eq!(
        h::clean_reply("Satz: Licht kam 1881 auf; 1881."),
        "Licht kam 1881 auf."
    );
}

#[test]
fn klammer_echo_wiederholung_und_umgestellte_verneinung() {
    let src = "Letztendlich zeigt sich: Technischer Fortschritt und künstlerische Gestaltung sind keine Gegensätze, \
        sondern bedingen einander.";
    let out = "Technischer Fortschritt und künstlerische Gestaltung bedingen sich gegenseitig. Diese Wechselwirkung \
        beweist, dass sie keine Gegensätze sind (so dass sich zeigt, dass sie keine Gegensätze sind). Technik und \
        künstlerische Gestaltung beeinflussen sich gegenseitig.";
    assert!(h::missing_negations(src, out).is_empty());
    let parts = h::raw_sentences(out);
    assert_eq!(
        h::strip_stray_parens(src, &parts[1]),
        "Diese Wechselwirkung beweist, dass sie keine Gegensätze sind."
    );
    assert!(verknuepfungen(src, out).contains(&"so dass".to_string()));
    assert_eq!(h::drop_repeats(&parts), parts[..2]);
    // Klammern aus dem Original bleiben.
    let keep = "Die Halle (ein ehemaliger Lokschuppen am Stadtrand) fasst viele Gäste.";
    assert_eq!(h::strip_stray_parens(keep, keep), keep);
}

// --- Zitate, Quellenangaben, Zuschreibungen, Dateien -------------------------------------------------------------

fn docx(pfad: &std::path::Path, absaetze: &[&str]) {
    let body: String = absaetze
        .iter()
        .map(|p| format!("<w:p><w:r><w:t xml:space=\"preserve\">{p}</w:t></w:r></w:p>"))
        .collect();
    let mut z = zip::ZipWriter::new(std::fs::File::create(pfad).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("[Content_Types].xml", o).unwrap();
    z.write_all(
        b"<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>",
    )
    .unwrap();
    z.start_file("word/document.xml", o).unwrap();
    write!(
        z,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><w:document \
         xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}</w:body></w:document>"
    )
    .unwrap();
    z.finish().unwrap();
}

/// Kleinste gültige PDF mit Text.
fn pdf(pfad: &std::path::Path, zeilen: &[&str]) {
    let text: Vec<String> = zeilen.iter().map(|z| format!("({z}) Tj T*")).collect();
    let strom = format!("BT /F1 11 Tf 50 750 Td 14 TL {} ET", text.join(" "));
    let teile = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"
            .into(),
        format!("<< /Length {} >>\nstream\n{strom}\nendstream", strom.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    let (mut out, mut stellen) = (String::from("%PDF-1.4\n"), String::new());
    for (i, t) in teile.iter().enumerate() {
        stellen += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{t}\nendobj\n", i + 1);
    }
    let (xref, n) = (out.len(), teile.len() + 1);
    out += &format!("xref\n0 {n}\n0000000000 65535 f \n{stellen}");
    out += &format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF");
    std::fs::write(pfad, out).unwrap();
}

#[test]
fn absaetze_an_einfachen_umbruechen_und_ueberschriften() {
    let text = "2 Ursprünge: Von Japan nach Europa\nDie Bühne ist jung. Sie kam spät.\n2.1 Vorformen in der Antike\n\
        Ein Satz läuft\nüber zwei Zeilen weiter.\n\nNeuer Absatz hier.";
    let (blocks, seps) = h::split_blocks(text);
    assert_eq!(
        blocks,
        [
            "2 Ursprünge: Von Japan nach Europa",
            "Die Bühne ist jung. Sie kam spät.",
            "2.1 Vorformen in der Antike",
            "Ein Satz läuft über zwei Zeilen weiter.",
            "Neuer Absatz hier."
        ]
    );
    assert_eq!(seps, ["\n", "\n", "\n", "\n\n", ""]);
    assert!(h::is_heading("2.5 Quellenkritik") && !h::is_heading("Die Bühne ist jung."));
}

#[test]
fn quellenangaben_in_allen_formen() {
    let text = "A (Hendrickson und Buckhurst, 2013, S. 359). B (vgl. Britannica Editors, o. J.). C (vgl. Koch, 1993, \
        S. 31; Semper, 1904, S. 323 f.). D (vgl. Tsuboi, 2002, S. 208 und S. 211 f.). E (Brockett et al., 2010, S. 200).";
    assert_eq!(CITATION.findall(text).len(), 5);
    for plain in [
        "Osaka (Kadoza) baute",
        "in den Jahren (1715 bis 1735)",
        "Namiki (1758)",
        "(vgl. Koch, 1993, S. 359. Bei",
    ] {
        assert!(CITATION.findall(plain).is_empty(), "{plain}");
    }
}

#[test]
fn platzhalter_hin_und_zurueck() {
    let text = "Grösel schreibt, eine Drehscheibe biete „eine sehr einfache Möglichkeit zur Verwandlung“ (Grösel, 2007, \
        S. 94). Britannica stimmt zu (vgl. Britannica Editors, o. J.).";
    let (masked, mapping) = h::protect(text);
    assert!(!masked.contains('„') && !masked.contains("Grösel, 2007") && mapping.len() == 3);
    assert_eq!(h::unprotect(&masked, &mapping), text);
    assert_eq!(
        h::normalize_tokens("x [Qa] und ⟦ Zb ⟧", Some(&Vec::new())),
        "x ⟦Qa⟧ und ⟦Zb⟧"
    );
    assert_eq!(
        h::normalize_tokens(
            "biete „eine sehr einfache Möglichkeit zur Verwandlung“",
            Some(&mapping)
        ),
        "biete ⟦Za⟧"
    );
}

#[test]
fn zitate_und_quellen_bleiben_zeichengenau() {
    let para = "Hendrickson und Buckhurst bezeichnen das Drehen von Szenerie als „relatively recent introduction into \
        Western set design“ (Hendrickson und Buckhurst, 2013, S. 359). Grösel beschreibt den Nutzen technisch: Eine \
        Drehscheibe biete „eine sehr einfache Möglichkeit zur Verwandlung des Bühnenbildes“ (Grösel, 2007, S. 94).";
    let mut woertlich = QUOTE.findall(para);
    woertlich.extend(CITATION.findall(para));
    assert_eq!(woertlich.len(), 4);
    for (entwurf, konjunktiv) in [
        // Modell 1: verbiegt die Platzhalter leicht, behält sie aber.
        (
            "Als ⟦Za⟧ [Qa] bezeichnen Hendrickson und Buckhurst das Drehen von Szenerie. Technisch beschreibt Grösel \
             den Nutzen so: Eine Drehscheibe biete ⟦Zb⟧ ⟦Qb⟧.",
            false,
        ),
        // Modell 2: übersetzt das Zitat und lässt die Quelle weg, also kommen die Originalsätze zurück.
        (
            "Hendrickson und Buckhurst nennen das Drehen eine relativ neue Einführung. Grösel sagt, die Drehscheibe \
             bietet eine einfache Möglichkeit.",
            true,
        ),
    ] {
        let drafts = [("Drehen", entwurf)];
        let (out, _, _) = Stub::entwuerfe(&drafts, "", nein).absatz(para, &[]);
        for w in &woertlich {
            assert!(out.contains(w), "{w} fehlt in: {out}");
        }
        assert!(!konjunktiv || out.contains("biete „"));
    }
}

#[test]
fn zuschreibung_und_konjunktiv() {
    let src = "Grösel beschreibt den Nutzen: Eine Drehscheibe biete eine einfache Verwandlung (Grösel, 2007, S. 94). \
        Nach Koch bestand sie aus 16 Segmenten (vgl. Koch, 1993, S. 32).";
    assert_eq!(
        h::author_names(src),
        BTreeSet::from(["Grösel".to_string(), "Koch".to_string()])
    );
    let lost = "Eine Drehscheibe bietet eine einfache Verwandlung (Grösel, 2007, S. 94). Sie bestand aus 16 Segmenten \
        (vgl. Koch, 1993, S. 32).";
    assert_eq!(h::missing_attributions(src, lost, None).len(), 2);
    assert_eq!(
        h::missing_subjunctive(src, lost),
        [&*h::raw_sentences(src)[0]]
    );
    let kept = "Den Nutzen beschreibt Grösel so: Eine Drehscheibe biete eine einfache Verwandlung (Grösel, 2007, \
        S. 94). Sie bestand nach Koch aus 16 Segmenten (vgl. Koch, 1993, S. 32).";
    assert!(h::missing_attributions(src, kept, None).is_empty());
    assert!(h::missing_subjunctive(src, kept).is_empty());
    let out = h::restore_facts(src, &h::raw_sentences(lost), true)
        .0
        .join(" ");
    assert!(out.contains("Grösel beschreibt") && out.contains("Nach Koch"));
}

#[test]
fn hinweise_zum_original() {
    let text = "Sie gerieten in Vergessenheit (vgl. Hendrickson und Buckhurst, 2013, S. 359. Bei Leonardo gehen die \
        Angaben auseinander. Brockett et al. datieren seinen Entwurf auf 1496 (vgl. Brockett et al., 2010, S. 200). \
        Brockett et al. datieren seinen Entwurf auf 1496 (vgl. Brockett et al., 2010, S. 200).";
    let hints = h::original_hints(text);
    for anfang in ["Klammer nicht geschlossen", "Satz wiederholt"] {
        assert!(hints.iter().any(|x| x.starts_with(anfang)), "{anfang}");
    }
    assert!(warnungen_streng(text, text).contains("Im Original"));
}

#[test]
fn dateien_lesen_und_quellen_pruefen() {
    let dir = ordner("dateien");
    let d = dir.join("literatur.docx");
    docx(
        &d,
        &[
            "Literaturverzeichnis",
            "Grösel, Bernhard (2007): Bühnentechnik. München.",
            "Koch, Anna (1993): Die Drehbühne. Diplomarbeit.",
        ],
    );
    assert!(docs::read_docx(&d)
        .unwrap()
        .contains("Grösel, Bernhard (2007)"));
    let p = dir.join("quelle.pdf");
    pdf(
        &p,
        &[
            "Turntables are a relatively recent intro-",
            "duction into Western set design.",
        ],
    );
    assert!(docs::read_document(&p)
        .unwrap()
        .contains("Western set design"));
    let t = dir.join("alt.txt");
    std::fs::write(&t, b"B\xfchne").unwrap();
    assert_eq!(docs::read_document(&t).unwrap(), "Bühne");
    assert!(docs::read_document(&dir.join("x.odt")).is_err());
    let sources = [
        docs::read_document(&d).unwrap(),
        docs::read_document(&p).unwrap(),
    ];
    let text = "Sie sei eine „relatively recent introduction into Western set design“ (Hendrickson und Buckhurst, 2013, \
        S. 359). Laut Grösel „ganz anders formuliert“ (Grösel, 2007, S. 94).";
    assert_eq!(
        h::quotes_not_in_sources(text, &sources),
        ["„ganz anders formuliert“"]
    );
    assert_eq!(
        h::citations_not_in_sources(text, &sources),
        ["Hendrickson und Buckhurst, 2013, S. 359"]
    );
    assert!(h::source_hints(text, &sources)
        .starts_with("Quellen-Check: Zitat nicht in den Quellen gefunden"));
    assert_eq!(h::source_hints(text, &[]), "");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn abkuerzungen_in_quellenangaben() {
    let text = "Wien 1708 (vgl. Stadtarchiv Wien, o. J.). Danach kam mehr. Er war bei Koyo Seiko Co., Ltd. in Osaka \
        tätig.";
    assert_eq!(h::raw_sentences(text).len(), 3);
    assert!(h::fragments(text).is_empty());
}

#[test]
fn lange_absaetze_werden_stueckweise_umgeschrieben() {
    let saetze: Vec<String> = (0..9)
        .map(|i| {
            format!("Satz {i} sagt etwas „mit einem Zitat. Und Punkt“ (vgl. Koch, 1993, S. {i}).")
        })
        .collect();
    let stuecke = h::chunks(&saetze.join(" "));
    let zahl: Vec<usize> = stuecke
        .iter()
        .map(|s| h::raw_sentences(&h::protect(s).0).len())
        .collect();
    assert_eq!(zahl, [3, 3, 3]);
    assert_eq!(stuecke.join(" "), saetze.join(" ")); // nichts verloren, kein Zitat zerschnitten
    let kurz = "Kurz. Auch kurz. Noch einer.";
    assert_eq!(h::chunks(kurz), [kurz]);
}

#[test]
fn doppelte_quellenangabe_faellt_weg() {
    assert_eq!(
        h::dedupe_tokens(&v(&[
            "Koch nennt 1716 ⟦Qa⟧.",
            "Ein Beleg fehlt in unseren Quellen und ⟦Qa⟧.",
            "Sie waren einfach [⟦Qa⟧]."
        ])),
        [
            "Koch nennt 1716 ⟦Qa⟧.",
            "Ein Beleg fehlt in unseren Quellen.",
            "Sie waren einfach."
        ]
    );
    let gut = v(&["Kurz.", "Lang ⟦Qa⟧ und ⟦Qb⟧."]);
    assert_eq!(h::dedupe_tokens(&gut), gut);
}

#[test]
fn doppeltes_zitat_hinterlaesst_keine_luecke() {
    // Aus der Abnahme: "wobei es ab diesem Zeitpunkt in dieumbenannt wurde", "denn er betonte."
    let teile = v(&[
        "Das Büro heißt ⟦Za⟧.",
        "Später wurde es in die ⟦Za⟧ umbenannt.",
        "Es ging um Kraft, denn er betonte ⟦Za⟧.",
    ]);
    assert_eq!(h::dedupe_tokens(&teile), teile);
    assert_eq!(
        h::dedupe_tokens(&v(&["Koch nennt 1716 ⟦Qa⟧.", "Tsuboi ⟦Qa⟧ nennt 1758."])),
        ["Koch nennt 1716 ⟦Qa⟧.", "Tsuboi nennt 1758."]
    );
}

#[test]
fn punkt_mitten_im_satz_trennt_nicht() {
    // Aus der Abnahme: Der Satzanfang mit "J." oder "Mehmed II." fiel als Satzrest weg.
    let text = "J. hingegen wählt den Titel. Nachdem Mehmed II. am 29. Mai 1453 kam, floh E. T. A. Müller. Über das Web \
        2. reden sie.";
    assert_eq!(
        h::raw_sentences(text),
        [
            "J. hingegen wählt den Titel.",
            "Nachdem Mehmed II. am 29. Mai 1453 kam, floh E. T. A. Müller.",
            "Über das Web 2. reden sie."
        ]
    );
    assert_eq!(h::sentences(text).len(), 3);
    assert!(h::fragments(text).is_empty());
}

#[test]
fn zitat_wird_nicht_nacherzaehlt() {
    let mapping = zuordnung(&[
        (
            "⟦Za⟧",
            "„eine sehr einfache Möglichkeit zur Verwandlung des Bühnenbildes“",
        ),
        ("⟦Qa⟧", "(Grösel, 2007, S. 94)"),
    ]);
    let satz = "Eine Drehscheibe biete ⟦Za⟧ ⟦Qa⟧, was sie zu einer sehr einfachen Möglichkeit zur Verwandlung des \
        Bühnenbildes macht.";
    assert_eq!(
        h::strip_quote_echo(&v(&[satz]), &mapping),
        ["Eine Drehscheibe biete ⟦Za⟧ ⟦Qa⟧."]
    );
    let anders =
        "Eine Drehscheibe biete ⟦Za⟧ ⟦Qa⟧, wobei Reinhardt sie später künstlerisch einsetzte.";
    assert_eq!(h::strip_quote_echo(&v(&[anders]), &mapping), [anders]);
}

#[test]
fn wiederholung_mit_schon_genannter_quelle_faellt_weg() {
    let teile = v(&[
        "Brockett et al. datieren Leonardos Entwurf für Danae auf 1496 ⟦Qa⟧.",
        "Leonardos Entwurf für Danae datieren Brockett et al. auf 1496 ⟦Qa⟧.",
        "Leonardos Entwurf für Danae datieren Brockett et al. ebenfalls auf 1496 ⟦Qb⟧.",
    ]);
    // Die eigene Quelle ⟦Qb⟧ bleibt, sie steht im Original.
    assert_eq!(h::drop_repeats(&teile), [&*teile[0], &*teile[2]]);
}

#[test]
fn kaputte_platzhalter_kommen_nie_in_den_text() {
    let m = zuordnung(&[("⟦Qa⟧", "(vgl. A, 2000)"), ("⟦Qb⟧", "(vgl. B, 2001)")]);
    let src = "Er nennt 1758 auf S. 207 ⟦Qa⟧. Sugino wird zitiert ⟦Qb⟧.";
    assert_eq!(
        h::strip_token_debris(
            src,
            "Er nennt 1758 auf S. 207 [207. Sugino wird zitiert [⟧Za⟧ ⟦Zc⟧ [⟦Qa⟧] ⟦Qb⟧.",
            &m
        ),
        "Er nennt 1758 auf S. 207. Sugino wird zitiert ⟦Qa⟧ ⟦Qb⟧."
    );
    assert_eq!(
        h::strip_token_debris(src, "Semper notierte 1904 [⟧ und [⟧Za⟦] ⟦Qa⟧ ⟦Qb⟧.", &m),
        "Semper notierte 1904 und ⟦Qa⟧ ⟦Qb⟧."
    );
}

#[test]
fn gehaeufte_quellen_werden_erkannt() {
    let src = "Koch nennt 1716 ⟦Qa⟧, Tsuboi 1758 ⟦Qb⟧. Beide bestätigen 1896 ⟦Qc⟧ ⟦Qd⟧.";
    let gehaeuft = "Koch nennt 1716, Tsuboi 1758 ⟦Qa⟧ ⟦Qb⟧.";
    let gut = "1896 bestätigen beide ⟦Qc⟧ ⟦Qd⟧.";
    assert!(h::clumped_citations(src, gehaeuft) && !h::clumped_citations(src, gut));
    let (parts, _) = h::restore_facts(src, &v(&[gehaeuft, gut]), false);
    assert_eq!(parts[0], "Koch nennt 1716 ⟦Qa⟧, Tsuboi 1758 ⟦Qb⟧.");
}

#[test]
fn zitat_steht_nur_einmal_und_ohne_vorgesagten_text() {
    assert_eq!(
        h::dedupe_tokens(&v(&[
            "Arnold und Pech nennen sie ⟦Za⟧ ⟦Qa⟧.",
            "Das fasst dieses Kapitel zusammen ⟦Za⟧."
        ])),
        [
            "Arnold und Pech nennen sie ⟦Za⟧ ⟦Qa⟧.",
            "Das fasst dieses Kapitel zusammen."
        ]
    );
    assert_eq!(
        h::strip_quote_echo(
            &v(&["Sie zählen andere Bauarten als erste Versenkung ⟦Za⟧."]),
            &zuordnung(&[("⟦Za⟧", "„erste Versenkung“")])
        ),
        ["Sie zählen andere Bauarten als ⟦Za⟧."]
    );
}

// --- Ganzes Dokument: Deckblatt, Verzeichnisse, Platzhalter, Literatur (aus einem Echtlauf nachgebaut) -----------

const DOKUMENT: &str = "Musterhochschule Linz\nProjektarbeit, Wintersemester 2026/2027\nDer Verfolgerscheinwerfer\n\
    1 Seite, nicht nummeriert. Dieses Blatt zeigt Titel, Namen und Abgabedatum und wird am Ende ausgefüllt.\n\n\
    Inhaltsverzeichnis\n1 Einleitung\t3\n2 Ursprünge\t4\nA Literaturverzeichnis\t9\nLiteratur\t10\nB Anhang\t11\n\n\
    1 Einleitung\n\
    Die Arbeit untersucht, wie sich Lichtquelle und Bedienung des Scheinwerfers verändert haben. Sie folgt einem klaren Aufbau.\n\
    2 Ursprünge\n\
    Weidner verweist auf Kerzenspiegel im Barocktheater und ordnet sie nur als Vorstufe ein (vgl. Weidner, 2006, S. 55). \
    Tanaka datiert den ersten Scheinwerfer auf 1837 (vgl. Tanaka, 2008, S. 91).\n\
    3 Steuerung\n3.1 [frei]\n[Text]\n4 Fazit [Gemeinsam. Antwort auf die Forschungsfrage.]\n\
    A Literaturverzeichnis\nLiteratur\n\
    Okonkwo, Ada (1999): Lichtführung im Theater, Diplomarbeit, Universität Wien\n\
    Tanaka, Hiro (2008): Early Electric Followspots, in: Journal of Theatre Engineering, Jg. 12, S. 88–97\n\
    Weidner, Karl (2006): Beleuchtung der Bühne, 3. Auflage, Berlin: Technikverlag\n\
    Internetquellen\n\
    Lexikon der Bühne (o. J.): Verfolger, https://example.org/verfolger, 16.11.2026 [Abrufdatum auf den Tag des Screenshots setzen.]\n\
    B Anhang [Screenshots der Internetquellen mit sichtbarer URL und Abrufdatum.]";

#[test]
fn verzeichnisse_und_platzhalter_sind_geschuetzt() {
    let bloecke = h::split_blocks(DOKUMENT).0;
    let geschuetzt = h::protected_blocks(&bloecke);
    let stelle = |b: &str| {
        bloecke
            .iter()
            .position(|x| x == b)
            .unwrap_or_else(|| panic!("{b} fehlt"))
    };
    let offen: Vec<&String> = bloecke
        .iter()
        .enumerate()
        .filter(|(i, b)| !geschuetzt.contains(i) && h::needs_rewrite(b))
        .map(|(_, b)| b)
        .collect();
    assert_eq!(offen.len(), 2);
    assert!(offen[0].starts_with("Die Arbeit untersucht"));
    assert!(offen[1].starts_with("Weidner verweist"));
    // Literatureinträge ohne Satzpunkt kleben nicht zu einem Absatz zusammen.
    assert_eq!(bloecke.iter().filter(|b| ENTRY.matches_start(b)).count(), 4);
    stelle("Okonkwo, Ada (1999): Lichtführung im Theater, Diplomarbeit, Universität Wien");
    for b in [
        "[Text]",
        "3.1 [frei]",
        "4 Fazit [Gemeinsam. Antwort auf die Forschungsfrage.]",
        "Musterhochschule Linz",
    ] {
        assert!(geschuetzt.contains(&stelle(b)), "{b}");
    }
    // Das Inhaltsverzeichnis verschluckt den Text danach nicht.
    assert!(!geschuetzt.contains(&stelle(offen[0])));
}

#[test]
fn dokument_wird_nur_im_fliesstext_umgeschrieben() {
    let mut stub = Stub::neu(|_| {
        "Ein ganz anderer Satz zu dieser Sache. Dazu kommt noch ein zweiter Satz.".into()
    });
    let out = stub
        .lauf(1, |r| {
            pipeline::humanize_checked(r, DOKUMENT, "Akademisch", &[], 1, &mut |_, _| {})
        })
        .text;
    let bloecke = h::split_blocks(DOKUMENT).0;
    for i in h::protected_blocks(&bloecke) {
        assert!(out.contains(&bloecke[i]), "{}", bloecke[i]);
    }
    assert_eq!(out.matches('\n').count(), DOKUMENT.matches('\n').count()); // Zeilenstruktur bleibt
    let calls = stub.aufrufe.borrow();
    assert!(!calls.is_empty());
    for m in calls.iter().flatten().filter(|m| m.role == "user") {
        for w in ["Okonkwo", "Lexikon der Bühne", "Wintersemester"] {
            assert!(!m.content.contains(w), "{w}");
        }
    }
}

#[test]
fn text_ohne_verzeichnisse_wird_nicht_geschuetzt() {
    // Ohne Verzeichnis-Überschrift, ohne Platzhalter: nichts geschützt.
    let text = "Die Anlage läuft seit Jahren zuverlässig im Dauerbetrieb. Sie wird regelmäßig gewartet und geprüft.\n\
        2 Technik\nNoch ein Absatz.";
    assert!(h::protected_blocks(&h::split_blocks(text).0).is_empty());
    let lang = "Das Team prüft jede Leitung vor dem Aufbau gründlich und dokumentiert alle Ergebnisse in einer Liste, \
        wie der Hersteller es [sic] vorschreibt. Danach folgt die Abnahme durch die Bauleitung.";
    assert!(h::protected_blocks(&v(&[lang])).is_empty());
}

#[test]
fn doppelte_klammer_um_quellenangabe() {
    let m = zuordnung(&[
        ("⟦Qa⟧", "(vgl. Koch, 1993, S. 31)"),
        ("⟦Qb⟧", "(vgl. Semper, 1904, S. 320)"),
    ]);
    let ohne = h::normalize_tokens(
        "Premiere (vgl. ⟦Qa⟧), danach (vgl. ⟦Qa⟧; ⟦Qb⟧) und (⟦Qb⟧).",
        Some(&m),
    );
    assert!(!ohne.contains('('), "{ohne}");
    assert_eq!(
        h::unprotect("Premiere ⟦Qa⟧.", &m),
        "Premiere (vgl. Koch, 1993, S. 31)."
    );
    assert_eq!(
        h::fix_nested_citations(
            "A (vgl. (vgl. Koch, 1993, S. 31)) B (vgl. (vgl. Semper, 1904, S. 320); (vgl. Koch, 1993, S. 32))."
        ),
        "A (vgl. Koch, 1993, S. 31) B (vgl. Semper, 1904, S. 320); (vgl. Koch, 1993, S. 32)."
    );
}

#[test]
fn modell_darf_klammer_um_platzhalter_setzen() {
    let quelle = "Koch führt für Japan das Jahr 1716 an und betont, dass sie nicht der Münchner Scheibe entsprach (vgl. \
        Koch, 1993, S. 31 f.).";
    let antwort =
        "Koch nennt das Jahr 1716 (vgl. ⟦Qa⟧). Er betont den Unterschied zur Münchner Scheibe.";
    let (out, _, _) = Stub::neu(|_| antwort.into()).absatz(quelle, &[]);
    assert!(!out.contains("(vgl. (vgl."));
    assert_eq!(out.matches("(vgl. Koch, 1993, S. 31 f.)").count(), 1);
}

#[test]
fn anweisung_taucht_nicht_im_text_auf() {
    let satz = "Der Satz bleibt.";
    let woertlich = Issues {
        woertlich: v(&[satz]),
        ..Default::default()
    };
    let r = h::repair_request(satz, &woertlich);
    assert!(!r.contains("Vorlage") && r.contains("Erwähne diese Anweisung nicht"));
    let leck = "Grösel übernimmt fast wörtlich aus einer Vorlage seine Sicht auf die Drehscheibe.";
    assert_eq!(
        h::meta_talk("Grösel beschreibt den Nutzen der Drehscheibe.", leck),
        ["fast wörtlich", "Vorlage"]
    );
    assert!(h::meta_talk("Das Wort Vorlage steht im Original.", "Die Vorlage bleibt.").is_empty());
    assert!(!h::sentence_issues("Grösel beschreibt den Nutzen.", leck)
        .unbelegt
        .is_empty());
}

#[test]
fn bruchstueck_mit_bekannter_quelle_faellt_weg() {
    let brockett = "(vgl. Brockett et al., 2010, S. 200)";
    let kubalcik = "(vgl. Kubalcik, 2004, S. 89)";
    h::set_context(
        zuordnung(&[
            ("⟦Qa⟧", brockett),
            ("⟦Qb⟧", kubalcik),
            ("⟦Qc⟧", brockett),
            ("⟦Qd⟧", kubalcik),
        ]),
        Default::default(),
    );
    let teile = v(&[
        "Brockett et al. nennen 1496 ⟦Qa⟧, Kubalcik 1490 ⟦Qb⟧.",
        "Brockett et al ⟦Qc⟧ ⟦Qd⟧.",
    ]);
    assert_eq!(h::drop_unfounded("x", &teile, true), teile[..1]);
    assert_eq!(h::drop_unfounded("x", &teile, false), teile); // nur im akademischen Stil
    let neu = v(&[
        "Koch nennt das Jahr 1716 ⟦Qa⟧.",
        "Brockett et al. sehen das anders ⟦Qc⟧.",
    ]);
    assert_eq!(h::drop_unfounded("x", &neu, true), neu); // ein vollständiger Satz bleibt
    h::set_context(Vec::new(), Default::default());
}

#[test]
fn satz_der_nur_vorgaenger_zusammenfasst_faellt_weg() {
    let erster = "Tsuboi zitiert auf Seite 208 den Historiker Sugino, nach dem die Münchner Bühne von 1896 erst 128 \
        Jahre nach Shozos Verbesserung der Bühne entstand.";
    let echo =
        "Sugino datiert die Münchner Bühne auf 128 Jahre nach Shozos Verbesserung der Bühne.";
    assert_eq!(h::drop_repeats(&v(&[erster, echo])), [erster]);
    let mit_neuem = v(&[
        erster,
        "Sugino datiert die Münchner Bühne auf 1896, nicht auf 1768.",
    ]);
    assert_eq!(h::drop_repeats(&mit_neuem), mit_neuem); // trägt eine neue Zahl
}

#[test]
fn warnungen_pruefen_nur_umgeschriebene_absaetze() {
    let warnen = |a: &str, b: &str| h::warnings(a, b, Some(&[]), true);
    let kuerzer = "2.2 Die Drehbühne im japanischen Kabuki\nDie Entwicklung begann in Kyoto. Sie dauerte lange.";
    let quelle = format!(
        "{kuerzer}\nOkonkwo, Ada (1999): Lichtführung im Theater, Diplomarbeit, Universität Wien\n\
         B Anhang [Screenshots der Internetquellen mit sichtbarer URL und Abrufdatum.]"
    );
    let gleich = warnen(&quelle, &quelle);
    for w in ["doppelt im Satz", "Anhang", "Screenshots"] {
        assert!(!gleich.contains(w), "{w}");
    }
    // Überschrift plus erster Satz sind kein "Satz"; ein anderer Absatz mit anderer Blockzahl paart nicht falsch.
    assert!(!warnen(&quelle, kuerzer).contains("ohne Grundlage"));
    assert!(h::aligned_blocks(&quelle, kuerzer).len() >= 2);
}

#[test]
fn autorenpaar_bleibt_zusammen() {
    let quelle = "Hendrickson und Buckhurst bezeichnen das Drehen als junge Einführung (vgl. Hendrickson und Buckhurst, \
        2013, S. 359). Sie sehen darin einen Effekt.";
    let fehlt = |r: &str| h::missing_attributions(quelle, r, None);
    assert!(!fehlt(
        "Hendrickson sowie Buckhurst bezeichnen das Drehen als junge Einführung. Sie sehen darin einen Effekt."
    )
    .is_empty());
    assert!(fehlt(
        "Hendrickson und Buckhurst sehen das Drehen als junge Einführung. Sie sehen darin einen Effekt."
    )
    .is_empty());
}

#[test]
fn datum_wird_nicht_zum_erscheinungsjahr() {
    let quelle = "Koch führt für Japan das Jahr 1716 an. Kubalcik datiert es auf 1758.";
    assert_eq!(
        h::year_as_publication(
            quelle,
            "Kochs Werk von 1716 gehört zur ersten Kategorie, Kubalciks Schrift von 1758 zur zweiten."
        ),
        ["Werk von 1716", "Schrift von 1758"]
    );
    let alt = "Das Werk von 1716 ist alt.";
    assert!(h::year_as_publication(alt, alt).is_empty());
    assert!(h::warnings(
        quelle,
        "Kochs Werk von 1716 gilt. Kubalcik datiert es auf 1758.",
        Some(&[]),
        true
    )
    .contains("Jahr jetzt als Erscheinungsjahr"));
}
