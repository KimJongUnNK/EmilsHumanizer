# Änderungen

## 2.3.5

**Geändert**
- In Arbeiten mit Quellen lässt die App deinen Satz jetzt auch in diesen Fällen stehen:
  - Aus einem Namen wird "er" oder "sie".
  - Die Forschungsfrage wird umformuliert.
  - Der Name steht doppelt da ("so Berger (vgl. Berger, 2010)").
  - Aus "Feste" wird "ein Fest".
  - Der Satz beginnt mit einer Ziffer. Jahreszahlen sind in Ordnung.
  - Ein Verb passt nicht, zum Beispiel "untermauert" bei Begriffen oder "schwanken" bei einzelnen Werten.
  - Ein neues Komma trennt Wörter, die zusammengehören, oder es kommen Gedankenstriche dazu.

## 2.3.4

**Geändert**
- Die App erkennt weitere Fehler nach dem Umschreiben und lässt dann deinen Satz stehen: wenn aus "ein wenig" ein "wenig" wird, wenn zu "fand" das "statt" fehlt, wenn ein Wort wie "von" verloren geht, wenn das Verb nach "dass" falsch steht oder wenn das neue Verb nicht zur Vorsilbe passt ("bewertet … aus").
- In Arbeiten mit Quellen achtet sie zusätzlich darauf, dass eine Aussage eine Aussage bleibt.
- Gegenlesen musst du trotzdem. Alle Fehler findet die App nicht.

## 2.3.3

**Geändert**
- Das Umschreiben geht auf Grafikkarten mit 8 GB deutlich schneller. Die App lud das Modell bei längeren Anfragen unnötig neu, oft mehrmals pro Absatz. Ein Absatz mit 69 Wörtern brauchte im Test 63 statt 90 Sekunden.
- An der Prüfung deiner Sätze hat sich nichts geändert.

## 2.3.2

**Geändert**
- Die App erkennt mehr Sätze, die nach dem Umschreiben etwas anderes sagen: wenn aus "1850" ein "seit 1850" wird, aus "mehr als 500" nur noch "500", oder wenn "nur" plötzlich vor einem anderen Wort steht. Solche Sätze lehnt sie ab.
- In Arbeiten mit Quellen lehnt sie einige gute Umbauten nicht mehr ab, zum Beispiel "verursachte großen Lärm" statt "war mit großem Lärm verbunden".
- Im Zweifel bleibt weiterhin dein Satz stehen. Gegenlesen musst du trotzdem.

## 2.3.1

**Geändert**
- Die App prüft jeden neuen Satz strenger. Neue Anführungszeichen, eine andere Zeitform, verschwundene kleine Wörter wie "noch" oder "nur", ungenau gemachte Zahlen und angehängte Satzfetzen lehnt sie ab. Im Zweifel bleibt dein Satz stehen.
- In Arbeiten mit Quellen oder wörtlichen Zitaten ist sie noch vorsichtiger. Dort bleiben mehr Sätze unverändert. Gegenlesen musst du trotzdem.

## 2.3.0

**Neu**
- Die App baut Sätze jetzt um, statt nur Wörter zu tauschen: Sie fängt mit einem anderen Satzteil an, macht aus "die Einbindung der Nachbarn" ein "wenn die Nachbarn eingebunden werden", teilt lange Sätze und sagt "stellt einen wesentlichen Aspekt dar" schlicht. Ein Satz mit Quelle bleibt genau ein Satz, damit die Quelle weiter dasselbe belegt.
- Für umgebaute Sätze gelten strengere Regeln: Jedes Wort mit Inhalt muss noch da sein, und "bereits", "insbesondere", "kann" und "oder" müssen bei ihrer Aussage bleiben. Klappt das nicht, schreibt die App den Satz um wie bisher.

**Geändert**
- Die Statuszeile zeigt, welcher von drei Schritten gerade läuft.

## 2.2.3

**Geändert**
- Offene Programme bremsen weniger: Manche halten Grafikspeicher fest, ohne ihn zu brauchen. Die App ließ deshalb den Prozessor mitrechnen, obwohl Windows den Platz von selbst freigemacht hätte. Jetzt nutzt sie die Karte ganz, solange dort kein anderes Programm arbeitet oder aufnimmt.
- Merkt das schreibende Modell, dass die Karte zu voll ist, weiß es das prüfende sofort und probiert es nicht noch einmal.

