# Eigenes Stilmodell trainieren

Ein Sprachmodell lernt hier, KI-typische Sätze so umzuschreiben, wie ein Mensch aus deinem Fach sie geschrieben
hätte. Grundlage sind echte deutsche Fachtexte (Arbeiten, Bücher, Berichte), die vor ChatGPT entstanden sind.

**Datenschutz:** Alles, was du hier hineinsteckst, bleibt im Ordner `training/privat/`. Der steht in `.gitignore`
und landet nie im Repository, nie in der exe und nie in einem veröffentlichten Modell. Die Paare baut dein eigenes
Ollama auf `127.0.0.1`. Trainierst du auf Kaggle oder Colab, liegen die Daten während des Trainings auf deren Servern.

## Wie es funktioniert

1. **Korpus:** PDFs, Word-Dateien und Texte werden bereinigt. Kopf- und Fußzeilen, Seitenzahlen, Silbentrennung,
   Fußnoten, Verzeichnisse, Abbildungen, Literaturverzeichnis und Interview-Abschriften fallen weg. Übrig bleiben
   deutsche Fließtext-Absätze. Einige ganze Dokumente werden als Prüfteil zurückgehalten.
2. **Paare:** Dein Ollama schreibt jeden echten Absatz absichtlich KI-typisch um (Floskeln, glatte Satzlängen). Das
   Paar ist *KI-Fassung → Original*. Das Modell lernt also genau die Richtung, die der Humanizer braucht.
3. **Trainingsbeispiele:** Die App baut daraus Anfragen, wie sie sie später schickt: immer ein Satz, Quellen (⟦Qa⟧)
   und Zitate (⟦Za⟧) durch Platzhalter ersetzt. Dafür steht `--saetze` im Befehl. Es bleiben nur Satzpaare, in denen
   nichts fehlt und nichts dazukam.
4. **Training:** QLoRA auf `gemma-3-12b-it` mit Unsloth. Die Lernrate wird am Prüfteil gewählt.
5. **Abnahme:** Basis und neues Modell schreiben ungesehene Absätze mit dem echten Humanizer um. Gemessen wird die
   Nähe zum menschlichen Original, Floskeln, Satzlängen-Streuung und Warnungen. Nur wenn das neue Modell nicht
   schlechter ist, lohnt es sich.

## Schritt für Schritt (Windows, PowerShell, im Repo-Ordner)

Voraussetzungen: Rust, Ollama mit `gemma3:4b` und `gemma3:12b` und die `Humanizer.exe` im Ordner `target\release\`
(sonst baut sie der Schritt, der sie braucht). Python brauchst du nur für das Training selbst (Schritt 4).

```powershell
# Einmal bauen
cargo build --release -p humanizer-app -p humanizer-werkzeuge

# 1. Korpus aus deinen Dateien (Ordner oder einzelne Dateien)
target\release\werkzeuge.exe korpus-bauen "C:\Pfad\zu\PDFs" "C:\Pfad\zu\Arbeit.docx"

# 2. KI-Fassungen erzeugen (fortsetzbar, Strg+C jederzeit; 3000 Paare ≈ 2–3 Stunden mit Grafikkarte)
target\release\werkzeuge.exe paare-bauen --modell gemma3:4b --anzahl 3000

# 3. Trainingsbeispiele im App-Format
target\release\Humanizer.exe trainingspaare training\privat\paare_train.jsonl --saetze --ziel training\privat\train.jsonl
target\release\Humanizer.exe trainingspaare training\privat\paare_pruef.jsonl --saetze --ziel training\privat\pruef.jsonl
```

Leite die Ausgabe nicht mit `>` um: In PowerShell bleibt die Datei dann leer.

### 4. Training

**Mit eigener NVIDIA-Grafikkarte (ab 12 GB):**

```powershell
pip install unsloth
python training\trainieren.py --suche
```

**Ohne passende Grafikkarte: Kaggle (kostenlos, 30 GPU-Stunden pro Woche).** Das Notebook erledigt Schritt 2 bis 4
selbst, ganz ohne Ollama und ohne eigene Grafikkarte:

1. Auf kaggle.com *Create → New Notebook → File → Import Notebook* und `training/trainieren.ipynb` wählen.
2. *Add Input → Upload*: `korpus_train.jsonl` und `korpus_pruef.jsonl` aus Schritt 1 als **privaten** Datensatz
   `humanizer-korpus` anlegen.
3. *Session options*: GPU T4 ×2 (oder P100), Internet an.
4. *Save Version → Save & Run All*. Das Notebook baut die KI-Fassungen mit gemma-3-4b auf der Grafikkarte, macht
   daraus mit dem Linux-Programm aus dem Release die Trainingsbeispiele und trainiert. Das Notebook
   zeigt Tempo und Restzeit. Kaggle bricht nach 12 Stunden ab. Reicht das nicht, stell `ANZAHL` im Notebook kleiner.
5. Unter *Output* die `.gguf`-Datei (schon auf q4_K_M verkleinert, etwa 7 GB) und `Modelfile` herunterladen.
   Dann `ollama create emils-stil -f Modelfile`, ohne `-q`.

Das Notebook nimmt dafür noch `training/paare_bauen.py --hf`: Das Modell läuft dort mit PyTorch auf der Grafikkarte,
das geht nicht in Rust.

Hast du `train.jsonl` und `pruef.jsonl` schon selbst gebaut, lade die hoch und setz im Notebook
`FERTIGE_BEISPIELE = True`.

### 5. In Ollama einbinden und prüfen

Nur nach dem Training auf der eigenen Grafikkarte (nach Kaggle hast du das schon erledigt):

```powershell
cd training\privat\modell
ollama create emils-stil -q q4_K_M -f Modelfile
cd ..\..\..
```

Nur nach Kaggle: Dort entstanden die Prüfpaare auf dem Kaggle-Rechner. Erzeug sie einmal bei dir:

```powershell
target\release\werkzeuge.exe paare-bauen --modell gemma3:4b --anzahl 0
```

Dann vergleichen:

```powershell
target\release\werkzeuge.exe abnahme --neu emils-stil --basis gemma3:12b
```

Danach steht `emils-stil` in der Modell-Auswahl des Humanizers.

## Ehrliche Erwartung

- Die Menge entscheidet mit: Unter 1000 Paaren lernt das Modell vor allem das Format, kaum Stil. 3000 bis 5000
  sind ein guter Bereich.
- Das Modell lernt den Ton seiner Vorlagen. Diplomarbeiten der Theater-, Film- und Medienwissenschaft klingen
  anders als ein technischer Bericht. Für Bühnentechnik passen Quellen aus Bühnen- und Veranstaltungstechnik am
  besten.
- Eigene alte Texte wären die beste Quelle, weil das Modell dann deinen Ton lernt. Ohne sie lernt es den Ton
  deines Fachs.
- Ob es besser ist als die Basis, sagt erst die Abnahme. Ist es nicht besser, bleib bei `gemma3:12b`.

## Rauchtest ohne Grafikkarte

Prüft die ganze Kette mit einem Mini-Modell (135 Millionen Parameter) auf der CPU. Das Ergebnis taugt nicht zum
Umschreiben, zeigt aber, dass Daten, Training, Prüffehler und GGUF-Umwandlung funktionieren:

```bash
python training/trainieren.py --rauchtest --suche --epochen 1 --llamacpp /pfad/zu/llama.cpp
```
