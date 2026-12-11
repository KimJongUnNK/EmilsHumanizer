//! Humanizer: schreibt deutsche Texte mit einem lokalen Sprachmodell (Ollama) so um, dass sie nach Mensch klingen.
//!
//! Ohne Argumente startet die Oberfläche. Für Build-Prüfung, Testreihe und Netzwerk-Nachweis gibt es zwei Befehle:
//!
//! - `Humanizer --selftest <datei.json>`: schreibt Version und eingebaute Teile als JSON.
//! - `Humanizer umschreiben <datei> [--stil S] [--modell M] [--vorlage V]`: schreibt eine Datei um, Ergebnis auf stdout.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod gui;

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

fn rewrite_cli(args: &[String]) -> Result<(), String> {
    use humanizer_core::{ollama, pipeline, store, text};
    let mut path = None;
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
            "--vorlage" => source = it.next().cloned().ok_or("--vorlage braucht einen Wert")?,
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
        "Welche Datei? Humanizer umschreiben <datei> [--stil S] [--modell M] [--vorlage V]",
    )?;
    let input = humanizer_core::docs::read_document(std::path::Path::new(&path))
        .map_err(|e| e.to_string())?;
    let url = ollama::default_url();
    let client = ollama::Ollama::new(&url);
    client.ensure(15).map_err(|e| e.to_string())?;
    let own = if source == "Meine Texte" {
        store::load_texts(&store::user_dir())
    } else {
        Vec::new()
    };
    let (pool, note) = pipeline::plan_pool(&source, &style, &own, &group_pool);
    let mut m = ollama::OllamaModel {
        ollama: client,
        model,
    };
    let mut run = pipeline::Run {
        model: &mut m,
        rng: humanizer_core::mt::PyRandom::from_entropy(),
        cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    };
    let input = humanizer_core::py::strip(&input).to_string();
    let out = pipeline::humanize_checked(&mut run, &input, &style, &pool, 1, &mut |done, total| {
        eprintln!("Absatz {done} von {total}")
    })
    .map_err(|e| match e {
        pipeline::ModelError::Failed(m) => m,
        pipeline::ModelError::Cancelled => "Abgebrochen.".into(),
    })?;
    println!("{}", out.text);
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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--selftest") if args.len() == 3 => {
            if let Err(e) = selftest(&args[2]) {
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
        _ => {
            if let Ok(exe) = std::env::current_exe() {
                humanizer_core::update::cleanup_old(&exe);
            }
            if let Err(e) = gui::run() {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
}
