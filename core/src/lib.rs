//! Kern des Humanizers: dieselbe Text-Pipeline wie `humanizer.py` (Stand `python-final`), nur in Rust.
//!
//! - [`text`]: Sätze, Schutz von Zitaten und Quellenangaben, alle Prüfungen und Warnungen.
//! - [`difflib`], [`mt`]: exakte Nachbauten von Pythons `difflib.SequenceMatcher` und `random.Random`.
//! - [`rx`], [`py`]: Regex- und String-Verhalten wie in Python.

// Die Schleifen über Indizes bilden den Python-Code bewusst 1:1 nach, damit die Orakel-Tests vergleichbar bleiben.
#![allow(clippy::needless_range_loop, clippy::type_complexity)]

#[rustfmt::skip]
pub mod consts;
pub mod difflib;
pub mod docs;
pub mod docx_out;
pub mod korpus;
pub mod mt;
pub mod net;
pub mod ollama;
pub mod pipeline;
pub mod py;
pub mod rx;
pub mod satzweise;
pub mod schnell;
pub mod setup;
pub mod store;
pub mod text;
pub mod training;
pub mod update;
