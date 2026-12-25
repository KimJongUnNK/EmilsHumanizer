//! Netzwerk-Nachweis: Die App baut beim Umschreiben keine einzige Verbindung außerhalb dieses Rechners auf.
//!
//! Startet die Ollama-Attrappe auf 127.0.0.1, lässt die App einen Testtext komplett umschreiben und zeichnet dabei mit
//! strace jeden `connect()`-Aufruf aller Prozesse und Threads auf. Erlaubt sind nur Loopback-Adressen (127.0.0.0/8,
//! ::1) und lokale Sockets. Jede andere Adresse lässt den Nachweis scheitern. Zum Gegenbeweis wird zusätzlich ein Ziel
//! außerhalb versucht (`OLLAMA_URL` auf eine fremde Adresse): Die App muss ablehnen, ohne zu verbinden.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use humanizer_core::py;

use crate::angaben::{datei_fehler, Angaben, Fehler};
use crate::programm::{ausfuehren, wurzel, Ergebnis, TempDatei};
use crate::{attrappe, python};

pub const HILFE: &str = "Beweisen, dass die App nur mit diesem Rechner spricht (Linux, strace)
Aufruf: werkzeuge netzwerk-nachweis target/release/Humanizer

Rückgabe 0: nur Loopback, fremde Ziele werden abgelehnt. Sonst ist der Nachweis gescheitert.";

humanizer_core::re!(CONNECT, r"connect\(\d+, \{sa_family=(\w+)([^}]*)\}");
humanizer_core::re!(
    ADRESSE,
    r#"inet_addr\("([^"]+)"\)|inet_pton\(AF_INET6, "([^"]+)""#
);

/// Familie und Adresse jedes `connect()` im Protokoll von strace.
fn verbindungen(log: &str) -> Vec<(String, String)> {
    log.lines()
        .filter_map(|z| {
            let m = CONNECT.search(z)?;
            let adresse = ADRESSE
                .search(m.g(2))
                .map(|a| a.group(1).or(a.group(2)).unwrap_or("").to_string())
                .unwrap_or_default();
            Some((m.g(1).to_string(), adresse))
        })
        .collect()
}

fn fremd(funde: &[(String, String)]) -> Vec<String> {
    funde
        .iter()
        .filter(|(familie, adresse)| match familie.as_str() {
            "AF_UNIX" | "AF_NETLINK" | "AF_UNSPEC" => false,
            "AF_INET" => !adresse.starts_with("127."),
            "AF_INET6" => adresse != "::1" && adresse != "::ffff:127.0.0.1",
            _ => true,
        })
        .map(|(familie, adresse)| format!("{familie} {adresse}"))
        .collect()
}

/// Ein Lauf der App unter strace, mit allen Verbindungen.
fn lauf(exe: &Path, url: &str, text: &Path) -> Result<(Ergebnis, Vec<(String, String)>), Fehler> {
    let log = TempDatei::neu("")?;
    let ergebnis = ausfuehren(
        Command::new("strace")
            .args(["-f", "-qq", "-e", "trace=connect", "-o"])
            .arg(&log.0)
            .arg(exe)
            .arg("umschreiben")
            .arg(text)
            .args(["--stil", "Akademisch", "--seed", "1"])
            .env("OLLAMA_URL", url),
        Some(Duration::from_secs(600)),
    )?;
    let roh = std::fs::read(&log.0).map_err(datei_fehler(&log.0))?;
    Ok((ergebnis, verbindungen(&String::from_utf8_lossy(&roh))))
}

/// Wie Python eine Rückgabe zeigt: Ein Signal kommt als negative Zahl oder hat keinen Code.
fn rueckgabe(e: &Ergebnis) -> String {
    e.code.map_or("unbekannt".into(), |c| c.to_string())
}

pub fn befehl(args: &[String]) -> Result<(), Fehler> {
    let a = Angaben::lesen(args, &[], &[])?;
    let [exe] = a.frei.as_slice() else {
        return Err(Fehler::Angabe(
            "Welches Programm soll geprüft werden?".into(),
        ));
    };
    let exe = std::path::absolute(exe).map_err(datei_fehler(Path::new(exe)))?;
    let url = attrappe::nebenher().map_err(|e| format!("Die Attrappe startet nicht: {e}"))?;
    let text = wurzel().join("werkzeuge/testtexte/1_nachhaltigkeit.txt");
    let mut fehler = 0;

    let (r, funde) = lauf(&exe, &url, &text)?;
    println!(
        "Umschreiben: Rückgabe {}, {} connect()-Aufrufe, {} Zeichen Text",
        rueckgabe(&r),
        funde.len(),
        py::clen(&r.stdout)
    );
    if !r.ok() || py::strip(&r.stdout).is_empty() {
        println!("{}", r.stderr);
        fehler += 1;
    }
    if !funde.iter().any(|(_, a)| a.starts_with("127.")) {
        println!("Kein einziger Aufruf an 127.0.0.1: strace hat nichts gesehen, der Nachweis wäre wertlos.");
        fehler += 1;
    }
    let schlecht = fremd(&funde);
    for s in &schlecht {
        println!("FREMDE VERBINDUNG: {s}");
    }
    fehler += schlecht.len();

    // Gegenbeweis: Ein fremdes Ollama-Ziel muss abgelehnt werden, bevor eine Verbindung entsteht.
    let (r, funde) = lauf(&exe, "http://203.0.113.7:11434", &text)?;
    let schlecht = fremd(&funde);
    println!(
        "Fremdes Ziel: Rückgabe {}, Meldung: {}",
        rueckgabe(&r),
        py::head(py::strip(&r.stderr), 120)
    );
    if r.ok() || !schlecht.is_empty() {
        let liste = python::repr_wert(&serde_json::json!(schlecht));
        println!("Fremdes Ziel wurde nicht blockiert: {liste}");
        fehler += 1;
    }
    if fehler > 0 {
        return Err(format!("Nachweis gescheitert ({fehler} Fehler).").into());
    }
    println!("Nachweis bestanden: nur Loopback, fremde Ziele werden abgelehnt.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strace_protokoll() {
        let log = r#"
101 connect(3, {sa_family=AF_UNIX, sun_path="/run/nscd/socket"}, 110) = -1 ENOENT
101 connect(3, {sa_family=AF_INET, sin_port=htons(11434), sin_addr=inet_addr("127.0.0.1")}, 16) = 0
102 connect(4, {sa_family=AF_INET6, sin6_port=htons(80), sin6_flowinfo=htonl(0), inet_pton(AF_INET6, "::1", &sin6_addr), sin6_scope_id=0}, 28) = 0
102 connect(5, {sa_family=AF_INET, sin_port=htons(443), sin_addr=inet_addr("203.0.113.7")}, 16 <unfinished ...>
102 connect(6, {sa_family=AF_INET6, sin6_port=htons(443), sin6_flowinfo=htonl(0), inet_pton(AF_INET6, "2001:db8::1", &sin6_addr), sin6_scope_id=0}, 28) = 0
102 +++ exited with 0 +++
"#;
        let funde = verbindungen(log);
        assert_eq!(funde.len(), 5);
        assert_eq!(funde[1], ("AF_INET".into(), "127.0.0.1".into()));
        assert_eq!(
            fremd(&funde),
            ["AF_INET 203.0.113.7", "AF_INET6 2001:db8::1"]
        );
        assert!(fremd(&funde[..3]).is_empty());
    }
}
