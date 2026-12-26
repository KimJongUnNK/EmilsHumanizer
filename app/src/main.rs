//! Humanizer: schreibt deutsche Texte mit einem lokalen Sprachmodell (Ollama) so um, dass sie nach Mensch klingen.
//!
//! Ohne Argumente startet die Oberfläche. Für Build-Prüfung, Testreihe, Netzwerk-Nachweis und Training gibt es Befehle:
//!
//! - `Humanizer --selftest <datei.json>`: schreibt Version und eingebaute Teile als JSON.
//! - `Humanizer umschreiben <datei> [--stil S] [--modell M] [--vorlage V] [--seed N] [--docx ziel.docx]`: schreibt eine
//!   Datei um, Ergebnis auf stdout; mit `--docx` (Eingabe .docx) zusätzlich als Word-Datei mit Originalformatierung.
//! - `Humanizer einrichten [--modell M] [--plan]`: dieselbe Einrichtung wie beim ersten Start; `--plan` zeigt nur, was
//!   passieren würde.
//! - `Humanizer korpus [--roh] <dateien oder ordner>`: bereinigte Absätze aus PDF, Word und Text als JSON-Zeilen
//!   (`--roh`: .txt-Dateien sind rohe PDF-Auszüge und werden auch bereinigt).
//! - `Humanizer trainingspaare <paare.jsonl> [--saetze] [--ziel datei.jsonl]`: Paare aus KI-Fassung und Original als
//!   Chat-Beispiele fürs Training, mit `--saetze` einzelne Sätze statt ganzer Absätze. Ohne `--ziel` auf stdout; in
//!   PowerShell kommt bei `>` nichts an, dort immer `--ziel` nehmen.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod gui;
mod instance;
mod wach;

use std::sync::{Arc, OnceLock};

use humanizer_core::text::PoolEntry;

macro_rules! pool_bytes {
    ($g:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/pool_", $g, ".bin"))
    };
}

struct Bundled {
    texts: usize,
    pool: Arc<Vec<PoolEntry>>,
}

fn unpack(packed: &[u8]) -> Bundled {
    let mut raw = Vec::new();
    brotli_decompressor::BrotliDecompress(&mut &packed[..], &mut raw)
        .expect("eingebettete Texte beschädigt");
    let v: serde_json::Value = serde_json::from_slice(&raw).expect("eingebettete Texte beschädigt");
    Bundled {
        texts: v["texte"].as_u64().unwrap_or(0) as usize,
        pool: Arc::new(
            serde_json::from_value(v["pool"].clone()).expect("eingebettete Texte beschädigt"),
        ),
    }
}

/// Die mitgelieferten Beispieltexte einer Textsorte, erst beim ersten Gebrauch entpackt.
fn bundled(group: &str) -> &'static Bundled {
    static SACHLICH: OnceLock<Bundled> = OnceLock::new();
    static BERICHT: OnceLock<Bundled> = OnceLock::new();
    static LOCKER: OnceLock<Bundled> = OnceLock::new();
    match group {
        "sachlich" => SACHLICH.get_or_init(|| unpack(pool_bytes!("sachlich"))),
        "bericht" => BERICHT.get_or_init(|| unpack(pool_bytes!("bericht"))),
        _ => LOCKER.get_or_init(|| unpack(pool_bytes!("locker"))),
    }
}

pub fn group_pool(group: &str) -> Arc<Vec<PoolEntry>> {
    bundled(group).pool.clone()
}

/// Ein winziges PDF mit Textebene, damit der Selbsttest den PDF-Leser wirklich durchläuft.
const TEST_PDF: &[u8] = include_bytes!("selbsttest.pdf");

fn selftest(target: &str) -> std::io::Result<()> {
    let pdf = humanizer_core::docs::read_pdf_pages(TEST_PDF)
        .map(|(pages, _)| pages.concat().contains("Selbsttest"))
        .unwrap_or(false);
    let docx = humanizer_core::docs::docx_xml_text(
        r#"<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>Selbsttest</w:t></w:r></w:p></w:body></w:document>"#,
    )
    .map(|t| t == "Selbsttest")
    .unwrap_or(false);
    let report = serde_json::json!({
        "build": humanizer_core::update::BUILD,
        "pdf": pdf,
        "docx": docx,
        "sachlich": bundled("sachlich").texts,
        "bericht": bundled("bericht").texts,
        "locker": bundled("locker").texts,
        "absaetze": (["sachlich", "bericht", "locker"].map(|g| bundled(g).pool.len())),
    });
    std::fs::write(target, report.to_string())
}

/// Unter Windows hat die GUI-.exe keine Konsole. Für die Befehle hängt sie sich an die Konsole, aus der sie kommt.
fn attach_console() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn AttachConsole(pid: u32) -> i32;
        }
        unsafe {
            AttachConsole(u32::MAX);
        }
    }
}

