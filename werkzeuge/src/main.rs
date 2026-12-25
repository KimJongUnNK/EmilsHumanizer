//! `werkzeuge <befehl> [angaben]`, siehe werkzeuge/LIESMICH.md.

use humanizer_werkzeuge::angaben::Fehler;
use humanizer_werkzeuge::{
    abnahme, attrappe, aufbereiten, auswertung, korpus_bauen, netzwerk, paare_bauen, testreihe,
    wikisource,
};

type Befehl = (
    &'static str,
    &'static str,
    fn(&[String]) -> Result<(), Fehler>,
);

const BEFEHLE: &[Befehl] = &[
    ("korpus-bauen", korpus_bauen::HILFE, korpus_bauen::befehl),
    ("paare-bauen", paare_bauen::HILFE, paare_bauen::befehl),
    ("abnahme", abnahme::HILFE, abnahme::befehl),
    ("testreihe", testreihe::HILFE, testreihe::befehl),
    ("auswertung", auswertung::HILFE, auswertung::befehl),
    ("ollama-attrappe", attrappe::HILFE, attrappe::befehl),
    ("netzwerk-nachweis", netzwerk::HILFE, netzwerk::befehl),
    (
        "texte-holen",
        wikisource::HILFE_HOLEN,
        wikisource::befehl_holen,
    ),
    (
        "seiten-einsetzen",
        wikisource::HILFE_SEITEN,
        wikisource::befehl_seiten,
    ),
    ("texte-aufbereiten", aufbereiten::HILFE, aufbereiten::befehl),
];

fn uebersicht() -> String {
    let mut s = String::from("Aufruf: werkzeuge <befehl> [angaben]\n\nBefehle:\n");
    for (name, hilfe, _) in BEFEHLE {
        s.push_str(&format!(
            "  {name:<18} {}\n",
            hilfe.lines().next().unwrap_or("")
        ));
    }
    s.push_str("\n`werkzeuge <befehl> --hilfe` zeigt die Angaben eines Befehls.");
    s
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let name = args.first().map(|a| a.replace('_', "-"));
    match name.as_deref() {
        Some("--hilfe" | "--help" | "-h") => {
            println!("{}", uebersicht());
            return;
        }
        None => {
            eprintln!("{}", uebersicht());
            std::process::exit(2);
        }
        _ => {}
    }
    let name = name.unwrap_or_default();
    let Some((_, hilfe, lauf)) = BEFEHLE.iter().find(|(n, _, _)| *n == name) else {
        eprintln!("Unbekannter Befehl: {name}\n\n{}", uebersicht());
        std::process::exit(2);
    };
    let rest = &args[1..];
    if rest
        .iter()
        .any(|a| matches!(a.as_str(), "--hilfe" | "--help" | "-h"))
    {
        println!("{hilfe}");
        return;
    }
    match lauf(rest) {
        Ok(()) => {}
        Err(Fehler::Angabe(m)) => {
            eprintln!("{m}\n\n{hilfe}");
            std::process::exit(2);
        }
        Err(Fehler::Lauf(m)) => {
            eprintln!("{m}");
            std::process::exit(1);
        }
    }
}
