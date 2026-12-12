//! Update über GitHub-Releases: neueste Version prüfen, die neue .exe laden, die SHA-256-Prüfsumme vergleichen und
//! erst dann tauschen. Ohne passende Prüfsumme wird nichts eingespielt.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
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

/// Lädt `url` nach `target`, prüft dabei die Prüfsumme und löscht die Datei, wenn sie nicht passt.
pub fn download_verified(
    url: &str,
    expected_sha256: &str,
    target: &Path,
    on_progress: &mut dyn FnMut(i64),
) -> Result<(), UpdateError> {
    let fail = || {
        UpdateError(
            "Der Download des Updates ist fehlgeschlagen. Die App bleibt, wie sie ist.".into(),
        )
    };
    let resp = net::request(
        "GET",
        url,
        &[],
        None,
        Duration::from_secs(60),
        "Update laden",
    )
    .map_err(|_| fail())?;
    let total: u64 = resp
        .header("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut reader = resp.into_reader();
    let mut out = std::fs::File::create(target).map_err(|_| fail())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 65536];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|_| fail())?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|_| fail())?;
        hasher.update(&buf[..n]);
        done += n as u64;
        on_progress(if total > 0 {
            crate::py::round(100.0 * done as f64 / total as f64)
        } else {
            0
        });
    }
    drop(out);
    let got = hex(&hasher.finalize());
    if got != expected_sha256 {
        let _ = std::fs::remove_file(target);
        return Err(UpdateError(
            "Das Update ist beschädigt oder wurde unterwegs verändert: Die Prüfsumme stimmt nicht. Die App bleibt, wie \
             sie ist."
                .into(),
        ));
    }
    Ok(())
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
