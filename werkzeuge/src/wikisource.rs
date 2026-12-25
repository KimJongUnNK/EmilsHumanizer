//! Beispieltexte von de.wikisource.org, Schritt 1 und 2: Kategorien herunterladen und eingebundene Scan-Seiten durch
//! ihren Text ersetzen. Schritt 3 ist [`crate::aufbereiten`].
//!
//! Der Kern lässt nur GitHub und diesen Rechner zu ([`humanizer_core::net`]), und das soll so bleiben. Deshalb hat
//! dieses Werkzeug eine eigene kleine Abfrage.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::LazyLock;
use std::time::Duration;

use humanizer_core::py;
use humanizer_core::rx;

use crate::angaben::{datei_fehler, Angaben, Fehler};
use crate::python;

pub const HILFE_HOLEN: &str = "Beispieltexte, Schritt 1: Kategorien von Wikisource laden
Aufruf: werkzeuge texte-holen ZIEL GRUPPE:KATEGORIE[:MAX] ...

Beispiel: werkzeuge texte-holen roh sachlich:Technik locker:Glosse bericht:Reportage:600
MAX begrenzt die Zahl der Texte je Kategorie (Standard 600). Schon geladene Texte werden übersprungen.";

pub const HILFE_SEITEN: &str = "Beispieltexte, Schritt 2: eingebundene Scan-Seiten einsetzen
Aufruf: werkzeuge seiten-einsetzen KORPUS SEITEN-CACHE

Schreibt neben jeden Text, der nur aus {{SeitePR}} oder <pages index=…> besteht, eine Datei .expanded.";

const WIKISOURCE: &str = "https://de.wikisource.org";

/// Die Tests zeigen damit auf einen eigenen Server.
fn basis() -> String {
    std::env::var("WIKISOURCE_URL").unwrap_or_else(|_| WIKISOURCE.into())
}

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    let bau = ureq::AgentBuilder::new();
    #[cfg(windows)]
    let bau = match native_tls::TlsConnector::new() {
        Ok(tls) => bau.tls_connector(std::sync::Arc::new(tls)),
        Err(_) => bau,
    };
    bau.timeout_connect(Duration::from_secs(40))
        .timeout_read(Duration::from_secs(40))
        .user_agent(
            "EmilsHumanizer/1.0 (https://github.com/KimJongUnNK/EmilsHumanizer; style corpus)",
        )
        .build()
});

enum Abruf {
    Text(String),
    GibtEsNicht,
    Fehler(String),
}

fn abrufen(url: &str) -> Abruf {
    let gelesen = match AGENT.get(url).call() {
        Ok(r) => {
            use std::io::Read;
            let mut roh = Vec::new();
            r.into_reader()
                .read_to_end(&mut roh)
                .map_err(|e| e.to_string())
                .and_then(|_| String::from_utf8(roh).map_err(|e| e.to_string()))
        }
        Err(ureq::Error::Status(404, _)) => return Abruf::GibtEsNicht,
        Err(e) => Err(e.to_string()),
    };
    match gelesen {
        Ok(t) => Abruf::Text(t),
        Err(e) => Abruf::Fehler(e),
    }
}

/// Holt eine Seite, bei Fehlern mit wachsenden Pausen. `None`: gibt es nicht oder klappt nicht.
fn holen(url: &str) -> Option<String> {
    for warten in [0, 10, 30, 60, 120] {
        std::thread::sleep(Duration::from_secs(warten));
        match abrufen(url) {
            Abruf::Text(t) => return Some(t),
            Abruf::GibtEsNicht => return None,
            Abruf::Fehler(e) => println!("  retry {e} {}", py::head(url, 100)),
        }
    }
    None
}

/// `urllib.parse.quote`.
fn quote(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"_.-~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn roh_url(basis: &str, titel: &str) -> String {
    format!(
        "{basis}/w/index.php?action=raw&title={}",
        quote(&titel.replace(' ', "_"))
    )
}

humanizer_core::re!(
    ZEICHEN,
    r"&(?:#(\d+)|#[xX]([0-9a-fA-F]+)|(amp|lt|gt|quot|apos|nbsp));"
);

/// `html.unescape` für das, was MediaWiki in Attributen schreibt: Zahlencodes und die fünf Grundzeichen.
fn unescape(s: &str) -> String {
    ZEICHEN.sub_fn(s, |m| {
        let code = match (m.group(1), m.group(2)) {
            (Some(d), _) => d.parse().ok(),
            (_, Some(x)) => u32::from_str_radix(x, 16).ok(),
            _ => {
                return match m.g(3) {
                    "amp" => "&",
                    "lt" => "<",
                    "gt" => ">",
                    "quot" => "\"",
                    "apos" => "'",
                    _ => "\u{a0}",
                }
                .into()
            }
        };
        code.and_then(char::from_u32)
            .unwrap_or('\u{fffd}')
            .to_string()
    })
}

