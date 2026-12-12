# Änderungen

## 2.1.0

**Neu**
- Word rein, Word raus: Nach dem Umschreiben einer geladenen .docx speichert **Als Word speichern …** eine Kopie mit dem neuen Text. Nur umgeschriebene Absätze werden ersetzt, Formatvorlagen, Überschriften, Verzeichnisse, Tabellen, Bilder, Kopf- und Fußzeilen und Fußnoten bleiben. Auch ohne Oberfläche: `umschreiben arbeit.docx --docx ziel.docx`.
- Training: `paare_bauen.py --hf MODELL` erzeugt die KI-Fassungen direkt auf der Grafikkarte (Kaggle, Colab) statt über Ollama.

## 2.0.0

Komplett neu in Rust. Bedienung, Einstellungen und Ordner bleiben gleich, das Update aus Version 1 holt die neue Fassung automatisch.

**Neu**
- Eine Datei, ca. 11 MB statt 20,5 MB, startet ohne Entpacken.
- "Meine Texte" nimmt Word und PDF. Die App räumt Kopf- und Fußzeilen, Seitenzahlen, Silbentrennung, Fußnoten und Verzeichnisse weg und wählt zu jedem Absatz die thematisch passendsten Vorbilder (BM25).
- Umschreiben lässt sich abbrechen.
- Fenster "Verbindungen": jede Netzwerkanfrage der Sitzung mit Ziel und Zweck.
- Neues Logo und App-Icon.
- Befehle ohne Oberfläche: `umschreiben`, `korpus`, `trainingspaare`, `--selftest`.
- `training/`: eigenes Stilmodell (gemma3 + QLoRA) aus Fachtexten trainieren und in Ollama einbinden.
- Webseite unter https://kimjongunnk.github.io/EmilsHumanizer/.

**Sicherheit**
- Netz-Allowlist im Code: nur Ollama auf diesem Rechner und GitHub für Updates, auch bei Weiterleitungen.
- Updates werden nur mit passender SHA-256 eingespielt.
- `OLLAMA_URL` auf einen fremden Rechner wird abgelehnt; Warnung bei offenem `OLLAMA_HOST`.
- Warnung vor Modellen mit Namensraum (`nutzer/modell`).
- Netzwerk-Nachweis per `strace`, `cargo-deny` und festgenagelte Actions in jedem Build.

**Behoben**
- Word: Textfelder, weiche Umbrüche und Tabs werden wie in Word gelesen; jeder Absatz bleibt eine eigene Zeile.
- PDF: Eine kaputte Seite bricht nicht mehr das ganze Dokument ab.

**Gleich geblieben, nachgewiesen:** 22.899 Funktionsaufrufe und 48 komplette Läufe liefern Byte für Byte dasselbe wie die letzte Python-Version (liegt eingefroren unter `referenz/`). Testreihe mit gemma3:12b unter gleichen Bedingungen: Rust 2 von 21, Python 3 von 21; beide stellen dieselben Anfragen, der Unterschied ist Sampling auf verschiedenen CPUs.

## 1.x

Python-Version mit Tkinter. Stand eingefroren im Branch `python-final` und unter `referenz/`.
