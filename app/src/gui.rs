//! Die Oberfläche. Aufbau, Texte und Verhalten wie in der Python-Version, dazu: Abbrechen während des Umschreibens,
//! ein Fenster mit allen Netzverbindungen der Sitzung und geprüfte Updates.
//!
//! Hintergrund-Threads fassen den Zustand nie direkt an. Sie schicken Ereignisse über einen Kanal, die Oberfläche
//! arbeitet sie zu Beginn jedes Bildes ab.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, FontFamily, FontId, RichText, TextFormat};
use humanizer_core::consts::{
    ACCENT, ADDED, BG, CATALOG, FG, GOOD, MUTED, PANEL, PREFERRED_MODEL, REMOVED, REPO, STYLES,
    STYLE_SOURCES,
};
use humanizer_core::ollama::{self, Ollama, OllamaError};
use humanizer_core::pipeline::{self, ModelError};
use humanizer_core::setup::{self, SetupError, Step};
use humanizer_core::{docs, net, py, store, text, update};
use serde_json::{json, Value};

const NO_MODEL: &str = "Noch nicht eingerichtet. Klick oben auf \"Einrichten\".";
const BUSY: &str = "Gerade läuft ein Umschreiben. Danach noch einmal klicken.";

fn hex(c: &str) -> Color32 {
    let v = u32::from_str_radix(c.trim_start_matches('#'), 16).unwrap_or(0);
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Python gibt Fließkommazahlen kürzestmöglich aus, ganze Werte aber mit ".0".
fn py_float(x: f64) -> String {
    if x.fract() == 0.0 && x.is_finite() {
        format!("{x:.1}")
    } else {
        format!("{x}")
    }
}

fn gb(size: f64) -> String {
    py_float(size).trim_end_matches(".0").replace('.', ",")
}

enum Ev {
    Memory((Option<f64>, Option<f64>)),
    Models(Vec<String>),
    Error(String),
    /// Eine Aufgabe im Hintergrund ist abgestürzt.
    Crashed,
    /// Ollama fehlt (`true`) oder es ist da, hat aber kein Modell.
    NeedsSetup(bool),
    SetupStep(Step),
    SetupDone(Vec<String>),
    SetupFailed(SetupError),
    Progress(usize, usize),
    Result(Box<Done>),
    Cancelled,
    Cleared(usize),
    PullProgress(String, i64),
    Pulled(String, Vec<String>),
    PullError(String),
    PullCancelled(String),
    Deleted(String, Vec<String>),
    UpdateChecked(String),
    UpdateError(String),
    UpdateProgress(i64),
    UpdateReady(PathBuf),
}

struct Done {
    source: String,
    result: String,
    seconds: f64,
    note: String,
    passes: usize,
    qualifiers: Vec<String>,
    sources: Vec<String>,
    blocks: Vec<(String, String)>,
}

/// Zustand der automatischen Einrichtung.
#[derive(Default)]
struct Setup {
    open: bool,
    ollama_missing: bool,
    /// Läuft gerade: was passiert.
    step: Option<Step>,
    problem: String,
    cancel: Arc<AtomicBool>,
}

enum Confirm {
    Delete(String),
    Update,
}

/// Markierungen gelten nur, solange der Text derselbe ist, für den sie berechnet wurden.
#[derive(Default)]
struct Marks {
    text: String,
    spans: Vec<(usize, usize)>,
}

pub struct App {
    /// Steht das Fenster schon so, dass es ganz auf den Bildschirm passt?
    eingepasst: bool,
    tx: Sender<Ev>,
    rx: Receiver<Ev>,
    ctx: egui::Context,
    ollama: Ollama,
    url_problem: Option<String>,
    settings: serde_json::Map<String, Value>,
    installed: Vec<String>,
    memory: (Option<f64>, Option<f64>),
    model: String,
    style: String,
    source: String,
    source_paths: Vec<String>,
    input: String,
    output: String,
    input_marks: Marks,
    output_marks: Marks,
    status: (String, Color32),
    copied: Option<(Instant, (String, Color32))>,
    warning: String,
    busy: bool,
    cancel_run: Arc<AtomicBool>,
    last_style: String,
    clearing: bool,
    pulling: Option<String>,
    cancel_pull: Arc<AtomicBool>,
    pull_status: (String, Color32),
    custom: String,
    updating: bool,
    models_open: bool,
    connections_open: bool,
    confirm: Option<Confirm>,
    setup: Setup,
    logo: egui::TextureHandle,
    /// Geladene Word-Datei: Daraus schreibt "Als Word speichern" eine umgeschriebene Kopie.
    docx_path: Option<std::path::PathBuf>,
    /// Blöcke (Original, Ergebnis) des letzten Laufs.
    last_blocks: Vec<(String, String)>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> App {
        setup_style(&cc.egui_ctx);
        let (tx, rx) = channel();
        let settings = store::load_settings();
        let style = settings
            .get("stil")
            .and_then(Value::as_str)
            .filter(|s| STYLES.iter().any(|(n, _)| n == s))
            .unwrap_or(STYLES[0].0)
            .to_string();
        let source = match settings.get("stilvorlage").and_then(Value::as_str) {
            Some(s) if STYLE_SOURCES.contains(&s) => s.to_string(),
            _ if std::fs::read_dir(store::user_dir()).is_ok_and(|mut d| d.next().is_some()) => {
                "Meine Texte".into()
            }
            _ => "Mitgeliefert".into(),
        };
        let source_paths = settings
            .get("quellen")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .filter(|p| std::path::Path::new(p).exists())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let url = ollama::default_url();
        let url_problem = net::check_ollama_url(&url).err();
        let mut warning = String::new();
        if let Some(w) = net::exposed_ollama_warning(std::env::var("OLLAMA_HOST").ok().as_deref()) {
            warning = w;
        }
        let app = App {
            eingepasst: false,
            tx,
            rx,
            ctx: cc.egui_ctx.clone(),
            ollama: Ollama::new(&url),
            url_problem,
            settings,
            installed: Vec::new(),
            memory: (None, None),
            model: String::new(),
            style,
            source,
            source_paths,
            input: String::new(),
            output: String::new(),
            input_marks: Marks::default(),
            output_marks: Marks::default(),
            docx_path: None,
            last_blocks: Vec::new(),
            status: ("Suche Ollama …".into(), hex(MUTED)),
            copied: None,
            warning,
            busy: false,
            cancel_run: Arc::new(AtomicBool::new(false)),
            last_style: String::new(),
            clearing: false,
            pulling: None,
            cancel_pull: Arc::new(AtomicBool::new(false)),
            pull_status: (String::new(), hex(MUTED)),
            custom: String::new(),
            updating: false,
            models_open: false,
            connections_open: false,
            confirm: None,
            setup: Setup::default(),
            logo: cc.egui_ctx.load_texture(
                "logo",
                egui::ColorImage::from_rgba_unmultiplied(
                    [64, 64],
                    include_bytes!("../../assets/icon-64.rgba"),
                ),
                egui::TextureOptions::LINEAR,
            ),
        };
        if let Some(problem) = &app.url_problem {
            let _ = app.tx.send(Ev::Error(problem.clone()));
        } else {
            let (tx, ctx, client) = (app.tx.clone(), app.ctx.clone(), app.ollama.clone());
            std::thread::spawn(move || {
                let _ = tx.send(Ev::Memory(ollama::system_memory()));
                let _ = tx.send(match client.ensure(15) {
                    Ok(m) if m.is_empty() => Ev::NeedsSetup(false),
                    Ok(m) => Ev::Models(m),
                    Err(OllamaError::NotInstalled(_)) => Ev::NeedsSetup(true),
                    Err(e) => Ev::Error(e.to_string()),
                });
                ctx.request_repaint();
            });
        }
        app
    }

    /// Führt `work` im Hintergrund aus und weckt danach die Oberfläche.
    fn spawn(&self, work: impl FnOnce(&Sender<Ev>) + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _wach = crate::wach::Wach::halten();
            // Stürzt eine Aufgabe ab, muss die Oberfläche es erfahren, sonst wartet sie ewig.
            let lauf = std::panic::AssertUnwindSafe(|| work(&tx));
            if std::panic::catch_unwind(lauf).is_err() {
                let _ = tx.send(Ev::Crashed);
            }
            ctx.request_repaint();
        });
    }

    fn set_status(&mut self, text: impl Into<String>, color: &str) {
        self.status = (text.into(), hex(color));
        self.copied = None;
    }

    fn remember(&mut self) {
        self.settings.insert("modell".into(), json!(self.model));
        self.settings.insert("stil".into(), json!(self.style));
        self.settings
            .insert("stilvorlage".into(), json!(self.source));
        store::save_settings(&self.settings);
    }

    fn set_models(&mut self, models: Vec<String>) {
        self.installed = models;
        if !self.installed.contains(&self.model) {
            let saved = self
                .settings
                .get("modell")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            self.model = if self.installed.contains(&saved) {
                saved
            } else if self.installed.iter().any(|m| m == PREFERRED_MODEL) {
                PREFERRED_MODEL.into()
            } else {
                self.installed.first().cloned().unwrap_or_default()
            };
        }
    }

    fn pull_message(&mut self, text: impl Into<String>, color: &str) {
        if self.models_open {
            self.pull_status = (text.into(), hex(color));
        } else {
            self.set_status(text, color);
        }
    }

    fn handle(&mut self, ev: Ev) {
        match ev {
            Ev::Memory(m) => self.memory = m,
            Ev::Models(models) => {
                let empty = models.is_empty();
                self.set_models(models);
                if empty {
                    self.set_status(NO_MODEL, ACCENT);
                } else {
                    self.set_status("Bereit. Text einfügen und Umschreiben klicken (oder Strg+Enter).", MUTED);
                }
            }
            Ev::Error(message) => {
                self.set_status(message, ACCENT);
                self.clearing = false;
                self.busy = false;
            }
            Ev::Crashed => {
                (self.busy, self.clearing, self.updating) = (false, false, false);
                self.pulling = None;
                let text = "Da ist etwas schiefgegangen. Versuch es noch einmal.";
                if self.setup.step.take().is_some() {
                    self.setup.problem = text.into();
                }
                self.set_status(text, ACCENT);
            }
            Ev::NeedsSetup(ollama_missing) => {
                self.setup.ollama_missing = ollama_missing;
                self.setup.open = true;
                self.set_status(NO_MODEL, ACCENT);
            }
            Ev::SetupStep(step) => {
                if step == Step::StartOllama {
                    self.setup.ollama_missing = false;
                }
                self.setup.step = Some(step);
            }
            Ev::SetupDone(models) => {
                self.setup = Setup::default();
                self.set_models(models);
                self.remember();
                self.set_status(
                    "Fertig eingerichtet. Text einfügen und Umschreiben klicken (oder Strg+Enter).",
                    GOOD,
                );
            }
            Ev::SetupFailed(e) => {
                self.setup.step = None;
                self.setup.problem = e.to_string();
            }
            Ev::Progress(done, total) => {
                let text = if done > total {
                    format!("Prüfe jeden Satz … Absatz {} von {total}", done - total)
                } else {
                    format!("Schreibe um … Absatz {done} von {total}")
                };
                self.set_status(text, MUTED)
            }
            Ev::Cancelled => {
                self.busy = false;
                self.set_status("Abgebrochen. Die Eingabe ist unverändert.", MUTED);
            }
            Ev::Result(done) => self.on_result(*done),
            Ev::Cleared(count) => {
                self.clearing = false;
                self.set_status(
                    if count == 0 {
                        "Es war kein Modell geladen, der Speicher ist schon frei.".to_string()
                    } else {
                        format!(
                            "Speicher freigegeben: {count} Modell{} entladen. Das nächste Umschreiben dauert dadurch \
                             etwas länger.",
                            if count > 1 { "e" } else { "" }
                        )
                    },
                    MUTED,
                );
            }
            Ev::PullProgress(name, percent) => self.pull_message(
                format!("{name}: {percent} % heruntergeladen. Du kannst das Fenster offen lassen und weiterarbeiten."),
                MUTED,
            ),
            Ev::Pulled(name, models) => {
                self.pulling = None;
                self.set_models(models);
                self.pull_message(format!("{name} ist installiert und steht jetzt in der Modell-Auswahl."), GOOD);
            }
            Ev::PullError(message) => {
                self.pulling = None;
                self.pull_message(message, ACCENT);
            }
            Ev::PullCancelled(message) => {
                self.pulling = None;
                self.pull_message(message, MUTED);
            }
            Ev::Deleted(name, models) => {
                let empty = models.is_empty();
                self.set_models(models);
                self.pull_message(format!("{name} ist gelöscht."), MUTED);
                if empty {
                    self.set_status(NO_MODEL, ACCENT);
                }
            }
            Ev::UpdateChecked(latest) => {
                if latest == update::BUILD {
                    self.update_done("Du hast die neueste Version.", MUTED);
                } else if update::BUILD == "dev" {
                    self.update_done(
                        &format!(
                            "Diese Kopie ist selbst gebaut und aktualisiert sich nicht selbst. Die aktuelle Version: \
                             github.com/{REPO}"
                        ),
                        MUTED,
                    );
                } else {
                    self.confirm = Some(Confirm::Update);
                }
            }
            Ev::UpdateError(message) => self.update_done(&message, ACCENT),
            Ev::UpdateProgress(percent) => self.set_status(format!("Lade Update … {percent} %"), MUTED),
            Ev::UpdateReady(new) => self.install_update(new),
        }
    }

    fn update_done(&mut self, text: &str, color: &str) {
        self.updating = false;
        self.set_status(text, color);
    }

    fn on_result(&mut self, d: Done) {
        self.busy = false;
        self.last_blocks = d.blocks.clone();
        self.output = d.result.clone();
        let (gone, added) = text::diff_spans(&d.source, &d.result);
        self.output_marks = Marks {
            text: d.result.clone(),
            spans: added.clone(),
        };
        // Die Eingabe wurde vor dem Umschreiben gestutzt; Markierungen verschieben sich um den Leerraum davor.
        if py::strip(&self.input) == d.source {
            let lead = self.input.chars().count() - py::lstrip(&self.input).chars().count();
            self.input_marks = Marks {
                text: self.input.clone(),
                spans: gone.iter().map(|(a, b)| (a + lead, b + lead)).collect(),
            };
        }
        let kept = text::protected_blocks(&text::split_blocks(&d.source).0).len();
        let mut status = format!("Fertig in {} s", py::round(d.seconds));
        if d.passes > 1 {
            status += &format!(" ({}× nachgebessert)", d.passes - 1);
        }
        status += &format!(
            "  ·  {} % neu formuliert  ·  Satzlängen-Streuung {} → {}  ·  KI-Floskeln {} → {}",
            text::changed_share(&d.result, &added),
            py_float(text::burstiness(&d.source)),
            py_float(text::burstiness(&d.result)),
            text::tell_count(&d.source),
            text::tell_count(&d.result),
        );
        if kept > 0 {
            status +=
                &format!("  ·  {kept} Absätze unverändert (Deckblatt, Verzeichnisse, Platzhalter)");
        }
        self.set_status(status, MUTED);
        let strict = self.last_style == "Akademisch";
        let parts = [
            text::warnings(&d.source, &d.result, Some(&d.qualifiers), strict),
            text::source_hints(&d.source, &d.sources),
            d.note,
        ];
        self.warning = parts
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("  ");
    }

    fn run(&mut self) {
        let text = py::strip(&self.input).to_string();
        if text.is_empty() || self.busy || self.installed.is_empty() {
            return;
        }
        self.busy = true;
        self.input_marks = Marks::default();
        self.warning.clear();
        self.set_status(
            "Schreibe um … jeder Satz wird einzeln geprüft, bei langen Texten dauert das.",
            MUTED,
        );
        let (model, style, source) = (self.model.clone(), self.style.clone(), self.source.clone());
        self.last_style = style.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_run = cancel.clone();
        let (client, paths) = (self.ollama.clone(), self.source_paths.clone());
        self.spawn(move |tx| {
            let start = Instant::now();
            let own = if source == "Meine Texte" {
                humanizer_core::korpus::corpus_texts(&store::user_dir())
            } else {
                Vec::new()
            };
            let (pool, note) = pipeline::plan_pool(&source, &style, &own, &crate::group_pool);
            let index = pipeline::similarity_index(&source, &own, &pool);
            let mut m = ollama::OllamaModel::new(client, model, true);
            let mut pruefer = m.pruefer();
            let mut run = pipeline::Run {
                model: &mut m,
                rng: humanizer_core::mt::PyRandom::from_entropy(),
                cancel,
                index,
                satzweise: true,
                pruefer: pruefer.as_mut().map(|p| p as &mut dyn pipeline::Model),
            };
            let progress_tx = tx.clone();
            let result = pipeline::humanize_checked(
                &mut run,
                &text,
                &style,
                &pool,
                1,
                &mut |done, total| {
                    let _ = progress_tx.send(Ev::Progress(done, total));
                },
            );
            let ev = match result {
                Ok(out) => Ev::Result(Box::new(Done {
                    source: text,
                    result: out.text,
                    seconds: start.elapsed().as_secs_f64(),
                    note,
                    passes: out.passes,
                    qualifiers: out.qualifiers,
                    blocks: out.blocks,
                    sources: paths
                        .iter()
                        .filter_map(|p| docs::read_document(std::path::Path::new(p)).ok())
                        .collect(),
                })),
                Err(ModelError::Cancelled) => Ev::Cancelled,
                Err(ModelError::Failed(m)) => Ev::Error(m),
            };
            let _ = tx.send(ev);
        });
    }

    fn clear_cache(&mut self) {
        if self.busy {
            self.set_status(BUSY, MUTED);
            return;
        }
        self.clearing = true;
        let client = self.ollama.clone();
        self.spawn(move |tx| {
            let _ = tx.send(match client.unload_models() {
                Ok(n) => Ev::Cleared(n),
                Err(e) => Ev::Error(e.to_string()),
            });
        });
    }

    fn copy_output(&mut self, ctx: &egui::Context) {
        let text = py::strip(&self.output).to_string();
        if text.is_empty() {
            return;
        }
        ctx.copy_text(text);
        // Nur kurz anzeigen, damit Zeit und Werte des letzten Durchgangs danach wieder lesbar sind.
        let before = std::mem::replace(&mut self.status, ("Ausgabe kopiert.".into(), hex(MUTED)));
        self.copied = Some((Instant::now(), before));
        ctx.request_repaint_after(Duration::from_millis(1600));
    }

    fn save_docx(&mut self) {
        let Some(src) = self.docx_path.clone() else {
            return;
        };
        let stem = src
            .file_stem()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Text".into());
        let mut dialog = rfd::FileDialog::new()
            .set_title("Als Word speichern")
            .add_filter("Word", &["docx"])
            .set_file_name(format!("{stem} (umgeschrieben).docx"));
        if let Some(dir) = src.parent() {
            dialog = dialog.set_directory(dir);
        }
        let Some(mut dst) = dialog.save_file() else {
            return;
        };
        if dst.extension().is_none() {
            dst.set_extension("docx");
        }
        match humanizer_core::docx_out::write_docx(&src, &dst, &self.last_blocks) {
            Ok(r) => {
                let line = crate::docx_report_line(&dst.to_string_lossy(), r);
                self.set_status(line, if r.unmatched > 0 { ACCENT } else { MUTED });
            }
            Err(e) => self.set_status(e.to_string(), ACCENT),
        }
    }

    fn load_text(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Text laden")
            .add_filter("Texte", &["docx", "pdf", "txt"])
            .add_filter("Word", &["docx"])
            .add_filter("PDF", &["pdf"])
            .add_filter("Text", &["txt"])
            .pick_file()
        else {
            return;
        };
        match docs::read_document(&path) {
            Ok(t) => {
                self.set_status(
                    format!(
                        "Geladen: {} ({} Wörter)",
                        path.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        py::wc(&t)
                    ),
                    MUTED,
                );
                self.input = t;
                self.input_marks = Marks::default();
                let is_docx = path
                    .extension()
                    .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("docx"));
                self.docx_path = is_docx.then(|| path.clone());
                self.last_blocks.clear();
            }
            Err(e) => self.set_status(e.to_string(), ACCENT),
        }
    }

    fn add_sources(&mut self) {
        let paths = rfd::FileDialog::new()
            .set_title("Quellen wählen (Literaturverzeichnis, Quellen-PDFs)")
            .add_filter("Quellen", &["docx", "pdf", "txt"])
            .add_filter("Word", &["docx"])
            .add_filter("PDF", &["pdf"])
            .add_filter("Text", &["txt"])
            .pick_files()
            .unwrap_or_default();
        let mut problems = Vec::new();
        for path in paths {
            if let Err(e) = docs::read_document(&path) {
                problems.push(e.to_string());
                continue;
            }
            let p = path.to_string_lossy().to_string();
            if !self.source_paths.contains(&p) {
                self.source_paths.push(p);
            }
        }
        self.settings
            .insert("quellen".into(), json!(self.source_paths));
        store::save_settings(&self.settings);
        if !problems.is_empty() {
            self.set_status(problems.join("  "), ACCENT);
        }
    }

    fn clear_sources(&mut self) {
        self.source_paths.clear();
        self.settings.insert("quellen".into(), json!([]));
        store::save_settings(&self.settings);
    }

    fn open_own_texts(&mut self) {
        let folder = store::user_dir();
        match store::open_folder(&folder) {
            Ok(()) => self.set_status(
                format!(
                    "Leg dort Texte ab, deren Stil du willst: eigene Arbeiten oder Fachtexte aus deinem Gebiet, als .txt, .docx oder .pdf. Die App bereinigt sie und nimmt Vorbilder zum selben Thema. Ordner: {}",
                    folder.display()
                ),
                MUTED,
            ),
            Err(e) => self.set_status(format!("Der Ordner ließ sich nicht öffnen: {e}"), ACCENT),
        }
    }

    fn start_pull(&mut self, name: String) {
        if name.is_empty() || self.pulling.is_some() {
            return;
        }
        if self.installed.contains(&name) {
            self.pull_message(format!("{name} ist schon installiert."), MUTED);
            return;
        }
        if name.contains('/') {
            self.pull_message(
                format!(
                    "{name}: Modelle mit Benutzernamen stammen nicht aus der offiziellen Ollama-Bibliothek. Lad sie nur, \
                     wenn du der Quelle vertraust. Download startet …"
                ),
                ACCENT,
            );
        } else {
            self.pull_message(format!("{name}: Download startet …"), MUTED);
        }
        self.pulling = Some(name.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_pull = cancel.clone();
        let (client, ctx) = (self.ollama.clone(), self.ctx.clone());
        self.spawn(move |tx| {
            let mut last = -1;
            let progress_tx = tx.clone();
            let result = client.pull_model(
                &name,
                &mut |percent, _| {
                    if percent != last {
                        last = percent;
                        let _ = progress_tx.send(Ev::PullProgress(name.clone(), percent));
                        ctx.request_repaint();
                    }
                },
                &cancel,
            );
            let _ = tx.send(match result.and_then(|_| client.list_models()) {
                Ok(models) => Ev::Pulled(name, models),
                Err(OllamaError::Cancelled(m)) => Ev::PullCancelled(m),
                Err(e) => Ev::PullError(e.to_string()),
            });
        });
    }

    fn start_setup(&mut self) {
        if self.setup.step.is_some() || self.pulling.is_some() {
            return;
        }
        self.setup.step = Some(Step::Check);
        self.setup.problem.clear();
        let cancel = Arc::new(AtomicBool::new(false));
        self.setup.cancel = cancel.clone();
        let memory = self.memory;
        let (client, ctx) = (self.ollama.clone(), self.ctx.clone());
        self.spawn(move |tx| {
            let mut last = None;
            let step_tx = tx.clone();
            // Gleich nach dem Start ist der Speicher noch nicht gemessen, dann käme das kleinste Modell heraus.
            let (ram, vram) = match memory {
                (None, None) => ollama::system_memory(),
                bekannt => bekannt,
            };
            let model = setup::recommended_model(ram, vram);
            let result = setup::run(&client, model, &cancel, &mut |step| {
                if last.as_ref() != Some(&step) {
                    last = Some(step.clone());
                    let _ = step_tx.send(Ev::SetupStep(step));
                    ctx.request_repaint();
                }
            });
            let _ = tx.send(match result {
                Ok(models) => Ev::SetupDone(models),
                Err(e) => Ev::SetupFailed(e),
            });
        });
    }

    fn stop_pull(&mut self) {
        if let Some(name) = self.pulling.clone() {
            self.cancel_pull.store(true, Ordering::Relaxed);
            self.pull_message(format!("{name}: Download wird abgebrochen …"), MUTED);
        }
    }

    fn ask_delete(&mut self, name: String) {
        if self.pulling.is_some() {
            return;
        }
        if self.busy {
            self.pull_message(BUSY, MUTED);
            return;
        }
        self.confirm = Some(Confirm::Delete(name));
    }

    fn delete(&mut self, name: String) {
        let client = self.ollama.clone();
        self.spawn(move |tx| {
            let _ = tx.send(
                match client
                    .delete_model(&name)
                    .and_then(|_| client.list_models())
                {
                    Ok(models) => Ev::Deleted(name, models),
                    Err(e) => Ev::PullError(e.to_string()),
                },
            );
        });
    }

    fn check_update(&mut self) {
        if self.updating {
            return;
        }
        self.updating = true;
        self.set_status("Suche nach einer neueren Version …", MUTED);
        self.spawn(|tx| {
            let _ = tx.send(match update::latest_build() {
                Ok(b) => Ev::UpdateChecked(b),
                Err(e) => Ev::UpdateError(e.to_string()),
            });
        });
    }

    fn download_update(&mut self) {
        let Ok(exe) = std::env::current_exe() else {
            self.update_done(
                "Der Speicherort der App ist unbekannt. Update nicht möglich.",
                ACCENT,
            );
            return;
        };
        let target = PathBuf::from(format!("{}.new", exe.display()));
        let ctx = self.ctx.clone();
        self.spawn(move |tx| {
            let mut last = -1;
            let progress_tx = tx.clone();
            let result = update::download_update(&target, &mut |percent| {
                if percent != last {
                    last = percent;
                    let _ = progress_tx.send(Ev::UpdateProgress(percent));
                    ctx.request_repaint();
                }
            });
            let _ = tx.send(match result {
                Ok(()) => Ev::UpdateReady(target),
                Err(e) => Ev::UpdateError(e.to_string()),
            });
        });
    }

    fn install_update(&mut self, new: PathBuf) {
        let result = std::env::current_exe().and_then(|exe| {
            update::swap_executable(&exe, &new)?;
            std::process::Command::new(&exe)
                .arg(crate::instance::AFTER_UPDATE)
                .spawn()
                .map(|_| ())
        });
        match result {
            Ok(()) => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => self.update_done(
                &format!(
                    "Das Update ließ sich nicht einspielen ({e}). Die App bleibt, wie sie ist."
                ),
                ACCENT,
            ),
        }
    }

    fn machine_text(&self) -> String {
        match self.memory {
            (None, _) => "Dein Rechner: Speicher konnte nicht ermittelt werden.".into(),
            (Some(ram), vram) => {
                let gpu = match vram {
                    Some(v) => format!("{} GB Grafikspeicher", py::round(v)),
                    None => "keine NVIDIA-Grafikkarte erkannt".into(),
                };
                format!("Dein Rechner: {} GB RAM, {gpu}", py::round(ram))
            }
        }
    }
}

