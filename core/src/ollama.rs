//! Ollama auf diesem Rechner: Modelle auflisten, laden, löschen, entladen, umschreiben. Meldungen wie die Python-Version.

use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::consts::{OLLAMA_CONTEXT, PREFERRED_MODEL};
use crate::net::{self, NetError};
use crate::pipeline::{Model, ModelError, Msg};
use crate::py;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OllamaError {
    Failed(String),
    Unreachable(String),
    NotInstalled(String),
    Cancelled(String),
}

impl OllamaError {
    pub fn message(&self) -> &str {
        match self {
            OllamaError::Failed(m)
            | OllamaError::Unreachable(m)
            | OllamaError::NotInstalled(m)
            | OllamaError::Cancelled(m) => m,
        }
    }
}

impl std::fmt::Display for OllamaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

const UNREACHABLE: &str = "Ollama läuft nicht. Starte die Ollama-App und dann den Humanizer neu.";

pub fn default_url() -> String {
    std::env::var("OLLAMA_URL").unwrap_or_else(|_| "http://localhost:11434".to_string())
}

/// Das Programm `ollama`. Direkt nach der Installation kennt der laufende Humanizer den neuen Suchpfad noch nicht,
/// deshalb zuerst der Standardordner.
pub(crate) fn program() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("Programs/Ollama/ollama.exe"))
        .filter(|p| p.is_file())
        .or_else(|| im_suchpfad(std::env::var_os("PATH")?))
}

/// Sucht `ollama` im Suchpfad, aber nicht neben der App: Dort liegen Downloads, und Windows nähme sonst die erste
/// `ollama.exe`, die neben dem Humanizer steht.
fn im_suchpfad(pfade: std::ffi::OsString) -> Option<std::path::PathBuf> {
    let eigener = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf));
    let name = if cfg!(windows) {
        "ollama.exe"
    } else {
        "ollama"
    };
    std::env::split_paths(&pfade)
        .filter(|d| d.is_absolute() && Some(d) != eigener.as_ref())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

#[derive(Clone, Debug)]
pub struct Ollama {
    pub url: String,
}

impl Ollama {
    pub fn new(url: &str) -> Ollama {
        Ollama {
            url: url.trim_end_matches('/').to_string(),
        }
    }

    fn request(
        &self,
        path: &str,
        payload: Option<Value>,
        timeout: u64,
        method: &str,
    ) -> Result<Value, OllamaError> {
        net::check_ollama_url(&self.url).map_err(OllamaError::Failed)?;
        let resp = net::request(
            method,
            &format!("{}{path}", self.url),
            &[("Content-Type", "application/json")],
            payload.as_ref(),
            Duration::from_secs(timeout),
            "Ollama",
        )
        .map_err(map_err)?;
        let body = resp
            .into_string()
            .map_err(|_| OllamaError::Unreachable(UNREACHABLE.into()))?;
        if py::strip(&body).is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_str(&body)
            .map_err(|e| OllamaError::Failed(format!("Ollama antwortet unverständlich ({e}).")))
    }

