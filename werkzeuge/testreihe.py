"""Testreihe: schreibt feste Testtexte mit einem echten Modell um und prüft jede Ausgabe gegen feste Kriterien.

Aufruf:  python werkzeuge/testreihe.py --exe target/release/Humanizer [--url http://localhost:11434]
                                       [--model gemma3:12b] [--runs 1] [--out datei.json]
Mit --exe schreibt die Rust-App um (Befehl `umschreiben`, Zufall mit --seed des Laufs festgelegt). Ohne --exe
die eingefrorene Python-Referenz in referenz/humanizer.py. Die Prüfkriterien kommen in beiden Fällen aus der
Referenz; die Rust-App rechnet sie nachweislich gleich (core/tests/orakel.rs).
Die Quellenangaben in den Testtexten sind erfunden.
"""
import argparse
import glob
import json
import os
import random
import re
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "referenz"))
import humanizer as h  # noqa: E402


def check(source: str, out: str, style: str) -> dict:
    """Jedes Kriterium als (Messwert, bestanden)."""
    strict = style == "Akademisch"
    # Zusammengehörige Absätze; Überschriften, Einzeiler, Deckblatt, Verzeichnisse und Platzhalter bleiben außen vor.
    pairs = h.rewritten_pairs(source, out)
    src_paras = [a for a, _ in pairs]
    qualifiers = [q for p in src_paras for q in h.extract_qualifiers(p)]
    body = " ".join(b for _, b in pairs) or out  # nur der umgeschriebene Text, ohne Verzeichnisse und Überschriften
    count = max(len(h.sentences(body)), 1)
    ratio = len(out.split()) / max(len(source.split()), 1)
    values = {
        "Zahlen fehlen": (h.missing_facts(source, out), lambda v: not v),
        "Zahlen erfunden": (h.added_facts(source, out), lambda v: not v),
        "Quellen fehlen": (h.missing_citations(source, out), lambda v: not v),
        "Quellen verrutscht": ([c for c, _ in h.misplaced_citations(source, out)], lambda v: not v),
        "Einschränkungen fehlen": (h.missing_qualifiers(qualifiers, out), lambda v: len(v) <= 1),
        "neue Verknüpfungen": (sum(e for a, b in pairs for _, e, _ in h.new_connectors(a, b)), lambda v: v <= 1),
        "Sätze ohne Grundlage": ([s[:60] for a, b in pairs for s in h.unsupported_sentences(a, b)], lambda v: len(v) <= 1),
        "Fragmente": ([f for _, b in pairs for f in h.fragments(b)] if strict else [], lambda v: not v),
        "Abschwächungen fehlen": ([x for a, b in pairs for x in h.missing_hedges(h.extract_hedges(a), b)], lambda v: len(v) <= 1),
        "Verneinungen fehlen": ([x[:60] for a, b in pairs for x in h.missing_negations(a, b)], lambda v: not v),
        "Quellen erfunden": (h.invented_citations(source, out), lambda v: not v),
        "Teilsätze ohne Grundlage": ([x[:60] for a, b in pairs for x in h.unsupported_clauses(a, b)], lambda v: len(v) <= 1),
        "Verneinungen erfunden": ([x[:60] for a, b in pairs for x in h.added_negations(a, b)], lambda v: not v),
        "Wiederholungen": (h.repeated_sentences(body) + [s for _, b in pairs for s in h.raw_sentences(b) if h.doubled_clauses(s)],
                           lambda v: not v),
        "Zitate verändert": ([q for q in h.QUOTE.findall(source) if q not in out], lambda v: not v),
        "Quellenangaben verändert": ([c for c in h.CITATION.findall(source) if c not in out], lambda v: not v),
        "Zuschreibungen fehlen": ([x[:60] for a, b in pairs for x in h.missing_attributions(a, b)], lambda v: not v),
        "Konjunktiv verloren": ([x[:60] for a, b in pairs for x in h.missing_subjunctive(a, b)], lambda v: len(v) <= 1),
        "Verzeichnisse und Platzhalter verändert": ([b[:50] for i, b in enumerate(h.split_blocks(source)[0])
                                                     if i in h.protected_blocks(h.split_blocks(source)[0]) and b not in out],
                                                    lambda v: not v),
        "Verschachtelte Quellenklammern": (re.findall(r"\(vgl\.\s*\(", out), lambda v: not v),
        "Autorenpaar getrennt": ([f"{a} und {b}" for a, b in re.findall(r"\b([A-ZÄÖÜ][\wäöüß-]+) und ([A-ZÄÖÜ][\wäöüß-]+)\b",
                                                                        h.CITATION.sub(" ", source))
                                  if {a, b} <= h.author_names(source) and f"{a} und {b}" not in out], lambda v: not v),
        "Überschriften verändert": ([p for p in h.paragraphs(source) if h.is_heading(p) and p not in h.paragraphs(out)],
                                    lambda v: not v),
        "Aussagen fehlen": ([x[:60] for a, b in pairs for x in h.dropped_statements(a, b)], lambda v: not v),
        # In 98 % der Menschentexte höchstens einer.
        "Füllsätze und Satzmuster-Echos": (h.filler_sentences(body) + [b for _, b in h.echo_pairs(body)], lambda v: len(v) <= 1),
        # An 900 mitgelieferten Menschentexten geeicht: 80 % von ihnen haben höchstens 2, und 80 % der sachlichen
        # eine Streuung ab 0,45.
        "Floskeln": (h.tell_count(body) + len(h.habits(body)), lambda v: v <= 2),
        "Streuung": (h.burstiness(body), lambda v: v >= 0.45),
        "kaum verändert": (sum(len(h.unchanged_sentences(a, b)) for a, b in pairs), lambda v: v <= 0.2 * count),
        # Kürzer ist in Ordnung, solange nichts verloren geht; das prüfen die Kriterien oben.
        "Länge": (round(ratio, 2), lambda v: 0.7 <= v <= 1.2),
    }
    return {name: {"wert": value, "ok": bool(ok(value))} for name, (value, ok) in values.items()}


