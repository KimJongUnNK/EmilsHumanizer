//! Ollama-Attrappe für Oberflächen-Tests, Screenshots und den Netzwerk-Nachweis in CI.
//!
//! Spricht die Teile der Ollama-API, die der Humanizer nutzt: `/api/tags`, `/api/ps`, `/api/chat`, `/api/generate`,
//! `/api/pull` (mit Fortschritt als Strom) und `/api/delete`. Die Antworten auf `/api/chat` kommen aus dem
//! deterministischen Fehlermodell ([`crate::fehlermodell`]), also reproduzierbar und ohne echtes Sprachmodell. Lauscht
//! nur auf 127.0.0.1.

use std::io::{self, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::Duration;

use humanizer_core::pipeline::Msg;
use serde_json::{json, Value};

use crate::angaben::{Angaben, Fehler};
use crate::fehlermodell;
use crate::http::{self, Anfrage};
use crate::python::json_ascii;

pub const HILFE: &str = "Ollama ohne Modell nachstellen, antwortet mit absichtlichen Fehlern
Aufruf: werkzeuge ollama-attrappe [PORT]   (Standard 11434)

  ATTRAPPE_LEER=1      noch kein Modell installiert, für den Test der Einrichtung
  ATTRAPPE_PAUSE=0.5   bremst jede Antwort um so viele Sekunden";

pub struct Attrappe {
    modelle: Mutex<Vec<String>>,
    pause: Duration,
}

impl Attrappe {
    pub fn new(leer: bool, pause: Duration) -> Attrappe {
        let modelle = if leer {
            vec![]
        } else {
            vec!["gemma3:12b".to_string(), "gemma3:4b".to_string()]
        };
        Attrappe {
            modelle: Mutex::new(modelle),
            pause,
        }
    }

    fn aus_umgebung() -> Attrappe {
        let wert = |n: &str| std::env::var(n).unwrap_or_default();
        let pause = wert("ATTRAPPE_PAUSE").trim().parse().unwrap_or(0.0);
        Attrappe::new(
            !wert("ATTRAPPE_LEER").is_empty(),
            Duration::try_from_secs_f64(pause).unwrap_or_default(),
        )
    }

    fn modelle(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
        self.modelle.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn bedienen(&self, a: &Anfrage, s: &mut TcpStream) -> io::Result<()> {
        let body: Value = if a.koerper.is_empty() {
            json!({})
        } else {
            serde_json::from_slice(&a.koerper)?
        };
        let name = body["model"].as_str().unwrap_or("").to_string();
        let senden = |s: &mut TcpStream, code, v: Value| {
            http::antwort(s, code, "application/json", json_ascii(&v).as_bytes())
        };
        match (a.methode.as_str(), a.pfad.as_str()) {
            ("GET", pfad) => {
                let da = self.modelle().clone();
                // Geladen ist immer das erste.
                let anzahl = if pfad == "/api/ps" { 1 } else { da.len() };
                let liste: Vec<Value> =
                    da.iter().take(anzahl).map(|n| json!({"name": n})).collect();
                senden(s, 200, json!({"models": liste}))
            }
            ("DELETE", _) => {
                let vorher = self.modelle().len();
                self.modelle().retain(|m| *m != name);
                if self.modelle().len() < vorher {
                    senden(s, 200, json!({}))
                } else {
                    let fehler = format!("model '{name}' not found");
                    senden(s, 404, json!({"error": fehler}))
                }
            }
            ("POST", "/api/generate") => senden(s, 200, json!({"done": true})),
            ("POST", "/api/pull") => {
                http::kopf(s, 200, "application/x-ndjson", None)?;
                for fertig in (0..=100).step_by(5) {
                    let zeile = json!({"status": "pulling", "digest": "sha256:attrappe", "total": 100,
                                       "completed": fertig});
                    writeln!(s, "{}", json_ascii(&zeile))?;
                    s.flush()?;
                    std::thread::sleep(self.pause.max(Duration::from_millis(50)));
                }
                s.write_all(b"{\"status\":\"success\"}\n")?;
                let mut da = self.modelle();
                if !da.contains(&name) {
                    da.push(name);
                }
                Ok(())
            }
            ("POST", "/api/chat") => {
                std::thread::sleep(self.pause);
                let messages: Vec<Msg> = serde_json::from_value(body["messages"].clone())?;
                let text = fehlermodell::antwort(&messages);
                let antwort =
                    json!({"message": {"role": "assistant", "content": text}, "done": true});
                senden(s, 200, antwort)
            }
            _ => senden(s, 404, json!({"error": "unbekannt"})),
        }
    }
}

/// Attrappe auf einem freien Port in diesem Prozess; liefert die Adresse.
pub fn nebenher() -> io::Result<String> {
    let attrappe = Attrappe::new(false, Duration::ZERO);
    http::nebenher(move |a, s| attrappe.bedienen(a, s))
}

pub fn befehl(args: &[String]) -> Result<(), Fehler> {
    let a = Angaben::lesen(args, &[], &[])?;
    let port: u16 = match a.frei.as_slice() {
        [] => 11434,
        [p] => p
            .parse()
            .map_err(|_| Fehler::Angabe(format!("{p} ist kein Port")))?,
        _ => return Err(Fehler::Angabe("Nur ein Port, bitte".into())),
    };
    let lauscher = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("Port {port} auf 127.0.0.1 ist nicht frei: {e}"))?;
    let attrappe = Attrappe::aus_umgebung();
    http::bedienen(lauscher, move |a, s| attrappe.bedienen(a, s));
    Ok(())
}
