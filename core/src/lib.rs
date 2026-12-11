//! Kern des Humanizers: dieselbe Text-Pipeline wie `humanizer.py` (Stand `python-final`), nur in Rust.
//!
//! - [`text`]: Sätze, Schutz von Zitaten und Quellenangaben, alle Prüfungen und Warnungen.
//! - [`difflib`], [`mt`]: exakte Nachbauten von Pythons `difflib.SequenceMatcher` und `random.Random`.
//! - [`rx`], [`py`]: Regex- und String-Verhalten wie in Python.

pub mod consts;
pub mod difflib;
pub mod mt;
pub mod pipeline;
pub mod py;
pub mod rx;
pub mod store;
pub mod text;