/// Was gerade passiert. Jeder Absatz kommt dreimal dran, `done` zählt dabei weiter.
fn durchgang(done: usize, total: usize) -> String {
    let (nr, absatz) = ((done - 1) / total.max(1), (done - 1) % total.max(1) + 1);
    let was = ["Schreibe um", "Feile nach", "Prüfe jeden Satz"][nr.min(2)];
    format!(
        "Schritt {} von 3: {was} … Absatz {absatz} von {total}",
        nr.min(2) + 1
    )
}

fn rewrite_cli(args: &[String]) -> Result<(), String> {
    use humanizer_core::{ollama, pipeline, store, text};
    let _wach = wach::Wach::halten();
    let mut path = None;
    let mut docx_out: Option<String> = None;
    let mut seed: Option<u64> = None;
    let mut satzweise = true;
    let (mut style, mut model, mut source) = (
        humanizer_core::consts::STYLES[0].0.to_string(),
        humanizer_core::consts::PREFERRED_MODEL.to_string(),
        "Mitgeliefert".to_string(),
    );
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--stil" => style = it.next().cloned().ok_or("--stil braucht einen Wert")?,
            "--modell" => model = it.next().cloned().ok_or("--modell braucht einen Wert")?,
            "--seed" => {
                seed = Some(
                    it.next()
                        .and_then(|v| v.parse().ok())
                        .ok_or("--seed braucht eine Zahl")?,
                )
            }
            // Nur zum Vergleichen: das frühere Umschreiben ganzer Absätze.
            "--absatzweise" => satzweise = false,
            "--vorlage" => source = it.next().cloned().ok_or("--vorlage braucht einen Wert")?,
            "--docx" => {
                docx_out = Some(
                    it.next()
                        .cloned()
                        .ok_or("--docx braucht einen Dateinamen")?,
                )
            }
            other => path = Some(other.to_string()),
        }
    }
    if !humanizer_core::consts::STYLES
        .iter()
        .any(|(name, _)| *name == style)
    {
        return Err(format!("Unbekannter Stil: {style}"));
    }
    let path = path.ok_or(
        "Welche Datei? Humanizer umschreiben <datei> [--stil S] [--modell M] [--vorlage V] [--seed N] [--docx ziel.docx]",
    )?;
    let input = humanizer_core::docs::read_document(std::path::Path::new(&path))
        .map_err(|e| e.to_string())?;
    if docx_out.is_some() && !path.to_lowercase().ends_with(".docx") {
        return Err("--docx geht nur, wenn die Eingabe eine .docx ist.".into());
    }
    let url = ollama::default_url();
    let client = ollama::Ollama::new(&url);
    client.ensure(15).map_err(|e| e.to_string())?;
    let own = if source == "Meine Texte" {
        humanizer_core::korpus::corpus_texts(&store::user_dir())
    } else {
        Vec::new()
    };
    let (pool, note) = pipeline::plan_pool(&source, &style, &own, &group_pool);
    let index = pipeline::similarity_index(&source, &own, &pool);
    let mut m = ollama::OllamaModel::new(client, model, satzweise);
    let mut pruefer = if satzweise { m.pruefer() } else { None };
    let mut run = pipeline::Run {
        model: &mut m,
        rng: seed
            .map(humanizer_core::mt::PyRandom::new)
            .unwrap_or_else(humanizer_core::mt::PyRandom::from_entropy),
        cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        index,
        satzweise,
        pruefer: pruefer.as_mut().map(|p| p as &mut dyn pipeline::Model),
    };
    let input = humanizer_core::py::strip(&input).to_string();
    let out = pipeline::humanize_checked(&mut run, &input, &style, &pool, 1, &mut |done, total| {
        if satzweise {
            eprintln!("{}", durchgang(done, total))
        } else {
            eprintln!("Absatz {done} von {total}")
        }
    })
    .map_err(|e| match e {
        pipeline::ModelError::Failed(m) => m,
        pipeline::ModelError::Cancelled => "Abgebrochen.".into(),
    })?;
    println!("{}", out.text);
    if let Some(ziel) = docx_out {
        let r = humanizer_core::docx_out::write_docx(
            std::path::Path::new(&path),
            std::path::Path::new(&ziel),
            &out.blocks,
        )
        .map_err(|e| e.to_string())?;
        eprintln!("{}", docx_report_line(&ziel, r));
    }
    let warn = text::warnings(
        &input,
        &out.text,
        Some(&out.qualifiers),
        style == "Akademisch",
    );
    for line in [warn, note] {
        if !line.is_empty() {
            eprintln!("{line}");
        }
    }
    Ok(())
}