## 2.2.2

**Behoben**
- Auf kleineren Bildschirmen ragte das Fenster beim Start unten hinaus, und der Knopf **Umschreiben** war nicht zu sehen. Es passt sich jetzt an den Bildschirm an.

## 2.2.1

**Neu**
- Schnelle Fassung für Grafikkarten mit 8 GB: gemma3:12b passt dort nicht ganz hinein, deshalb rechnete der Prozessor mit und bremste alles. Die Einrichtung speichert das Modell jetzt einmalig etwas gröber ab, sodass es ganz auf die Karte passt. Die App nimmt diese Fassung von selbst. Das Original bleibt erhalten, heruntergeladen wird nichts. Für schon installierte und eigene Modelle: `Humanizer einrichten --modell <Name>`. Braucht nebenbei ein anderes Programm die Grafikkarte, etwa eine Bildschirmaufnahme, merkt die App das nach wenigen Sekunden und lässt den Prozessor mithelfen.

**Geändert**
- Umschreiben braucht weniger Anfragen: Hat das Modell eine eigenständige Fassung gefunden, hört die App auf, nach weiteren zu fragen. Das Prüfmodell bricht seine vier Fassungen ab, sobald eine passt, und liest seine eigenen Sätze nicht noch einmal Korrektur. Die Vergleiche mit dem alten Satz und die Noten bleiben dieselben.

**Behoben**
- Aus "eine einfache technische Lösung" wurde "Die Lösung ist technisch, einfach". Ein Komma, das den Sinn verschiebt, nimmt die App jetzt weg.
- Die App nimmt ein "sehr" wieder heraus, wenn es im Original nur "einfach" heißt.

## 2.2.0

**Neu**
- Einrichtung beim ersten Start: Ein Klick auf **Einrichten** installiert Ollama, falls es fehlt, und lädt das Modell, das zu Grafikkarte und RAM passt. Abgerissene Downloads gehen an derselben Stelle weiter. Auch ohne Oberfläche: `Humanizer einrichten`.
- Es ist immer nur ein Fenster offen: Ein zweiter Start holt das laufende nach vorne.
- Nach dem ersten Start fragt Windows nicht mehr bei jedem Öffnen nach: Die App entfernt dann die Internet-Markierung von ihrer eigenen Datei.

