//! Deterministisches Ersatz-"Modell" für Aufnahme und Wiedergabe der Pipeline.
//!
//! Es antwortet auf jede Anfrage der App so, wie ein schwaches lokales Modell antworten würde, nur reproduzierbar: Es
//! stellt Sätze um, baut Floskeln ein, verdoppelt Sätze, verändert Platzhalter ("[Qa]", "(vgl. ⟦Qa⟧)"), lässt Zahlen
//! weg, erfindet welche oder schreibt Meta-Sätze ("laut Vorlage"). Welcher Fehler kommt, hängt nur vom Hash der Anfrage
//! ab. So läuft jeder Reparaturpfad der App.
//!
//! Die Aufnahmen in `core/tests/fixtures/pipeline.json.gz` stammen von der früheren Python-Fassung. Diese hier muss auf
//! jede aufgezeichnete Anfrage dieselbe Antwort geben (`werkzeuge/tests/fehlermodell.rs`).

use humanizer_core::pipeline::Msg;
use humanizer_core::py;
use humanizer_core::update::sha256_hex;

use crate::python::repr;

const TELLS: [&str; 5] = [
    "Darüber hinaus",
    "Des Weiteren",
    "Zudem",
    "Letztendlich",
    "Außerdem",
];

humanizer_core::re!(SATZENDE, r"(?<=[.!?])\s+");
humanizer_core::re!(QUELLE, r"⟦Q([a-z]+)⟧");
humanizer_core::re!(ANGABE, r"\b\d+(?:[.,]\d+)?\s?%?");

/// Der SHA-256 einer Anfrage als 256-Bit-Zahl, höchstwertiges Wort zuerst.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schluessel([u32; 8]);

impl Schluessel {
    pub fn aus(text: &str) -> Schluessel {
        let hex = sha256_hex(text.as_bytes());
        let mut w = [0; 8];
        for (i, w) in w.iter_mut().enumerate() {
            *w = u32::from_str_radix(&hex[8 * i..8 * i + 8], 16).expect("SHA-256 ist hexadezimal");
        }
        Schluessel(w)
    }

    /// `key >> n` für n unter 32.
    fn rechts(self, n: u32) -> Schluessel {
        let mut w = self.0;
        if n > 0 {
            for i in (0..8).rev() {
                let oben = if i > 0 { self.0[i - 1] << (32 - n) } else { 0 };
                w[i] = (self.0[i] >> n) | oben;
            }
        }
        Schluessel(w)
    }

    /// `key % n`.
    fn rest(self, n: usize) -> usize {
        let n = n as u64;
        self.0
            .iter()
            .fold(0u64, |r, &w| ((r << 32) | u64::from(w)) % n) as usize
    }
}

fn saetze(text: &str) -> Vec<String> {
    SATZENDE
        .split(py::strip(text))
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect()
}

fn erster_klein(s: &str) -> String {
    let kopf = py::head(s, 1);
    format!("{}{}", py::lower(kopf), &s[kopf.len()..])
}

fn erster_gross(s: &str) -> String {
    let kopf = py::head(s, 1);
    format!("{}{}", kopf.to_uppercase(), &s[kopf.len()..])
}

fn ohne_punkt(s: &str) -> &str {
    py::rstrip_chars(s, ".")
}

/// Stellt einen Satz grob um: ein Satzteil nach vorn, ein Wort getauscht.
fn umstellen(satz: &str, n: Schluessel) -> String {
    let worte = py::split(py::rstrip_chars(satz, ".!?"));
    if worte.len() < 6 {
        return satz.to_string();
    }
    let schnitt = 2 + n.rest(worte.len() - 3);
    let (kopf, ende) = worte.split_at(schnitt);
    let mut out: Vec<String> = ende.iter().chain(kopf).map(|w| w.to_string()).collect();
    if !out[0].starts_with('⟦') {
        out[0] = erster_gross(&out[0]);
    }
    for w in out.iter_mut().skip(1) {
        let klein = matches!(
            py::lower(w).as_str(),
            "der" | "die" | "das" | "ein" | "eine" | "es" | "sie" | "er"
        );
        if klein && py::starts_upper(w) && w == kopf[0] {
            *w = erster_klein(w);
        }
    }
    out.join(" ") + "."
}