fn setup_style(ctx: &egui::Context) {
    // Nur Inter, ohne die eingebauten egui-Schriften: spart fast ein Megabyte. Die normale Schnittart ist vollständig
    // (Latein, Griechisch, Kyrillisch, Sonderzeichen), die fetten nur für Titel und Knöpfe und darum gekürzt.
    let mut fonts = egui::FontDefinitions::empty();
    for (name, data) in [
        (
            "inter",
            &include_bytes!("../../assets/fonts/Inter-Regular-voll.ttf")[..],
        ),
        (
            "inter-semi",
            &include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")[..],
        ),
        (
            "inter-black",
            &include_bytes!("../../assets/fonts/Inter-Black.ttf")[..],
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(egui::FontData::from_static(data)));
    }
    for (family, list) in [
        (FontFamily::Proportional, vec!["inter"]),
        (FontFamily::Monospace, vec!["inter"]),
        (FontFamily::Name("semi".into()), vec!["inter-semi", "inter"]),
        (
            FontFamily::Name("black".into()),
            vec!["inter-black", "inter"],
        ),
    ] {
        fonts
            .families
            .insert(family, list.into_iter().map(str::to_string).collect());
    }
    ctx.set_fonts(fonts);

    let mut visuals = egui::Visuals::dark();
    let (bg, panel, fg) = (hex(BG), hex(PANEL), hex(FG));
    visuals.panel_fill = bg;
    visuals.window_fill = bg;
    visuals.extreme_bg_color = panel;
    visuals.faint_bg_color = panel;
    visuals.override_text_color = Some(fg);
    visuals.selection.bg_fill = hex(ACCENT).gamma_multiply(0.6);
    visuals.hyperlink_color = hex(ACCENT);
    for w in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.corner_radius = egui::CornerRadius::same(4);
        w.bg_stroke = egui::Stroke::NONE;
    }
    visuals.widgets.inactive.weak_bg_fill = panel;
    visuals.widgets.inactive.bg_fill = panel;
    visuals.widgets.hovered.weak_bg_fill = hex("#333333");
    visuals.widgets.hovered.bg_fill = hex("#333333");
    visuals.widgets.active.weak_bg_fill = hex("#3d3d3d");
    visuals.widgets.open.weak_bg_fill = hex("#333333");
    visuals.window_stroke = egui::Stroke::new(1.0, hex("#2e2e2e"));
    ctx.set_visuals(visuals);
    ctx.global_style_mut(|s| {
        s.spacing.button_padding = egui::vec2(12.0, 5.0);
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        // Zeilen so hoch wie die Knöpfe, damit Beschriftungen mittig daneben stehen.
        s.spacing.interact_size.y = 30.0;
        s.text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.0));
        s.text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(12.0));
    });
}

fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semi".into()))
}

fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(hex(MUTED))
}

fn button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()))
}

/// Text mit farbig hinterlegten Zeichenbereichen (Zeichen, nicht Bytes).
fn marked_job(text: &str, marks: &Marks, color: Color32, wrap: f32) -> egui::text::LayoutJob {
    let font = FontId::proportional(15.0);
    let plain = TextFormat::simple(font.clone(), hex(FG));
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = wrap;
    if marks.text != text || marks.spans.is_empty() {
        job.append(text, 0.0, plain);
        return job;
    }
    let starts: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain([text.len()])
        .collect();
    let byte = |c: usize| starts[c.min(starts.len() - 1)];
    let mut pos = 0;
    for &(a, b) in &marks.spans {
        let (a, b) = (byte(a), byte(b));
        if a < pos || b < a {
            continue;
        }
        job.append(&text[pos..a], 0.0, plain.clone());
        job.append(
            &text[a..b],
            0.0,
            TextFormat {
                background: color,
                ..plain.clone()
            },
        );
        pos = b;
    }
    job.append(&text[pos..], 0.0, plain);
    job
}

fn pane(
    ui: &mut egui::Ui,
    title: &str,
    id: &str,
    text: &mut String,
    marks: &Marks,
    color: Color32,
) -> bool {
    ui.label(muted(title));
    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
        ui.fonts_mut(|f| f.layout_job(marked_job(buf.as_str(), marks, color, wrap)))
    };
    let mut changed = false;
    egui::Frame::new()
        .fill(hex(PANEL))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(id)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let r = ui.add_sized(
                        ui.available_size(),
                        egui::TextEdit::multiline(text)
                            .id_salt(id)
                            .frame(egui::Frame::NONE)
                            .background_color(hex(PANEL))
                            .desired_width(f32::INFINITY)
                            .layouter(&mut layouter),
                    );
                    changed = r.changed();
                });
        });
    changed
}

