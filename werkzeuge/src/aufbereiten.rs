//! Beispieltexte, Schritt 3: macht aus Wikisource-Rohtexten Stilvorlagen. Nur Prosa, Auszüge von 150 bis 400 Wörtern,
//! ohne Beleidigungen, in heutiger Rechtschreibung.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use humanizer_core::rx;
use humanizer_core::{py, re};
use unicode_normalization::UnicodeNormalization;

use crate::angaben::{datei_fehler, Angaben, Fehler};
use crate::python;

pub const HILFE: &str =
    "Beispieltexte, Schritt 3: Prosa auswählen, zuschneiden, Rechtschreibung anpassen
Aufruf: werkzeuge texte-aufbereiten KORPUS ZIEL

KORPUS enthält GRUPPE/KATEGORIE/*.wiki, ZIEL bekommt GRUPPE/KATEGORIE__TITEL__NUMMER.txt.";

/// Steht einer davon allein in einem Absatz, ist er die Unterschrift.
const PSEUDONYME: &[&str] = &[
    "Ignaz Wrobel",
    "Kaspar Hauser",
    "Kurt Tucholsky",
    "Paulus Bünzly",
    "Peter Panter",
    "Theobald Tiger",
];

/// Lange Vokale und Doppellaute behalten ihr ß, nach kurzem Vokal wird es zu ss.
const LANG: &[&str] = &[
    "groß",
    "größ",
    "fuß",
    "füß",
    "saß",
    "säß",
    "maß",
    "mäß",
    "süß",
    "gruß",
    "grüß",
    "bloß",
    "spaß",
    "späß",
    "straß",
    "stoß",
    "stöß",
    "floß",
    "flöß",
    "kloß",
    "klöß",
    "soß",
    "ruß",
    "fraß",
    "fräß",
    "gefäß",
    "buß",
    "büß",
    "muße",
    "schoß",
    "schöß",
    "spieß",
    "gieß",
    "fließ",
    "schließ",
    "ließ",
    "hieß",
    "stieß",
    "grieß",
    "genieß",
    "verdrieß",
    "sprieß",
    "schieß",
    "mieß",
    "rieß",
];

/// Schreibungen des 19. Jahrhunderts, auch mitten im Wort (mittheilen, nöthig, Werthschätzung).
const STAEMME: &[(&str, &str)] = &[
    ("theil", "teil"),
    ("Theil", "Teil"),
    ("thun", "tun"),
    ("Thun", "Tun"),
    ("thue", "tue"),
    ("thut", "tut"),
    ("thät", "tät"),
    ("Thät", "Tät"),
    ("nöth", "nöt"),
    ("Nöth", "Nöt"),
    ("noth", "not"),
    ("Noth", "Not"),
    ("muth", "mut"),
    ("Muth", "Mut"),
    ("wuth", "wut"),
    ("Wuth", "Wut"),
    ("werth", "wert"),
    ("Werth", "Wert"),
    ("thür", "tür"),
    ("Thür", "Tür"),
    ("thier", "tier"),
    ("Thier", "Tier"),
    ("thräne", "träne"),
    ("Thräne", "Träne"),
    ("giebt", "gibt"),
    ("gieng", "ging"),
    ("hieng", "hing"),
    ("Kameel", "Kamel"),
    ("Thee", "Tee"),
    ("Brod", "Brot"),
    ("thüm", "tüm"),
    ("Thüm", "Tüm"),
    ("todt", "tot"),
    ("Todt", "Tot"),
    ("Litteratur", "Literatur"),
    ("litterar", "literar"),
    ("Congress", "Kongress"),
    ("October", "Oktober"),
    ("Central", "Zentral"),
    ("central", "zentral"),
    ("Vicepräsident", "Vizepräsident"),
    ("Comit", "Komit"),
    ("Concurrenz", "Konkurrenz"),
    ("Capital", "Kapital"),
    ("Fabrication", "Fabrikation"),
    ("ction", "ktion"),
    ("Princip", "Prinzip"),
    ("princip", "prinzip"),
];

/// Nur als ganzes Wort.
const WOERTER: &[(&str, &str)] = &[
    ("seyn", "sein"),
    ("Seyn", "Sein"),
    ("bey", "bei"),
    ("Bey", "Bei"),
    ("drey", "drei"),
    ("frey", "frei"),
    ("zwey", "zwei"),
    ("sey", "sei"),
    ("Sey", "Sei"),
    ("seyd", "seid"),
    ("meynen", "meinen"),
    ("Freyheit", "Freiheit"),
];

/// Nur am Wortanfang.
const ALT: &[(&str, &str)] = &[
    ("Thür", "Tür"),
    ("thür", "tür"),
    ("Thee", "Tee"),
    ("thun", "tun"),
    ("thut", "tut"),
    ("Theil", "Teil"),
    ("theil", "teil"),
    ("Thier", "Tier"),
    ("thier", "tier"),
    ("Thal", "Tal"),
    ("Noth", "Not"),
    ("noth", "not"),
    ("Muth", "Mut"),
    ("muth", "mut"),
    ("Werth", "Wert"),
    ("werth", "wert"),
    ("Rath", "Rat"),
    ("Thräne", "Träne"),
    ("Thor ", "Tor "),
    ("giebt", "gibt"),
    ("Giebt", "Gibt"),
    ("seyn", "sein"),
    ("Cigarre", "Zigarre"),
    ("Cigarette", "Zigarette"),
    ("Concert", "Konzert"),
    ("Couvert", "Kuvert"),
    ("Café", "Café"),
];

/// Kurze Wörter, an denen deutscher Text zu erkennen ist.
const DEUTSCH: &[&str] = &[
    "aber", "als", "auch", "auf", "das", "dass", "dem", "den", "der", "des", "die", "ein", "eine",
    "er", "es", "hat", "ich", "im", "in", "ist", "man", "mit", "nicht", "noch", "nur", "schon",
    "sich", "sie", "sind", "so", "und", "von", "war", "wenn", "wie", "wir", "wird", "zu",
];

re!(
    SPERRE,
    r"neger|nigger|zigeun|mohren|kaffer|hottentott|mulatt|rassen|untermensch|schwuchtel|hakenkreuz|hitler|judensau|judenrepublik|judenfahne|saujud|kanake|polack|itzig|weiber|weibsbild",
    i
);

// --- Wiki-Auszeichnung -------------------------------------------------------------------------------------------

re!(KOMMENTAR, r"(?s)<!--.*?-->");
re!(FUSSNOTE, r"(?s)<ref[^>]*/>|<ref[^>]*>.*?</ref>");
re!(
    LEERES_ELEMENT,
    r"<(?:noinclude|pages|poem|math|gallery|score|table)[^>]*/>"
);
re!(
    ELEMENT,
    r"(?s)<noinclude[^>]*>.*?</noinclude>|<math[^>]*>.*?</math>|<gallery[^>]*>.*?</gallery>|<score[^>]*>.*?</score>|<poem[^>]*>.*?</poem>"
);
re!(
    TEXTVORLAGE,
    r"\{\{\s*(SperrSchrift|Sperrschrift|g|G|Kapitälchen|Antiqua|right|Right|center|Center|zentriert|Zentriert|Bruch|idt|idt2|Block|KapitälchenSchrift|uline)\s*\|([^{}]*)\}\}"
);
re!(VORLAGE, r"\{\{[^{}]*\}\}");
re!(TABELLE, r"(?s)\{\|.*?\|\}");
re!(TABELLENZEILE, r"(?m)^\s*[|!][-+}]?.*$");
re!(
    DATEILINK,
    r"\[\[(?:Kategorie|Category|Datei|File|Bild|Image):[^\]]*\]\]"
);
re!(LINK, r"\[\[(?:[^\]|]*\|)?([^\]]*)\]\]");
re!(WEBLINK, r"\[https?://\S+(?: ([^\]]*))?\]");
re!(FETT_KURSIV, r"'{2,}");
re!(UMBRUCH, r"<br\s*/?>");
re!(TAG, r"</?[a-zA-Z][^>]*>");
re!(UEBERSCHRIFT, r"(?m)^=+.*?=+\s*$");
re!(LISTENZEICHEN, r"(?m)^[:;*#|!]+\s*");
re!(FUSSNOTENZAHL, r"\[\d+\]");
re!(LEERRAUM, r"[ \t]+");
re!(LEERZEILEN, r"\n{3,}");

