# Humanizer: alles Technische

Diese Seite ist für Leute, die es genau wissen wollen. Zum Herunterladen und Loslegen reicht die [Startseite](../README.md).

## Download (Windows)

**[Humanizer.exe herunterladen](https://github.com/KimJongUnNK/EmilsHumanizer/releases/latest/download/Humanizer.exe)** (eine Datei, ca. 13 MB, keine Installation)

1. `Humanizer.exe` herunterladen und per Doppelklick starten.
2. Beim ersten Start auf **Einrichten** klicken. Die App installiert Ollama, falls es fehlt, und lädt das Modell, das zu deinem Rechner passt. Je nach Rechner sind das 1 bis 10 GB, einmalig. Bei einer Grafikkarte mit 8 GB legt sie danach noch eine kleinere Fassung des Modells an, die ganz auf die Karte passt. Das dauert rund eine Minute, braucht weitere 6 GB auf der Festplatte und macht das Umschreiben etwa doppelt so schnell.
3. Text einfügen und **Umschreiben** klicken.

| Rechner | Modell |
| --- | --- |
| NVIDIA-Grafikkarte ab 10 GB, oder 8 GB und mindestens 16 GB RAM | gemma3:12b |
| NVIDIA-Grafikkarte ab 4 GB, oder mindestens 8 GB RAM | gemma3:4b |
| darunter | gemma3:1b (nur zum Ausprobieren) |

Andere Grafikkarten erkennt die App nicht und wählt dann nach dem RAM. Unter **Modelle …** kannst du jederzeit ein anderes Modell nehmen.

Windows zeigt beim ersten Start die Warnung "Der Computer wurde durch Windows geschützt", weil die Datei nicht signiert ist. Auf **Weitere Informationen** und dann **Trotzdem ausführen** klicken. Das ist nur einmal nötig: Danach entfernt die App die Internet-Markierung von ihrer eigenen Datei, und du kannst sie an die Taskleiste anheften und direkt öffnen. Wer prüfen will, ob die Datei unverändert ist, vergleicht ihre Prüfsumme mit der auf der [Release-Seite](https://github.com/KimJongUnNK/EmilsHumanizer/releases/latest): in PowerShell `(Get-FileHash Humanizer.exe).Hash`. Die exe wird bei jedem Stand auf `main` von GitHub Actions aus genau diesem Quellcode gebaut.

## Datenschutz: was die App ins Netz schickt

Die App kennt genau drei Ziele. Sie stehen fest im Code (`core/src/net.rs`), jede andere Adresse wird abgelehnt, bevor eine Verbindung aufgeht, auch bei Weiterleitungen.

| Ziel | Wann | Was |
|---|---|---|
| Ollama auf diesem Rechner (`127.0.0.1`, `localhost`, `::1`) | beim Umschreiben, Modelle verwalten | dein Text und die Anweisungen ans Modell |
| `api.github.com` | nur auf Klick auf **Update** oder **Einrichten** | Frage nach der neuesten Version der App oder von Ollama, ohne Text und ohne Daten über dich |
| `github.com`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com` | nur wenn du ein Update bestätigst oder die Einrichtung Ollama holt | Download der neuen exe oder des Ollama-Installers; benutzt werden sie nur, wenn die SHA-256 zur veröffentlichten Prüfsumme passt |

- Keine Telemetrie, kein Konto, keine KI-Cloud. Das Fenster **Verbindungen** listet jede Anfrage der laufenden Sitzung mit Ziel und Zweck; abgelehnte Versuche stehen rot darin.
![Fenster Verbindungen: jede Anfrage der Sitzung mit Ziel, Zweck und Uhrzeit](../site/bilder/verbindungen.png)

- `OLLAMA_URL` darf nur auf diesen Rechner zeigen. Ein Ollama auf einem fremden Rechner würde deinen Text dorthin schicken, deshalb lehnt die App das ab.
- Steht bei dir `OLLAMA_HOST=0.0.0.0`, ist dein Ollama aus dem Netz erreichbar. Solche Server werden massenhaft gescannt. Die App warnt dann.
- Den Ollama-Installer nimmt die Einrichtung nur aus dem offiziellen Release `github.com/ollama/ollama`. Zusätzlich zur Prüfsumme muss er eine gültige Windows-Signatur von Ollama Inc. tragen, sonst startet die App ihn nicht.
- Modelle lädt Ollama selbst aus seiner Bibliothek. Modelle mit Namensraum (`nutzer/modell`) stammen nicht von Ollama; die App warnt vor dem Download.
- **Beweis statt Versprechen:** Bei jedem Build läuft der Befehl `netzwerk-nachweis` aus `werkzeuge/`. Er lässt die App unter `strace` einen kompletten Text umschreiben, schneidet jeden `connect`-Aufruf mit und schlägt fehl, sobald einer nicht auf den eigenen Rechner geht. Dazu prüft es, dass ein fremdes `OLLAMA_URL` abgelehnt wird, ohne dass überhaupt eine Verbindung entsteht.
- **Lieferkette:** Alle Abhängigkeiten kommen von crates.io, mit festem `Cargo.lock`. `cargo-deny` prüft bei jedem Build Sicherheitsmeldungen (RustSec), Lizenzen und Herkunft. Die GitHub Actions sind auf Commit-Hashes festgenagelt.

## Was die App macht

- Schreibt den Text mit einem lokalen Sprachmodell um: Satzlängen mischen, KI-Floskeln streichen, Nominalstil und Passiv auflösen.
- Drei Stile: Natürlich, Akademisch, Locker.
- Zeigt nach dem Umschreiben, was sich geändert hat: links rot = gestrichen, rechts grün = neu formuliert.
- Zeigt Kennzahlen: Anteil neu formulierter Wörter, Streuung der Satzlängen, Anzahl KI-Floskeln vorher und nachher.
- Richtet sich beim ersten Start selbst ein: installiert Ollama und lädt das passende Modell.
- Lädt weitere Modelle direkt in der App herunter und zeigt, was jedes braucht.
- **Word rein, Word raus:** Eine geladene .docx lässt sich nach dem Umschreiben mit **Als Word speichern …** als Kopie sichern. Nur die umgeschriebenen Absätze werden ersetzt; Formatvorlagen, Überschriften, Deckblatt, Verzeichnisse, Tabellen, Bilder, Kopf- und Fußzeilen und Fußnoten bleiben, wie sie sind.

Die App garantiert nicht, dass ein Text an KI-Detektoren vorbeikommt. Lokale Modelle können außerdem Inhalte leicht verändern oder kürzen, also die Ausgabe gegenlesen.

## Bedienung

1. Modell und Stil oben auswählen. Die Liste zeigt alle in Ollama installierten Modelle.
2. Text links einfügen oder mit **Text laden …** aus Word, PDF oder .txt holen. Optional mit **Quellen …** Literaturverzeichnis und Quellen laden.
3. **Umschreiben** klicken oder Strg+Enter drücken.
4. Ergebnis rechts prüfen und mit **Kopieren** übernehmen.

**Cache leeren** wirft das Modell aus dem Arbeits- und Grafikspeicher. Ollama hält es sonst noch einige Minuten nach dem letzten Text geladen. Sinnvoll, wenn du den Speicher gleich für etwas anderes brauchst, etwa ein Spiel oder einen Videoschnitt. Das nächste Umschreiben dauert danach etwas länger, weil das Modell neu geladen wird.

Lange Texte gehen in einem Stück. Sie dauern nur länger, weil die App jeden Satz einzeln umschreibt und prüft.

## Stilvorlage: echte Menschentexte

Die Hörproben stammen aus Texten, die nachweislich Menschen geschrieben haben. Daran sieht das Modell, wie menschliches Deutsch klingt: wechselnde Satzlängen, Sprünge, Ton. Inhalte übernimmt es daraus nicht. Das Modell wird dabei nicht trainiert, die Vorbilder wechseln bei jedem Absatz.

Oben in der App unter **Stilvorlage**:

- **Mitgeliefert:** Texte, die mit der App kommen, passend zum Stil ausgewählt. "Akademisch" nimmt sachliche Texte (Technik, Physik, Architektur, Geschichte, Musik, Essays, Fachaufsätze), "Locker" nimmt Feuilletons und Glossen, "Natürlich" vor allem Reiseberichte und Reportagen.
- **Meine Texte:** Eigene Texte. **Meine Texte …** öffnet den Ordner (`%APPDATA%\EmilsHumanizer\texte`), dort `.txt`-, `.docx`- oder `.pdf`-Dateien ablegen. Am besten wirken eigene frühere Arbeiten oder Fachliteratur aus deinem Gebiet. Die App räumt die Dateien auf (Kopf- und Fußzeilen, Seitenzahlen, Silbentrennung, Fußnoten, Inhalts- und Literaturverzeichnisse fliegen raus) und sucht zu jedem Absatz die thematisch ähnlichsten Absätze als Vorbilder (BM25). Der Ordner liegt nur auf deinem Rechner und kommt nie ins Repo.
- **Aus:** ohne Vorlage.

## Satz für Satz, damit nichts verloren geht

Die App schreibt jeden Satz einzeln um und vergleicht jede Antwort mit genau diesem Satz. Überschriften, Bildunterschriften, Stichpunkte und Verzeichnisse bleiben stehen. Nur Listenpunkte aus Word, die ganze Sätze sind, schreibt sie mit um.

1. **Umbauen:** Zuerst bekommt das Prüfmodell jeden Satz mit bis zu vier Bauaufträgen, die aus dem Satz selbst kommen: mit einem anderen Satzteil anfangen, aus einem Nomen ein Verb machen, einen langen Satz teilen, "stellt einen wesentlichen Aspekt dar" schlicht sagen. Zwei kurze Sätze ohne Quelle darf es verbinden. Ein Satz mit Quelle bleibt genau ein Satz, die Quelle steht am Ende, damit sie weiter dasselbe belegt. Hier sind die Regeln strenger als unten: Jedes Wort mit Inhalt muss noch da sein, und "bereits", "insbesondere" und "kann" müssen bei ihrer Aussage stehen. Klappt der Umbau nicht, geht der Satz den Weg ab Schritt 2.
2. **Umschreiben:** Das Modell bekommt einen Satz, die Angaben, die wörtlich bleiben müssen (Zahlen, Daten, Quellenangaben wie "(vgl. Berger 2021, S. 45)"), und je nach Stilvorlage einen echten, von einem Menschen geschriebenen Absatz als Hörprobe.
3. **Vergleichen:** Feste Regeln prüfen die Antwort. Fehlt ein Fachwort, eine Zahl, eine Quelle, ein "kann", ein "nicht" oder ein "oder"? Fällt ein Eigenschaftswort ersatzlos weg? Ist ein Nomen dazugekommen, das im Absatz nicht vorkommt? Synonyme wie "häufig" und "oft" sind erlaubt. Jeder Satz hat bis zu sechs Versuche. Geht etwas schief, sagt die App dem Modell beim nächsten Mal, was gefehlt hat. Sie sammelt bis zu drei brauchbare Fassungen.
4. **Korrigieren:** Ein Prüfmodell verbessert die Grammatik und gibt jeder Fassung eine Note von 1 bis 5. Nur 1 und 2 bestehen, die beste gewinnt. Schreibt ein anderes Modell und ist gemma3:12b installiert, prüft gemma3:12b, sonst prüft das Modell sich selbst. Bleibt ein Satz dabei stehen oder ist er dem alten noch sehr ähnlich, schlägt das prüfende Modell noch einmal vier Fassungen auf einmal vor, für die dieselben Regeln gelten.
5. **Im Zweifel das Original:** Besteht keine Fassung, bleibt der Satz so, wie er war.

Die Statuszeile zeigt den Fortschritt ("Schritt 1 von 3: Schreibe um … Absatz 3 von 6", danach "Feile nach" und "Prüfe jeden Satz") und am Ende, wie oft eingegriffen wurde. Zum Schluss vergleicht die App noch einmal den ganzen Text. Was fehlt, erfunden oder kaum verändert ist, steht rot unter den Textfeldern.

Bis Version 2.1 schrieb die App ganze Absätze um. Das klang freier, ließ aber manchmal Aussagen weg. Zum Vergleichen geht das ohne Oberfläche weiter mit `--absatzweise`.

Nicht erkannt werden verdrehte Zusammenhänge ohne Signalwort ("das Konzept begrenzt die Dichte" statt "die Verordnung schreibt sie vor"), erfundene Teilsätze in sonst passenden Sätzen und Wiederholungen mit ganz anderen Worten. Ein Satz, der fast nur aus Synonymen besteht, kann umgekehrt fälschlich als "ohne Grundlage" gemeldet werden. Vor allem bei Uni-Texten die Ausgabe gegen das Original lesen.

## Zitate und Quellen

Für Uni-Texte gilt: Direkte Zitate und Quellenangaben bleiben Zeichen für Zeichen, wie sie sind.

- **Zitate** in „…“, »…« oder "…" und **Quellenangaben** in Klammern ersetzt die App vor dem Umschreiben durch Platzhalter (⟦Za⟧, ⟦Qa⟧). Das Modell sieht sie gar nicht und kann sie weder umformulieren noch übersetzen; danach setzt die App sie wieder ein. Fehlt ein Platzhalter, kommt der Originalsatz zurück.
- Erkannt werden Angaben mit und ohne "vgl.", mit Jahr oder "o. J.", auch mehrere in einer Klammer: "(Hofer, 2007, S. 94)", "(vgl. Lexikon der Mühlen, o. J.)", "(vgl. Weidner, 1993, S. 31; Tanaka, 2008, S. 91 f.)".
- **Zuschreibungen** bleiben: Nennt ein Satz den Autor im Fließtext ("Nach Weidner …", "Tanaka verweist …"), muss der Name auch in der Umformulierung stehen, sonst wird aus der Wiedergabe eine eigene Behauptung. Indirekte Rede bleibt im Konjunktiv ("Ein Wasserrad biete …").
- **Überschriften** wie "2.1 Vorformen in der Antike" bleiben stehen, auch wenn Absätze nur mit einfachem Zeilenumbruch getrennt sind (wie beim Kopieren aus Word). Die Zeilenstruktur der Ausgabe entspricht dem Original.
- **Hinweise zum Original:** Eine nicht geschlossene Klammer oder ein doppelter Satz im Original wird gemeldet, aber nicht verändert.

**Ganze Dokumente (Projektarbeit mit Deckblatt und Verzeichnissen):** Die App schreibt nur Fließtext um. Unverändert bleiben:
- das **Deckblatt** (alles vor dem "Inhaltsverzeichnis"),
- **Verzeichnisse und Anhänge** ab ihrer Überschrift: Inhalts-, Literatur-, Quellen-, Abbildungs-, Tabellen-, Abkürzungsverzeichnis, "Internetquellen", "Anhang", "Glossar", "Eidesstattliche Erklärung". Ein Verzeichnis reicht bis zum nächsten nummerierten Kapitel,
- **Literatureinträge** wie "Tanaka, Hiro (2008): …" oder "ASME (o. J.): …", auch ohne Satzpunkt am Zeilenende, und Zeilen mit Internetadresse,
- **Platzhalter in eckigen Klammern** ("[Text]", "[frei]", "[Abbildung 1: Quelle, Seite]") und Überschriften mit solchem Platzhalter.

Die Statuszeile nennt, wie viele Absätze unverändert blieben. Die Verzeichnis-Überschriften erkennt die App am Namen; heißt dein Literaturverzeichnis anders, bleibt es nur geschützt, soweit seine Einträge wie oben aussehen.

**Text laden …** holt den Text direkt aus einer Word-Datei (.docx), PDF oder .txt.

**Als Word speichern …** erscheint, wenn eine .docx geladen ist. Nach dem Umschreiben schreibt die App eine Kopie der Original-Datei (Vorschlag: "Name (umgeschrieben).docx"), in der jeder umgeschriebene Absatz ersetzt ist. Was dabei bleibt und was nicht:

- Bleibt: Formatvorlagen, Überschriften, Absatzformat (Einzug, Blocksatz, Abstände), Deckblatt, Verzeichnisse, Tabellen, Bilder, Kopf- und Fußzeilen, Fußnoten samt Fußnotenzeichen, Seitenumbrüche.
- In einem umgeschriebenen Absatz bekommt der neue Text die Schrift, die in diesem Absatz überwiegt. Einzelne fett oder kursiv gesetzte Wörter gehen dort verloren, weil die Sätze neu gebaut sind. Fußnotenzeichen und Bilder rücken an das Ende bzw. den Anfang des Absatzes, Zitierfelder (Zotero, Citavi) werden zu festem Text.
- Absätze, die du vor dem Umschreiben im Eingabefeld von Hand geändert hast, findet die App in der Word-Datei nicht wieder. Sie bleiben dort unverändert, und die Statuszeile sagt, wie viele es sind.

Ohne Oberfläche: `Humanizer umschreiben arbeit.docx --docx "arbeit (umgeschrieben).docx"`.

**Quellen …** lädt dein Literaturverzeichnis und/oder die Quellen selbst (.docx, .pdf, .txt). Nach dem Umschreiben prüft die App:
- ob jedes direkte Zitat in den Quellen vorkommt (Groß/Klein, Zeilenumbrüche, Silbentrennung und Anführungszeichen egal),
- ob Autor und Jahr jeder Quellenangabe in den Quellen vorkommen.

Die Quellen dienen nur zum Prüfen. Ihr Inhalt geht nicht ans Modell, und nichts verlässt den Rechner. Ob ein Zitat auf der angegebenen *Seite* steht, prüft die App nicht. Gescannte PDFs ohne Textebene kann sie nicht lesen und sagt das.

## Update

Der Knopf **Update** unten rechts prüft, ob es eine neuere Version gibt. Wenn ja, lädt die App sie nach einer Rückfrage herunter, vergleicht die SHA-256 mit der veröffentlichten Prüfsumme, ersetzt sich selbst und startet neu. Passt die Prüfsumme nicht, bleibt die alte Version. Die App prüft nur auf Klick, nie von allein. Wer selbst baut, holt sich neue Versionen per `git pull`.

## Modelle

![Fenster Modelle: Liste empfohlener Modelle mit Größe und Einschätzung für den eigenen Rechner](../site/bilder/modelle.png)

Der Knopf **Modelle …** öffnet eine Liste empfohlener Modelle. Zu jedem steht die Download-Größe, was es an Grafikspeicher oder RAM braucht, und wie es auf deinem Rechner voraussichtlich läuft. **Herunterladen** holt das Modell über Ollama, der Fortschritt steht unten im Fenster. Über "Anderes Modell" lässt sich jedes Modell aus der [Ollama-Bibliothek](https://ollama.com/library) per Name laden.

| Modell | Download | Braucht |
| --- | --- | --- |
| gemma3:1b | 0,8 GB | 2 GB Grafikspeicher oder 4 GB RAM |
| gemma3:4b | 3,3 GB | 4 GB Grafikspeicher oder 8 GB RAM |
| gemma3:12b | 8,1 GB | 10 GB Grafikspeicher oder 16 GB RAM |
| mistral-nemo:12b | 7,1 GB | 10 GB Grafikspeicher oder 16 GB RAM |
| mistral-small3.2:24b | 15 GB | 18 GB Grafikspeicher oder 32 GB RAM |
| gemma3:27b | 17 GB | 20 GB Grafikspeicher oder 32 GB RAM |

Ein laufender Download lässt sich mit **Abbrechen** stoppen. Was schon geladen ist, bleibt liegen, beim nächsten Versuch geht es dort weiter. Installierte Modelle haben einen **Löschen**-Knopf, das gibt den Speicherplatz wieder frei.

Die Werte sind Richtwerte. Reicht der Grafikspeicher nicht, läuft ein Modell zum Teil über den RAM, nur deutlich langsamer. Fehlt nur wenig, hilft `Humanizer einrichten --modell <Name>`: Das legt eine etwas gröbere Fassung an, die ganz auf die Karte passt. Die App nimmt sie von selbst, sobald das Original nicht passt. Die App erkennt den Grafikspeicher nur bei NVIDIA-Karten.

## Selbst bauen (Windows, macOS, Linux)

Braucht ein aktuelles stabiles [Rust](https://rustup.rs) (`rustup update`). Im Ordner des Repos:

```
cargo build --release
```

Die App liegt dann in `target/release/` (`Humanizer.exe` bzw. `Humanizer`). Unter Linux braucht die Oberfläche X11 oder XWayland. Läuft Ollama auf einem anderen Port, die Adresse über die Umgebungsvariable `OLLAMA_URL` setzen (Standard: `http://localhost:11434`, nur dieser Rechner).

Ohne Oberfläche, etwa für Skripte:

```
Humanizer umschreiben text.txt --stil Akademisch [--modell gemma3:12b] [--vorlage Mitgeliefert|"Meine Texte"|Aus] [--seed 1] [--docx ziel.docx] [--absatzweise]
Humanizer einrichten [--modell gemma3:12b] [--plan]  # wie beim ersten Start, auch für eigene Modelle; --plan zeigt nur, was passieren würde
Humanizer trainingspaare paare.jsonl [--saetze] [--ziel train.jsonl]
Humanizer korpus [--roh] ordner_oder_dateien …      # bereinigte Absätze als JSONL
Humanizer --selftest ergebnis.json                  # prüft die fertige exe
```

## Aufbau

Bis Version 1 war die App ein Python-Programm (Tkinter, PyInstaller, 20,5 MB). Seit Version 2 ist sie in Rust geschrieben: eine Datei, ca. 13 MB, startet sofort, und Virenscanner schlagen seltener fälschlich an.

- `core/`: alles ohne Oberfläche. Text in Absätze zerlegen, Zitate und Quellen versiegeln, Baupläne, Prüfungen und Reparaturen, Word- und PDF-Leser, Ollama-Client, Netz-Allowlist, Update mit Prüfsumme, Bereinigung eigener Texte, BM25-Suche, Trainingspaare.
- `app/`: die Oberfläche (egui) und die Befehle ohne Oberfläche. Die mitgelieferten Beispieltexte stecken komprimiert (Brotli) in der exe.
- `training/`: eigenes Stilmodell trainieren (siehe unten).
- `werkzeuge/`: Testreihe, Netzwerk-Nachweis, Ollama-Attrappe, Trainingspaare, Erzeugung der Beispieltexte. Auch das ist Rust. Python sind nur noch `training/trainieren.py`, das Notebook und `training/paare_bauen.py` für die KI-Fassungen auf Kaggle: Die laufen mit PyTorch.

**Gleich wie das Original, nachgewiesen:** Jede Funktion der letzten Python-Version wurde mit 22.815 Eingaben aufgerufen und das Ergebnis aufgezeichnet; die Rust-Fassung muss jede Ausgabe Byte für Byte treffen (`core/tests/orakel.rs`). Dazu spielt `core/tests/wiedergabe.rs` 48 komplette Umschreib-Läufe ab: Die Rust-App muss dieselben Anfragen in derselben Reihenfolge an das Modell schicken und dasselbe Ergebnis liefern. Damit das bis auf die letzte Stelle klappt, sind Pythons `difflib.SequenceMatcher` und sein Zufallsgenerator (Mersenne Twister) exakt nachgebaut.

**Abhängigkeiten,** bewusst wenige:

| Paket | wofür |
|---|---|
| `eframe`/`egui` | Oberfläche, ohne Webbrowser-Unterbau |
| `rfd` | Dateiauswahl-Dialog des Systems |
| `ureq` | HTTP; unter Windows mit der eingebauten Windows-Verschlüsselung (SChannel), sonst `rustls` |
| `url` | Adressen sauber zerlegen, für die Allowlist |
| `regex`, `fancy-regex` | Textregeln; `fancy-regex` für Rückblicke und Rückverweise, die das Python-Original nutzt |
| `serde`, `serde_json` | Einstellungen und Ollama-Schnittstelle |
| `zip`, `quick-xml` | Word-Dateien lesen und schreiben |
| `pdf-extract` | PDFs lesen |
| `sha2` | Prüfsumme der Updates |
| `miniz_oxide`, `brotli-decompressor` | Beispieltexte entpacken |

## Eigenes Stilmodell trainieren

Stilvorlagen wirken mit jedem Modell sofort. Wer weiter gehen will, trainiert gemma3 auf echte Fachtexte nach: Der Ordner `training/` baut aus PDFs und Word-Dateien Trainingspaare "KI-Fassung → Original" in dem Format, in dem die App das Modell Satz für Satz anspricht, trainiert mit QLoRA und bindet das Ergebnis als `emils-stil` in Ollama ein. Für gemma3:12b braucht das eine NVIDIA-Grafikkarte mit mindestens 12 GB oder eine kostenlose GPU auf Kaggle. Anleitung: [`training/LIESMICH.md`](../training/LIESMICH.md). Trainingsdaten und Modell bleiben bei dir und gehören nicht ins Repo (`training/privat/` ist ausgeschlossen).

## Testreihe: so gut ist der Stand gemessen

In `werkzeuge/testtexte/` liegen sieben Texte zu Event-Engineering-Themen (Nachhaltigkeit, Technikgeschichte, Sponsoring, Zeitplanung, Kaffeekultur, Bühnenversenkung, Verfolgerscheinwerfer), sechs akademisch, einer locker. Der sechste ist wie ein Uni-Kapitel gebaut: nummerierte Überschriften, einfache Zeilenumbrüche, direkte Zitate auf Deutsch und Englisch, Quellenangaben mit und ohne "vgl.", "o. J.", Autoren im Fließtext und indirekte Rede. Der siebte ist eine ganze Projektarbeit mit Deckblatt, Inhaltsverzeichnis, Platzhaltern, Literaturverzeichnis, Internetquellen und Anhang. Alle Quellenangaben und Inhalte darin sind erfunden. Der Befehl `testreihe` schreibt jeden Text um und prüft das Ergebnis gegen feste Kriterien:

| Kriterium | Grenze |
|---|---|
| Zahlen und Daten fehlen oder erfunden | keine |
| Quellenangaben fehlen, verrutscht oder erfunden (auch Platzhalter wie "(vgl. [Quelle])") | keine |
| Einschränkungen (Orte, Zeiträume, Gruppen) fehlen | höchstens 1 |
| Abschwächungen und Modalverben fehlen ("häufig", "etwa", "muss" → "sollte") | höchstens 1 |
| Verneinungen fehlen ("sind keine Gegensätze") | keine |
| Verneinungen erfunden | keine |
| Aussagen des Originals fehlen ganz | keine |
| neu behauptete Zusammenhänge ("obwohl", "sodass", "dadurch", "weil" …) | höchstens 1 |
| Sätze ohne Grundlage im Original | höchstens 1 |
| Teilsätze ohne Grundlage ("…, und es gibt keine Belege dafür") | höchstens 1 |
| Wiederholungen (ganzer Satz oder doppelte Satzhälfte) | keine |
| direkte Zitate oder Quellenangaben verändert | keine |
| Überschriften verändert | keine |
| Verzeichnisse, Deckblatt und Platzhalter verändert | keine |
| verschachtelte Quellenklammern "(vgl. (vgl. …))" | keine |
| Autorenpaar "A und B" getrennt | keine |
| Zuschreibungen fehlen ("Nach Koch …" wird zur eigenen Behauptung) | keine |
| Konjunktiv der indirekten Rede verloren ("biete" → "bietet") | höchstens 1 |
| Füllsätze und Satzmuster-Echos ("Sicherheit ist entscheidend.") | höchstens 1 |
| Satzfragmente (akademisch) | keine |
| Floskeln, KI-Überleitungen, Kommasätze | höchstens 2, wie bei echten Menschentexten |
| Streuung der Satzlängen | ab 0,45 |
| fast wörtlich übernommene Sätze | höchstens 20 % |
| Länge im Vergleich zum Original | 70 bis 120 % |

Die Prüfungen auf Füllsätze, Echos, Kommasätze und doppelte Satzhälften sind an rund 5.500 echten Menschentexten aus `beispieltexte/` geeicht: Dort schlagen sie in höchstens 1 bis 2 % der Texte an.

**Letzte Messung (Version 2.0, Dezember 2026, noch mit ganzen Absätzen statt Satz für Satz): Rust-App 2 von 21, Python-Referenz 3 von 21.** `gemma3:12b` (Q4_K_M, llama.cpp ohne Grafikkarte, temperature 1.0 wie bei Ollama), sieben Texte, je drei Läufe, beide Fassungen unter denselben Bedingungen auf GitHub Actions ([`testreihe.yml`](../.github/workflows/testreihe.yml), Ergebnis im Branch `testreihe-ergebnis`). Das Ziel von 8 von 10 ist klar verfehlt. Das liegt am 12B-Modell, nicht an der App.

| Text | Rust | Python |
|---|---|---|
| Nachhaltigkeit | 0 von 3 | 0 von 3 |
| Technikgeschichte | 0 von 3 | 0 von 3 |
| Sponsoring | 1 von 3 | 2 von 3 |
| Zeitplanung | 0 von 3 | 1 von 3 |
| Kaffeekultur | 0 von 3 | 0 von 3 |
| Bühnenversenkung | 1 von 3 | 0 von 3 |
| Projektarbeit mit Verzeichnissen | 0 von 3 | 0 von 3 |

Häufigste Gründe, in beiden Fassungen gleich verteilt: Sätze kaum verändert (je 9 Läufe), Wiederholungen, fehlende Aussagen, hinzugedichtete Teilsätze, Floskeln.

Warum Rust und Python nicht wortgleich abschneiden, obwohl die Rust-App nachweislich dieselben Anfragen stellt (über alle sieben Texte 362 von 362 Anfragen identisch): Die Jobs laufen auf verschiedenen GitHub-Rechnern. Auf einer anderen CPU rundet llama.cpp anders, und bei temperature 1.0 zieht das Modell dann andere Wörter. Beim Kaffeetext bekommen beide Fassungen schon in Anfrage 1 denselben Prompt (1408 Tokens) und erhalten verschieden lange Antworten. Wo beide Jobs auf gleich schnellen Rechnern liefen (Technikgeschichte), sind alle 126 Anfragen und Antworten identisch. Der Unterschied von einem Lauf ist also Zufall, kein Fehler im Port.

Was in allen 42 Läufen hält: Deckblatt, Verzeichnisse und Platzhalter bleiben wortgleich. Es gibt keine verschachtelte Quellenklammer und kein getrenntes Autorenpaar. Kein direktes Zitat und keine Quellenangabe wird verändert oder erfunden, keine Überschrift verändert.

Frühere Messung (ältere Python-Version vom 20.11.2026, je zwei Läufe): 5 von 14. Sie lief in einer anderen Umgebung mit anderer llama.cpp-Version und ist deshalb nur grob vergleichbar. Bei wenigen Läufen pro Text schwankt die Quote stark.

Der Hebel für bessere Zahlen ist das eigene Stilmodell (siehe "Eigenes Stilmodell trainieren"), nicht weitere Regeln.

Ein echter Lauf eines Nutzers liegt als fester Prüffall in `werkzeuge/pruefaelle/`.

Selbst laufen lassen, zum Beispiel mit dem 24b-Modell (dauert je nach Rechner eine bis mehrere Stunden):

```
cargo run --release -p humanizer-werkzeuge -- testreihe --exe target/release/Humanizer --model mistral-small3.2:24b
```

Ohne `--exe` läuft das frühere Umschreiben ganzer Absätze. Auf GitHub startet der Workflow **Testreihe** dieselbe Prüfung mit gemma3:12b auf GitHubs Rechnern, alle sieben Texte parallel.

Was die Testreihe nicht sieht: inhaltlich verdrehte Aussagen ohne Signalwort (aus "1888 folgte das Burgtheater" wird "1888 entstand das Burgtheater", aus "die meisten Opernhäuser hatten mindestens zwei Versenkungen" wird "mindestens zwei Opernhäuser hatten Versenkungen") und Umschreibungen, die mit anderen Wörtern etwas dazudichten. Je dichter ein Absatz mit Quellen und Jahreszahlen ist, etwa in einer Quellenkritik, desto häufiger passiert das. Bei Uni-Texten die Ausgabe immer gegen das Original lesen.

## Tests

```
cargo test --release
```

Die Tests brauchen kein installiertes Modell: Unit-Tests, Orakel (22.815 Vergleiche mit der letzten Python-Version), Wiedergabe (48 komplette Läufe gegen aufgezeichnete Modellantworten) und die Tests der Python-Version, übertragen nach Rust (`core/tests/referenztests.rs`).

Bei jedem Pull Request und jedem Stand auf `main` prüft GitHub:
- Formatierung, Clippy, alle Tests,
- `cargo-deny`,
- den Netzwerk-Nachweis,
- unter Windows den Build mit Selbsttest der exe (Version, PDF- und Word-Leser, eingebettete Beispieltexte, Größe).

Auf `main` wird daraus die `Humanizer.exe` samt `Humanizer.exe.sha256` zum Download und die Webseite aus `site/`.
