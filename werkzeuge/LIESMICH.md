# Werkzeuge

Entwicklerwerkzeuge in Rust, ein Programm mit mehreren Befehlen. Keiner davon steckt in der exe.

```
cargo run --release -p humanizer-werkzeuge -- BEFEHL [ANGABEN]
```

Ohne Befehl kommt die Übersicht, `BEFEHL --hilfe` erklärt die Angaben.

| Befehl | wofür |
|---|---|
| `korpus-bauen`, `paare-bauen`, `abnahme` | Eigenes Stilmodell trainieren, siehe [training/LIESMICH.md](../training/LIESMICH.md). |
| `testreihe` | Schreibt die sieben Texte aus `testtexte/` mit einem echten Modell um und prüft jede Ausgabe gegen feste Kriterien (siehe `docs/TECHNIK.md`). `--exe target/release/Humanizer` prüft die App, ohne `--exe` das frühere Umschreiben ganzer Absätze, das dem Python-Original entspricht. |
| `auswertung` | Fasst die Ergebnisse beider Varianten zu einer Tabelle zusammen (letzter Schritt in `testreihe.yml`). |
| `ollama-attrappe` | Ollama-Attrappe ohne Modell, antwortet über das Fehlermodell mit absichtlich fehlerhaften Texten. Für Oberflächentests. `ATTRAPPE_PAUSE=0.5` bremst jede Antwort, `ATTRAPPE_LEER=1` startet ohne Modell. |
| `netzwerk-nachweis` | Lässt die App unter `strace` einen Text umschreiben und schlägt fehl, sobald eine Verbindung nicht auf diesen Rechner geht. Prüft außerdem, dass ein fremdes `OLLAMA_URL` ohne Verbindungsversuch abgelehnt wird. Läuft in jedem Build, nur unter Linux. |
| `texte-holen`, `seiten-einsetzen`, `texte-aufbereiten` | Beispieltexte neu erzeugen, siehe unten. |

Das Fehlermodell (`src/fehlermodell.rs`) baut gezielt typische Fehler ein (Zitat verändert, Satz verdoppelt, Meta-Satz …),
damit jeder Reparaturpfad der App läuft. Mit ihm sind die Aufnahmen in `core/tests/fixtures/` entstanden.

| Datei | wofür |
|---|---|
| `testreihe.Modelfile` | gemma3:12b für die Testreihe auf GitHub, mit Vorlage und Werten aus der Ollama-Bibliothek. |
| `testtexte/` | Die sieben Texte der Testreihe. Alle Quellenangaben darin sind erfunden. |
| `pruefaelle/` | Ein echter Lauf eines Nutzers als fester Prüffall. |

## Beispieltexte neu erzeugen

Die Texte in `beispieltexte/` entstehen in drei Schritten aus de.wikisource.org:

```
cargo run --release -p humanizer-werkzeuge -- texte-holen roh sachlich:Technik locker:Glosse bericht:Reportage:600 …
cargo run --release -p humanizer-werkzeuge -- seiten-einsetzen roh seiten
cargo run --release -p humanizer-werkzeuge -- texte-aufbereiten roh beispieltexte
```

1. `texte-holen` lädt alle Seiten der angegebenen Kategorien als Rohtext, abgelegt nach Textsorte (`sachlich`, `bericht`, `locker`). Die Zahl hinter der Kategorie begrenzt, wie viele Texte geholt werden (Standard 600).
2. `seiten-einsetzen` füllt Texte auf, die auf Wikisource nur aus eingebundenen Scan-Seiten bestehen (z. B. Artikel aus der "Gartenlaube").
3. `texte-aufbereiten` sortiert Gedichte und Listen aus, schneidet Auszüge von 150 bis 400 Wörtern, entfernt Absätze mit rassistischen oder antisemitischen Begriffen und passt die Rechtschreibung an.
