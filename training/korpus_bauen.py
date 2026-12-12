"""Schritt 1: Aus PDFs, Word-Dateien und Texten einen bereinigten Absatz-Korpus bauen.

Aufruf:
    python training/korpus_bauen.py QUELLE [QUELLE ...] [--ziel training/privat] [--pruefteil 0.08] [--roh]

QUELLE sind Dateien oder Ordner (.pdf, .docx, .txt). Die Bereinigung macht die App selbst (Befehl `korpus`, derselbe
Code wie bei "Meine Texte"): Kopf- und Fußzeilen, Seitenzahlen, Silbentrennung, Fußnoten, Verzeichnisse,
Abbildungen, Literaturverzeichnis und Interview-Abschriften fallen weg, nur deutsche Fließtext-Absätze bleiben.
Mit --roh gelten .txt-Dateien als rohe PDF-Auszüge (Seiten durch Seitenvorschub getrennt) und werden ebenfalls
bereinigt.

Ergebnis in --ziel:
    korpus_train.jsonl   Absätze zum Lernen
    korpus_pruef.jsonl   zurückgehaltene Absätze ganzer Dokumente (nie im Training, nur zum Prüfen)

Der Prüfteil wird nach Dokumenten getrennt, nicht nach Absätzen: Sonst sähe das Modell beim Prüfen Absätze aus
Arbeiten, die es beim Lernen schon kannte, und die Prüfung wäre geschönt.
"""
import argparse
import hashlib
import json
import os
import random
import re
import shutil
import subprocess
import sys

HIER = os.path.dirname(os.path.abspath(__file__))
WURZEL = os.path.dirname(HIER)


def humanizer() -> list[str]:
    """Die Humanizer-exe (neben dem Repo gebaut) oder `cargo run`."""
    for kandidat in ("target/release/Humanizer.exe", "target/release/Humanizer"):
        pfad = os.path.join(WURZEL, kandidat)
        if os.path.exists(pfad):
            return [pfad]
    if shutil.which("Humanizer"):
        return ["Humanizer"]
    return ["cargo", "run", "--release", "-q", "-p", "humanizer-app", "--"]


def schluessel(absatz: str) -> str:
    """Für den Dublettenfilter: nur Buchstaben, klein."""
    return hashlib.sha1(re.sub(r"[^a-zäöüß]", "", absatz.lower()).encode()).hexdigest()


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("quellen", nargs="+")
    ap.add_argument("--ziel", default=os.path.join(HIER, "privat"))
    ap.add_argument("--pruefteil", type=float, default=0.08, help="Anteil der Dokumente, die zurückgehalten werden")
    ap.add_argument("--roh", action="store_true", help=".txt-Dateien sind rohe PDF-Auszüge")
    ap.add_argument("--seed", type=int, default=7)
    args = ap.parse_args()

    befehl = humanizer() + ["korpus"] + (["--roh"] if args.roh else []) + args.quellen
    lauf = subprocess.run(befehl, capture_output=True, text=True, encoding="utf-8", cwd=WURZEL)
    if lauf.returncode != 0:
        sys.exit(lauf.stderr)
    sys.stderr.write(lauf.stderr)

    gesehen, dokumente = set(), {}
    for zeile in lauf.stdout.splitlines():
        d = json.loads(zeile)
        k = schluessel(d["absatz"])
        if k in gesehen:
            continue
        gesehen.add(k)
        dokumente.setdefault(d["datei"], []).append(d["absatz"])

    namen = sorted(dokumente)
    random.Random(args.seed).shuffle(namen)
    gesamt = sum(len(v) for v in dokumente.values())
    pruef, n = set(), 0
    for name in namen:  # ganze Dokumente, bis der Anteil erreicht ist
        if n >= gesamt * args.pruefteil:
            break
        pruef.add(name)
        n += len(dokumente[name])

    os.makedirs(args.ziel, exist_ok=True)
    zaehler = {"train": 0, "pruef": 0}
    with open(os.path.join(args.ziel, "korpus_train.jsonl"), "w", encoding="utf-8") as train, \
            open(os.path.join(args.ziel, "korpus_pruef.jsonl"), "w", encoding="utf-8") as test:
        for name in sorted(dokumente):
            teil = "pruef" if name in pruef else "train"
            ziel = test if teil == "pruef" else train
            for absatz in dokumente[name]:
                ziel.write(json.dumps({"datei": name, "absatz": absatz}, ensure_ascii=False) + "\n")
                zaehler[teil] += 1
    worte = sum(len(a.split()) for v in dokumente.values() for a in v)
    print(f"{len(dokumente)} Dokumente, {gesamt} Absätze ({worte} Wörter) nach Dublettenfilter.")
    print(f"Training: {zaehler['train']} Absätze, Prüfteil: {zaehler['pruef']} Absätze aus {len(pruef)} Dokumenten.")
    print(f"Gespeichert in {args.ziel}")


if __name__ == "__main__":
    main()
