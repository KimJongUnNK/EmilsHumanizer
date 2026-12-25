# Sicherheit

## Lücke melden

Bitte **nicht** als öffentliches Issue. Nutze auf GitHub **Security → Report a vulnerability** (privater Bericht). Beschreibe, was passiert, wie man es nachstellt und welche Version betroffen ist (steht im Selbsttest: `Humanizer.exe --selftest ergebnis.json`, Feld `build`).

Besonders interessiert:
- jede Netzwerkverbindung an ein Ziel außerhalb der Liste unten,
- Wege, ein Update ohne passende Prüfsumme einzuspielen,
- Dateien (Word, PDF, Text), die die App abstürzen lassen oder sie dazu bringen, etwas anderes zu tun als lesen.

## Was die App verspricht

- **Netz:** nur Ollama auf diesem Rechner (`127.0.0.1`, `localhost`, `::1`) sowie für das Update und die Einrichtung, nur auf Klick, `api.github.com`, `github.com`, `objects.githubusercontent.com` und `release-assets.githubusercontent.com`. Die Liste steht in `core/src/net.rs`, wird bei jeder Weiterleitung erneut geprüft und durch `netzwerk-nachweis` aus `werkzeuge/` bei jedem Build unter `strace` nachgewiesen.
- **Updates:** Die App spielt eine neue exe nur ein, wenn ihre SHA-256 zur Datei `Humanizer.exe.sha256` im selben Release passt. Beide entstehen im GitHub-Workflow `build.yml` aus dem veröffentlichten Quellcode.
- **Einrichtung:** Den Ollama-Installer lädt die App nur aus dem offiziellen Release `github.com/ollama/ollama`. Sie startet ihn nur, wenn die von GitHub genannte SHA-256 passt und die Windows-Signatur gültig ist und auf Ollama Inc. lautet.
- **Daten:** Keine Telemetrie. Einstellungen und eigene Stilvorlagen liegen nur in `%APPDATA%\EmilsHumanizer`.

## Grenzen

- Die exe ist nicht mit einem kostenpflichtigen Zertifikat signiert. Die Prüfsumme schützt ein Update vor Veränderung auf dem Transportweg, nicht vor einem übernommenen GitHub-Konto.
- Ollama ist ein eigenes Programm mit eigenem Netzverhalten (z. B. Modell-Downloads aus `registry.ollama.ai`). Die App kann nur prüfen, mit wem sie selbst spricht.
- Ein offenes `OLLAMA_HOST=0.0.0.0` macht Ollama im Netz erreichbar. Die App warnt, ändert die Einstellung aber nicht selbst.