pub fn absatz_antwort(absatz: &str, key: Schluessel) -> String {
    let teile = saetze(absatz);
    if teile.is_empty() {
        return absatz.to_string();
    }
    let alle =
        |n: u32| -> Vec<String> { teile.iter().map(|s| umstellen(s, key.rechts(n))).collect() };
    let out = match key.rest(11) {
        // sauber umgestellt
        0 => alle(4),
        // Floskel und Verknüpfung
        1 => {
            let mut out = alle(5);
            out[0] = format!(
                "{} {}",
                TELLS[key.rechts(8).rest(TELLS.len())],
                erster_klein(&out[0])
            );
            if out.len() > 1 {
                out[1] = format!("{}, obwohl das selten gesagt wird.", ohne_punkt(&out[1]));
            }
            out
        }
        // Satz verdoppelt
        2 => {
            let mut out = teile.clone();
            out.push(teile[key.rechts(6).rest(teile.len())].clone());
            out
        }
        // Platzhalter verändert
        3 => {
            let klammer = key.rechts(7).rest(2) == 1;
            return QUELLE.subn_fn(&teile.join(" "), 1, &mut |m| {
                if klammer {
                    format!("(vgl. ⟦Q{}⟧)", m.g(1))
                } else {
                    format!("[Q{}]", m.g(1))
                }
            });
        }
        // Zahl weggelassen
        4 => return ANGABE.subn(&alle(3).join(" "), "viele", 1),
        // Zahl erfunden
        5 => {
            let mut out = teile.clone();
            if let Some(letzter) = out.last_mut() {
                *letzter = format!("{} seit 2019.", ohne_punkt(letzter));
            }
            out
        }
        // Meta-Satz
        6 => {
            let mut out = teile.clone();
            out.push("Die Vorlage nennt dazu keine weiteren Platzhalter.".into());
            out
        }
        // Sätze zusammengelegt
        7 if teile.len() >= 2 => {
            let mut out = vec![format!(
                "{}, und {}",
                ohne_punkt(&teile[0]),
                erster_klein(&teile[1])
            )];
            out.extend_from_slice(&teile[2..]);
            out
        }
        // Erfundener Satz ohne Grundlage
        8 => {
            let mut out = alle(9);
            out.push("Das gilt für alle Bereiche der modernen Gesellschaft gleichermaßen.".into());
            out
        }
        // Zeilenumbrüche
        9 => {
            let ende = if key.rest(2) == 1 { "\n" } else { "" };
            return teile.join("\n") + ende;
        }
        // fast wörtlich
        _ => teile.clone(),
    };
    out.join(" ")
}

/// Alles nach der letzten Marke, ohne Marke der ganze Text.
fn nach<'a>(text: &'a str, marke: &str) -> &'a str {
    text.rsplit_once(marke).map_or(text, |(_, r)| r)
}

/// Antwort auf eine `/api/chat`-Anfrage der App.
pub fn antwort(messages: &[Msg]) -> String {
    let Some(letzte) = messages.last() else {
        return String::new();
    };
    let user = letzte.content.as_str();
    // Der Hash gilt der Python-Schreibweise der Nachrichten, sonst passen die Aufnahmen nicht mehr.
    let teile: Vec<String> = messages
        .iter()
        .map(|m| {
            format!(
                "{{'role': {}, 'content': {}}}",
                repr(&m.role),
                repr(&m.content)
            )
        })
        .collect();
    let key = Schluessel::aus(&format!("[{}]", teile.join(", ")));
    if user.starts_with("Formuliere diesen Satz neu.") {
        let satz = nach(user, "\n\nSatz: ");
        return match key.rest(6) {
            0 => format!("Neuer Satz: {}", umstellen(satz, key.rechts(3))),
            1 => format!("„{}“", umstellen(satz, key.rechts(4))),
            2 => satz
                .replace("Darüber hinaus", "Außerdem")
                .replace("wichtig", "nötig"),
            3 => umstellen(satz, key.rechts(5)) + "; 2015; 67.",
            4 => "Das ist kein Satz.".into(),
            _ => umstellen(satz, key.rechts(6)),
        };
    }
    if user.starts_with("Teile diesen Satz") {
        let satz = nach(user, "\n\nSatz: ");
        let worte = py::split(satz);
        if worte.len() < 10 || key.rest(3) == 0 {
            return satz.to_string();
        }
        let (vorn, hinten) = worte.split_at(4 + key.rest(4));
        let vorn = vorn.join(" ");
        return format!(
            "{}. Das {}",
            py::rstrip_chars(&vorn, ","),
            erster_klein(&hinten.join(" "))
        );
    }
    if user.starts_with("Verbinde diese zwei Sätze") {
        let paar = nach(user, "\n\nSätze: ");
        let teile = saetze(paar);
        if teile.len() < 2 || key.rest(4) == 0 {
            return paar.to_string();
        }
        return format!("{}, und {}", ohne_punkt(&teile[0]), erster_klein(&teile[1]));
    }
    if user.starts_with("Das passt noch nicht") {
        let erste = messages
            .iter()
            .find(|m| m.role == "user")
            .map_or(user, |m| &m.content);
        return absatz_antwort(nach(erste, "Absatz:\n"), key.rechts(2));
    }
    absatz_antwort(nach(user, "Absatz:\n"), key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rechnen_mit_256_bit() {
        // int(hashlib.sha256(b"abc").hexdigest(), 16)
        let k = Schluessel::aus("abc");
        assert_eq!(k.0[0], 0xba7816bf);
        assert_eq!(k.rest(1 << 16), 0x15ad);
        assert_eq!(k.rechts(4).rest(1 << 16), 0x015a);
        assert_eq!(k.rechts(0), k);
        assert_eq!((k.rest(11), k.rechts(9).rest(97)), (7, 46));
    }
}
