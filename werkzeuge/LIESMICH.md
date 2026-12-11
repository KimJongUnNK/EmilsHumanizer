# Werkzeuge

Entwicklerwerkzeuge. Keines davon steckt in der exe.

| Datei | wofür |
|---|---|
| `testreihe.py` | Schreibt die sieben Texte aus `testtexte/` mit einem echten Modell um und prüft jede Ausgabe gegen feste Kriterien (siehe README). `--exe target/release/Humanizer` prüft die Rust-App, ohne `--exe` die Python-Referenz. |
| `ollama_shim.py` | Minimaler Ollama-Ersatz über `llama-cpp-python` für die Testreihe, wo kein Ollama läuft (z. B. GitHub Actions): `python ollama_shim.py modell.gguf 11500 log.txt` |
| `ollama_attrappe.py` | Ollama-Attrappe ohne Modell, antwortet über `fehlermodell.py` mit absichtlich fehlerhaften Texten. Für Oberflächentests und den Netzwerk-Nachweis. `ATTRAPPE_PAUSE=0.5` bremst jede Antwort. |
| `fehlermodell.py` | Regel-"Modell", das gezielt typische Fehler einbaut (Zitat verändert, Satz verdoppelt, Meta-Satz …), damit jeder Reparaturpfad der App läuft. |
| `netzwerk_nachweis.py` | Lässt die App unter `strace` einen Text umschreiben und schlägt fehl, sobald eine Verbindung nicht auf diesen Rechner geht. Prüft außerdem, dass ein fremdes `OLLAMA_URL` ohne Verbindungsversuch abgelehnt wird. Läuft in jedem Build. |
| `orakel.py` | Ruft jede Funktion der Python-Referenz mit vielen Eingaben auf und schreibt Ein- und Ausgaben nach `core/tests/fixtures/`. Die Rust-Tests vergleichen dagegen. |
| `konstanten_rust.py` | Überträgt Wortlisten und Konstanten aus der Python-Referenz nach `core/src/consts.rs`. |
| `pruefaelle/` | Ein echter Lauf eines Nutzers als fester Prüffall. |

## Beispieltexte neu erzeugen

Die Texte in `beispieltexte/` entstehen in drei Schritten aus de.wikisource.org:

```
python werkzeuge/texte_holen.py roh sachlich:Technik locker:Glosse bericht:Reportage:600 …
python werkzeuge/seiten_einsetzen.py roh seiten
python werkzeuge/texte_aufbereiten.py roh beispieltexte
```

1. `texte_holen.py` lädt alle Seiten der angegebenen Kategorien als Rohtext, abgelegt nach Textsorte (`sachlich`, `bericht`, `locker`). Die Zahl hinter der Kategorie begrenzt, wie viele Texte geholt werden (Standard 600).
2. `seiten_einsetzen.py` füllt Texte auf, die auf Wikisource nur aus eingebundenen Scan-Seiten bestehen (z. B. Artikel aus der "Gartenlaube").
3. `texte_aufbereiten.py` sortiert Gedichte und Listen aus, schneidet Auszüge von 150 bis 400 Wörtern, entfernt Absätze mit rassistischen oder antisemitischen Begriffen und passt die Rechtschreibung an.