**Geändert**
- Umschreiben Satz für Satz: Die App vergleicht jeden neuen Satz mit dem alten. Fehlt etwas oder kam etwas dazu, versucht sie es neu, und im Zweifel bleibt der alte Satz. Auch umgedrehter Sinn ("steigt" → "sinkt"), vertauschte Zahlen, Einheiten und Quellen fallen auf. Vorher konnten beim Umschreiben ganzer Absätze Aussagen verschwinden.
- Ein Prüfmodell (gemma3:12b, falls installiert) korrigiert die Grammatik und benotet jeden neuen Satz. Schlechte Noten fallen durch.
- Fällt dem gewählten Modell zu einem Satz nichts Brauchbares ein, schlägt das Prüfmodell vier Fassungen vor. Dadurch bleiben weniger Sätze stehen.
- Die Sätze unterscheiden sich stärker vom Entwurf: Die Regeln lassen mehr Fassungen zu, die dasselbe mit anderen Worten sagen ("geht der Frage nach, wie" → "untersucht", "abhängig von" → "je nach", "zum Antrieb der Mühle" → "um die Mühle anzutreiben"). Unter gleich guten Fassungen gewinnt die eigenständigere, und ist ein Satz dem alten noch zu ähnlich, sucht das Prüfmodell eine bessere.
- Typische KI-Sätze bleiben seltener stehen: Aus "Die Wartung der Maschinen erfolgt" darf "Die Maschinen werden gewartet" werden, aus "erfordert" ein "müssen". Bei solchen Sätzen fragt die App auch öfter nach.
- Vertauschte Rollen fallen auf: "Der Erfolg hängt vom Wetter ab" darf nicht "Das Wetter hängt vom Erfolg ab" werden, und "Die Wartung der Maschinen erfolgt jährlich" nicht "Die Maschinen warten jährlich".
- Verschobener Sinn fällt öfter auf: Aus "wird auch als Kammrad bezeichnet" wird nicht mehr "dient als Kammrad", aus "die Möglichkeit, Räder einzubauen" nicht "der Einbau der Räder". Stehen in einem Satz zwei Aussagen ("wird über ein Rad bewegt, das neben der Tür angebracht ist"), müssen beide erhalten bleiben.
- Steife Fassungen wie "Während des Drehens des Rads" zählen nicht mehr als fertig. Ein überflüssiges Komma ("eine starre, mechanische Verbindung") nimmt die App selbst weg.
- Kleine Wörter gehen nicht mehr verloren: "zunächst", "Auch" am Satzanfang und "weit verbreitet" müssen erhalten bleiben. Nach mehreren Dingen steht "können" statt "kann". "Seine" am Satzanfang wird nicht mehr zu "Ihre". Aus "1850 wurden 48 Mühlen betrieben" wird nicht mehr "1850 betrieben 48 Mühlen". "Es wird untersucht, wie …" bleibt eine Frage und wird nicht zur Tatsache.
- Mehr Fehler fallen auf: falscher Artikel, falscher Fall nach einem Doppelpunkt, Einzahl statt Mehrzahl, abgebrochene Sätze, verlorenes "außerdem", erfundenes "dort", "zu … gehören" ohne Einschränkung.
- Zahlen werden einzeln verglichen, auch "230V", "-20 °C", "fünf" und Quellen wie "[3]". Bisher fielen manche davon durchs Raster.
- Die neuen Sätze klingen lebendiger: weniger Passiv, keine typischen KI-Wendungen, und bloß umgestellte Sätze versucht die App noch einmal mit anderen Wörtern.
- Absätze aus nur einem Satz werden jetzt auch umgeschrieben. Bildunterschriften, Literaturangaben, Fragen und die eidesstattliche Erklärung bleiben.
- Die Hilfswerkzeuge (Testreihe, Netzwerk-Nachweis, Trainingspaare, Beispieltexte) sind jetzt auch in Rust. Die alte Python-Version ist aus dem Projekt entfernt, ihre Tests laufen in Rust weiter.
- Webseite: neue Anleitung für ein eigenes Modell, mit fertigem Prompt für Claude.

**Behoben**
- Sagte das Prüfmodell nur "Dieser Satz ist richtig", ging die gute Fassung verloren.
- Nach dem Zuklappen des Laptops blieb das Fenster manchmal schwarz oder weiß. Es zeichnet sich jetzt von selbst neu. Beim Umschreiben und Laden hält die App den Rechner außerdem wach.
- Stand ein Zitat im Entwurf doppelt, blieb manchmal eine Lücke ("in dieumbenannt wurde").
- Nach "J." oder "Mehmed II." mitten im Satz sah die App ein Satzende und warf den Satzanfang weg.
- Stand ein Zitat in einer Quellenklammer ("(Koch, "Titel", 1993)"), blieb davon nur ein Platzhalter übrig.
- "19. Jh.", "max. 500 kg" oder "2. Weltkrieg" zerteilen keinen Satz mehr.
- Zitate in anderen Anführungszeichen («…», “…”) oder über mehrere Sätze bleiben jetzt unangetastet.
- Eine einzelne Zeitüberschreitung des Modells verwirft nicht mehr den ganzen Text.
- Stürzt eine Aufgabe im Hintergrund ab, meldet die App das, statt ewig zu warten.
- `trainingspaare --ziel datei.jsonl` schreibt die Datei selbst. In PowerShell blieb sie mit `>` leer.

**Sicherheit**
- Der Ollama-Installer kommt nur aus dem offiziellen GitHub-Release und startet nur mit passender SHA-256 und gültiger Signatur von Ollama Inc.
- Eine fremde `ollama.exe` im Download-Ordner wird nie gestartet.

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

**Gleich geblieben, nachgewiesen:** 22.899 Funktionsaufrufe und 48 komplette Läufe liefern Byte für Byte dasselbe wie die letzte Python-Version (eingefroren im Branch `python-final`). Testreihe mit gemma3:12b unter gleichen Bedingungen: Rust 2 von 21, Python 3 von 21; beide stellen dieselben Anfragen, der Unterschied ist Sampling auf verschiedenen CPUs.

## 1.x

Python-Version mit Tkinter. Stand eingefroren im Branch `python-final` und in der Versionsgeschichte unter `referenz/`.
