//! Angaben auf der Befehlszeile, so wie `argparse` sie versteht: `--name wert`, `--name=wert`, eindeutige Abkürzungen,
//! freie Angaben in beliebiger Reihenfolge.

use std::str::FromStr;

/// `Angabe`: falscher Aufruf (Rückgabe 2, mit Hilfe). `Lauf`: der Befehl selbst ist gescheitert (Rückgabe 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fehler {
    Angabe(String),
    Lauf(String),
}

impl From<String> for Fehler {
    fn from(m: String) -> Fehler {
        Fehler::Lauf(m)
    }
}

impl From<&str> for Fehler {
    fn from(m: &str) -> Fehler {
        Fehler::Lauf(m.to_string())
    }
}

/// Macht aus einem Dateifehler eine Meldung mit Pfad.
pub fn datei_fehler(pfad: &std::path::Path) -> impl Fn(std::io::Error) -> Fehler + '_ {
    move |e| Fehler::Lauf(format!("{}: {e}", pfad.display()))
}

#[derive(Debug, Default)]
pub struct Angaben {
    werte: Vec<(String, String)>,
    schalter: Vec<String>,
    pub frei: Vec<String>,
}

impl Angaben {
    /// `mit_wert` und `schalter` sind die erlaubten Namen ohne `--`.
    pub fn lesen(args: &[String], mit_wert: &[&str], schalter: &[&str]) -> Result<Angaben, Fehler> {
        let mut a = Angaben::default();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            if arg == "--" {
                a.frei.extend(it.by_ref().cloned());
                break;
            }
            let Some(rest) = arg.strip_prefix("--") else {
                a.frei.push(arg.clone());
                continue;
            };
            let (kurz, wert) = match rest.split_once('=') {
                Some((k, w)) => (k, Some(w.to_string())),
                None => (rest, None),
            };
            let name = voller_name(kurz, mit_wert, schalter)?;
            if schalter.contains(&name) {
                if wert.is_some() {
                    return Err(Fehler::Angabe(format!("--{name} nimmt keinen Wert")));
                }
                a.schalter.push(name.to_string());
                continue;
            }
            let wert = wert
                .or_else(|| it.next().cloned())
                .ok_or_else(|| Fehler::Angabe(format!("--{name} braucht einen Wert")))?;
            a.werte.push((name.to_string(), wert));
        }
        Ok(a)
    }

    pub fn ist(&self, name: &str) -> bool {
        self.schalter.iter().any(|s| s == name)
    }

    /// Der letzte angegebene Wert gilt.
    pub fn text(&self, name: &str, standard: &str) -> String {
        self.werte
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map_or(standard, |(_, w)| w)
            .to_string()
    }

    pub fn zahl<T: FromStr>(&self, name: &str, standard: T) -> Result<T, Fehler> {
        match self.werte.iter().rev().find(|(n, _)| n == name) {
            None => Ok(standard),
            Some((_, w)) => w
                .trim()
                .parse()
                .map_err(|_| Fehler::Angabe(format!("--{name} {w}: keine gültige Zahl"))),
        }
    }

    /// Für Befehle ohne freie Angaben.
    pub fn nichts_frei(&self) -> Result<(), Fehler> {
        match self.frei.first() {
            None => Ok(()),
            Some(x) => Err(Fehler::Angabe(format!("Unbekannte Angabe: {x}"))),
        }
    }
}

fn voller_name<'a>(
    kurz: &str,
    mit_wert: &[&'a str],
    schalter: &[&'a str],
) -> Result<&'a str, Fehler> {
    let alle = || mit_wert.iter().chain(schalter).copied();
    if let Some(n) = alle().find(|n| *n == kurz) {
        return Ok(n);
    }
    let passend: Vec<&str> = alle().filter(|n| n.starts_with(kurz)).collect();
    match passend.as_slice() {
        [n] => Ok(n),
        [] => Err(Fehler::Angabe(format!("Unbekannte Angabe: --{kurz}"))),
        viele => Err(Fehler::Angabe(format!(
            "--{kurz} ist nicht eindeutig: --{}",
            viele.join(", --")
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lesen(args: &[&str]) -> Result<Angaben, Fehler> {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        Angaben::lesen(&args, &["ziel", "anzahl", "pruefteil"], &["roh"])
    }

    #[test]
    fn wie_argparse() {
        let a = lesen(&["a.pdf", "--anzahl", "5", "--roh", "--ziel=x y", "b.pdf"]).unwrap();
        assert_eq!(a.frei, ["a.pdf", "b.pdf"]);
        assert_eq!(a.zahl("anzahl", 1usize), Ok(5));
        assert_eq!(a.zahl("pruefteil", 0.08), Ok(0.08));
        assert_eq!(a.text("ziel", ""), "x y");
        assert!(a.ist("roh"));
        assert_eq!(
            lesen(&["--anz", "7"]).unwrap().zahl("anzahl", 1usize),
            Ok(7)
        );
        assert_eq!(lesen(&["--", "--roh"]).unwrap().frei, ["--roh"]);
    }

    #[test]
    fn falsche_angaben() {
        for f in [
            &["--gibtsnicht"][..],
            &["--ziel"],
            &["--roh=1"],
            &["--", "x"][..0],
        ] {
            assert_eq!(lesen(f).is_err(), !f.is_empty());
        }
        let a = lesen(&["--anzahl", "viele"]).unwrap();
        assert!(matches!(a.zahl("anzahl", 1usize), Err(Fehler::Angabe(_))));
    }
}
