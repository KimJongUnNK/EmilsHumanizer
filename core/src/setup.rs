//! Automatische Einrichtung beim ersten Start: Ollama holen und installieren, falls es fehlt, dann das Modell laden,
//! das zu diesem Rechner passt.
//!
//! Der Installer kommt aus dem offiziellen Release `github.com/ollama/ollama`. Gestartet wird er nur, wenn beides
//! stimmt: die SHA-256-Prüfsumme, die GitHub zum Release nennt, und die Windows-Signatur von "Ollama Inc.". Ohne
//! Klick der Nutzerin oder des Nutzers passiert nichts davon.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::consts::CATALOG;
use crate::ollama::{Ollama, OllamaError};
use crate::update::{self, Fetch};
use crate::{net, py, store};

const RELEASE_API: &str = "https://api.github.com/repos/ollama/ollama/releases/latest";
const RELEASE_PREFIX: &str = "https://github.com/ollama/ollama/releases/download/";
const INSTALLER: &str = "OllamaSetup.exe";
/// Platz für die Installation selbst (rund 3,7 GB) plus Luft.
const OLLAMA_INSTALLED_GB: f64 = 4.0;
const MANUAL: &str = "Du kannst Ollama auch selbst installieren: ollama.com/download.";

/// Was gerade passiert, für die Anzeige.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Check,
    DownloadOllama(i64),
    InstallOllama,
    StartOllama,
    DownloadModel(String, i64),
    /// Einmalig eine Fassung anlegen, die ganz auf die Grafikkarte passt ([`crate::schnell`]).
    SpeedUp(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupError {
    Failed(String),
    Cancelled,
}

impl std::fmt::Display for SetupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            SetupError::Failed(m) => m,
            SetupError::Cancelled => "Einrichtung abgebrochen. Du kannst sie jederzeit fortsetzen.",
        })
    }
}

/// Das Modell, das auf diesem Rechner gutes Deutsch in erträglicher Zeit liefert.
///
/// gemma3:12b ab 10 GB Grafikspeicher. Mit 8 GB läuft es zur Hälfte über den Prozessor, das geht noch, wenn genug RAM
/// da ist. Ganz ohne passende Grafikkarte wäre es quälend langsam, dann das kleinere Modell.
pub fn recommended_model(ram: Option<f64>, vram: Option<f64>) -> &'static str {
    let ram = ram.map_or(0, py::round);
    let vram = vram.map_or(0, py::round);
    if vram >= 10 || (vram >= 8 && ram >= 16) {
        "gemma3:12b"
    } else if vram >= 4 || ram >= 8 {
        "gemma3:4b"
    } else {
        "gemma3:1b"
    }
}

