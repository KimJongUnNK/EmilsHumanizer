"""Schritt 5: Bringt das eigene Modell etwas? Vergleich mit dem Basismodell auf ungesehenen Absätzen.

Aufruf (Ollama läuft, beide Modelle sind installiert):
    python training/abnahme.py --neu emils-stil --basis gemma3:12b [--anzahl 40]

Nimmt KI-Fassungen aus paare_pruef.jsonl (Dokumente, die nie im Training waren), lässt beide Modelle sie mit dem
echten Humanizer umschreiben (Befehl `umschreiben`, Stilvorlage Aus, Stil Akademisch) und misst:

- Nähe zum menschlichen Original (Wortfolgen-Ähnlichkeit, höher = besser): Trifft das Modell, wie ein Mensch
  diesen Inhalt geschrieben hat?
- KI-Floskeln im Ergebnis (weniger = besser) und Satzlängen-Streuung (Menschen ≈ 0,5 und mehr).
- Warnungen der App (weniger = besser): veränderte Zahlen, fehlende Quellen, kaum veränderte Sätze.

Das Ergebnis steht in bericht_abnahme.json. Empfehlung: emils-stil nur nehmen, wenn es bei Nähe und Warnungen
nicht schlechter ist als die Basis.
"""
import argparse
import difflib
import json
import os
import re
import statistics
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from korpus_bauen import WURZEL, humanizer  # noqa: E402

HIER = os.path.dirname(os.path.abspath(__file__))
FLOSKELN = ["darüber hinaus", "zudem", "des weiteren", "insgesamt", "zentrale rolle", "von großer bedeutung",
            "ferner", "somit", "maßgeblich", "zusammenfassend", "nicht zuletzt", "letztendlich"]


def streuung(text: str) -> float:
    laengen = [len(s.split()) for s in re.split(r"(?<=[.!?])\s+", text.strip()) if s]
    if len(laengen) < 2:
        return 0.0
    return statistics.pstdev(laengen) / statistics.mean(laengen)


def umschreiben(modell: str, text: str) -> tuple[str, int]:
    with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False, encoding="utf-8") as f:
        f.write(text)
    try:
        lauf = subprocess.run(humanizer() + ["umschreiben", f.name, "--modell", modell, "--stil", "Akademisch",
                                             "--vorlage", "Aus"], capture_output=True, text=True, encoding="utf-8",
                              cwd=WURZEL, timeout=1800)
    finally:
        os.unlink(f.name)
    if lauf.returncode != 0:
        raise SystemExit(lauf.stderr)
    warnungen = sum(z.startswith("Achtung") for z in lauf.stderr.splitlines())
    return lauf.stdout.strip(), warnungen


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--neu", default="emils-stil")
    ap.add_argument("--basis", default="gemma3:12b")
    ap.add_argument("--anzahl", type=int, default=40)
    ap.add_argument("--ziel", default=os.path.join(HIER, "privat"))
    args = ap.parse_args()

    paare = [json.loads(z) for z in open(os.path.join(args.ziel, "paare_pruef.jsonl"), encoding="utf-8")]
    paare = paare[: args.anzahl]
    werte = {args.basis: [], args.neu: []}
    for i, p in enumerate(paare, 1):
        for modell in werte:
            text, warnungen = umschreiben(modell, p["ki"])
            werte[modell].append({
                "naehe": difflib.SequenceMatcher(None, text.split(), p["original"].split(), autojunk=False).ratio(),
                "floskeln": sum(text.lower().count(f) for f in FLOSKELN),
                "streuung": streuung(text),
                "warnungen": warnungen,
            })
        print(f"{i}/{len(paare)}")

    bericht = {}
    for modell, liste in werte.items():
        bericht[modell] = {k: round(statistics.mean(w[k] for w in liste), 3) for k in liste[0]}
    b, n = bericht[args.basis], bericht[args.neu]
    besser = n["naehe"] >= b["naehe"] and n["warnungen"] <= b["warnungen"]
    bericht["empfehlung"] = args.neu if besser else args.basis
    with open(os.path.join(args.ziel, "bericht_abnahme.json"), "w", encoding="utf-8") as f:
        json.dump(bericht, f, indent=2, ensure_ascii=False)
    print(json.dumps(bericht, indent=2, ensure_ascii=False))
    print(f"\nEmpfehlung: {bericht['empfehlung']}")


if __name__ == "__main__":
    main()