fn ohne_auszeichnung(roh: &str) -> String {
    let t = KOMMENTAR.sub(roh, "");
    let t = FUSSNOTE.sub(&t, "");
    let t = LEERES_ELEMENT.sub(&t, "");
    let mut t = ELEMENT.sub(&t, "");
    // Vorlagen stecken ineinander, deshalb von innen nach außen.
    for _ in 0..12 {
        let neu = TEXTVORLAGE.sub_fn(&t, |m| m.g(2).split('|').next().unwrap_or("").to_string());
        let neu = VORLAGE.sub(&neu, "");
        if neu == t {
            break;
        }
        t = neu;
    }
    let t = TABELLE.sub_fn(&t, |m| {
        let innen = m.as_str();
        // "{|}" wäre ein Anfang ohne Inhalt.
        TABELLENZEILE.sub(innen.get(2..innen.len() - 2).unwrap_or(""), "")
    });
    let t = DATEILINK.sub(&t, "");
    let t = LINK.sub(&t, r"\1");
    let t = WEBLINK.sub(&t, r"\1");
    let t = FETT_KURSIV.sub(&t, "");
    let t = UMBRUCH.sub(&t, "\n");
    let t = TAG.sub(&t, "");
    let t = t.replace("&nbsp;", " ").replace("&#160;", " ");
    let t = UEBERSCHRIFT.sub(&t, "");
    let t = LISTENZEICHEN.sub(&t, "");
    let t = FUSSNOTENZAHL.sub(&t, "");
    let t = LEERRAUM.sub(&t, " ");
    py::strip(&LEERZEILEN.sub(&t, "\n\n")).to_string()
}