/// Download-Größe eines Modells aus dem Katalog in GB.
pub fn model_size(name: &str) -> Option<f64> {
    CATALOG
        .iter()
        .find(|(n, ..)| *n == name)
        .map(|(_, size, ..)| *size)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installer {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

/// Liest Adresse, Prüfsumme und Größe des Windows-Installers aus der Release-Antwort von GitHub.
pub fn parse_installer(release: &serde_json::Value) -> Option<Installer> {
    let asset = release["assets"]
        .as_array()?
        .iter()
        .find(|a| a["name"].as_str() == Some(INSTALLER))?;
    let url = asset["browser_download_url"].as_str()?;
    if !url.starts_with(RELEASE_PREFIX) || !url.ends_with(INSTALLER) {
        return None;
    }
    Some(Installer {
        url: url.to_string(),
        sha256: update::parse_sha256(asset["digest"].as_str()?.strip_prefix("sha256:")?)?,
        size: asset["size"].as_u64()?,
    })
}

pub fn latest_installer() -> Result<Installer, SetupError> {
    let fail = || {
        SetupError::Failed(format!(
            "Der Ollama-Installer ist gerade nicht erreichbar. Prüf deine Internetverbindung und versuch es noch \
             einmal. {MANUAL}"
        ))
    };
    let resp = net::request(
        "GET",
        RELEASE_API,
        &[("Accept", "application/vnd.github+json")],
        None,
        Duration::from_secs(20),
        "Ollama-Version prüfen",
    )
    .map_err(|_| fail())?;
    let v = serde_json::from_str(&resp.into_string().map_err(|_| fail())?).map_err(|_| fail())?;
    parse_installer(&v).ok_or_else(fail)
}

/// Ist die Datei gültig signiert, und zwar von Ollama?
#[cfg(windows)]
fn signed_by_ollama(path: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    // Voller Pfad: Windows sucht sonst zuerst neben der eigenen exe, also meist im Download-Ordner.
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let powershell = Path::new(&system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let out = std::process::Command::new(powershell)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$s = Get-AuthenticodeSignature -LiteralPath $env:HUMANIZER_PRUEFEN; \
             \"$($s.Status)|$($s.SignerCertificate.Subject)\"",
        ])
        .env("HUMANIZER_PRUEFEN", path)
        // Aus PowerShell 7 geerbt, findet Windows PowerShell sonst das eigene Modul nicht.
        .env_remove("PSModulePath")
        .creation_flags(0x0800_0000)
        .output();
    out.is_ok_and(|o| signature_ok(&String::from_utf8_lossy(&o.stdout)))
}

/// Erwartet "Status|Zertifikatsinhaber".
#[cfg_attr(not(windows), allow(dead_code))]
fn signature_ok(line: &str) -> bool {
    line.trim()
        .strip_prefix("Valid|")
        .is_some_and(|subject| subject.split(", ").any(|part| part == "O=Ollama Inc."))
}

#[cfg(windows)]
fn run_installer(path: &Path) -> Result<(), SetupError> {
    if !signed_by_ollama(path) {
        return Err(SetupError::Failed(format!(
            "Der Ollama-Installer trägt keine gültige Signatur von Ollama. Die App startet ihn deshalb nicht. {MANUAL}"
        )));
    }
    // Inno Setup: ohne Fenster und Rückfragen, installiert nur für dieses Benutzerkonto (kein Administrator nötig).
    let status = std::process::Command::new(path)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
        .status();
    match status {
        Ok(s) if s.success() => Ok(()),
        _ => Err(SetupError::Failed(format!(
            "Die Installation von Ollama hat nicht geklappt. {MANUAL}"
        ))),
    }
}

#[cfg(not(windows))]
fn run_installer(_: &Path) -> Result<(), SetupError> {
    Err(SetupError::Failed(format!(
        "Ollama automatisch installieren geht nur unter Windows. {MANUAL}"
    )))
}

fn installer_path() -> PathBuf {
    store::app_dir().join("OllamaSetup.exe")
}

/// Lädt den Installer und prüft ihn. Die Datei wird nach der Installation gelöscht.
pub fn download_installer(
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(i64),
) -> Result<PathBuf, SetupError> {
    let installer = latest_installer()?;
    let path = installer_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    update::fetch_verified(
        &installer.url,
        &installer.sha256,
        &path,
        "Ollama laden",
        cancel,
        on_progress,
    )
    .map_err(|e| match e {
        Fetch::Cancelled => SetupError::Cancelled,
        Fetch::BadHash => SetupError::Failed(format!(
            "Der Ollama-Installer ist beschädigt oder wurde unterwegs verändert: Die Prüfsumme stimmt nicht. Er wurde \
             gelöscht. {MANUAL}"
        )),
        Fetch::Failed => SetupError::Failed(format!(
            "Der Download von Ollama ist abgebrochen. Versuch es noch einmal. {MANUAL}"
        )),
    })?;
    Ok(path)
}

/// Freier Platz auf dem Laufwerk dieses Ordners in GB.
#[cfg(windows)]
fn free_gb(folder: &Path) -> Option<f64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            dir: *const u16,
            free: *mut u64,
            total: *mut u64,
            all: *mut u64,
        ) -> i32;
    }
    let wide: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, mut total, mut all) = (0u64, 0u64, 0u64);
    // SAFETY: nullterminierter Pfad und drei gültige Zeiger, wie von der Windows-API verlangt.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut all) };
    (ok != 0).then(|| free as f64 / 1024f64.powi(3))
}

#[cfg(not(windows))]
fn free_gb(_: &Path) -> Option<f64> {
    None
}

/// Meldung, wenn der Platz nicht reicht. Lässt er sich nicht ermitteln, geht es ohne Warnung weiter.
fn space_problem(free: Option<f64>, need: f64) -> Option<String> {
    let free = free?;
    (free < need).then(|| {
        format!(
            "Zu wenig Speicherplatz: Die Einrichtung braucht rund {} GB, frei sind {} GB. Mach Platz und versuch es \
             noch einmal.",
            need.ceil(),
            free.floor()
        )
    })
}

