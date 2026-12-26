<p align="center"><a href="https://kimjongunnk.github.io/EmilsHumanizer/"><img src="assets/logo-zeile.png" alt="Humanizer" width="400"></a></p>

<h3 align="center">Schreibt deutsche KI-Texte um. Kostenlos und auf deinem eigenen PC.</h3>

<p align="center">
  <a href="https://github.com/KimJongUnNK/EmilsHumanizer/releases/latest/download/Humanizer.exe"><img src="assets/knopf-download.svg" alt="Für Windows herunterladen" width="330"></a>
</p>

<p align="center">Windows 10 und 11 · 13 MB · kein Konto · <a href="https://kimjongunnk.github.io/EmilsHumanizer/">zur Webseite</a></p>

![Das Fenster der App: Links den Text einfügen, unten auf Umschreiben klicken, rechts steht der neue Text.](site/bilder/app.png)

## Was macht die App?

Du fügst einen Text ein, den eine KI wie ChatGPT geschrieben hat. Die App schreibt ihn Satz für Satz um und nimmt typische KI-Floskeln heraus.

| Vorher | Nachher |
| --- | --- |
| Darüber hinaus trägt der Ausbau von Radwegen maßgeblich zur Verbesserung der Sicherheit bei. | Außerdem verbessert der Ausbau von Radwegen die Sicherheit erheblich. |
| Im Jahr 2020 wurden in der Region 48 Kilometer neue Radwege errichtet (vgl. Huber, 2022, S. 12). | In der Region schuf man im Jahr 2020 48 Kilometer neue Radwege (vgl. Huber, 2022, S. 12). |
| Zusammenfassend lässt sich sagen, dass die Förderung des Radverkehrs eine nachhaltige Investition in die Lebensqualität darstellt. | Die Förderung des Radverkehrs verbessert die Lebensqualität und ist eine nachhaltige Investition. |

*Drei Sätze aus einem echten Durchlauf, nichts nachgebessert. Der Text hatte fünf Sätze. Einen hat die App nur gekürzt, einen ließ sie stehen, weil keine neue Fassung gut genug war.*

- **Quellen und Zahlen bleiben gleich.** Fehlt eine, nimmt die App den neuen Satz nicht.
- **Dein Text bleibt auf deinem PC.** Er wird nirgendwo hochgeladen.
- **Word geht auch.** Word-Datei laden, umschreiben, als Word-Datei speichern.

## So fängst du an

**1. Herunterladen**<br>
Klick oben auf den roten Knopf. Du bekommst eine einzige Datei: `Humanizer.exe`.

**2. Doppelklick auf die Datei**<br>
Beim ersten Mal warnt Windows, weil es die App nicht kennt. Klick auf **Weitere Informationen** und dann auf **Trotzdem ausführen**.

<img src="site/bilder/windows-warnung.png" alt="Nachgezeichnete Windows-Warnung: zuerst auf Weitere Informationen klicken, dann auf Trotzdem ausführen." width="640">

**3. Auf „Einrichten“ klicken**<br>
Die App lädt die KI herunter, die zu deinem PC passt. Das sind 1 bis 10 GB und passiert nur einmal.

**4. Text einfügen und auf „Umschreiben“ klicken**<br>
Lies den neuen Text danach durch, bevor du ihn benutzt.

## Schafft das mein PC?

Du musst nichts nachschauen. Die App prüft deinen PC selbst und nimmt die passende KI.

| Dein PC | So läuft es |
| --- | --- |
| NVIDIA-Grafikkarte mit 8 GB und 16 GB Arbeitsspeicher, oder besser | Gut. Fünf Sätze dauern ein bis zwei Minuten. |
| Kleinere NVIDIA-Grafikkarte, oder keine und mindestens 8 GB Arbeitsspeicher | Geht. Das Deutsch ist schwächer, und ohne Grafikkarte brauchst du Geduld. |
| Weniger | Nur zum Ausprobieren. |

Halte 10 bis 16 GB Speicherplatz frei.

## Was die App nicht kann

- **Sie schützt dich nicht sicher vor KI-Detektoren.** Das kann kein Programm versprechen, und getestet ist es nicht.
- **Sie baut nicht jeden Satz um.** Einfache Sätze fängt sie oft anders an, teilt sie oder sagt sie schlichter. Lange, verschachtelte Sätze bleiben fast gleich, und der Text kann weiter nach KI klingen. Die Reihenfolge deiner Aussagen bleibt immer.
- **Sie macht Fehler.** Manchmal verschiebt sich der Sinn eines Satzes. Vergleich den neuen Text mit dem alten.
- **Sie kann nur Deutsch.**

## Fragen

<details>
<summary><b>Warum warnt Windows? Ist die Datei gefährlich?</b></summary>
<br>

Windows warnt bei Programmen, für die niemand ein teures Zertifikat gekauft hat. GitHub baut die Datei automatisch aus dem Code, der hier offen liegt. Wer nachprüfen will, ob die Datei echt ist, findet die [Anleitung bei den technischen Infos](docs/TECHNIK.md#download-windows).
</details>

<details>
<summary><b>Kostet das etwas?</b></summary>
<br>

Nein. Es gibt kein Abo, kein Konto und keine Werbung.
</details>

<details>
<summary><b>Brauche ich Internet?</b></summary>
<br>

Nur zum Herunterladen und Einrichten. Danach läuft alles ohne.
</details>

<details>
<summary><b>Kann die App meinen eigenen Stil nachmachen?</b></summary>
<br>

Ein Stück weit. Leg unter **Meine Texte …** ein paar Texte ab, die du selbst geschrieben hast. Die App nimmt sie als Vorbild. Sie bleiben auf deinem PC.
</details>

<details>
<summary><b>Gibt es die App für Mac oder Handy?</b></summary>
<br>

Zum Herunterladen gibt es sie nur für Windows. Für Mac und Linux kannst du sie [selbst bauen](docs/TECHNIK.md#selbst-bauen-windows-macos-linux). Fürs Handy gibt es keine.
</details>

<details>
<summary><b>Wie werde ich die App wieder los?</b></summary>
<br>

Lösch `Humanizer.exe`. Die KI nimmt am meisten Platz weg: Lösch sie vorher in der App unter **Modelle …** und deinstallier danach **Ollama** in den Windows-Einstellungen unter Apps.
</details>

---

**Für Technik-Leute:** [Wie es funktioniert, Datenschutz im Detail, Messwerte, selbst bauen](docs/TECHNIK.md) · [Eigenes Modell trainieren](https://kimjongunnk.github.io/EmilsHumanizer/training.html) · [Änderungen](CHANGELOG.md) · [Sicherheit](SECURITY.md) · [MIT-Lizenz](LICENSE)