/// Gedichtzeilen sind kurz und stehen untereinander; Prosa ist ein Absatz am Stück.
fn ist_prosa(absatz: &str) -> bool {
    let zeilen: Vec<&str> = absatz
        .split('\n')
        .filter(|z| !py::strip(z).is_empty())
        .collect();
    if zeilen.len() == 1 {
        return py::wc(absatz) >= 6 || py::rstrip(absatz).ends_with(['.', '!', '?', '…']);
    }
    let zeichen: usize = zeilen.iter().map(|z| py::clen(z)).sum();
    zeichen as f64 / zeilen.len() as f64 >= 70.0
}

// --- Rechtschreibung ---------------------------------------------------------------------------------------------

re!(BEHAELT_ESZETT, r"aßen?|äße", i);
re!(WORT_MIT_ESZETT, r"\w*ß\w*");
re!(WORT, r"\w+");
re!(UMLAUT_GETRENNT, r"\b(Ae|Oe|Ue)(?=[a-zäöüß])");
// Was nach dem Anpassen noch so aussieht, ist zu alt, um als Vorbild für heutiges Deutsch zu taugen.
re!(
    ALTERTUEMLICH,
    r"\b(vnd|vmb|vnnd|tzu|auff|ward|ists|itzt|jetzo|anitzo|selbiger|selbigen|dero|ihro|allhier|alldort|gantz|seind|fuer|wz|dz|thet|vnser|vns|soll'n|desselbigen|derohalben|nemlich|sondern's)\b|\b[a-zäöüß]*ey[a-zäöüß]*\b|\b(?:th|[a-zäöüß]*[aeiouäöü]th)[aeiouäöü]\w*",
    i
);
re!(
    HEUTIGES_TH,
    r"theat|thema|method|rhythm|apothe|biblioth|thron|kathol|athen|goethe|luther|sympath|mathem|ethi|ästheti|esthet|hypoth|theor|thes|orthogr|mytho|patho|thermo|katheder|thüring|lothring|gothi|ather|athlet|asthm|myth|zither|panther|forsythie|thomas|theo|ruth|elisabeth|arth|marth|beth|dorothe|bertha|thur|thor\b|methyl|ethan|äther|thymian|labyrinth|rhetor",
    i
);
re!(IMMER_ALT, r"vnd|vmb|tzu|seind|dero|ihro", i);