fn angefangen(blobs: &Path) -> bool {
    std::fs::read_dir(blobs).is_ok_and(|d| {
        d.flatten()
            .any(|e| e.file_name().to_string_lossy().contains("-partial"))
    })
}

fn check_space(model: &str, with_ollama: bool) -> Result<(), SetupError> {
    // Liegen die Modelle auf einem anderen Laufwerk, zählt hier nur Ollama selbst.
    let model_gb = match std::env::var_os("OLLAMA_MODELS") {
        Some(_) => 0.0,
        // Ein angefangener Download belegt seinen Platz schon.
        None if angefangen(&store::home().join(".ollama/models/blobs")) => 0.0,
        None => model_size(model).unwrap_or(0.0) + 1.0,
    };
    let need = model_gb
        + if with_ollama {
            OLLAMA_INSTALLED_GB + 2.5
        } else {
            0.0
        };
    match space_problem(free_gb(&store::home()), need) {
        Some(m) => Err(SetupError::Failed(m)),
        None => Ok(()),
    }
}

/// Klappt es nicht, läuft das Modell trotzdem, nur langsamer. Deshalb ist nur ein Abbruch ein Fehler.
fn schneller_machen(
    client: &Ollama,
    model: &str,
    cancel: &AtomicBool,
    on_step: &mut dyn FnMut(Step),
) -> Result<(), SetupError> {
    let platz = free_gb(&store::home());
    let mut beginnt = || on_step(Step::SpeedUp(model.to_string()));
    match crate::schnell::anlegen(client, model, platz, cancel, &mut beginnt) {
        Err(OllamaError::Cancelled(_)) => Err(SetupError::Cancelled),
        _ => Ok(()),
    }
}

