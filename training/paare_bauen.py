"""Schritt 2: Zu jedem echten Absatz eine absichtlich KI-typische Fassung erzeugen, mit dem lokalen Ollama.

Aufruf:
    python training/paare_bauen.py [--modell gemma3:4b] [--anzahl 3000] [--ziel training/privat]
    python training/paare_bauen.py --hf unsloth/gemma-3-4b-it [--stapel 16] ...   (Grafikkarte, ohne Ollama)

Liest korpus_train.jsonl und korpus_pruef.jsonl aus --ziel und schreibt paare_train.jsonl und paare_pruef.jsonl:
je Zeile {"ki": KI-Fassung, "original": echter Absatz, "stil": "Akademisch", "beispiel": anderer Absatz oder fehlt}.

Das Training lernt daraus die Rückrichtung: KI-Fassung rein, menschlicher Absatz raus. Genau das soll der
Humanizer können. Quellenangaben, Zitate, Zahlen und Namen müssen in der KI-Fassung exakt erhalten bleiben, sonst
wird das Paar später verworfen (die App prüft das beim Umwandeln in Trainingsbeispiele).

Der Lauf ist fortsetzbar: Bereits erzeugte Paare werden übersprungen. Abbrechen mit Strg+C ist jederzeit möglich.
Tempo mit gemma3:4b auf einer Mittelklasse-Grafikkarte: grob 2–4 Sekunden pro Absatz, 3000 Absätze also 2–3 Stunden.
Die Anfragen gehen nur an Ollama auf diesem Rechner (127.0.0.1).

Mit --hf läuft das Modell direkt in Python (transformers, auf Kaggle/Colab mit Unsloth), in Stapeln auf der
Grafikkarte. So baut das Kaggle-Notebook die Paare selbst, ohne Ollama. Ohne Grafikkarte nur für Rauchtests.

Mehrere Grafikkarten: je Karte ein Prozess mit --teil 0/2, --teil 1/2 (und CUDA_VISIBLE_DEVICES=0 bzw. 1). Jeder
Prozess schreibt eine eigene Datei, danach führt `--zusammenfuehren` sie zur Hauptdatei zusammen.
"""
import argparse
import difflib
import glob
import hashlib
import json
import os
import random
import time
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


def hf_erzeuger(modell: str, stapel: int):
    """Erzeugt KI-Fassungen stapelweise mit einem Modell in Python. Gibt eine Funktion Liste→Liste zurück."""
    import torch
    try:
        if not torch.cuda.is_available():
            raise ImportError
        from unsloth import FastModel
        model, tok = FastModel.from_pretrained(model_name=modell, max_seq_length=4096, load_in_4bit=True)
        FastModel.for_inference(model)
    except ImportError:
        from transformers import AutoModelForCausalLM, AutoTokenizer
        tok = AutoTokenizer.from_pretrained(modell)
        model = AutoModelForCausalLM.from_pretrained(modell)
    tok = getattr(tok, "tokenizer", tok)  # Gemma 3 kommt mit einem Prozessor
    tok.padding_side = "left"
    if tok.pad_token is None:
        tok.pad_token = tok.eos_token
    geraet = next(model.parameters()).device

    def erzeugen(texte: list[str]) -> list[str]:
        aus = []
        for i in range(0, len(texte), stapel):
            teil = texte[i:i + stapel]
            prompts = [tok.apply_chat_template([{"role": "user", "content": AUFTRAG + t}], tokenize=False,
                                               add_generation_prompt=True) for t in teil]
            enc = tok(prompts, return_tensors="pt", padding=True, add_special_tokens=False).to(geraet)
            laenge = max(len(t.split()) for t in teil)
            with torch.no_grad():
                gen = model.generate(**enc, do_sample=True, temperature=0.7, top_p=0.95,
                                     max_new_tokens=min(1024, int(laenge * 2.5) + 64), pad_token_id=tok.pad_token_id)
            for zeile in gen[:, enc["input_ids"].shape[1]:]:
                aus.append(tok.decode(zeile, skip_special_tokens=True).strip())
        return aus
    return erzeugen


def brauchbar(ki: str, original: str) -> bool:
    """Deutlich umformuliert, aber nicht neu erfunden, und wirklich KI-typischer als das Original."""
    if not ki or "\n\n" in ki.strip():
        return False
    nah = difflib.SequenceMatcher(None, ki.split(), original.split(), autojunk=False).ratio()
    floskeln = sum(ki.lower().count(f) for f in FLOSKELN) - sum(original.lower().count(f) for f in FLOSKELN)
    laenge = len(ki.split()) / max(1, len(original.split()))
    return 0.25 <= nah <= 0.92 and floskeln >= 1 and 0.7 <= laenge <= 1.5


def teildateien(ziel_ordner: str, teil: str) -> list[str]:
    """Hauptdatei plus die Dateien paralleler Prozesse (paare_train.0.jsonl, paare_train.1.jsonl, ...)."""
    haupt = os.path.join(ziel_ordner, f"paare_{teil}.jsonl")
    return [haupt] + sorted(glob.glob(os.path.join(ziel_ordner, f"paare_{teil}.[0-9]*.jsonl")))


def zaehlen(dateien: list[str]) -> int:
    n = 0
    for d in dateien:
        if os.path.exists(d):
            with open(d, encoding="utf-8") as f:
                n += sum(1 for z in f if z.strip())
    return n


