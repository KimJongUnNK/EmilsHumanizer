# Eigenes Stilmodell trainieren

Ein Sprachmodell lernt hier, KI-typische Absätze so umzuschreiben, wie ein Mensch aus deinem Fach sie geschrieben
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
3. **Trainingsbeispiele:** Die App baut daraus Anfragen im exakten Format, das sie später schickt: maskierte Quellen
   (⟦Qa⟧) und Zitate (⟦Za⟧), Legende, Satzbauplan. Der Bauplan ist der Satzbau des Originals. So lernt das Modell
   nebenbei, Baupläne einzuhalten und Platzhalter nicht anzufassen.
4. **Training:** QLoRA auf `gemma-3-12b-it` mit Unsloth. Die Lernrate wird am Prüfteil gewählt.
5. **Abnahme:** Basis und neues Modell schreiben ungesehene Absätze mit dem echten Humanizer um. Gemessen wird die
   Nähe zum menschlichen Original, Floskeln, Satzlängen-Streuung und Warnungen. Nur wenn das neue Modell nicht
   schlechter ist, lohnt es sich.

## Schritt für Schritt (Windows, PowerShell, im Repo-Ordner)

Voraussetzungen: Python 3.10 oder neuer, Ollama mit `gemma3:4b` und `gemma3:12b`, die `Humanizer.exe` im Ordner
`target\release\` (oder Rust installiert, dann baut das Skript sie selbst).

```powershell
# 1. Korpus aus deinen Dateien (Ordner oder einzelne Dateien)
python training\korpus_bauen.py "C:\Pfad\zu\PDFs" "C:\Pfad\zu\Arbeit.docx"

# 2. KI-Fassungen erzeugen (fortsetzbar, Strg+C jederzeit; 3000 Paare ≈ 2–3 Stunden mit Grafikkarte)
python training\paare_bauen.py --modell gemma3:4b --anzahl 3000

# 3. Trainingsbeispiele im App-Format
target\release\Humanizer.exe trainingspaare training\privat\paare_train.jsonl > training\privat\train.jsonl
target\release\Humanizer.exe trainingspaare training\privat\paare_pruef.jsonl > training\privat\pruef.jsonl
```

PowerShell schreibt mit `>` je nach Version UTF-16. Sicherer:
`... | Out-File -Encoding utf8 training\privat\train.jsonl`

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
   daraus mit dem Linux-Programm aus dem Release die Trainingsbeispiele und trainiert. Dauer grob 3–6 Stunden.
5. Unter *Output* die `.gguf`-Datei (schon auf q4_K_M verkleinert, etwa 7 GB) und `Modelfile` herunterladen.
   Dann `ollama create emils-stil -f Modelfile`, ohne `-q`.

Hast du `train.jsonl` und `pruef.jsonl` schon selbst gebaut, lade die hoch und setz im Notebook
`FERTIGE_BEISPIELE = True`.

### 5. In Ollama einbinden und prüfen

```powershell
cd training\privat\modell
ollama create emils-stil -q q4_K_M -f Modelfile
cd ..\..\..
python training\abnahme.py --neu emils-stil --basis gemma3:12b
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
