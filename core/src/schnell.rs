//! Schnelle Fassung eines Modells für kleine Grafikkarten.
//!
//! gemma3:12b braucht rund 7,5 GB Grafikspeicher. Auf einer Karte mit 8 GB rechnet deshalb der Prozessor einen Teil mit,
//! und alles dauert mehr als doppelt so lang. Ollama bringt `llama-quantize` mit. Damit speichert die App das Modell
//! einmalig etwas gröber ab, sodass es ganz auf die Karte passt. Das Original bleibt, wie es ist. Heruntergeladen wird
//! dafür nichts.
//!
//! Gröber werden nur die Teile, bei denen es am wenigsten schadet: die mit Q6 gespeicherten auf Q4 und in den mittleren
//! Schichten die großen Tabellen auf Q3. Rund 500 der 626 Teile bleiben bitgenau gleich. Alles auf Q3_K_M wäre noch
//! kleiner, schreibt aber deutlich schlechteres Deutsch.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::ollama::{passt_ganz, program, schneller_name, Ollama, OllamaError, ZUSCHLAG_KNAPP_MB};

/// Die schnelle Fassung ist so viel mal so groß wie das Original (gemessen: 6061 statt 6956 MB).
const ANTEIL: f64 = 0.872;
/// Angaben für `llama-quantize`, siehe oben.
const REZEPT: &[&str] = &[
    "--allow-requantize",
    "--token-embedding-type",
    "q4_K",
    "--tensor-type",
    r"blk\.(1[4-9]|2[0-9]|3[0-3])\.ffn_(up|gate)=q3_K",
];