/// Platz für die Taskleiste.
const TASKLEISTE: f32 = 56.0;

/// Neue Position und Innengröße, falls das Fenster unten oder rechts aus dem Bildschirm ragt. Bei 1080 Zeilen und 125 %
/// setzt Windows es sonst so tief, dass der Knopf "Umschreiben" nicht zu sehen ist.
fn einpassen(
    bildschirm: egui::Vec2,
    aussen: egui::Rect,
    innen: egui::Vec2,
) -> Option<(egui::Pos2, egui::Vec2)> {
    let platz = egui::vec2(bildschirm.x, bildschirm.y - TASKLEISTE);
    let hier = egui::Rect::from_min_size(egui::Pos2::ZERO, bildschirm).contains(aussen.min);
    if !hier || aussen.right() <= platz.x && aussen.bottom() <= platz.y {
        return None;
    }
    let rahmen = aussen.size() - innen;
    let innen = innen.min(platz - rahmen);
    let ecke = (platz - innen - rahmen) / 2.0;
    Some((ecke.to_pos2(), innen))
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.eingepasst {
            let lage = ctx.input(|i| {
                let v = i.viewport();
                Some((v.monitor_size?, v.outer_rect?, v.inner_rect?.size()))
            });
            if let Some((bildschirm, aussen, innen)) = lage {
                self.eingepasst = true;
                if let Some((ecke, innen)) = einpassen(bildschirm, aussen, innen) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(innen));
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(ecke));
                }
            }
        }
        while let Ok(ev) = self.rx.try_recv() {
            self.handle(ev);
        }
        if let Some((at, before)) = &self.copied {
            if at.elapsed() >= Duration::from_millis(1500) {
                self.status = before.clone();
                self.copied = None;
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)) {
            self.run();
        }
        if self.pulling.is_some() || self.busy || self.updating || self.setup.step.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        egui::Panel::top("kopf")
            .frame(egui::Frame::new().fill(hex(BG)).inner_margin(egui::Margin {
                left: 24,
                right: 24,
                top: 18,
                bottom: 6,
            }))
            .show_separator_line(false)
            .show(ui, |ui| self.header(ui));
        egui::Panel::bottom("fuss")
            .frame(egui::Frame::new().fill(hex(BG)).inner_margin(egui::Margin {
                left: 24,
                right: 24,
                top: 8,
                bottom: 16,
            }))
            .show_separator_line(false)
            .show(ui, |ui| self.footer(ui, &ctx));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(hex(BG)).inner_margin(egui::Margin {
                left: 24,
                right: 24,
                top: 8,
                bottom: 0,
            }))
            .show(ui, |ui| {
                let (removed, added) = (hex(REMOVED), hex(ADDED));
                ui.columns(2, |cols| {
                    if pane(
                        &mut cols[0],
                        "Eingabe  ·  rot = gestrichen",
                        "eingabe",
                        &mut self.input,
                        &self.input_marks,
                        removed,
                    ) {
                        // Sobald die Eingabe bearbeitet wird, stimmen die Markierungen nicht mehr.
                        self.input_marks = Marks::default();
                    }
                    pane(
                        &mut cols[1],
                        "Ausgabe  ·  grün = neu formuliert",
                        "ausgabe",
                        &mut self.output,
                        &self.output_marks,
                        added,
                    );
                });
            });

        if self.setup.open {
            self.setup_dialog(&ctx);
        }
        if self.models_open {
            self.models_window(&ctx);
        }
        if self.connections_open {
            self.connections_window(&ctx);
        }
        self.confirm_dialog(&ctx);
    }
}

