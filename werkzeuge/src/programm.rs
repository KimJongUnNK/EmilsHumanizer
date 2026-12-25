//! Ordner des Repos und Aufrufe der App.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::angaben::Fehler;

fn ist_wurzel(p: &Path) -> bool {
    p.join("core/Cargo.toml").is_file() && p.join("werkzeuge/testtexte").is_dir()
}

/// Der Hauptordner des Repos: über dem aktuellen Ordner, sonst über dem Programm, sonst der Ordner beim Bauen.
pub fn wurzel() -> PathBuf {
    let hier = std::env::current_dir().ok();
    let programm = std::env::current_exe().ok();
    [hier, programm]
        .iter()
        .flatten()
        .flat_map(|p| p.ancestors())
        .find(|p| ist_wurzel(p))
        .map(Path::to_path_buf)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default()
        })
}

/// Der Ordner für Trainingsdaten, wenn `--ziel` fehlt.
pub fn privat() -> String {
    wurzel()
        .join("training")
        .join("privat")
        .display()
        .to_string()
}

/// Die Humanizer-exe (im Repo gebaut oder im Suchpfad), sonst `cargo run`.
pub fn humanizer() -> Command {
    let name = if cfg!(windows) {
        "Humanizer.exe"
    } else {
        "Humanizer"
    };
    let gebaut = wurzel().join("target").join("release").join(name);
    let pfade = std::env::var_os("PATH").unwrap_or_default();
    let exe = std::iter::once(gebaut)
        .chain(std::env::split_paths(&pfade).map(|p| p.join(name)))
        .find(|p| p.is_file());
    match exe {
        Some(p) => Command::new(p),
        None => {
            let mut c = Command::new("cargo");
            c.args(["run", "--release", "-q", "-p", "humanizer-app", "--"]);
            c
        }
    }
}

pub struct Ergebnis {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Ergebnis {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
}

/// Startet ein Programm, sammelt beide Ausgaben und beendet es nach `frist`.
pub fn ausfuehren(cmd: &mut Command, frist: Option<Duration>) -> Result<Ergebnis, Fehler> {
    fn sammeln(r: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut roh = Vec::new();
            if let Some(mut r) = r {
                let _ = r.read_to_end(&mut roh);
            }
            String::from_utf8_lossy(&roh).replace("\r\n", "\n")
        })
    }
    let name = cmd.get_program().to_string_lossy().to_string();
    let mut kind = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{name} startet nicht: {e}"))?;
    let (stdout, stderr) = (sammeln(kind.stdout.take()), sammeln(kind.stderr.take()));
    let beginn = Instant::now();
    let status = loop {
        if let Some(s) = kind.try_wait().map_err(|e| format!("{name}: {e}"))? {
            break s;
        }
        if frist.is_some_and(|f| beginn.elapsed() > f) {
            let _ = kind.kill();
            let _ = kind.wait();
            return Err(format!(
                "{name} ist nach {} s nicht fertig",
                beginn.elapsed().as_secs()
            )
            .into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    Ok(Ergebnis {
        code: status.code(),
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

/// Eine Textdatei im Temp-Ordner, die beim Aufräumen wieder verschwindet.
pub struct TempDatei(pub PathBuf);

impl TempDatei {
    pub fn neu(text: &str) -> Result<TempDatei, Fehler> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NUMMER: AtomicUsize = AtomicUsize::new(0);
        let pfad = std::env::temp_dir().join(format!(
            "humanizer-werkzeuge-{}-{}.txt",
            std::process::id(),
            NUMMER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&pfad, text).map_err(crate::angaben::datei_fehler(&pfad))?;
        Ok(TempDatei(pfad))
    }
}

impl Drop for TempDatei {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wurzel_gefunden() {
        assert!(ist_wurzel(&wurzel()));
        assert!(Path::new(&privat()).ends_with("training/privat"));
    }

    #[test]
    fn tempdatei_verschwindet() {
        let t = TempDatei::neu("Grüße").unwrap();
        let pfad = t.0.clone();
        assert_eq!(std::fs::read_to_string(&pfad).unwrap(), "Grüße");
        drop(t);
        assert!(!pfad.exists());
    }
}
