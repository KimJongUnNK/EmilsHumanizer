//! Ollama auf diesem Rechner: Modelle auflisten, laden, löschen, entladen, umschreiben. Meldungen wie die Python-Version.

use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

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
fn program() -> Option<std::path::PathBuf> {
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

    pub fn list_models(&self) -> Result<Vec<String>, OllamaError> {
        let v = self.request("/api/tags", None, 5, "GET")?;
        let mut names: Vec<String> = v["models"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|m| m["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        Ok(names)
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

/// Ein Ollama-Modell als [`Model`] für die Pipeline.
pub struct OllamaModel {
    pub ollama: Ollama,
    pub model: String,
    /// Einzelne Sätze brauchen wenig Kontext. Mit weniger passt mehr vom Modell auf die Grafikkarte.
    pub satzweise: bool,
}

/// Kontext für einzelne Sätze, und wie lang eine Anfrage dafür höchstens sein darf (in Zeichen, rund 2.000 Tokens).
const SATZ_CONTEXT: u32 = 4096;
const SATZ_ZEICHEN: usize = 6000;

fn kontext(satzweise: bool, messages: &[Msg]) -> u32 {
    let zeichen: usize = messages.iter().map(|m| py::clen(&m.content)).sum();
    if satzweise && zeichen <= SATZ_ZEICHEN {
        SATZ_CONTEXT
    } else {
        OLLAMA_CONTEXT
    }
}

impl OllamaModel {
    /// Das Modell, das beim Umschreiben Satz für Satz korrigiert und vergleicht: das empfohlene, falls es da ist und
    /// nicht ohnehin schreibt. Ein auf Stil trainiertes Modell schreibt gut, findet aber seine eigenen Fehler nicht.
    pub fn pruefer(&self) -> Option<OllamaModel> {
        let da = self.model != PREFERRED_MODEL
            && self
                .ollama
                .list_models()
                .is_ok_and(|m| m.iter().any(|m| m == PREFERRED_MODEL));
        da.then(|| OllamaModel {
            ollama: self.ollama.clone(),
            model: PREFERRED_MODEL.to_string(),
            satzweise: true,
        })
    }
}

impl Model for OllamaModel {
    fn pruefen(&mut self, messages: &[Msg]) -> Result<String, ModelError> {
        let options = json!({"num_ctx": kontext(self.satzweise, messages), "temperature": 0});
        self.ollama
            .chat_mit(&self.model, messages, options)
            .map_err(|e| ModelError::Failed(e.to_string()))
    }

    fn chat(&mut self, messages: &[Msg]) -> Result<String, ModelError> {
        self.ollama
            .chat_mit(
                &self.model,
                messages,
                json!({"num_ctx": kontext(self.satzweise, messages)}),
            )
            .map_err(|e| ModelError::Failed(e.to_string()))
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

/// Nur NVIDIA-Karten, andere bleiben unbekannt.
fn vram_gb() -> Option<f64> {
    // Unter Windows mit vollem Pfad, sonst sucht das System zuerst neben der eigenen exe.
    #[cfg(windows)]
    let programm = std::path::Path::new(
        &std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()),
    )
    .join(r"System32\nvidia-smi.exe");
    #[cfg(not(windows))]
    let programm = "nvidia-smi";
    let mut cmd = std::process::Command::new(programm);
    cmd.args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"]);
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
        .map(|mb| mb / 1024.0)
}