fn quantisierer() -> Option<PathBuf> {
    let ollama = program()?;
    let ordner = ollama.parent()?;
    let name = if cfg!(windows) {
        "llama-quantize.exe"
    } else {
        "llama-quantize"
    };
    [ordner.join("lib/ollama"), ordner.join("../lib/ollama")]
        .into_iter()
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// Der Pfad hinter dem ersten `FROM`: die Datei mit dem Sprachmodell. Ein zweites `FROM` ist der Teil für Bilder.
fn modelldatei(modelfile: &str) -> Option<&str> {
    modelfile
        .lines()
        .find_map(|l| l.strip_prefix("FROM "))
        .map(str::trim)
}

/// Dasselbe Modelfile mit der neuen Datei, ohne Bildteil und Kommentare.
fn neues_modelfile(modelfile: &str, datei: &Path) -> String {
    let mut out = format!("FROM {}\n", datei.display());
    for zeile in modelfile.lines() {
        if !zeile.starts_with("FROM ") && !zeile.starts_with('#') {
            out.push_str(zeile);
            out.push('\n');
        }
    }
    out
}

/// Lohnt es sich? Nur, wenn das Original nicht ganz auf die Karte passt, die schnelle Fassung aber schon.
fn lohnt_sich(original_mb: u64, platz_mb: u64) -> bool {
    let schnell_mb = (original_mb as f64 * ANTEIL) as u64;
    !passt_ganz(original_mb, platz_mb) && schnell_mb + ZUSCHLAG_KNAPP_MB <= platz_mb
}

fn still(cmd: &mut Command) -> &mut Command {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Wartet auf das Programm und beendet es, wenn `cancel` gesetzt wird.
fn laufen_lassen(cmd: &mut Command, cancel: &AtomicBool) -> Result<bool, OllamaError> {
    let fehler = |e: std::io::Error| OllamaError::Failed(e.to_string());
    let mut kind = still(cmd).spawn().map_err(fehler)?;
    loop {
        if let Some(status) = kind.try_wait().map_err(fehler)? {
            return Ok(status.success());
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = kind.kill();
            let _ = kind.wait();
            return Err(OllamaError::Cancelled("Abgebrochen.".into()));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Löscht die Zwischendateien, auch bei einem Fehler.
struct Aufraeumen(Vec<PathBuf>);

impl Drop for Aufraeumen {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Legt die schnelle Fassung an, falls sie fehlt und auf diesem Rechner etwas bringt. `true`: Sie ist neu dazugekommen.
/// `platz_gb` liefert den freien Speicherplatz, `beginnt` läuft, bevor es an die Arbeit geht (rund eine Minute).
pub fn anlegen(
    client: &Ollama,
    model: &str,
    platz_gb: Option<f64>,
    cancel: &AtomicBool,
    beginnt: &mut dyn FnMut(),
) -> Result<bool, OllamaError> {
    let (Some(ziel), Some(karte), Some(werkzeug), Some(ollama)) = (
        schneller_name(model),
        client.platz_auf_der_karte(),
        quantisierer(),
        program(),
    ) else {
        return Ok(false);
    };
    if client.models_with_size()?.iter().any(|(n, _)| *n == ziel) {
        return Ok(false);
    }
    let (modelfile, stufe) = client.modelfile(model)?;
    // Schon gröbere Fassungen noch einmal zu verkleinern, kostet zu viel Qualität.
    let Some(quelle) = modelldatei(&modelfile).filter(|_| stufe == "Q4_K_M") else {
        return Ok(false);
    };
    let Ok(groesse) = std::fs::metadata(quelle).map(|m| m.len()) else {
        return Ok(false);
    };
    // Kurz liegen zwei Kopien da: die Zwischendatei und die in Ollama.
    let braucht_gb = 2.0 * ANTEIL * groesse as f64 / 1e9 + 2.0;
    if !lohnt_sich(groesse >> 20, karte) || platz_gb.is_some_and(|p| p < braucht_gb) {
        return Ok(false);
    }
    beginnt();
    let basis = std::env::temp_dir().join(format!("humanizer-{}", std::process::id()));
    let (gguf, datei) = (
        basis.with_extension("gguf"),
        basis.with_extension("modelfile"),
    );
    let _aufraeumen = Aufraeumen(vec![gguf.clone(), datei.clone()]);
    let gescheitert = || OllamaError::Failed(format!("{model} ließ sich nicht verkleinern."));
    if !laufen_lassen(
        Command::new(werkzeug)
            .args(REZEPT)
            .arg(quelle)
            .arg(&gguf)
            .arg("Q4_K_S"),
        cancel,
    )? {
        return Err(gescheitert());
    }
    std::fs::write(&datei, neues_modelfile(&modelfile, &gguf)).map_err(|_| gescheitert())?;
    if !laufen_lassen(
        Command::new(ollama)
            .args(["create", &ziel, "-f"])
            .arg(&datei)
            .env("OLLAMA_HOST", &client.url),
        cancel,
    )? {
        return Err(gescheitert());
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODELFILE: &str = "# Modelfile generated by \"ollama show\"\nFROM C:\\blobs\\sha256-aa\nFROM C:\\blobs\\sha256-bb\nTEMPLATE \"\"\"{{ .Prompt }}\"\"\"\nPARAMETER top_k 64\n";

    #[test]
    fn modelfile_bekommt_die_neue_datei() {
        assert_eq!(modelldatei(MODELFILE), Some("C:\\blobs\\sha256-aa"));
        let neu = neues_modelfile(MODELFILE, Path::new("neu.gguf"));
        assert_eq!(
            neu,
            "FROM neu.gguf\nTEMPLATE \"\"\"{{ .Prompt }}\"\"\"\nPARAMETER top_k 64\n"
        );
        assert_eq!(modelldatei("PARAMETER top_k 64"), None);
    }

    #[test]
    fn nur_wenn_es_etwas_bringt() {
        assert!(lohnt_sich(6971, 6900)); // 12b auf einer Karte mit 8 GB
        assert!(!lohnt_sich(6971, 15000)); // passt ohnehin
        assert!(!lohnt_sich(6971, 5500)); // passt auch verkleinert nicht
    }
}