impl App {
    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(egui::vec2(34.0, 34.0)));
            ui.label(
                RichText::new("HUMANIZER")
                    .font(FontId::new(30.0, FontFamily::Name("black".into()))),
            );
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(muted("Modell"));
            let before = self.model.clone();
            egui::ComboBox::from_id_salt("modell")
                .width(190.0)
                .selected_text(if self.model.is_empty() {
                    "–".to_string()
                } else {
                    self.model.clone()
                })
                .show_ui(ui, |ui| {
                    for m in self.installed.clone() {
                        ui.selectable_value(&mut self.model, m.clone(), m);
                    }
                });
            if self.installed.is_empty() && self.url_problem.is_none() {
                let go = egui::Button::new(RichText::new("Einrichten").color(Color32::WHITE));
                if ui.add(go.fill(hex(ACCENT))).clicked() {
                    self.setup.open = true;
                }
            }
            if ui.add(button("Modelle …")).clicked() {
                self.models_open = true;
            }
            ui.add_space(16.0);
            ui.label(muted("Stil"));
            let style_before = self.style.clone();
            egui::ComboBox::from_id_salt("stil")
                .width(130.0)
                .selected_text(self.style.clone())
                .show_ui(ui, |ui| {
                    for (name, _) in STYLES {
                        ui.selectable_value(&mut self.style, name.to_string(), *name);
                    }
                });
            if before != self.model || style_before != self.style {
                self.remember();
            }
        });
        // Zweite Zeile, damit nichts abgeschnitten wird, wenn Windows auf dem Laptop hochskaliert.
        ui.horizontal_wrapped(|ui| {
            ui.label(muted("Stilvorlage"));
            let before = self.source.clone();
            egui::ComboBox::from_id_salt("vorlage")
                .width(130.0)
                .selected_text(self.source.clone())
                .show_ui(ui, |ui| {
                    for s in STYLE_SOURCES {
                        ui.selectable_value(&mut self.source, s.to_string(), *s);
                    }
                });
            if before != self.source {
                self.remember();
            }
            if ui.add(button("Meine Texte …")).clicked() {
                self.open_own_texts();
            }
            ui.add_space(12.0);
            if ui.add(button("Text laden …")).clicked() {
                self.load_text();
            }
            if ui.add(button("Quellen …")).clicked() {
                self.add_sources();
            }
            let n = self.source_paths.len();
            ui.label(muted(if n > 0 {
                format!("{n} Quelle{} geladen", if n != 1 { "n" } else { "" })
            } else {
                "keine Quellen".into()
            }));
            if n > 0 && ui.add(button("Quellen leeren")).clicked() {
                self.clear_sources();
            }
        });
    }

    fn footer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if !self.warning.is_empty() {
            ui.add(egui::Label::new(RichText::new(self.warning.clone()).color(hex(ACCENT))).wrap());
            ui.add_space(4.0);
        }
        ui.horizontal(|ui| {
            let go = if self.busy {
                egui::Button::new(
                    RichText::new("Abbrechen")
                        .font(semi(15.0))
                        .color(Color32::WHITE),
                )
                .fill(hex("#7a2a2a"))
            } else {
                egui::Button::new(
                    RichText::new("Umschreiben")
                        .font(semi(15.0))
                        .color(Color32::WHITE),
                )
                .fill(hex(ACCENT))
            };
            let can_run = !self.installed.is_empty() || self.busy;
            if ui
                .add_enabled(can_run, go.min_size(egui::vec2(140.0, 36.0)))
                .on_hover_text("Strg+Enter")
                .clicked()
            {
                if self.busy {
                    self.cancel_run.store(true, Ordering::Relaxed);
                    self.set_status("Breche nach dem laufenden Absatz ab …", MUTED);
                } else {
                    self.run();
                }
            }
            if ui
                .add(button("Kopieren").min_size(egui::vec2(0.0, 36.0)))
                .clicked()
            {
                self.copy_output(ctx);
            }
            if self.docx_path.is_some()
                && ui
                    .add_enabled(
                        !self.busy && !self.last_blocks.is_empty(),
                        button("Als Word speichern …").min_size(egui::vec2(0.0, 36.0)),
                    )
                    .on_hover_text(
                        "Kopie der geladenen Word-Datei mit dem umgeschriebenen Text. Formatierung, Überschriften, \
                         Verzeichnisse, Tabellen und Bilder bleiben.",
                    )
                    .clicked()
            {
                self.save_docx();
            }
            if ui
                .add_enabled(
                    !self.clearing,
                    button("Cache leeren").min_size(egui::vec2(0.0, 36.0)),
                )
                .clicked()
            {
                self.clear_cache();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Unten statt oben: Oben wird es bei Windows-Skalierung auf Laptops zu eng.
                if ui
                    .add_enabled(
                        !self.updating,
                        button("Update").min_size(egui::vec2(0.0, 36.0)),
                    )
                    .clicked()
                {
                    self.check_update();
                }
                if ui
                    .add(button("Verbindungen").min_size(egui::vec2(0.0, 36.0)))
                    .on_hover_text("Jede Netzverbindung dieser Sitzung")
                    .clicked()
                {
                    self.connections_open = true;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(self.status.0.clone()).color(self.status.1))
                            .wrap(),
                    )
                    .on_hover_text(self.status.0.clone());
                });
            });
        });
    }

    fn setup_dialog(&mut self, ctx: &egui::Context) {
        let model = setup::recommended_model(self.memory.0, self.memory.1);
        let size = setup::model_size(model).unwrap_or(0.0);
        let (mut start, mut close) = (false, false);
        egui::Modal::new(egui::Id::unique("einrichten")).show(ctx, |ui| {
            ui.set_width(480.0);
            ui.label(
                RichText::new("EINRICHTEN")
                    .font(FontId::new(22.0, FontFamily::Name("black".into()))),
            );
            ui.add_space(8.0);
            if let Some(step) = &self.setup.step {
                let (text, percent) = match step {
                    Step::Check => ("Prüfe, was schon da ist …".to_string(), None),
                    Step::DownloadOllama(p) => (format!("Lade Ollama … {p} %"), Some(*p)),
                    Step::InstallOllama => {
                        ("Installiere Ollama … das dauert ein paar Minuten.".into(), None)
                    }
                    Step::StartOllama => ("Starte Ollama …".into(), None),
                    Step::DownloadModel(name, p) => (format!("Lade {name} … {p} %"), Some(*p)),
                    Step::SpeedUp(name) => (
                        format!("Passe {name} an deine Grafikkarte an … rund eine Minute."),
                        None,
                    ),
                };
                let stopping = self.setup.cancel.load(Ordering::Relaxed);
                ui.label(if stopping { "Breche ab …".into() } else { text });
                ui.add_space(8.0);
                match percent {
                    Some(p) => {
                        ui.add(egui::ProgressBar::new(p as f32 / 100.0).fill(hex(ACCENT)));
                    }
                    None => {
                        ui.spinner();
                    }
                }
                ui.add_space(8.0);
                ui.label(muted("Lass die App so lange offen. Danach kannst du sofort loslegen."));
                ui.add_space(12.0);
                let can_stop = !stopping && *step != Step::InstallOllama;
                if ui.add_enabled(can_stop, button("Abbrechen")).clicked() {
                    self.setup.cancel.store(true, Ordering::Relaxed);
                }
                return;
            }
            let what = if self.setup.ollama_missing {
                format!(
                    "Einmalig lädt die App zwei Dinge herunter: Ollama (rund 2 GB), das Programm, in dem die KI auf \
                     deinem Rechner läuft, und das passende Modell {model} ({} GB). Ollama wird dabei installiert.",
                    gb(size)
                )
            } else {
                format!(
                    "Ollama ist da. Einmalig lädt die App jetzt noch das passende Modell {model} ({} GB).",
                    gb(size)
                )
            };
            ui.add(egui::Label::new(what).wrap());
            ui.add_space(6.0);
            ui.label(muted(self.machine_text()));
            ui.add(
                egui::Label::new(muted(
                    "Danach läuft alles ohne Internet, deine Texte bleiben auf diesem Rechner. Ein anderes Modell \
                     kannst du später unter \"Modelle …\" wählen.",
                ))
                .wrap(),
            );
            if !self.setup.problem.is_empty() {
                ui.add_space(8.0);
                let problem = RichText::new(self.setup.problem.clone()).color(hex(ACCENT));
                ui.add(egui::Label::new(problem).wrap());
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let label = if self.setup.problem.is_empty() {
                    "Einrichten"
                } else {
                    "Noch einmal versuchen"
                };
                let go = egui::Button::new(RichText::new(label).font(semi(15.0)).color(Color32::WHITE))
                    .fill(hex(ACCENT))
                    .min_size(egui::vec2(140.0, 36.0));
                start = ui.add(go).clicked();
                close = ui
                    .add(button("Später").min_size(egui::vec2(0.0, 36.0)))
                    .clicked();
            });
        });
        if start {
            self.start_setup();
        }
        if close {
            self.setup.open = false;
        }
    }

    fn models_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut action: Option<(String, &'static str)> = None;
        egui::Window::new(RichText::new("MODELLE").font(FontId::new(22.0, FontFamily::Name("black".into()))))
            .id(egui::Id::unique("modelle"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(muted(self.machine_text()));
                ui.add_space(8.0);
                egui::Grid::new("katalog").num_columns(5).spacing([18.0, 10.0]).striped(false).show(ui, |ui| {
                    for h in ["Modell", "Download", "Braucht", "Beschreibung", ""] {
                        ui.label(muted(h));
                    }
                    ui.end_row();
                    for (name, size, need_vram, need_ram, note) in CATALOG {
                        ui.label(RichText::new(*name).font(semi(14.0)));
                        ui.label(format!("{} GB", gb(*size)));
                        ui.label(format!("{need_vram} GB Grafikspeicher\noder {need_ram} GB RAM (langsamer)"));
                        let verdict = text::verdict(*need_vram as f64, *need_ram as f64, self.memory.0, self.memory.1);
                        let color = match verdict.as_str() {
                            "läuft flüssig" => GOOD,
                            "zu groß für diesen Rechner" => ACCENT,
                            _ => MUTED,
                        };
                        let mut fit = Vec::new();
                        if self.installed.iter().any(|m| m == name) {
                            fit.push("Installiert".to_string());
                        }
                        if !verdict.is_empty() {
                            fit.push(format!("Auf deinem Rechner: {verdict}"));
                        }
                        ui.vertical(|ui| {
                            ui.add(egui::Label::new(*note).extend());
                            ui.add(egui::Label::new(RichText::new(fit.join("  ·  ")).color(hex(color))).extend());
                        });
                        let (label, enabled) = if self.pulling.as_deref() == Some(name) {
                            ("Abbrechen", true)
                        } else if self.installed.iter().any(|m| m == name) {
                            ("Löschen", self.pulling.is_none())
                        } else {
                            ("Herunterladen", self.pulling.is_none())
                        };
                        if ui.add_enabled(enabled, button(label).min_size(egui::vec2(120.0, 0.0))).clicked() {
                            action = Some((name.to_string(), label));
                        }
                        ui.end_row();
                    }
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.label(muted("Anderes Modell"));
                    ui.add(egui::TextEdit::singleline(&mut self.custom).desired_width(220.0));
                    let custom_pull =
                        self.pulling.as_ref().is_some_and(|p| !CATALOG.iter().any(|(n, ..)| n == p));
                    let label = if custom_pull { "Abbrechen" } else { "Herunterladen" };
                    if ui.add_enabled(custom_pull || self.pulling.is_none(), button(label)).clicked() {
                        action = Some((py::strip(&self.custom).to_string(), if custom_pull { "Abbrechen" } else { "Herunterladen" }));
                    }
                    ui.label(muted("Name von ollama.com/library, z. B. llama3.1:8b"));
                });
                let others: Vec<String> =
                    self.installed.iter().filter(|m| !CATALOG.iter().any(|(n, ..)| n == m)).cloned().collect();
                if !others.is_empty() {
                    ui.add_space(10.0);
                    ui.label(muted("Weitere installierte Modelle"));
                    for name in others {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&name).font(semi(14.0)));
                            if ui.add_enabled(self.pulling.is_none(), button("Löschen")).clicked() {
                                action = Some((name.clone(), "Löschen"));
                            }
                        });
                    }
                }
                if !self.pull_status.0.is_empty() {
                    ui.add_space(8.0);
                    ui.add(egui::Label::new(RichText::new(self.pull_status.0.clone()).color(self.pull_status.1)).wrap());
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Größen und Anforderungen sind Richtwerte. Ohne passende Grafikkarte läuft ein Modell über den \
                         RAM, nur deutlich langsamer.",
                    )
                    .small()
                    .color(hex(MUTED)),
                );
            });
        self.models_open = open;
        match action {
            Some((_, "Abbrechen")) => self.stop_pull(),
            Some((name, "Löschen")) => self.ask_delete(name),
            Some((name, _)) => self.start_pull(name),
            None => {}
        }
    }

    fn connections_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new(RichText::new("VERBINDUNGEN").font(FontId::new(22.0, FontFamily::Name("black".into()))))
            .id(egui::Id::unique("verbindungen"))
            .open(&mut open)
            .collapsible(false)
            .default_width(640.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(muted(
                    "Jede Verbindung, die die App in dieser Sitzung aufbauen wollte. Erlaubt sind nur Ollama auf diesem \
                     Rechner und GitHub, wenn du auf Update klickst oder die Einrichtung Ollama holt. Alles andere \
                     blockiert die App selbst.",
                ));
                ui.add_space(8.0);
                let list = net::connections();
                if list.is_empty() {
                    ui.label("Noch keine Verbindung.");
                }
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    egui::Grid::new("liste").num_columns(4).spacing([14.0, 4.0]).show(ui, |ui| {
                        for c in list.iter().rev().take(300) {
                            let age = c.at.elapsed().map(|d| d.as_secs()).unwrap_or(0);
                            ui.label(muted(match age {
                                0..=59 => format!("vor {age} s"),
                                60..=3599 => format!("vor {} min", age / 60),
                                _ => format!("vor {} h", age / 3600),
                            }));
                            ui.label(RichText::new(&c.host).font(semi(13.0)));
                            ui.label(format!("{} {}", c.method, c.path));
                            if c.allowed {
                                ui.label(muted(&c.purpose));
                            } else {
                                ui.label(RichText::new(format!("{} · blockiert", c.purpose)).color(hex(ACCENT)));
                            }
                            ui.end_row();
                        }
                    });
                });
            });
        self.connections_open = open;
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(confirm) = &self.confirm else { return };
        let (title, question) = match confirm {
            Confirm::Delete(name) => {
                let size = CATALOG
                    .iter()
                    .find(|(n, ..)| n == name)
                    .map(|(_, s, ..)| format!(" Das gibt rund {} GB frei.", gb(*s)))
                    .unwrap_or_default();
                ("Modell löschen", format!("{name} wirklich löschen?{size}"))
            }
            Confirm::Update => (
                "Update",
                "Es gibt eine neuere Version. Jetzt herunterladen und neu starten? Die App prüft die Datei vor dem \
                 Einspielen mit einer Prüfsumme."
                    .to_string(),
            ),
        };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("frage")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(RichText::new(title).font(semi(17.0)));
            ui.add_space(6.0);
            ui.add(egui::Label::new(question).wrap());
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Ja").color(Color32::WHITE))
                            .fill(hex(ACCENT)),
                    )
                    .clicked()
                {
                    answer = Some(true);
                }
                if ui.add(button("Nein")).clicked() {
                    answer = Some(false);
                }
            });
        });
        let Some(yes) = answer else { return };
        match self.confirm.take() {
            Some(Confirm::Delete(name)) if yes => self.delete(name),
            Some(Confirm::Update) if yes => self.download_update(),
            Some(Confirm::Update) => {
                self.update_done("Update abgebrochen. Es gibt eine neuere Version.", MUTED)
            }
            _ => {}
        }
    }
}