/// Die ganze Einrichtung. Schon Erledigtes wird übersprungen, ein zweiter Aufruf macht also dort weiter.
pub fn run(
    client: &Ollama,
    model: &str,
    cancel: &AtomicBool,
    on_step: &mut dyn FnMut(Step),
) -> Result<Vec<String>, SetupError> {
    on_step(Step::Check);
    let installed = match client.ensure(15) {
        Ok(m) => m,
        Err(OllamaError::NotInstalled(_)) => {
            check_space(model, true)?;
            on_step(Step::DownloadOllama(0));
            let path = download_installer(cancel, &mut |p| on_step(Step::DownloadOllama(p)))?;
            if cancel.load(Ordering::Relaxed) {
                let _ = std::fs::remove_file(&path);
                return Err(SetupError::Cancelled);
            }
            on_step(Step::InstallOllama);
            let result = run_installer(&path);
            let _ = std::fs::remove_file(&path);
            result?;
            on_step(Step::StartOllama);
            client
                .ensure(60)
                .map_err(|e| SetupError::Failed(e.to_string()))?
        }
        Err(e) => return Err(SetupError::Failed(e.to_string())),
    };
    // Eigene Modelle heißen in Ollama "name:latest", auch wenn man sie nur "name" nennt.
    let mit_tag = format!("{model}:latest");
    if installed.iter().any(|m| m == model || *m == mit_tag) {
        schneller_machen(client, model, cancel, on_step)?;
        return Ok(installed);
    }
    check_space(model, false)?;
    // Reißt die Verbindung ab, macht Ollama beim nächsten Versuch dort weiter, wo es war.
    let mut tries = 0;
    loop {
        on_step(Step::DownloadModel(model.to_string(), 0));
        let mut progress = |p, _: &str| on_step(Step::DownloadModel(model.to_string(), p));
        match client.pull_model(model, &mut progress, cancel) {
            Ok(()) => break,
            Err(OllamaError::Cancelled(_)) => return Err(SetupError::Cancelled),
            Err(e) => {
                tries += 1;
                if tries >= 4 {
                    return Err(SetupError::Failed(e.to_string()));
                }
                std::thread::sleep(Duration::from_secs(3));
                if cancel.load(Ordering::Relaxed) {
                    return Err(SetupError::Cancelled);
                }
            }
        }
    }
    let models = client
        .list_models()
        .map_err(|e| SetupError::Failed(e.to_string()))?;
    if models.iter().any(|m| m == model) {
        schneller_machen(client, model, cancel, on_step)?;
        Ok(models)
    } else {
        Err(SetupError::Failed(format!(
            "{model} wurde geladen, taucht in Ollama aber nicht auf. Starte die Einrichtung noch einmal."
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn modell_passend_zum_rechner() {
        let m = |ram: f64, vram: Option<f64>| recommended_model(Some(ram), vram);
        assert_eq!(m(32.0, Some(16.0)), "gemma3:12b");
        assert_eq!(m(31.7, Some(7.96)), "gemma3:12b"); // 8-GB-Laptop mit 32 GB RAM
        assert_eq!(m(8.0, Some(8.0)), "gemma3:4b");
        assert_eq!(m(16.0, Some(6.0)), "gemma3:4b");
        assert_eq!(m(64.0, None), "gemma3:4b"); // ohne Grafikkarte wäre 12b zu langsam
        assert_eq!(m(7.8, None), "gemma3:4b");
        assert_eq!(m(4.0, None), "gemma3:1b");
        assert_eq!(recommended_model(None, None), "gemma3:1b");
        for v in [None, Some(4.0), Some(24.0)] {
            assert!(model_size(recommended_model(Some(32.0), v)).is_some());
        }
    }

    fn release(url: &str, digest: &str) -> serde_json::Value {
        json!({"assets": [
            {"name": "ollama-linux-amd64.tgz", "browser_download_url": "x", "digest": "y", "size": 1},
            {"name": "OllamaSetup.exe", "browser_download_url": url, "digest": digest, "size": 5}
        ]})
    }

    #[test]
    fn installer_nur_aus_dem_offiziellen_release() {
        let hash = "a".repeat(64);
        let good = format!("{RELEASE_PREFIX}v0.40.25/OllamaSetup.exe");
        let i = parse_installer(&release(&good, &format!("sha256:{hash}"))).unwrap();
        assert_eq!((i.url, i.sha256, i.size), (good.clone(), hash.clone(), 5));
        let fremd = "https://github.com/jemand/ollama/releases/download/v1/OllamaSetup.exe";
        assert!(parse_installer(&release(fremd, &format!("sha256:{hash}"))).is_none());
        assert!(parse_installer(&release(&good, "sha256:kurz")).is_none());
        assert!(parse_installer(&release(&good, &hash)).is_none());
        assert!(parse_installer(&json!({"assets": []})).is_none());
        assert!(parse_installer(&json!({"message": "rate limit"})).is_none());
    }

    #[test]
    fn signatur_nur_von_ollama() {
        assert!(signature_ok(
            "Valid|CN=Ollama Inc., O=Ollama Inc., L=Toronto, C=CA\r\n"
        ));
        assert!(!signature_ok("NotSigned|"));
        assert!(!signature_ok("HashMismatch|CN=Ollama Inc., O=Ollama Inc."));
        assert!(!signature_ok("Valid|CN=Jemand, O=Nicht Ollama Inc."));
        assert!(!signature_ok(""));
    }

    #[test]
    fn speicherplatz() {
        assert!(space_problem(Some(5.0), 9.1).is_some_and(|m| m.contains("rund 10 GB")));
        assert!(space_problem(Some(50.0), 9.1).is_none());
        assert!(space_problem(None, 9.1).is_none());
    }

    /// Lädt den echten Installer (rund 2 GB), startet ihn aber nicht:
    /// `cargo test --release -p humanizer-core --lib echter_installer -- --ignored`
    #[cfg(windows)]
    #[test]
    #[ignore = "lädt 2 GB"]
    fn echter_installer_ist_geprueft_und_signiert() {
        let path = download_installer(&AtomicBool::new(false), &mut |_| {}).unwrap();
        let ok = signed_by_ollama(&path);
        // Ein einziges verändertes Byte macht die Signatur ungültig.
        use std::io::{Seek, SeekFrom, Write};
        let mut f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        f.seek(SeekFrom::Start(100_000)).unwrap();
        f.write_all(b"X").unwrap();
        drop(f);
        let changed = signed_by_ollama(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(ok, "Original muss gültig signiert sein");
        assert!(!changed, "verändert darf er nicht durchgehen");
    }
}