fn heutiges_wort(w: &str) -> String {
    let klein = py::lower(w);
    if !klein.contains('ß') || LANG.iter().any(|s| klein.contains(s)) || BEHAELT_ESZETT.fullmatch(w)
    {
        return w.to_string();
    }
    let zeichen: Vec<char> = w.chars().collect();
    let mut out = String::new();
    for (i, &c) in zeichen.iter().enumerate() {
        let davor: String = zeichen[i.saturating_sub(2)..i].iter().collect();
        let doppellaut = matches!(
            py::lower(&davor).as_str(),
            "ei" | "ai" | "au" | "eu" | "äu" | "ie"
        );
        if c == 'ß' && !doppellaut {
            out.push_str("ss");
        } else {
            out.push(c);
        }
    }
    out
}

fn heutige_schreibung(text: &str) -> String {
    let mut t = text.to_string();
    for (a, b) in STAEMME {
        t = t.replace(a, b);
    }
    for (a, b) in WOERTER {
        t = rx::dynamic(&format!(r"\b{a}\b"), false).sub(&t, b);
    }
    for (a, b) in [
        ("ſ", "s"),
        ("Telephon", "Telefon"),
        ("telephon", "telefon"),
        ("Bureau", "Büro"),
        ("bureau", "büro"),
    ] {
        t = t.replace(a, b);
    }
    t = UMLAUT_GETRENNT.sub_fn(&t, |m| {
        match m.g(1) {
            "Ae" => "Ä",
            "Oe" => "Ö",
            _ => "Ü",
        }
        .to_string()
    });
    for (a, b) in ALT {
        let muster = format!("(?<![A-Za-zäöüÄÖÜß]){}", rx::escape(a));
        t = rx::dynamic(&muster, false).sub(&t, b);
    }
    WORT_MIT_ESZETT.sub_fn(&t, |m| heutiges_wort(m.as_str()))
}

/// Englische, lateinische oder französische Texte fallen raus: deutsche haben viele dieser kurzen Wörter.
fn ist_deutsch(text: &str) -> bool {
    let worte = WORT.findall(&py::lower(text));
    let treffer = worte
        .iter()
        .filter(|w| DEUTSCH.contains(&w.as_str()))
        .count();
    treffer as f64 / worte.len().max(1) as f64 >= 0.12
}

/// Altertümliche Wörter je 100 Wörter.
fn altertuemlich(text: &str) -> f64 {
    let treffer = ALTERTUEMLICH
        .find_iter(text)
        .iter()
        .map(|m| m.as_str())
        .filter(|w| !HEUTIGES_TH.is_match(w) && !py::starts_upper(w) || IMMER_ALT.matches_start(w))
        .count();
    (100 * treffer) as f64 / py::wc(text).max(1) as f64
}

// --- Auszüge -----------------------------------------------------------------------------------------------------

const MINDESTENS: usize = 150;
const HOECHSTENS: usize = 400;
const AUSZUEGE: usize = 3;

/// Zusammenhängende Absätze von 150 bis 400 Wörtern, höchstens drei Auszüge je Text.
fn auszuege<'a>(absaetze: &[&'a str]) -> Vec<Vec<&'a str>> {
    let mut out: Vec<Vec<&str>> = Vec::new();
    let mut jetzt: Vec<&str> = Vec::new();
    let worte = |a: &[&str]| -> usize { a.iter().map(|p| py::wc(p)).sum() };
    for p in absaetze {
        if SPERRE.is_match(p) || PSEUDONYME.contains(&py::strip(p)) {
            let fertig = std::mem::take(&mut jetzt);
            if worte(&fertig) >= MINDESTENS {
                out.push(fertig);
            }
            continue;
        }
        if !jetzt.is_empty() && worte(&jetzt) + py::wc(p) > HOECHSTENS {
            let fertig = std::mem::take(&mut jetzt);
            if worte(&fertig) >= MINDESTENS {
                out.push(fertig);
            }
        }
        if py::wc(p) > HOECHSTENS {
            continue;
        }
        jetzt.push(p);
        if out.len() >= AUSZUEGE {
            break;
        }
    }
    if out.len() < AUSZUEGE && worte(&jetzt) >= MINDESTENS {
        out.push(jetzt);
    }
    out.truncate(AUSZUEGE);
    out
}

