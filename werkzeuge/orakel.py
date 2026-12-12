"""Orakel für den Rust-Port: zeichnet auf, was der Python-Humanizer (Stand python-final) mit echten Eingaben macht.

Jede reine Funktion aus humanizer.py wird mitgeschnitten, während
  1. die Tests aus test_humanizer.py laufen (ohne Fenster-Tests),
  2. die ganze Pipeline die Testtexte mit dem Fehlermodell (fehlermodell.py) in allen drei Stilen umschreibt,
  3. die Prüfungen über 400 zufällige Absätze aus beispieltexte/ und deren verfälschte Fassungen laufen.
Pro Funktion bleiben bis zu 250 verschiedene Aufrufe (Reservoir-Stichprobe, fester Seed). Der Rust-Kern muss für
jeden Aufruf Byte für Byte dasselbe liefern.

Dazu kommen die Aufnahmen der Pipeline (jede Anfrage an das Modell und die Antwort, Endergebnis, Warnungen), die
Zufallszahlen von random.Random (MT19937) und die Satzbaupläne mit festem Seed.

Aufruf:  python werkzeuge/orakel.py [--out core/tests/fixtures]
"""
import argparse
import gzip
import glob
import inspect
import json
import os
import random
import re
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path.insert(0, os.path.join(ROOT, "referenz"))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import humanizer as h  # noqa: E402
import fehlermodell  # noqa: E402

# Nicht rein (Netz, Dateien, Oberfläche, Modell) oder vom Zufall abhängig: eigene Aufnahmen weiter unten.
SKIP = {
    "_chat", "repair_sentences", "split_longest", "merge_pair", "vary_rhythm", "rewrite_paragraph", "_rewrite_masked",
    "rewrite_block", "humanize_checked", "sentence_plan", "_request", "list_models", "ensure_ollama", "unload_models",
    "delete_model", "pull_model", "latest_build", "download_file", "swap_executable", "cleanup_old", "system_memory",
    "bundled_dir", "user_dir", "settings_path", "load_settings", "save_settings", "load_texts", "bundled_texts",
    "group_pool", "plan_pool", "open_folder", "read_docx", "read_pdf", "read_document", "selftest", "main",
    "paragraph_pool",
}
CAP = 250
MAX_LEN = 40000


class Unserializable(Exception):
    pass


def conv(value):
    if isinstance(value, (str, int, float, bool)) or value is None:
        return value
    if isinstance(value, (list, tuple)):
        return [conv(v) for v in value]
    if isinstance(value, (set, frozenset)):
        return sorted(conv(v) for v in value)
    if isinstance(value, dict):
        return {str(k): conv(v) for k, v in value.items()}
    raise Unserializable(type(value).__name__)


class Recorder:
    def __init__(self):
        self.store: dict[str, list] = {}
        self.keys: dict[str, set] = {}
        self.seen: dict[str, int] = {}
        self.rng = random.Random(20261211)
        self.depth = 0

    def wrap(self, name, fn):
        sig = inspect.signature(fn)
        rec = self

        def wrapper(*args, **kwargs):
            # Argumente vor dem Aufruf festhalten, manche Funktionen ändern Listen an Ort und Stelle.
            n = rec.seen[name] = rec.seen.get(name, 0) + 1
            slot = n - 1 if n <= CAP else rec.rng.randrange(n)
            take = slot < CAP
            if take:
                try:
                    bound = sig.bind(*args, **kwargs)
                    bound.apply_defaults()
                    params = {k: conv(v) for k, v in bound.arguments.items()}
                    ctx = {"active": conv(dict(h._ACTIVE)), "names": conv(set(h._NAMES))}
                except Unserializable:
                    take = False
            result = fn(*args, **kwargs)
            if take:
                try:
                    entry = {"f": name, "a": params, "c": ctx, "r": conv(result)}
                except Unserializable:
                    return result
                line = json.dumps(entry, ensure_ascii=False, sort_keys=False)
                key = json.dumps([params, ctx], ensure_ascii=False, sort_keys=True)
                if len(line) <= MAX_LEN and key not in rec.keys.setdefault(name, set()):
                    bucket = rec.store.setdefault(name, [])
                    rec.keys[name].add(key)
                    if len(bucket) < CAP:
                        bucket.append(line)
                    else:
                        bucket[slot] = line
            return result
        wrapper.__wrapped__ = fn
        return wrapper

    def install(self):
        for name, fn in list(vars(h).items()):
            if inspect.isfunction(fn) and fn.__module__ == h.__name__ and name not in SKIP:
                setattr(h, name, self.wrap(name, fn))