def rust(args, source: str, style: str, seed: int) -> str:
    with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False, encoding="utf-8") as f:
        f.write(source)
    try:
        lauf = subprocess.run([args.exe, "umschreiben", f.name, "--stil", style, "--modell", args.model,
                               "--vorlage", "Mitgeliefert", "--seed", str(seed)], capture_output=True, text=True,
                              encoding="utf-8", env={**os.environ, "OLLAMA_URL": args.url})
    finally:
        os.unlink(f.name)
    if lauf.returncode != 0:
        raise SystemExit(lauf.stderr)
    return lauf.stdout.strip()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--url", default=h.OLLAMA_URL)
    parser.add_argument("--model", default=h.PREFERRED_MODEL)
    parser.add_argument("--runs", type=int, default=1)
    parser.add_argument("--out", default="")
    parser.add_argument("--only", default="")
    parser.add_argument("--exe", default="", help="Pfad zur Rust-App; ohne: Python-Referenz")
    args = parser.parse_args()
    folder = os.path.join(os.path.dirname(os.path.abspath(__file__)), "testtexte")
    results = {}
    for path in sorted(glob.glob(os.path.join(folder, "*.txt"))):
        name = os.path.basename(path)[:-4]
        if args.only and args.only not in name:
            continue
        head, source = open(path, encoding="utf-8").read().split("\n", 1)
        style, source = head.split(":", 1)[1].strip(), source.strip()
        pool, _ = h.plan_pool("Mitgeliefert", style, [])
        for run in range(args.runs):
            start = time.time()
            if args.exe:
                out, passes = rust(args, source, style, run), 0
            else:
                out, passes, _ = h.humanize_checked(source, style, args.model, args.url, pool, rng=random.Random(run))
            checks = check(source, out, style)
            failed = [k for k, v in checks.items() if not v["ok"]]
            results[f"{name}#{run}"] = {"bestanden": not failed, "durchgefallen": failed, "kriterien": checks,
                                        "sekunden": round(time.time() - start), "durchgaenge": passes, "text": out}
            print(f"{name}#{run}: {'BESTANDEN' if not failed else 'durchgefallen: ' + ', '.join(f'{k} = {checks[k]['wert']}' for k in failed)}",
                  flush=True)
            if args.out:
                json.dump(results, open(args.out, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    passed = sum(r["bestanden"] for r in results.values())
    print(f"\n{passed} von {len(results)} Läufen bestanden")


if __name__ == "__main__":
    main()
