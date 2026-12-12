"""Schritt 2: Zu jedem echten Absatz eine absichtlich KI-typische Fassung erzeugen, mit dem lokalen Ollama.

Aufruf:
    python training/paare_bauen.py [--modell gemma3:4b] [--anzahl 3000] [--ziel training/privat]

Liest korpus_train.jsonl und korpus_pruef.jsonl aus --ziel und schreibt paare_train.jsonl und paare_pruef.jsonl:
je Zeile {"ki": KI-Fassung, "original": echter Absatz, "stil": "Akademisch", "beispiel": anderer Absatz oder fehlt}.

Das Training lernt daraus die Rückrichtung: KI-Fassung rein, menschlicher Absatz raus. Genau das soll der
Humanizer können. Quellenangaben, Zitate, Zahlen und Namen müssen in der KI-Fassung exakt erhalten bleiben, sonst
wird das Paar später verworfen (die App prüft das beim Umwandeln in Trainingsbeispiele).

Der Lauf ist fortsetzbar: Bereits erzeugte Paare werden übersprungen. Abbrechen mit Strg+C ist jederzeit möglich.
Tempo mit gemma3:4b auf einer Mittelklasse-Grafikkarte: grob 2–4 Sekunden pro Absatz, 3000 Absätze also 2–3 Stunden.
Die Anfragen gehen nur an Ollama auf diesem Rechner (127.0.0.1).
"""
import argparse
import difflib
import hashlib
import json
import os
import random
import urllib.request

HIER = os.path.dirname(os.path.abspath(__file__))
OLLAMA = os.environ.get("OLLAMA_URL", "http://127.0.0.1:11434").rstrip("/")

AUFTRAG = (
    "Formuliere den folgenden Absatz so um, wie ihn ein typischer KI-Assistent schreiben würde: glatte, ähnlich "
    "lange Sätze, Überleitungen wie \"Darüber hinaus\", \"Zudem\", \"Des Weiteren\", \"Insgesamt\", Wendungen wie "
    "\"spielt eine zentrale Rolle\", \"ist von großer Bedeutung\", \"stellt einen wesentlichen Aspekt dar\". "
    "Inhalt, Zahlen, Namen, Fachbegriffe, Quellenangaben in Klammern und wörtliche Zitate in Anführungszeichen "
    "bleiben exakt gleich. Gib nur den umformulierten Absatz aus, ohne Einleitung.\n\nAbsatz:\n"
)
FLOSKELN = ["darüber hinaus", "zudem", "des weiteren", "insgesamt", "zentrale rolle", "von großer bedeutung",
            "wesentlich", "ferner", "somit", "maßgeblich", "entscheidend", "zusammenfassend"]


def nur_lokal(url: str) -> None:
    host = urllib.request.urlparse(url).hostname or ""
    if host not in ("127.0.0.1", "localhost", "::1"):
        raise SystemExit(f"OLLAMA_URL zeigt auf {host}. Die Paare werden nur mit einem Ollama auf diesem Rechner gebaut.")


def chat(modell: str, text: str) -> str:
    daten = json.dumps({"model": modell, "stream": False, "options": {"temperature": 0.7, "num_ctx": 4096},
                        "messages": [{"role": "user", "content": AUFTRAG + text}]}).encode()
    anfrage = urllib.request.Request(OLLAMA + "/api/chat", data=daten, headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(anfrage, timeout=600) as antwort:
        return json.loads(antwort.read())["message"]["content"].strip()


def brauchbar(ki: str, original: str) -> bool:
    """Deutlich umformuliert, aber nicht neu erfunden, und wirklich KI-typischer als das Original."""
    if not ki or "\n\n" in ki.strip():
        return False
    nah = difflib.SequenceMatcher(None, ki.split(), original.split(), autojunk=False).ratio()
    floskeln = sum(ki.lower().count(f) for f in FLOSKELN) - sum(original.lower().count(f) for f in FLOSKELN)
    laenge = len(ki.split()) / max(1, len(original.split()))
    return 0.25 <= nah <= 0.92 and floskeln >= 1 and 0.7 <= laenge <= 1.5


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--modell", default="gemma3:4b")
    ap.add_argument("--anzahl", type=int, default=3000, help="höchstens so viele Trainingspaare")
    ap.add_argument("--pruefanzahl", type=int, default=150, help="höchstens so viele Prüfpaare")
    ap.add_argument("--ziel", default=os.path.join(HIER, "privat"))
    ap.add_argument("--seed", type=int, default=11)
    args = ap.parse_args()
    nur_lokal(OLLAMA)

    for teil, anzahl in (("pruef", args.pruefanzahl), ("train", args.anzahl)):
        quelle = os.path.join(args.ziel, f"korpus_{teil}.jsonl")
        ziel = os.path.join(args.ziel, f"paare_{teil}.jsonl")
        absaetze = [json.loads(z) for z in open(quelle, encoding="utf-8")]
        rng = random.Random(args.seed)
        rng.shuffle(absaetze)
        nach_datei: dict[str, list[str]] = {}
        for a in absaetze:
            nach_datei.setdefault(a["datei"], []).append(a["absatz"])
        fertig = set()
        if os.path.exists(ziel):
            for z in open(ziel, encoding="utf-8"):
                fertig.add(hashlib.sha1(json.loads(z)["original"].encode()).hexdigest())
        n, verworfen = len(fertig), 0
        with open(ziel, "a", encoding="utf-8") as aus:
            for a in absaetze:
                if n >= anzahl:
                    break
                schluessel = hashlib.sha1(a["absatz"].encode()).hexdigest()
                if schluessel in fertig:
                    continue
                try:
                    ki = chat(args.modell, a["absatz"])
                except OSError as e:
                    raise SystemExit(f"Ollama antwortet nicht ({e}). Läuft Ollama, und ist {args.modell} geladen?")
                if not brauchbar(ki, a["absatz"]):
                    verworfen += 1
                    continue
                zeile = {"ki": ki, "original": a["absatz"], "stil": "Akademisch", "datei": a["datei"]}
                # Wie in der App: meist ein Vorbild-Absatz im Systemtext, manchmal keiner.
                andere = [x for x in nach_datei[a["datei"]] if x != a["absatz"]]
                if andere and rng.random() < 0.7:
                    zeile["beispiel"] = rng.choice(andere)
                aus.write(json.dumps(zeile, ensure_ascii=False) + "\n")
                aus.flush()
                n += 1
                if n % 25 == 0:
                    print(f"{teil}: {n}/{anzahl} Paare, {verworfen} verworfen")
        print(f"{teil}: fertig, {n} Paare in {ziel} ({verworfen} verworfen)")


if __name__ == "__main__":
    main()