pub fn run() -> eframe::Result {
    let rgba = include_bytes!("../../assets/icon-64.rgba").to_vec();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Humanizer")
            .with_inner_size([1200.0, 760.0])
            .with_min_inner_size([800.0, 520.0])
            .with_icon(egui::IconData {
                rgba,
                width: 64,
                height: 64,
            }),
        ..Default::default()
    };
    eframe::run_native(
        "Humanizer",
        options,
        Box::new(|cc| {
            crate::wach::frisch_halten(&cc.egui_ctx);
            Ok(Box::new(App::new(cc)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::{einpassen, TASKLEISTE};
    use eframe::egui::{pos2, vec2, Rect};

    #[test]
    fn fenster_ragt_nicht_aus_dem_bildschirm() {
        let innen = vec2(1200.0, 760.0);
        let fenster = |x, y| Rect::from_min_size(pos2(x, y), innen + vec2(14.0, 38.0));
        // Laptop mit 1920 x 1080 bei 125 % und bei 150 %
        for bildschirm in [vec2(1536.0, 864.0), vec2(1280.0, 720.0)] {
            let (ecke, neu) = einpassen(bildschirm, fenster(128.0, 128.0), innen).unwrap();
            let da = Rect::from_min_size(ecke, neu + vec2(14.0, 38.0));
            assert!(da.left() >= 0.0 && da.top() >= 0.0, "{da:?}");
            assert!(da.right() <= bildschirm.x, "{da:?}");
            assert!(da.bottom() <= bildschirm.y - TASKLEISTE, "{da:?}");
        }
        // Passt es, bleibt es, wo es ist. Auf einem zweiten Bildschirm auch.
        assert!(einpassen(vec2(2560.0, 1440.0), fenster(128.0, 128.0), innen).is_none());
        assert!(einpassen(vec2(1536.0, 864.0), fenster(1700.0, 128.0), innen).is_none());
    }
}
