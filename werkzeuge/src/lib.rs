//! Entwicklerwerkzeuge des Humanizers, ein Programm mit Unterbefehlen. Nichts davon steckt in der exe der App.
//!
//! Die Werkzeuge waren früher Python-Skripte. Optionen, Eingaben und Ausgabedateien sind gleich geblieben, deshalb
//! bildet [`python`] die Stellen nach, an denen Python anders formatiert als Rust.

pub mod abnahme;
pub mod angaben;
pub mod attrappe;
pub mod aufbereiten;
pub mod auswertung;
pub mod fehlermodell;
pub mod http;
pub mod korpus_bauen;
pub mod netzwerk;
pub mod paare_bauen;
pub mod programm;
pub mod python;
pub mod testreihe;
pub mod wikisource;