def pipeline_runs() -> list[dict]:
    """Die ganze Pipeline mit dem Fehlermodell. Rust spielt jede Aufnahme ab und muss dieselben Anfragen stellen."""
    runs = []
    texts = sorted(glob.glob(os.path.join(ROOT, "werkzeuge", "testtexte", "*.txt")))
    texts += sorted(glob.glob(os.path.join(ROOT, "werkzeuge", "pruefaelle", "*.txt")))
    for path in texts:
        text = open(path, encoding="utf-8").read().strip()
        for style in h.STYLES:
            for seed in (1, 2):
                calls = []

                def chat(model, url, messages, calls=calls):
                    reply = fehlermodell.answer(messages)
                    calls.append({"messages": messages, "reply": reply})
                    return reply.strip()

                original = h._chat
                h._chat = chat
                try:
                    pool, _ = h.plan_pool("Mitgeliefert", style, [])
                    result, passes, qualifiers = h.humanize_checked(text, style, "gemma3:12b", "http://127.0.0.1:1",
                                                                    pool, rng=random.Random(seed))
                finally:
                    h._chat = original
                runs.append({
                    "name": os.path.basename(path), "style": style, "seed": seed, "text": text, "calls": calls,
                    "result": result, "passes": passes, "qualifiers": qualifiers,
                    "warnings": h.warnings(text, result, qualifiers, style == "Akademisch"),
                    "diff": conv(h.diff_spans(text, result)),
                    "burstiness": [h.burstiness(text), h.burstiness(result)],
                    "tells": [h.tell_count(text), h.tell_count(result)],
                })
                print(f"  Pipeline {os.path.basename(path)} {style} {seed}: {len(calls)} Anfragen", flush=True)
    return runs


def sample_paragraphs(n: int) -> list[str]:
    rng = random.Random(7)
    files = sorted(glob.glob(os.path.join(ROOT, "beispieltexte", "*", "*.txt")))
    paras = []
    for path in rng.sample(files, min(len(files), n)):
        ps = h.raw_paragraphs(open(path, encoding="utf-8").read())
        ps = [p for p in ps if len(p.split()) >= 12]
        if ps:
            paras.append(rng.choice(ps))
    return paras


def random_fixtures() -> dict:
    out = {"getrandbits32": [], "shuffle": [], "randbelow": []}
    for seed in (0, 1, 2, 7, 42, 12345, 2**32 + 5, 20261211):
        r = random.Random(seed)
        out["getrandbits32"].append({"seed": seed, "values": [r.getrandbits(32) for _ in range(700)]})
    for seed in (1, 2, 3, 99):
        for n in (0, 1, 2, 5, 60, 1000, 40000):
            r = random.Random(seed)
            items = list(range(n))
            r.shuffle(items)
            out["shuffle"].append({"seed": seed, "n": n, "result": items})
    for seed in (5, 6):
        r = random.Random(seed)
        out["randbelow"].append({"seed": seed, "values": [[k, r._randbelow(k)] for k in
                                                          (1, 2, 3, 7, 100, 2**31, 2**32 - 1, 2**32, 10**9, 3) * 20]})
    return out