humanizer_core::re!(TITEL, r#"<li><a href="/wiki/[^"]+" title="([^"]+)""#);
humanizer_core::re!(
    WEITER,
    r#"href="(/w/index\.php\?title=Kategorie:[^"]*pagefrom=[^"]*)"[^>]*>nächste Seite"#
);

/// Titel einer Kategorieseite und die Adresse der nächsten.
fn kategorieseite(html: &str) -> (Vec<String>, Option<String>) {
    let liste = html.find("id=\"mw-pages\"").map_or("", |i| &html[i..]);
    let titel = TITEL.findall(liste).iter().map(|t| unescape(t)).collect();
    (titel, WEITER.search(liste).map(|m| unescape(m.g(1))))
}

fn kategorie(basis: &str, name: &str, hoechstens: usize) -> Vec<String> {
    let mut titel = Vec::new();
    let mut url = Some(format!("{basis}/wiki/Kategorie:{}", quote(name)));
    while let Some(u) = url.filter(|_| titel.len() < hoechstens) {
        let (neue, weiter) = kategorieseite(&holen(&u).unwrap_or_default());
        titel.extend(neue);
        url = weiter.map(|w| format!("{basis}{w}"));
        std::thread::sleep(Duration::from_secs(3));
    }
    titel.truncate(hoechstens);
    titel
}

humanizer_core::re!(KEIN_WORTZEICHEN, r"\W");

/// Dateiname aus einem Titel: alles außer Buchstaben und Ziffern wird zum Unterstrich.
fn dateiname(titel: &str) -> String {
    KEIN_WORTZEICHEN.sub(titel, "_")
}

/// Arbeitet die Liste mit vier Threads ab, damit der Server nicht überrannt wird.
fn zu_viert<T: Sync>(
    liste: &[T],
    f: impl Fn(&T) -> Result<(), Fehler> + Sync,
) -> Result<(), Fehler> {
    let naechster = AtomicUsize::new(0);
    std::thread::scope(|s| {
        let arbeiter: Vec<_> = (0..4)
            .map(|_| {
                s.spawn(|| {
                    while let Some(x) = liste.get(naechster.fetch_add(1, Ordering::Relaxed)) {
                        f(x)?;
                    }
                    Ok(())
                })
            })
            .collect();
        arbeiter
            .into_iter()
            .try_for_each(|a| a.join().unwrap_or(Err("Ein Abruf ist abgestürzt.".into())))
    })
}

fn schreiben(pfad: &Path, text: &str) -> Result<(), Fehler> {
    std::fs::write(pfad, text).map_err(datei_fehler(pfad))
}

/// Pause zwischen zwei Abrufen eines Threads.
const PAUSE: Duration = Duration::from_millis(600);

pub fn befehl_holen(args: &[String]) -> Result<(), Fehler> {
    let a = Angaben::lesen(args, &[], &[])?;
    let Some((ziel, angaben)) = a.frei.split_first() else {
        return Err(Fehler::Angabe("Wohin sollen die Texte?".into()));
    };
    let basis = basis();
    let mut gesehen = HashSet::new();
    for angabe in angaben {
        let teile: Vec<&str> = angabe.split(':').collect();
        let (gruppe, name, hoechstens) = match teile[..] {
            [g, k] => (g, k, 600),
            [g, k, n, ..] => (
                g,
                k,
                n.parse()
                    .map_err(|_| Fehler::Angabe(format!("{angabe}: {n} ist keine Zahl")))?,
            ),
            _ => {
                return Err(Fehler::Angabe(format!(
                    "{angabe}: erwartet GRUPPE:KATEGORIE"
                )))
            }
        };
        let mut titel = kategorie(&basis, name, hoechstens);
        titel.retain(|t| gesehen.insert(t.clone()));
        let ordner = Path::new(ziel).join(gruppe).join(name.replace(' ', "_"));
        std::fs::create_dir_all(&ordner).map_err(datei_fehler(&ordner))?;
        println!("{gruppe} {name} {} Texte", titel.len());
        zu_viert(&titel, |t| {
            let datei = dateiname(t);
            let datei = py::head(py::strip_chars(&datei, "_"), 120);
            let pfad = ordner.join(format!("{datei}.wiki"));
            if pfad.exists() {
                return Ok(());
            }
            if let Some(roh) = holen(&roh_url(&basis, t)) {
                schreiben(&pfad, &format!("{t}\n{roh}"))?;
            }
            std::thread::sleep(PAUSE);
            Ok(())
        })?;
        println!("  fertig {name}");
    }
    println!("FERTIG");
    Ok(())
}

humanizer_core::re!(
    SEITE_PR,
    r"\{\{SeitePR\|([^|}]+)\|([^|}]+)(?:\|([^|}]*))?\}\}"
);
humanizer_core::re!(PAGES, r"<pages\s+([^>]*)/>");
humanizer_core::re!(ATTRIBUT, r#"(\w+)\s*=\s*"?([^"\s/]+(?: [^"\s/=]+)*)"?"#);
humanizer_core::re!(NOINCLUDE, r"(?s)<noinclude>.*?</noinclude>");
humanizer_core::re!(TRENNSTRICH, r"(\w)-\s*\n\s*(\w)");

/// Die eingebundenen Seiten eines Texts mit dem gewünschten Abschnitt. Für drei Auszüge zu je 400 Wörtern reichen die
/// ersten zwei Druckseiten.
fn gebraucht(roh: &str) -> Vec<(String, String)> {
    let mut seiten: Vec<(String, String)> = SEITE_PR
        .find_iter(roh)
        .iter()
        .map(|m| {
            (
                format!("Seite:{}", py::strip(m.g(2))),
                py::strip(m.g(3)).to_string(),
            )
        })
        .collect();
    for m in PAGES.find_iter(roh) {
        let attribute = ATTRIBUT.findall_groups(m.g(1));
        // Kommt ein Attribut doppelt vor, gilt das letzte.
        let wert = |name: &str| {
            attribute
                .iter()
                .rev()
                .find(|a| a[0] == name)
                .map(|a| a[1].as_str())
        };
        let nummer = |name| wert(name).and_then(|w| w.parse::<u32>().ok());
        if let (Some(index), Some(von), Some(bis)) = (wert("index"), nummer("from"), nummer("to")) {
            if bis < von.saturating_add(40) {
                seiten.extend((von..=bis).map(|n| (format!("Seite:{index}/{n}"), String::new())));
            }
        }
    }
    seiten.truncate(2);
    seiten
}

fn abschnitt(text: &str, name: &str) -> String {
    if name.is_empty() {
        return text.to_string();
    }
    let n = rx::escape(name);
    let muster = format!(r#"(?s)<section begin="?{n}"?\s*/>(.*?)<section end="?{n}"?\s*/>"#);
    rx::dynamic(&muster, false)
        .search(text)
        .map(|m| m.g(1).to_string())
        .unwrap_or_default()
}

fn cache_pfad(cache: &Path, seite: &str) -> PathBuf {
    cache.join(format!("{}.wiki", py::head(&dateiname(seite), 150)))
}

fn seite_holen(basis: &str, cache: &Path, seite: &str) -> Result<(), Fehler> {
    let ziel = cache_pfad(cache, seite);
    if ziel.exists() {
        return Ok(());
    }
    for warten in [0, 10, 30, 60] {
        std::thread::sleep(Duration::from_secs(warten));
        match abrufen(&roh_url(basis, seite)) {
            Abruf::Text(t) => {
                schreiben(&ziel, &t)?;
                break;
            }
            Abruf::GibtEsNicht => {
                schreiben(&ziel, "")?;
                break;
            }
            Abruf::Fehler(_) => {}
        }
    }
    std::thread::sleep(PAUSE);
    Ok(())
}

/// Alle .wiki-Dateien unter einem Ordner, sortiert.
fn wiki_dateien(ordner: &Path) -> Result<Vec<PathBuf>, Fehler> {
    let mut alle = Vec::new();
    let mut offen = vec![ordner.to_path_buf()];
    while let Some(o) = offen.pop() {
        for e in std::fs::read_dir(&o).map_err(datei_fehler(&o))? {
            let p = e.map_err(datei_fehler(&o))?.path();
            if p.is_dir() {
                offen.push(p);
            } else if p.extension().is_some_and(|e| e == "wiki") {
                alle.push(p);
            }
        }
    }
    alle.sort();
    Ok(alle)
}

pub fn befehl_seiten(args: &[String]) -> Result<(), Fehler> {
    let a = Angaben::lesen(args, &[], &[])?;
    let [korpus, cache] = a.frei.as_slice() else {
        return Err(Fehler::Angabe(
            "Zwei Ordner, bitte: Korpus und Cache".into(),
        ));
    };
    let (basis, cache) = (basis(), Path::new(cache));
    std::fs::create_dir_all(cache).map_err(datei_fehler(cache))?;
    let dateien = wiki_dateien(Path::new(korpus))?;
    let mut seiten: Vec<String> = Vec::new();
    let mut gesehen = HashSet::new();
    for f in &dateien {
        let text = python::lesen(f).map_err(datei_fehler(f))?;
        for (seite, _) in gebraucht(&text) {
            if gesehen.insert(seite.clone()) {
                seiten.push(seite);
            }
        }
    }
    println!(
        "{} Dateien, {} Seiten zu holen",
        dateien.len(),
        seiten.len()
    );
    let geholt = AtomicUsize::new(0);
    zu_viert(&seiten, |s| {
        seite_holen(&basis, cache, s)?;
        let i = geholt.fetch_add(1, Ordering::Relaxed);
        if i.is_multiple_of(250) {
            println!("  {i} / {}", seiten.len());
        }
        Ok(())
    })?;
    let mut fertig = 0;
    for f in &dateien {
        let inhalt = python::lesen(f).map_err(datei_fehler(f))?;
        let Some((titel, roh)) = inhalt.split_once('\n') else {
            continue;
        };
        let teile = gebraucht(roh);
        if teile.is_empty() {
            continue;
        }
        let texte: Vec<String> = teile
            .iter()
            .map(|(seite, name)| {
                abschnitt(
                    &python::lesen(&cache_pfad(cache, seite)).unwrap_or_default(),
                    name,
                )
            })
            .collect();
        let text = NOINCLUDE.sub(&texte.join("\n"), "");
        // Silbentrennung über Seitengrenzen: "Telegra-\n" + "phen" wieder zusammenfügen.
        let text = TRENNSTRICH.sub(&text, r"\1\2");
        let mut ziel = f.clone().into_os_string();
        ziel.push(".expanded");
        schreiben(Path::new(&ziel), &format!("{titel}\n{text}"))?;
        fertig += 1;
    }
    println!("FERTIG {fertig} Texte aufgefüllt");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adressen_und_namen() {
        assert_eq!(
            quote("Größe & a/b.c_d-e~"),
            "Gr%C3%B6%C3%9Fe%20%26%20a/b.c_d-e~"
        );
        assert_eq!(
            unescape("Müller &amp; Sohn &#039;x&#x27; &quot;&lt;&unbekannt;"),
            "Müller & Sohn 'x' \"<&unbekannt;"
        );
        assert_eq!(dateiname("Die Größe (1890) m²"), "Die_Größe__1890__m²");
    }

    #[test]
    fn kategorie_mit_folgeseite() {
        let html = r#"<li><a href="/wiki/X" title="davor">x</a></li><div id="mw-pages">
            <li><a href="/wiki/A" title="A &amp; B">A</a></li><li><a href="/wiki/C" title="C">C</a></li>
            <a href="/w/index.php?title=Kategorie:T&amp;pagefrom=D#mw-pages" title="K">nächste Seite</a></div>"#;
        let (titel, weiter) = kategorieseite(html);
        assert_eq!(titel, ["A & B", "C"]);
        assert_eq!(
            weiter.as_deref(),
            Some("/w/index.php?title=Kategorie:T&pagefrom=D#mw-pages")
        );
        assert_eq!(kategorieseite("nichts"), (vec![], None));
    }

    #[test]
    fn eingebundene_seiten() {
        let paar = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            gebraucht("{{SeitePR|1|Buch.djvu/5|teil}} {{SeitePR|2| Buch.djvu/6}}"),
            [
                paar("Seite:Buch.djvu/5", "teil"),
                paar("Seite:Buch.djvu/6", "")
            ]
        );
        assert_eq!(
            gebraucht("<pages index=\"Die Laube 1890.djvu\" from=\"7\" to=\"9\" />"),
            [
                paar("Seite:Die Laube 1890.djvu/7", ""),
                paar("Seite:Die Laube 1890.djvu/8", "")
            ]
        );
        assert!(gebraucht("<pages index=\"X\" from=1 to=99 />").is_empty());
        assert!(gebraucht("<pages index=\"X\" from=9 to=1 />").is_empty());
        let text = "a<section begin=\"x.1\" />Mitte\nhier<section end=x.1 />b";
        assert_eq!(abschnitt(text, "x.1"), "Mitte\nhier");
        assert_eq!(abschnitt(text, "y"), "");
        assert_eq!(abschnitt(text, ""), text);
    }
}
