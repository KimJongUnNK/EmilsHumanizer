//! Dateien des Nutzers: eigene Texte, Einstellungen, Ordner. Dieselben Pfade wie die Python-Version, damit ein
//! Update alles übernimmt: `%APPDATA%\EmilsHumanizer\einstellungen.json` und `%APPDATA%\EmilsHumanizer\texte`.

use std::path::{Path, PathBuf};

use crate::py;

/// Ordner für eigene Texte (`user_dir`).
pub fn user_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("HUMANIZER_USER_DIR") {
        return PathBuf::from(dir);
    }
    let base = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config"));
    base.join("EmilsHumanizer").join("texte")
}

pub fn home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn app_dir() -> PathBuf {
    user_dir()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn settings_path() -> PathBuf {
    app_dir().join("einstellungen.json")
}

/// Einstellungen als JSON-Objekt; fehlt die Datei oder ist sie kaputt, ist es ein leeres Objekt.
pub fn load_settings() -> serde_json::Map<String, serde_json::Value> {
    std::fs::read_to_string(settings_path())
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// Merken ist Komfort; scheitert es, startet die App eben mit den Standardwerten.
pub fn save_settings(data: &serde_json::Map<String, serde_json::Value>) {
    let path = settings_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(s) = serde_json::to_string(data) {
        let _ = std::fs::write(path, s);
    }
}

/// Windows-1252 nach Unicode; nicht belegte Bytes werden wie bei `errors="replace"` zu U+FFFD.
pub fn decode_cp1252(raw: &[u8]) -> String {
    const HIGH: [u16; 32] = [
        0x20AC, 0xFFFD, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160,
        0x2039, 0x0152, 0xFFFD, 0x017D, 0xFFFD, 0xFFFD, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022,
        0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0xFFFD, 0x017E, 0x0178,
    ];
    raw.iter()
        .map(|&b| match b {
            0x80..=0x9F => char::from_u32(HIGH[(b - 0x80) as usize] as u32).unwrap(),
            _ => b as char,
        })
        .collect()
}

/// Text einer Datei: UTF-8 (mit oder ohne BOM), sonst Windows-1252 wie ältere Windows-Editoren.
pub fn decode_text(raw: &[u8]) -> String {
    let body = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    match std::str::from_utf8(body) {
        Ok(s) => s.to_string(),
        Err(_) => decode_cp1252(raw),
    }
}

/// Alle .txt-Dateien eines Ordners, alphabetisch (`load_texts`). Fehlt der Ordner, ist die Liste leer.
pub fn load_texts(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.to_lowercase().ends_with(".txt"))
        .collect();
    names.sort();
    let mut texts = Vec::new();
    for name in names {
        let Ok(raw) = std::fs::read(folder.join(&name)) else {
            continue;
        };
        let text = decode_text(&raw);
        let t = py::strip(&text);
        if !t.is_empty() {
            texts.push(t.to_string());
        }
    }
    texts
}

/// Öffnet einen Ordner im Dateimanager.
pub fn open_folder(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(windows)]
    let cmd = "explorer";
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let cmd = "xdg-open";
    std::process::Command::new(cmd)
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
}