def plan_fixtures(paragraphs: list[str]) -> list[dict]:
    out = []
    pools = {style: h.plan_pool("Mitgeliefert", style, [])[0] for style in h.STYLES}
    for i, p in enumerate(paragraphs[:60]):
        style = list(h.STYLES)[i % 3]
        for seed in (1, 2):
            plan, example = h.sentence_plan(p, pools[style], random.Random(seed), style == "Akademisch")
            out.append({"paragraph": p, "style": style, "seed": seed, "plan": plan, "example": example})
    own = paragraphs[100:140]
    pool = h.paragraph_pool(own)
    out_pool = {"texts": own, "pool": conv(pool)}
    for i, p in enumerate(paragraphs[60:90]):
        plan, example = h.sentence_plan(p, pool, random.Random(i), i % 2 == 0)
        out.append({"paragraph": p, "own": True, "strict": i % 2 == 0, "seed": i, "plan": plan, "example": example})
    return out, out_pool, {style: len(pool) for style, pool in pools.items()}


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=os.path.join(ROOT, "core", "tests", "fixtures"))
    args = ap.parse_args()
    os.makedirs(args.out, exist_ok=True)

    paragraphs = sample_paragraphs(400)
    plans, pool, sizes = plan_fixtures(paragraphs)  # vor dem Mitschnitt, damit die Pools nicht mitgeschnitten werden
    with gzip.open(os.path.join(args.out, "plaene.json.gz"), "wt", encoding="utf-8") as f:
        json.dump({"plans": plans, "own_pool": pool, "pool_sizes": sizes}, f, ensure_ascii=False)
    with open(os.path.join(args.out, "zufall.json"), "w", encoding="utf-8") as f:
        json.dump(random_fixtures(), f)

    rec = Recorder()
    rec.install()

    print("1. Tests", flush=True)
    import pytest
    os.chdir(ROOT)
    pytest.main(["-q", "-p", "no:cacheprovider", "-x", "-k", "not app_", "referenz/test_humanizer.py"])

    print("2. Pipeline", flush=True)
    runs = pipeline_runs()
    with gzip.open(os.path.join(args.out, "pipeline.json.gz"), "wt", encoding="utf-8") as f:
        json.dump(runs, f, ensure_ascii=False)

    print("3. Absätze", flush=True)
    for i, p in enumerate(paragraphs):
        fake = fehlermodell.paragraph_answer(h.protect(p)[0], 0, fehlermodell._h(p))
        fake = h.unprotect(fake, h.protect(p)[1])
        for style in ("Akademisch", "Natürlich"):
            h.warnings(p, fake, h.extract_qualifiers(p), style == "Akademisch")
        h.paragraph_problems(p, fake, h.fallback_plan(len(p.split())), [], h.extract_qualifiers(p), i % 2 == 0)
        h.paragraph_badness(p, fake, h.fallback_plan(len(p.split())), [], h.extract_qualifiers(p), i % 2 == 0)
        h.paragraph_request(p, h.fallback_plan(len(p.split())), ["\"somit\""], h.extract_qualifiers(p))
        for s in h.raw_sentences(fake)[:3]:
            h.sentence_issues(p, s)
            h.keeps_content(p, s, fehlermodell._rotate(s, i), h.extract_qualifiers(p), i % 2 == 0)
            h.repair_request(s, h.sentence_issues(p, s) or {"wörtlich": [s]})
            h.clean_reply(s + "; 2015; 67.")
        h.restore_facts(p, h.raw_sentences(fake), complete=i % 2 == 0)
        h.drop_unfounded(p, h.raw_sentences(fake), i % 2 == 0)
        h.drop_repeats(h.raw_sentences(fake))
        h.diff_spans(p, fake)
        h.chunks(p)
        h.split_blocks(p + "\n" + fake)
        h.original_hints(p)
        h.source_hints(fake, [p])

    total = 0
    with gzip.open(os.path.join(args.out, "aufrufe.jsonl.gz"), "wt", encoding="utf-8") as f:
        for name in sorted(rec.store):
            for line in rec.store[name]:
                f.write(line + "\n")
                total += 1
    print(f"{total} Aufrufe aus {len(rec.store)} Funktionen, {len(runs)} Pipeline-Läufe", flush=True)
    missing = sorted(n for n, fn in vars(h).items() if inspect.isfunction(fn) and hasattr(fn, "__wrapped__")
                     and n not in rec.store)
    print("Nie aufgerufen:", ", ".join(missing))


if __name__ == "__main__":
    main()