def zusammenfuehren(ziel_ordner: str) -> None:
    """Hängt die Dateien paralleler Prozesse an die Hauptdatei an und löscht sie."""
    for teil in ("pruef", "train"):
        haupt, *teile = teildateien(ziel_ordner, teil)
        with open(haupt, "a", encoding="utf-8") as aus:
            for d in teile:
                with open(d, encoding="utf-8") as f:
                    for z in f:
                        if z.strip():
                            aus.write(z if z.endswith("\n") else z + "\n")
                os.remove(d)
        print(f"{teil}: {zaehlen([haupt])} Paare in {haupt}")


def dauer(sekunden: float) -> str:
    m = int(sekunden // 60)
    return f"{m // 60} h {m % 60:02d} min" if m >= 60 else f"{m} min"


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--modell", default="gemma3:4b")
    ap.add_argument("--anzahl", type=int, default=3000, help="höchstens so viele Trainingspaare")
    ap.add_argument("--pruefanzahl", type=int, default=150, help="höchstens so viele Prüfpaare")
    ap.add_argument("--ziel", default=os.path.join(HIER, "privat"))
    ap.add_argument("--seed", type=int, default=11)
    ap.add_argument("--hf", default="", help="Modell direkt in Python statt Ollama, z. B. unsloth/gemma-3-4b-it")
    ap.add_argument("--stapel", type=int, default=16, help="Absätze pro Stapel mit --hf")
    ap.add_argument("--teil", default="0/1", help="i/k: dieser Prozess nimmt jeden k-ten Absatz ab i (eine GPU je Prozess)")
    ap.add_argument("--zusammenfuehren", action="store_true", help="Dateien paralleler Prozesse zusammenführen, dann Ende")
    args = ap.parse_args()
    if args.zusammenfuehren:
        zusammenfuehren(args.ziel)
        return
    nr, von = (int(x) for x in args.teil.split("/"))
    if not 0 <= nr < von:
        raise SystemExit(f"--teil {args.teil}: erwartet i/k mit 0 <= i < k")
    name = f"[{nr + 1}/{von}] " if von > 1 else ""
    if args.hf:
        erzeuger = hf_erzeuger(args.hf, args.stapel)
        schritt = args.stapel * 4
    else:
        nur_lokal(OLLAMA)

        def erzeuger(texte: list[str]) -> list[str]:
            try:
                return [chat(args.modell, t) for t in texte]
            except OSError as e:
                raise SystemExit(f"Ollama antwortet nicht ({e}). Läuft Ollama, und ist {args.modell} geladen?")
        schritt = 1

    for teil, anzahl in (("pruef", args.pruefanzahl), ("train", args.anzahl)):
        quelle = os.path.join(args.ziel, f"korpus_{teil}.jsonl")
        dateien = teildateien(args.ziel, teil)
        # Ohne --teil die Hauptdatei wie bisher, sonst eine eigene Datei je Prozess (kein gleichzeitiges Schreiben).
        ziel = dateien[0] if von == 1 else os.path.join(args.ziel, f"paare_{teil}.{nr}.jsonl")
        if ziel not in dateien:
            dateien.append(ziel)
        absaetze = [json.loads(z) for z in open(quelle, encoding="utf-8")]
        rng = random.Random(args.seed)
        rng.shuffle(absaetze)
        nach_datei: dict[str, list[str]] = {}
        for a in absaetze:
            nach_datei.setdefault(a["datei"], []).append(a["absatz"])
        fertig = set()
        for d in dateien:
            if os.path.exists(d):
                for z in open(d, encoding="utf-8"):
                    if z.strip():
                        fertig.add(hashlib.sha1(json.loads(z)["original"].encode()).hexdigest())
        n, verworfen = len(fertig), 0
        mein_anteil = absaetze[nr::von]
        ist_fertig = [hashlib.sha1(a["absatz"].encode()).hexdigest() in fertig for a in mein_anteil]
        # Beim Fortsetzen zuerst die noch nie probierten Absätze: Vor dem letzten fertigen Paar liegen sonst nur
        # Absätze, die schon einmal verworfen wurden. Die kommen erst dran, wenn der Rest nicht reicht.
        weiter = max((i + 1 for i, f in enumerate(ist_fertig) if f), default=0)
        reihenfolge = [*range(weiter, len(mein_anteil)), *range(weiter)]
        offen = [mein_anteil[i] for i in reihenfolge if not ist_fertig[i]]
        beginn, n_beginn, n_alle_beginn = time.time(), n, zaehlen(teildateien(args.ziel, teil))
        if n >= anzahl:
            print(f"{name}{teil}: schon fertig, {n} Paare")
            continue
        with open(ziel, "a", encoding="utf-8") as aus:
            for start in range(0, len(offen), schritt):
                n_alle = zaehlen(teildateien(args.ziel, teil)) if von > 1 else n  # alle Prozesse
                if n_alle >= anzahl:
                    break
                teil_absaetze = offen[start:start + schritt]
                for a, ki in zip(teil_absaetze, erzeuger([a["absatz"] for a in teil_absaetze])):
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
                    if von == 1 and n >= anzahl:
                        break
                n_alle = zaehlen(teildateien(args.ziel, teil)) if von > 1 else n
                vergangen = time.time() - beginn
                tempo = (n_alle - n_alle_beginn) / max(vergangen, 1) * 60  # Paare/min aller Prozesse
                rest = f", noch etwa {dauer((anzahl - n_alle) / tempo * 60)}" if tempo > 0 and n_alle < anzahl else ""
                print(f"{name}{teil}: {min(n_alle, anzahl)}/{anzahl} Paare, {verworfen} verworfen, "
                      f"{tempo:.1f} Paare/min{rest}", flush=True)
        print(f"{name}{teil}: fertig, {n - n_beginn} neue Paare in {ziel} ({verworfen} verworfen)")


if __name__ == "__main__":
    main()