    /// Alle Modelle mit ihrer Größe in MB, auch die schnellen Fassungen.
    pub(crate) fn models_with_size(&self) -> Result<Vec<(String, u64)>, OllamaError> {
        let v = self.request("/api/tags", None, 5, "GET")?;
        Ok(v["models"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|m| {
                        let mb = m["size"].as_u64().unwrap_or(0) >> 20;
                        Some((m["name"].as_str()?.to_string(), mb))
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Die installierten Modelle, ohne die schnellen Fassungen.
    pub fn list_models(&self) -> Result<Vec<String>, OllamaError> {
        let alle = self.models_with_size()?.into_iter().map(|(n, _)| n);
        let mut names = ohne_schnelle(alle.collect());
        names.sort();
        Ok(names)
    }

    /// Modelfile und Quantisierung (etwa "Q4_K_M") eines Modells.
    pub(crate) fn modelfile(&self, name: &str) -> Result<(String, String), OllamaError> {
        let v = self.request("/api/show", Some(json!({"model": name})), 30, "POST")?;
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        Ok((
            text(&v["modelfile"]),
            text(&v["details"]["quantization_level"]),
        ))
    }

    /// Grafikspeicher in MB, den ein Modell haben könnte: der freie, der, den Ollama gerade selbst belegt, und der, den
    /// andere Programme nur festhalten.
    pub(crate) fn platz_auf_der_karte(&self) -> Option<u64> {
        let frei = nvidia("memory.free")? as u64;
        let v = self.request("/api/ps", None, 5, "GET").ok()?;
        let belegt: u64 = v["models"]
            .as_array()
            .map(|a| a.iter().filter_map(|m| m["size_vram"].as_u64()).sum())
            .unwrap_or(0);
        let last = nvidia("utilization.gpu").zip(nvidia("utilization.encoder"));
        let gesamt = nvidia("memory.total")? as u64;
        Some(moeglicher_platz(frei + (belegt >> 20), gesamt, last))
    }

    /// Liefert die installierten Modelle und startet Ollama, falls es nicht läuft.
    pub fn ensure(&self, wait: u32) -> Result<Vec<String>, OllamaError> {
        match self.list_models() {
            Err(OllamaError::Unreachable(_)) => {}
            other => return other,
        }
        let fehlt = || {
            OllamaError::NotInstalled(
                "Ollama ist nicht installiert. Lade es von ollama.com/download, installiere es und starte den \
                 Humanizer neu."
                    .into(),
            )
        };
        let mut cmd = std::process::Command::new(program().ok_or_else(fehlt)?);
        cmd.arg("serve")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        if cmd.spawn().is_err() {
            return Err(fehlt());
        }
        for _ in 0..wait {
            std::thread::sleep(Duration::from_secs(1));
            match self.list_models() {
                Err(OllamaError::Unreachable(_)) => continue,
                other => return other,
            }
        }
        self.list_models()
    }

    /// Wirft alle geladenen Modelle aus dem Speicher. Liefert, wie viele es waren.
    pub fn unload_models(&self) -> Result<usize, OllamaError> {
        let v = self.request("/api/ps", None, 5, "GET")?;
        let loaded: Vec<String> = v["models"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|m| m["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        for name in &loaded {
            self.request(
                "/api/generate",
                Some(json!({"model": name, "keep_alive": 0})),
                30,
                "POST",
            )?;
        }
        Ok(loaded.len())
    }

    pub fn delete_model(&self, name: &str) -> Result<(), OllamaError> {
        // Die schnelle Fassung taucht nirgends auf, also geht sie mit.
        if let Some(schnell) = schneller_name(name) {
            if self.models_with_size()?.iter().any(|(n, _)| *n == schnell) {
                self.request("/api/delete", Some(json!({"model": schnell})), 60, "DELETE")?;
            }
        }
        self.request("/api/delete", Some(json!({"model": name})), 60, "DELETE")
            .map(|_| ())
    }

    /// Lädt ein Modell herunter und meldet den Fortschritt in Prozent. Ist `cancel` gesetzt, bricht der Download ab.
    pub fn pull_model(
        &self,
        name: &str,
        on_progress: &mut dyn FnMut(i64, &str),
        cancel: &AtomicBool,
    ) -> Result<(), OllamaError> {
        net::check_ollama_url(&self.url).map_err(OllamaError::Failed)?;
        let lost = || {
            OllamaError::Unreachable(
                "Die Verbindung zu Ollama ist abgebrochen. Download noch einmal starten.".into(),
            )
        };
        let resp = net::request(
            "POST",
            &format!("{}/api/pull", self.url),
            &[("Content-Type", "application/json")],
            Some(&json!({"model": name, "stream": true})),
            Duration::from_secs(600), // Am Ende prüft Ollama die ganze Datei, ohne sich zu melden.
            "Ollama",
        )
        .map_err(|e| match e {
            NetError::Io(_) => lost(),
            other => map_err(other),
        })?;
        let mut layers: Vec<(String, (u64, u64))> = Vec::new();
        for line in BufReader::new(resp.into_reader()).lines() {
            if cancel.load(Ordering::Relaxed) {
                return Err(OllamaError::Cancelled(format!(
                    "Download von {name} abgebrochen. Was schon geladen ist, bleibt liegen: Beim nächsten Versuch geht \
                     es dort weiter."
                )));
            }
            let line = line.map_err(|_| lost())?;
            if py::strip(&line).is_empty() {
                continue;
            }
            let msg: Value = serde_json::from_str(&line).map_err(|_| lost())?;
            if let Some(err) = msg.get("error") {
                let err = err
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| err.to_string());
                return Err(OllamaError::Failed(format!(
                    "Download von \"{name}\" fehlgeschlagen: {err}"
                )));
            }
            let digest = msg["digest"].as_str().unwrap_or("");
            let total = msg["total"].as_u64().unwrap_or(0);
            if !digest.is_empty() && total > 0 {
                let done = msg["completed"].as_u64().unwrap_or(0);
                match layers.iter_mut().find(|(d, _)| d == digest) {
                    Some(l) => l.1 = (done, total),
                    None => layers.push((digest.to_string(), (done, total))),
                }
            }
            let total: u64 = layers.iter().map(|l| l.1 .1).sum();
            let done: u64 = layers.iter().map(|l| l.1 .0).sum();
            let percent = if total > 0 {
                py::round(100.0 * done as f64 / total as f64)
            } else {
                0
            };
            on_progress(percent, msg["status"].as_str().unwrap_or(""));
        }
        Ok(())
    }

    pub fn chat(&self, model: &str, messages: &[Msg]) -> Result<String, OllamaError> {
        self.chat_mit(model, messages, json!({"num_ctx": OLLAMA_CONTEXT}))
    }

    fn chat_mit(
        &self,
        model: &str,
        messages: &[Msg],
        options: serde_json::Value,
    ) -> Result<String, OllamaError> {
        let reply = self.request(
            "/api/chat",
            Some(json!({
                "model": model,
                "stream": false,
                "options": options,
                "messages": messages,
            })),
            600,
            "POST",
        )?;
        match reply["message"]["content"].as_str() {
            Some(c) => Ok(py::strip(c).to_string()),
            None => Err(OllamaError::Failed(
                "Ollama hat keine Antwort geliefert.".into(),
            )),
        }
    }

    /// Liest die Antwort Zeile für Zeile mit. Stimmt `genug` zu, bricht die Verbindung ab, und Ollama hört auf zu
    /// schreiben.
    fn chat_bis(
        &self,
        model: &str,
        messages: &[Msg],
        options: serde_json::Value,
        genug: &mut dyn FnMut(&str) -> bool,
        mut tempo: Option<&mut Tempo>,
    ) -> Result<String, OllamaError> {
        net::check_ollama_url(&self.url).map_err(OllamaError::Failed)?;
        let weg = || OllamaError::Unreachable(UNREACHABLE.into());
        let resp = net::request(
            "POST",
            &format!("{}/api/chat", self.url),
            &[("Content-Type", "application/json")],
            Some(&json!({
                "model": model,
                "stream": true,
                "options": options,
                "messages": messages,
            })),
            Duration::from_secs(600),
            "Ollama",
        )
        .map_err(map_err)?;
        let mut text = String::new();
        for line in BufReader::new(resp.into_reader()).lines() {
            let line = line.map_err(|_| weg())?;
            if py::strip(&line).is_empty() {
                continue;
            }
            let msg: Value = serde_json::from_str(&line).map_err(|_| weg())?;
            if let Some(err) = msg["error"].as_str() {
                return Err(OllamaError::Failed(format!("Ollama meldet Fehler: {err}")));
            }
            let stueck = msg["message"]["content"].as_str().unwrap_or("");
            text.push_str(stueck);
            let fertig = msg["done"].as_bool() == Some(true);
            if let Some(t) = tempo.as_mut() {
                if fertig {
                    t.ende(&msg);
                } else if t.stueck(Instant::now()) {
                    return Err(OllamaError::Failed("Die Grafikkarte ist zu voll.".into()));
                }
            }
            if fertig {
                break;
            }
            if stueck.contains('\n') {
                let fertig = text.rfind('\n').unwrap_or(0);
                if genug(&text[..fertig]) {
                    text.truncate(fertig);
                    break;
                }
            }
        }
        let text = py::strip(&text).to_string();
        if text.is_empty() {
            return Err(OllamaError::Failed(
                "Ollama hat keine Antwort geliefert.".into(),
            ));
        }
        Ok(text)
    }
}

fn map_err(e: NetError) -> OllamaError {
    match e {
        NetError::Status(code, body) => OllamaError::Failed(format!("Ollama meldet Fehler {code}: {body}")),
        NetError::Blocked(host) => OllamaError::Failed(format!(
            "Verbindung zu {host} blockiert: Der Humanizer spricht nur mit Ollama auf diesem Rechner."
        )),
        NetError::Io(_) => OllamaError::Unreachable(UNREACHABLE.into()),
    }
}

/// Name der schnellen Fassung eines Modells ("gemma3:12b" → "gemma3:12b-schnell"). `None`, wenn es schon eine ist.
pub fn schneller_name(model: &str) -> Option<String> {
    let (name, tag) = model.split_once(':').unwrap_or((model, "latest"));
    if tag == "schnell" || tag.ends_with("-schnell") {
        None
    } else if tag == "latest" {
        Some(format!("{name}:schnell"))
    } else {
        Some(format!("{name}:{tag}-schnell"))
    }
}

/// Lässt die schnellen Fassungen weg: Die nimmt die App von selbst. Fehlt das Original, bleibt sie sichtbar, sonst
/// belegt sie unbemerkt Platz.
fn ohne_schnelle(mut names: Vec<String>) -> Vec<String> {
    let schnelle: Vec<String> = names.iter().filter_map(|n| schneller_name(n)).collect();
    names.retain(|n| !schnelle.contains(n));
    names
}

/// So viel MB Grafikspeicher braucht ein Modell zusätzlich zu seiner Datei (gemessen mit [`SATZ_CONTEXT`]).
const ZUSCHLAG_MB: u64 = 700;
/// Bei der schnellen Fassung reicht für einen Versuch auch weniger: Windows lagert dann aus, was gerade niemand braucht,
/// und das Modell läuft trotzdem mit vollem Tempo. Klappt es nicht, merkt das [`Tempo`].
pub(crate) const ZUSCHLAG_KNAPP_MB: u64 = 150;

/// So viel MB der Grafikkarte bleiben auch dann belegt, wenn alle anderen Programme ruhen.
const RUHE_MB: u64 = 1200;

/// Offene Programme halten oft Grafikspeicher fest, den sie gerade nicht brauchen. Windows lagert ihn aus, sobald ein
/// Modell ihn haben will. `last` ist die Auslastung in Prozent (Rechnen, Video aufnehmen): Arbeitet gerade ein anderes
/// Programm auf der Karte, zählt nur, was wirklich frei ist, sonst würde es ruckeln.
fn moeglicher_platz(frei_mb: u64, gesamt_mb: u64, last: Option<(f64, f64)>) -> u64 {
    match last {
        Some((rechnen, aufnehmen)) if rechnen < 25.0 && aufnehmen == 0.0 => {
            frei_mb.max(gesamt_mb.saturating_sub(RUHE_MB))
        }
        _ => frei_mb,
    }
}

/// Merkt, wenn die Grafikkarte zu voll wird, etwa weil nebenbei eine Bildschirmaufnahme läuft: Dann lagert Windows Teile
/// des Modells in den RAM aus, und statt 45 Wortteilen kommen nur noch 1 bis 3 in der Sekunde.
#[derive(Default)]
struct Tempo {
    erstes: Option<Instant>,
    stuecke: u32,
    /// Die letzte Messzeit war schon zu langsam.
    stockt: bool,
    langsam: bool,
}

impl Tempo {
    /// Teilen sich Karte und Prozessor die Arbeit, sind es 20 bis 30 Wortteile je Sekunde. Darunter lohnt der Wechsel.
    const MINDESTENS: f64 = 15.0;
    /// So lange wird gemessen, zweimal hintereinander: Direkt nach dem Laden stockt es manchmal, während Windows noch
    /// Platz macht.
    const MESSZEIT: Duration = Duration::from_secs(3);

    /// Ein weiteres Stück der Antwort ist da. `true`: Es geht viel zu langsam, abbrechen.
    fn stueck(&mut self, jetzt: Instant) -> bool {
        let seit = jetzt.duration_since(*self.erstes.get_or_insert(jetzt));
        self.stuecke += 1;
        if seit >= Self::MESSZEIT {
            let zaeh = f64::from(self.stuecke) < Self::MINDESTENS * seit.as_secs_f64();
            self.langsam = zaeh && self.stockt;
            self.stockt = zaeh;
            self.erstes = Some(jetzt);
            self.stuecke = 0;
        }
        self.langsam
    }

    /// Kurze Antworten wie eine Note sind fertig, bevor die Messzeit um ist. Dort zählt die ganze Rechenzeit, ohne das
    /// Laden des Modells.
    fn ende(&mut self, msg: &Value) {
        let ns = |feld: &str| msg[feld].as_f64().unwrap_or(0.0);
        let sekunden = (ns("prompt_eval_duration") + ns("eval_duration")) / 1e9;
        self.langsam = sekunden > 6.0 && ns("eval_count") < Self::MINDESTENS * sekunden;
    }
}

/// Passt ein Modell dieser Größe ganz auf die Grafikkarte?
pub(crate) fn passt_ganz(modell_mb: u64, platz_mb: u64) -> bool {
    modell_mb > 0 && modell_mb + ZUSCHLAG_MB <= platz_mb
}

/// Welche Fassung rechnet, und ob sie ganz auf die Grafikkarte kommt.
fn waehle_fassung(model: &str, modelle: &[(String, u64)], platz_mb: Option<u64>) -> (String, bool) {
    let mb = |name: &str| {
        modelle
            .iter()
            .find(|(n, _)| n == name || *n == format!("{name}:latest"))
            .map(|(_, mb)| *mb)
    };
    let Some(platz) = platz_mb else {
        return (model.to_string(), false);
    };
    if mb(model).is_some_and(|m| passt_ganz(m, platz)) {
        return (model.to_string(), true);
    }
    match schneller_name(model).and_then(|s| mb(&s).map(|m| (s, m))) {
        Some((schnell, m)) => (schnell, m + ZUSCHLAG_KNAPP_MB <= platz),
        None => (model.to_string(), false),
    }
}

/// Ein Ollama-Modell als [`Model`] für die Pipeline.
pub struct OllamaModel {
    ollama: Ollama,
    model: String,
    /// Einzelne Sätze brauchen wenig Kontext. Mit weniger passt mehr vom Modell auf die Grafikkarte.
    satzweise: bool,
    /// Ergebnis von [`waehle_fassung`], ab der ersten Anfrage.
    fassung: Option<(String, bool)>,
    /// Die Karte ist zu voll für ein ganzes Modell. Das gilt auch für den Prüfer, der muss es nicht noch einmal merken.
    voll: Arc<AtomicBool>,
}

/// Kontext für einzelne Sätze, und wie lang eine Anfrage dafür höchstens sein darf (in Zeichen, höchstens rund 2.400
/// Tokens, der Rest ist für die Antwort). Jeder Wechsel auf den großen Kontext lädt das Modell neu, hin und zurück
/// rund 10 Sekunden. Die Anfragen mit Bauplan sind rund 6.100 Zeichen lang und müssen deshalb noch hineinpassen.
const SATZ_CONTEXT: u32 = 3072;
const SATZ_ZEICHEN: usize = 8000;
/// So viele Wortteile liest das Modell auf einmal. Weniger als die üblichen 512 spart rund 170 MB Grafikspeicher. Ist
/// nebenbei ein anderes Programm offen, entscheidet das, ob das Modell noch ganz auf die Karte passt. Rechnet der
/// Prozessor mit, wäre es dagegen langsamer.
const SATZ_BATCH: u32 = 128;

fn kontext(satzweise: bool, messages: &[Msg]) -> u32 {
    let zeichen: usize = messages.iter().map(|m| py::clen(&m.content)).sum();
    if satzweise && zeichen <= SATZ_ZEICHEN {
        SATZ_CONTEXT
    } else {
        OLLAMA_CONTEXT
    }
}

impl OllamaModel {
    pub fn new(ollama: Ollama, model: String, satzweise: bool) -> OllamaModel {
        OllamaModel {
            ollama,
            model,
            satzweise,
            fassung: None,
            voll: Arc::default(),
        }
    }

    /// Schickt eine Anfrage an die Fassung, die auf diesem Rechner am schnellsten ist. Läuft ein Teil des Modells über
    /// den Prozessor, dauert alles mehr als doppelt so lang.
    fn frage(
        &mut self,
        messages: &[Msg],
        ohne_zufall: bool,
        mut genug: Option<&mut dyn FnMut(&str) -> bool>,
    ) -> Result<String, ModelError> {
        let ollama = &self.ollama;
        let (name, ganz) = self.fassung.get_or_insert_with(|| {
            if !self.satzweise {
                return (self.model.clone(), false);
            }
            let modelle = ollama.models_with_size().unwrap_or_default();
            waehle_fassung(&self.model, &modelle, ollama.platz_auf_der_karte())
        });
        *ganz &= !self.voll.load(Ordering::Relaxed);
        loop {
            let kontext = kontext(self.satzweise, messages);
            let mut options = json!({"num_ctx": kontext});
            if ohne_zufall {
                options["temperature"] = json!(0);
            }
            if *ganz && kontext == SATZ_CONTEXT {
                options["num_gpu"] = json!(99); // Von selbst ließe Ollama 1 GB frei und den Rest dem Prozessor.
                options["num_batch"] = json!(SATZ_BATCH);
            }
            let mut tempo = Tempo::default();
            let messen = ganz.then_some(&mut tempo);
            let antwort = match genug.as_mut() {
                Some(g) => ollama.chat_bis(name, messages, options, *g, messen),
                None if *ganz => ollama.chat_bis(name, messages, options, &mut |_| false, messen),
                None => ollama.chat_mit(name, messages, options),
            };
            // Inzwischen braucht ein anderes Programm die Grafikkarte: Dann soll Ollama selbst aufteilen.
            let zu_voll = tempo.langsam || matches!(antwort, Err(OllamaError::Failed(_)));
            self.voll.fetch_or(*ganz && zu_voll, Ordering::Relaxed);
            if std::mem::replace(ganz, *ganz && !zu_voll) && antwort.is_err() && zu_voll {
                continue;
            }
            return antwort.map_err(|e| ModelError::Failed(e.to_string()));
        }
    }

    /// Das Modell, das beim Umschreiben Satz für Satz korrigiert und vergleicht: das empfohlene, falls es da ist und
    /// nicht ohnehin schreibt. Ein auf Stil trainiertes Modell schreibt gut, findet aber seine eigenen Fehler nicht.
    pub fn pruefer(&self) -> Option<OllamaModel> {
        let da = self.model != PREFERRED_MODEL
            && self
                .ollama
                .list_models()
                .is_ok_and(|m| m.iter().any(|m| m == PREFERRED_MODEL));
        da.then(|| OllamaModel {
            voll: self.voll.clone(),
            ..OllamaModel::new(self.ollama.clone(), PREFERRED_MODEL.to_string(), true)
        })
    }
}

impl Model for OllamaModel {
    fn pruefen(&mut self, messages: &[Msg]) -> Result<String, ModelError> {
        self.frage(messages, true, None)
    }

    fn pruefen_bis(
        &mut self,
        messages: &[Msg],
        genug: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, ModelError> {
        self.frage(messages, true, Some(genug))
    }

    fn chat(&mut self, messages: &[Msg]) -> Result<String, ModelError> {
        self.frage(messages, false, None)
    }
}

/// (RAM, Grafikspeicher) dieses Rechners in GB. `None`, wenn sich ein Wert nicht ermitteln lässt.
pub fn system_memory() -> (Option<f64>, Option<f64>) {
    (ram_gb(), vram_gb())
}

#[cfg(windows)]
fn ram_gb() -> Option<f64> {
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        load: u32,
        total: u64,
        avail: u64,
        page_total: u64,
        page_avail: u64,
        virtual_total: u64,
        virtual_avail: u64,
        extended: u64,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
    }
    let mut s = MemoryStatusEx {
        length: std::mem::size_of::<MemoryStatusEx>() as u32,
        load: 0,
        total: 0,
        avail: 0,
        page_total: 0,
        page_avail: 0,
        virtual_total: 0,
        virtual_avail: 0,
        extended: 0,
    };
    // SAFETY: Puffer mit korrekter Größe, wie von der Windows-API verlangt.
    let ok = unsafe { GlobalMemoryStatusEx(&mut s) };
    (ok != 0).then(|| s.total as f64 / 1024f64.powi(3))
}

#[cfg(not(windows))]
fn ram_gb() -> Option<f64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb: f64 = info
        .lines()
        .find(|l| l.starts_with("MemTotal:"))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()?;
    Some(kb / 1024f64.powi(2))
}

fn vram_gb() -> Option<f64> {
    nvidia("memory.total").map(|mb| mb / 1024.0)
}

/// Ein Wert der Grafikkarte, Speicher in MB, Auslastung in Prozent. Nur NVIDIA-Karten, andere bleiben unbekannt.
fn nvidia(wert: &str) -> Option<f64> {
    // Unter Windows mit vollem Pfad, sonst sucht das System zuerst neben der eigenen exe.
    #[cfg(windows)]
    let programm = std::path::Path::new(
        &std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()),
    )
    .join(r"System32\nvidia-smi.exe");
    #[cfg(not(windows))]
    let programm = "nvidia-smi";
    let mut cmd = std::process::Command::new(programm);
    cmd.args([
        &format!("--query-gpu={wert}"),
        "--format=csv,noheader,nounits",
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.split_whitespace()
        .filter_map(|x| x.parse::<f64>().ok())
        .reduce(f64::max)
}

#[cfg(test)]
mod fassung_tests {
    use super::{
        kontext, moeglicher_platz, ohne_schnelle, schneller_name, waehle_fassung, Ollama,
        OllamaModel, Tempo, SATZ_CONTEXT,
    };
    use crate::consts::OLLAMA_CONTEXT;
    use crate::pipeline::{Model, Msg};
    use serde_json::json;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::time::{Duration, Instant};

    /// Ein Ollama, das nur dann flott antwortet, wenn es selbst aufteilen darf.
    fn volles_ollama() -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for strom in l.incoming() {
                let mut strom = strom.unwrap();
                let mut lesen = BufReader::new(strom.try_clone().unwrap());
                let (mut zeile, mut laenge) = (String::new(), 0);
                while lesen.read_line(&mut zeile).unwrap() > 2 {
                    if let Some(n) = zeile.to_lowercase().strip_prefix("content-length:") {
                        laenge = n.trim().parse().unwrap();
                    }
                    zeile.clear();
                }
                let mut body = vec![0; laenge];
                lesen.read_exact(&mut body).unwrap();
                let frage: serde_json::Value = serde_json::from_slice(&body).unwrap();
                let _ = strom.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
                if frage["options"]["num_gpu"] == 99 {
                    let stueck = json!({"message": {"content": "zäh "}, "done": false});
                    for _ in 0..40 {
                        if writeln!(strom, "{stueck}").is_err() {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(400));
                    }
                } else {
                    let ganz = json!({"message": {"content": "Das Rad dreht sich."}, "done": true});
                    let _ = writeln!(strom, "{ganz}");
                }
            }
        });
        url
    }

    #[test]
    fn volle_grafikkarte_wechselt_die_aufteilung() {
        let mut m = OllamaModel::new(Ollama::new(&volles_ollama()), "stil".into(), true);
        m.fassung = Some(("stil:schnell".into(), true));
        let start = Instant::now();
        let frage = [Msg::new("user", "Satz: Das Rad dreht sich.")];
        assert_eq!(m.chat(&frage).unwrap(), "Das Rad dreht sich.");
        assert_eq!(m.fassung, Some(("stil:schnell".into(), false)));
        assert!(start.elapsed() < Duration::from_secs(8));
        // Ab jetzt ohne Umweg.
        let start = Instant::now();
        assert_eq!(m.pruefen(&frage).unwrap(), "Das Rad dreht sich.");
        assert!(start.elapsed() < Duration::from_secs(2));
        // Ein zweites Modell im selben Lauf probiert es gar nicht erst.
        let mut zweites = OllamaModel::new(m.ollama.clone(), "stil".into(), true);
        zweites.voll = m.voll.clone();
        zweites.fassung = Some(("stil:schnell".into(), true));
        let start = Instant::now();
        assert_eq!(zweites.pruefen(&frage).unwrap(), "Das Rad dreht sich.");
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn ruhende_programme_machen_platz() {
        // Ein Programm hält 2 GB fest, tut aber nichts.
        assert_eq!(moeglicher_platz(5378, 8151, Some((6.0, 0.0))), 6951);
        assert_eq!(moeglicher_platz(7800, 8151, Some((6.0, 0.0))), 7800);
        // Es rechnet, es nimmt auf, oder die Karte verrät es nicht.
        for last in [Some((80.0, 0.0)), Some((6.0, 12.0)), None] {
            assert_eq!(moeglicher_platz(5378, 8151, last), 5378, "{last:?}");
        }
    }

    #[test]
    fn volle_grafikkarte_wird_erkannt() {
        let start = Instant::now();
        // (Wortteile je Sekunde, abbrechen?)
        for (je_s, soll) in [(45.0, false), (20.0, false), (2.0, true)] {
            let mut t = Tempo::default();
            let ab = (0..100).any(|i| t.stueck(start + Duration::from_secs_f64(i as f64 / je_s)));
            assert_eq!(ab, soll, "{je_s} je Sekunde");
        }
        // Nach dem Laden stockt es drei Sekunden, dann läuft es.
        let mut t = Tempo::default();
        let zeiten = (0..12).map(|i| f64::from(i) * 0.3);
        let zeiten = zeiten.chain((0..200).map(|i| 3.6 + f64::from(i) / 40.0));
        for s in zeiten {
            assert!(!t.stueck(start + Duration::from_secs_f64(s)), "nach {s} s");
        }
        let ende = |lesen: f64, schreiben: f64, stuecke: u32| {
            let mut t = Tempo::default();
            t.ende(&json!({
                "load_duration": 60e9,
                "prompt_eval_duration": lesen * 1e9,
                "eval_duration": schreiben * 1e9,
                "eval_count": stuecke,
            }));
            t.langsam
        };
        assert!(ende(12.0, 2.0, 2)); // eine Note, 14 Sekunden lang
        assert!(!ende(0.2, 0.1, 2));
        assert!(!ende(1.0, 9.0, 200)); // eine lange Antwort
    }

    #[test]
    fn anfrage_mit_bauplan_braucht_kein_neues_laden() {
        let lang = |n: usize| {
            vec![
                Msg::new("system", "ä".repeat(n / 2)),
                Msg::new("user", "b".repeat(n / 2)),
            ]
        };
        assert_eq!(kontext(true, &lang(6100)), SATZ_CONTEXT);
        assert_eq!(kontext(true, &lang(8002)), OLLAMA_CONTEXT);
        assert_eq!(kontext(false, &lang(10)), OLLAMA_CONTEXT);
    }

    #[test]
    fn name_der_schnellen_fassung() {
        assert_eq!(schneller_name("gemma3:12b").unwrap(), "gemma3:12b-schnell");
        assert_eq!(schneller_name("stil:latest").unwrap(), "stil:schnell");
        assert_eq!(schneller_name("stil").unwrap(), "stil:schnell");
        assert_eq!(schneller_name("stil:schnell"), None);
        assert_eq!(schneller_name("gemma3:12b-schnell"), None);
        let namen = |n: &[&str]| n.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            ohne_schnelle(namen(&["a:latest", "a:schnell", "b:7b-schnell"])),
            namen(&["a:latest", "b:7b-schnell"])
        );
    }

    #[test]
    fn schnelle_fassung_nur_auf_kleinen_karten() {
        let da = [
            ("gemma3:12b".to_string(), 7775),
            ("gemma3:12b-schnell".to_string(), 6066),
            ("stil:latest".to_string(), 6962),
        ];
        let w = |m: &str, platz| waehle_fassung(m, &da, platz);
        let schnell = || "gemma3:12b-schnell".to_string();
        assert_eq!(w("gemma3:12b", Some(6700)), (schnell(), true));
        assert_eq!(w("gemma3:12b", Some(6300)), (schnell(), true));
        assert_eq!(w("gemma3:12b", Some(8150)), (schnell(), true));
        assert_eq!(w("gemma3:12b", Some(5000)), (schnell(), false));
        assert_eq!(w("gemma3:12b", Some(15000)), ("gemma3:12b".into(), true));
        assert_eq!(w("gemma3:12b", None), ("gemma3:12b".into(), false));
        // Ohne schnelle Fassung bleibt es beim Original.
        assert_eq!(w("stil", Some(6700)), ("stil".into(), false));
        assert_eq!(w("stil", Some(15000)), ("stil".into(), true));
    }
}