re!(ZWEI_BUCHSTABEN, r"[A-Za-zÄÖÜäöüß]{2}");
re!(LISTENPUNKT, r"\s*(\d+[.)]|[-–•])\s");
re!(AUSZEICHNUNGSREST, r"\[\[|\]\]|\{\{|\}\}|\||<\w|&\w+;");
re!(ANMERKUNG, r"Anmerkung|Fußnote|\bS\. \d+");

/// Tabellen, Listen und Fußnotenreste taugen nicht als Stilvorlage.
fn sauber(auszug: &str) -> bool {
    let worte = py::split(auszug);
    let seltsam = worte
        .iter()
        .filter(|w| !ZWEI_BUCHSTABEN.is_match(w))
        .count();
    let listenpunkte = auszug
        .split('\n')
        .filter(|z| !py::strip(z).is_empty() && LISTENPUNKT.matches_start(z))
        .count();
    (seltsam as f64 / worte.len().max(1) as f64) < 0.08
        && listenpunkte <= 2
        && !AUSZEICHNUNGSREST.is_match(auszug)
        && !ANMERKUNG.is_match(auszug)
}

re!(WEITERLEITUNG, r"#(WEITERLEITUNG|REDIRECT)", i);
re!(ZEILENUMBRUCH, r"[ \t]*\n[ \t]*");
re!(MEHRERE_LEERZEICHEN, r"  +");
re!(KEINE_WORTZEICHEN, r"\W+");

/// Alle brauchbaren Auszüge eines Rohtexts mit ihrer Nummer. `gesehen` merkt sich die Anfänge gegen Dubletten.
pub fn aufbereiten(roh: &str, gesehen: &mut HashSet<String>) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    if WEITERLEITUNG.matches_start(py::strip(roh)) {
        return out;
    }
    let text = ohne_auszeichnung(roh);
    let absaetze: Vec<&str> = text
        .split("\n\n")
        .map(py::strip)
        .filter(|p| !p.is_empty())
        .collect();
    let prosa: Vec<&str> = absaetze.iter().filter(|p| ist_prosa(p)).copied().collect();
    let worte = |a: &[&str]| -> usize { a.iter().map(|p| py::wc(p)).sum() };
    if (worte(&prosa) as f64) / (worte(&absaetze).max(1) as f64) < 0.7 {
        return out;
    }
    for (i, auszug) in auszuege(&prosa).iter().enumerate() {
        // Gedichte sind schon aussortiert: Zeilenumbrüche im Absatz stammen von der Druckseite.
        let absaetze: Vec<String> = auszug.iter().map(|p| ZEILENUMBRUCH.sub(p, " ")).collect();
        let e = MEHRERE_LEERZEICHEN.sub(&absaetze.join("\n\n"), " ");
        let e: String = heutige_schreibung(&e).nfc().collect();
        let anfang = py::lower(&KEINE_WORTZEICHEN.sub(py::head(&e, 300), ""));
        if gesehen.contains(&anfang) || !sauber(&e) || !ist_deutsch(&e) || altertuemlich(&e) > 0.8 {
            continue;
        }
        gesehen.insert(anfang);
        out.push((i + 1, e));
    }
    out
}

/// Die Namen in einem Ordner, sortiert.
fn namen(ordner: &Path, nur_ordner: bool) -> Result<Vec<String>, Fehler> {
    let mut alle: Vec<String> = std::fs::read_dir(ordner)
        .map_err(datei_fehler(ordner))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir() == nur_ordner)
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    alle.sort();
    Ok(alle)
}

fn mit_endung(pfad: &Path, endung: &str) -> PathBuf {
    let mut p = pfad.to_path_buf().into_os_string();
    p.push(endung);
    p.into()
}