/// Die Einrichtung ohne Oberfläche, auch für den Test auf einem frischen Windows in CI.
fn setup_cli(args: &[String]) -> Result<(), String> {
    use humanizer_core::{ollama, setup};
    let (ram, vram) = ollama::system_memory();
    let mut model = setup::recommended_model(ram, vram).to_string();
    let mut plan = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--modell" => model = it.next().cloned().ok_or("--modell braucht einen Wert")?,
            "--plan" => plan = true,
            other => return Err(format!("Unbekannte Angabe: {other}")),
        }
    }
    println!("RAM {ram:.1?} GB, Grafikspeicher {vram:.1?} GB, Modell {model}");
    if plan {
        let i = setup::latest_installer().map_err(|e| e.to_string())?;
        println!("Ollama-Installer: {} ({} MB)", i.url, i.size / 1_000_000);
        return Ok(());
    }
    let client = ollama::Ollama::new(&ollama::default_url());
    let mut last = None;
    let models = setup::run(
        &client,
        &model,
        &std::sync::atomic::AtomicBool::new(false),
        &mut |step| {
            if last.as_ref() != Some(&step) {
                eprintln!("{step:?}");
                last = Some(step);
            }
        },
    )
    .map_err(|e| e.to_string())?;
    println!("Eingerichtet. Modelle: {}", models.join(", "));
    Ok(())
}

/// Eine Zeile über das Ergebnis der Word-Ausgabe.
pub fn docx_report_line(ziel: &str, r: humanizer_core::docx_out::DocxReport) -> String {
    let mut line = format!(
        "Word-Datei gespeichert: {ziel} ({} Absätze ersetzt",
        r.replaced
    );
    if r.unmatched > 0 {
        line.push_str(&format!(
            ", {} nicht gefunden und unverändert gelassen, weil der Text vorher von Hand geändert wurde",
            r.unmatched
        ));
    }
    line.push(')');
    line
}

/// Bereinigte Absätze aus Dateien oder Ordnern als JSON-Zeilen {"datei", "absatz"}: Grundlage für das Training.
fn korpus_cli(args: &[String]) {
    use std::io::Write;
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut files = Vec::new();
    let raw = args.iter().any(|a| a == "--roh");
    for a in args.iter().filter(|a| *a != "--roh") {
        let p = std::path::PathBuf::from(a);
        if p.is_dir() {
            let mut inner: Vec<_> = std::fs::read_dir(&p)
                .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect())
                .unwrap_or_default();
            inner.sort();
            files.extend(inner);
        } else {
            files.push(p);
        }
    }
    for f in files {
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let Some(text) = humanizer_core::korpus::read_corpus_file_as(&f, raw) else {
            eprintln!("{name}: nichts Brauchbares");
            continue;
        };
        let paragraphs = humanizer_core::text::raw_paragraphs(&text);
        eprintln!("{name}: {} Absätze", paragraphs.len());
        for p in paragraphs {
            let _ = writeln!(out, "{}", serde_json::json!({"datei": name, "absatz": p}));
        }
    }
}

/// JSON-Zeilen {"ki", "original", ...} → Chat-Beispiele im Anfrageformat der App (siehe training/LIESMICH.md).
fn pairs_cli(args: &[String]) -> Result<(), String> {
    use std::io::{BufRead, Write};
    let path = args.first().ok_or(
        "Welche Datei? Humanizer trainingspaare <paare.jsonl> [--saetze] [--ziel datei.jsonl]",
    )?;
    let saetze = args.iter().any(|a| a == "--saetze");
    let mut nummer = 0;
    let file = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let ziel: Box<dyn Write> = match args.iter().position(|a| a == "--ziel") {
        Some(i) => {
            let z = args.get(i + 1).ok_or("--ziel braucht einen Dateinamen")?;
            Box::new(std::fs::File::create(z).map_err(|e| format!("{z}: {e}"))?)
        }
        None => Box::new(std::io::stdout().lock()),
    };
    let mut out = std::io::BufWriter::new(ziel);
    let (mut kept, mut dropped) = (0, 0);
    for line in std::io::BufReader::new(file).lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
            dropped += 1;
            continue;
        };
        if saetze {
            let zeilen = humanizer_core::training::satz_zeilen(&v, &mut nummer);
            kept += zeilen.len();
            for z in zeilen {
                writeln!(out, "{z}").map_err(|e| e.to_string())?;
            }
            continue;
        }
        match humanizer_core::training::pair_line(&v) {
            Some(p) => {
                kept += 1;
                writeln!(out, "{p}").map_err(|e| e.to_string())?;
            }
            None => dropped += 1,
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    if saetze {
        eprintln!("{kept} Beispiele aus einzelnen Sätzen");
        return Ok(());
    }
    eprintln!("{kept} Beispiele, {dropped} verworfen (Quellen oder Zitate verändert, zu kurz)");
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--selftest") if args.len() == 3 => {
            if let Err(e) = selftest(&args[2]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Some("korpus") => {
            attach_console();
            korpus_cli(&args[2..]);
        }
        Some("trainingspaare") => {
            attach_console();
            if let Err(e) = pairs_cli(&args[2..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Some("einrichten") => {
            attach_console();
            if let Err(e) = setup_cli(&args[2..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Some("umschreiben") => {
            attach_console();
            if let Err(e) = rewrite_cli(&args[2..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        first => {
            if !instance::claim(first == Some(instance::AFTER_UPDATE)) {
                return;
            }
            if let Ok(exe) = std::env::current_exe() {
                humanizer_core::update::cleanup_old(&exe);
                instance::forget_download_mark(&exe);
            }
            if let Err(e) = gui::run() {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
}
