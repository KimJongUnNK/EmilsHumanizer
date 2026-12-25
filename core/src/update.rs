//! Update über GitHub-Releases: neueste Version prüfen, die neue .exe laden, die SHA-256-Prüfsumme vergleichen und
//! erst dann tauschen. Ohne passende Prüfsumme wird nichts eingespielt.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::consts::REPO;
use crate::net;

/// Commit, aus dem diese Datei gebaut ist. Beim Bauen setzt GitHub `HUMANIZER_BUILD`.
pub const BUILD: &str = match option_env!("HUMANIZER_BUILD") {
    Some(b) => b,
    None => "dev",
};

pub fn release_api() -> String {
    format!("https://api.github.com/repos/{REPO}/releases/latest")
}

pub fn exe_url() -> String {
    format!("https://github.com/{REPO}/releases/latest/download/Humanizer.exe")
}

pub fn sha_url() -> String {
    format!("https://github.com/{REPO}/releases/latest/download/Humanizer.exe.sha256")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateError(pub String);

impl std::fmt::Display for UpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Commit, aus dem die neueste veröffentlichte .exe gebaut wurde.
pub fn latest_build() -> Result<String, UpdateError> {
    let fail =
        || UpdateError("GitHub ist gerade nicht erreichbar. Versuch es später noch einmal.".into());
    let resp = net::request(
        "GET",
        &release_api(),
        &[("Accept", "application/vnd.github+json")],
        None,
        Duration::from_secs(15),
        "Update prüfen",
    )
    .map_err(|_| fail())?;
    let v: serde_json::Value =
        serde_json::from_str(&resp.into_string().map_err(|_| fail())?).map_err(|_| fail())?;
    v["target_commitish"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(fail)
}

/// Die erste 64-stellige Hex-Zahl einer `.sha256`-Datei (Format "hash  dateiname" oder nur der Hash).
pub fn parse_sha256(text: &str) -> Option<String> {
    let first = text.split_whitespace().next()?.to_ascii_lowercase();
    (first.len() == 64 && first.chars().all(|c| c.is_ascii_hexdigit())).then_some(first)
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex(&h.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Warum ein geprüfter Download nicht geklappt hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fetch {
    Failed,
    BadHash,
    Cancelled,
}

/// Lädt `url` nach `target` und prüft dabei die Prüfsumme. Reißt die Verbindung ab, geht es an derselben Stelle weiter.
/// Passt die Prüfsumme nicht oder klappt der Download nicht, bleibt keine Datei liegen.
pub fn fetch_verified(
    url: &str,
    expected_sha256: &str,
    target: &Path,
    purpose: &str,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(i64),
) -> Result<(), Fetch> {
    let result = fetch(url, expected_sha256, target, purpose, cancel, on_progress);
    if result.is_err() {
        let _ = std::fs::remove_file(target);
    }
    result
}

fn fetch(
    url: &str,
    expected_sha256: &str,
    target: &Path,
    purpose: &str,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(i64),
) -> Result<(), Fetch> {
    let mut out = std::fs::File::create(target).map_err(|_| Fetch::Failed)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 65536];
    let (mut done, mut total, mut stalls) = (0u64, 0u64, 0);
    loop {
        let before = done;
        let range = format!("bytes={done}-");
        let headers: &[(&str, &str)] = if done > 0 { &[("Range", &range)] } else { &[] };
        if let Ok(resp) = net::request("GET", url, headers, None, Duration::from_secs(60), purpose)
        {
            // Ohne Teilantwort käme die Datei wieder von vorn, das passt nicht zum schon Geschriebenen.
            if done > 0 && resp.status != 206 {
                return Err(Fetch::Failed);
            }
            if done == 0 {
                total = resp
                    .header("content-length")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
            }
            let mut reader = resp.into_reader();
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Fetch::Cancelled);
                }
                let n = match reader.read(&mut buf) {
                    Ok(0) if total == 0 || done >= total => {
                        drop(out);
                        return if hex(&hasher.finalize()) == expected_sha256 {
                            Ok(())
                        } else {
                            Err(Fetch::BadHash)
                        };
                    }
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                out.write_all(&buf[..n]).map_err(|_| Fetch::Failed)?;
                hasher.update(&buf[..n]);
                done += n as u64;
                on_progress(if total > 0 {
                    crate::py::round(100.0 * done as f64 / total as f64)
                } else {
                    0
                });
            }
        }
        stalls = if done > before { 0 } else { stalls + 1 };
        if stalls >= 3 {
            return Err(Fetch::Failed);
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(Fetch::Cancelled);
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Lädt ein Update nach `target`, prüft dabei die Prüfsumme und löscht die Datei, wenn sie nicht passt.
pub fn download_verified(
    url: &str,
    expected_sha256: &str,
    target: &Path,
    on_progress: &mut dyn FnMut(i64),
) -> Result<(), UpdateError> {
    fetch_verified(
        url,
        expected_sha256,
        target,
        "Update laden",
        &AtomicBool::new(false),
        on_progress,
    )
    .map_err(|e| {
        UpdateError(
            match e {
                Fetch::BadHash => {
                    "Das Update ist beschädigt oder wurde unterwegs verändert: Die Prüfsumme stimmt nicht. Die App \
                     bleibt, wie sie ist."
                }
                _ => "Der Download des Updates ist fehlgeschlagen. Die App bleibt, wie sie ist.",
            }
            .into(),
        )
    })
}

/// Holt die veröffentlichte Prüfsumme und lädt die neue .exe nach `target`.
pub fn download_update(target: &Path, on_progress: &mut dyn FnMut(i64)) -> Result<(), UpdateError> {
    let fail = || {
        UpdateError(
            "Der Download des Updates ist fehlgeschlagen. Die App bleibt, wie sie ist.".into(),
        )
    };
    let resp = net::request(
        "GET",
        &sha_url(),
        &[],
        None,
        Duration::from_secs(30),
        "Update-Prüfsumme",
    )
    .map_err(|_| fail())?;
    let text = resp.into_string().map_err(|_| fail())?;
    let expected = parse_sha256(&text).ok_or_else(|| {
        UpdateError(
            "Zum Update gibt es keine gültige Prüfsumme. Ohne Prüfsumme spielt die App nichts ein."
                .into(),
        )
    })?;
    download_verified(&exe_url(), &expected, target, on_progress)
}

pub fn backup_path(executable: &Path) -> PathBuf {
    PathBuf::from(crate::text::backup_path(&executable.to_string_lossy()))
}

/// Setzt `new` an die Stelle von `current`. Die bisherige Datei bleibt als .old daneben liegen.
///
/// Windows lässt eine laufende .exe nicht überschreiben, aber umbenennen. Geht der zweite Schritt schief, wird
/// zurückbenannt, damit die alte Version startbar bleibt.
pub fn swap_executable(current: &Path, new: &Path) -> std::io::Result<()> {
    let old = backup_path(current);
    if old.exists() {
        std::fs::remove_file(&old)?;
    }
    std::fs::rename(current, &old)?;
    if let Err(e) = std::fs::rename(new, current) {
        let _ = std::fs::rename(&old, current);
        return Err(e);
    }
    Ok(())
}

/// Räumt die Vorgängerversion weg, die ein Update liegen gelassen hat.
pub fn cleanup_old(executable: &Path) {
    let _ = std::fs::remove_file(backup_path(executable));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pruefsumme_lesen() {
        let h = "a".repeat(64);
        assert_eq!(
            parse_sha256(&format!("{h}  Humanizer.exe\n")),
            Some(h.clone())
        );
        assert_eq!(parse_sha256(&h.to_uppercase()), Some(h));
        assert_eq!(parse_sha256("abc"), None);
        assert_eq!(parse_sha256(""), None);
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    /// Kleiner Server: Die erste Antwort bricht nach der Hälfte ab, die zweite liefert den Rest.
    fn wackeliger_server(data: &'static [u8]) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/datei", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                let start = req
                    .split("range: bytes=")
                    .nth(1)
                    .and_then(|r| r.split('-').next()?.parse::<usize>().ok());
                let (code, from, to) = match start {
                    Some(f) => ("206 Partial Content", f, data.len()),
                    None => ("200 OK", 0, data.len() / 2),
                };
                let head = format!(
                    "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len() - from
                );
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&data[from..to]);
            }
        });
        url
    }

    #[test]
    fn download_setzt_nach_abriss_fort() {
        let data: &'static [u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
        let url = wackeliger_server(data);
        let target = std::env::temp_dir().join(format!("hz-fetch-{}", std::process::id()));
        let go = AtomicBool::new(false);
        let mut last = 0;
        let ok = sha256_hex(data);
        fetch_verified(&url, &ok, &target, "Test", &go, &mut |p| last = p).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), data);
        assert_eq!(last, 100);
        let r = fetch_verified(&url, &"0".repeat(64), &target, "Test", &go, &mut |_| {});
        assert_eq!(r, Err(Fetch::BadHash));
        assert!(!target.exists(), "falsche Datei bleibt nicht liegen");
        go.store(true, Ordering::Relaxed);
        let r = fetch_verified(&url, &ok, &target, "Test", &go, &mut |_| {});
        assert_eq!(r, Err(Fetch::Cancelled));
        assert!(!target.exists());
    }

    #[test]
    fn tausch_mit_ruecksicherung() {
        let dir = std::env::temp_dir().join(format!("hz-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cur = dir.join("Humanizer.exe");
        let new = dir.join("Humanizer.exe.new");
        std::fs::write(&cur, b"alt").unwrap();
        std::fs::write(&new, b"neu").unwrap();
        swap_executable(&cur, &new).unwrap();
        assert_eq!(std::fs::read(&cur).unwrap(), b"neu");
        assert_eq!(
            std::fs::read(dir.join("Humanizer.old.exe")).unwrap(),
            b"alt"
        );
        cleanup_old(&cur);
        assert!(!dir.join("Humanizer.old.exe").exists());
        // Fehlt die neue Datei, bleibt die alte startbar.
        assert!(swap_executable(&cur, &dir.join("fehlt.exe")).is_err());
        assert_eq!(std::fs::read(&cur).unwrap(), b"neu");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