pub fn befehl(args: &[String]) -> Result<(), Fehler> {
    let a = Angaben::lesen(args, &[], &[])?;
    let [quelle, ziel] = a.frei.as_slice() else {
        return Err(Fehler::Angabe("Zwei Ordner, bitte: Korpus und Ziel".into()));
    };
    let (quelle, ziel) = (Path::new(quelle), Path::new(ziel));
    let mut gesehen = HashSet::new();
    let mut gesamt = 0;
    for gruppe in namen(quelle, true)? {
        for kategorie in namen(&quelle.join(&gruppe), true)? {
            let ordner = quelle.join(&gruppe).join(&kategorie);
            let ziel = ziel.join(&gruppe);
            std::fs::create_dir_all(&ziel).map_err(datei_fehler(&ziel))?;
            let mut n = 0;
            for name in namen(&ordner, false)?
                .iter()
                .filter(|n| n.ends_with(".wiki"))
            {
                // Hat Schritt 2 Scan-Seiten eingesetzt, gilt diese Fassung.
                let original = ordner.join(name);
                let ergaenzt = mit_endung(&original, ".expanded");
                let pfad = if ergaenzt.exists() {
                    ergaenzt
                } else {
                    original
                };
                let inhalt = python::lesen(&pfad).map_err(datei_fehler(&pfad))?;
                let Some((titel, roh)) = inhalt.split_once('\n') else {
                    continue;
                };
                let kurz = KEINE_WORTZEICHEN.sub(titel, "_");
                let kurz = py::head(py::strip_chars(&kurz, "_"), 70);
                for (i, text) in aufbereiten(roh, &mut gesehen) {
                    let pfad = ziel.join(format!("{kategorie}__{kurz}__{i}.txt"));
                    std::fs::write(&pfad, text + "\n").map_err(datei_fehler(&pfad))?;
                    n += 1;
                }
            }
            println!("{gruppe} {kategorie} {n}");
            gesamt += n;
        }
    }
    println!("gesamt {gesamt}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auszeichnung_faellt_weg() {
        let roh = "== Titel ==\n<!-- x\ny -->Das {{SperrSchrift|ist|x}} [[Wien|Wiener]] [[Art]].<ref name=\"a\">Weg</ref>\n\
                   {|\n| Zelle\nText\n|}\n[[Datei:x.jpg|mini]]'''Fett''' <br/>neu [http://a.b Link] {{Weg|1}}<poem>\nVers\n</poem>[12]\n\n\n\n: Ende&nbsp;hier";
        assert_eq!(
            ohne_auszeichnung(roh),
            "Das ist Wiener Art.\n\nText\n\nFett \nneu Link \n\nEnde hier"
        );
        // Wie im Python-Skript: Steckt eine Vorlage in einer anderen, fällt die äußere mit ihrem Text weg.
        assert_eq!(ohne_auszeichnung("Das {{g|ist {{g|sehr}}}} gut"), "Das gut");
    }

    #[test]
    fn rechtschreibung() {
        for (alt, neu) in [
            ("daß", "dass"),
            ("Straße", "Straße"),
            ("Kuß", "Kuss"),
            ("weiß", "weiß"),
            ("aßen", "aßen"),
            ("müßte", "müsste"),
            ("Theil", "Teil"),
            ("mittheilen", "mitteilen"),
            ("Freyheit", "Freiheit"),
            ("Aerzte", "Ärzte"),
            ("Bureau", "Büro"),
            ("giebt", "gibt"),
            ("Thor war", "Tor war"),
        ] {
            assert_eq!(heutige_schreibung(alt), neu);
        }
        assert_eq!(altertuemlich("Das Theater und die Methode."), 0.0);
        assert!(altertuemlich("Er ward seyn und jetzo da.") > 40.0);
    }

    #[test]
    fn prosa_und_auszuege() {
        assert!(ist_prosa(
            "Ein Satz am Stück, ohne jeden Umbruch dazwischen"
        ));
        assert!(!ist_prosa("Kurze Zeile\nnoch eine\nund aus"));
        let p = |n: usize| "wort ".repeat(n);
        let (a, b, c) = (p(100), p(120), p(300));
        let e = auszuege(&[&a, &b, &c]);
        assert_eq!(e.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1]);
        assert!(auszuege(&[&a, "Kurt Tucholsky", &a]).is_empty());
        assert!(auszuege(&[&p(401)]).is_empty());
    }
}
