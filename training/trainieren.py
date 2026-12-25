"""Schritt 4: Ein Sprachmodell auf die Trainingsbeispiele nachtrainieren (QLoRA) und für Ollama verpacken.

Mit Grafikkarte (NVIDIA, ab 12 GB; Kaggle und Colab haben eine kostenlos):
    python training/trainieren.py --daten training/privat/train.jsonl --pruef training/privat/pruef.jsonl --suche

Ohne Grafikkarte, nur um die Kette zu prüfen (winziges Modell, wenige Schritte, CPU):
    python training/trainieren.py --rauchtest --daten ... --pruef ...

Ablauf:
1. Lernrate wählen (--suche): kurze Läufe mit drei Lernraten, gewonnen hat der niedrigste Fehler auf dem Prüfteil.
   Der Prüfteil stammt aus Dokumenten, die nie im Training vorkommen.
2. Volltraining mit der gewählten Lernrate. Gelernt wird nur die Antwort (der menschliche Absatz), nicht die Anfrage.
3. Zusammenführen und als GGUF (F16) speichern. Daraus macht `ollama create -q q4_K_M` das fertige Modell; den
   Befehl und die Modelfile schreibt das Skript dazu.

Alles bleibt auf diesem Rechner bzw. in deiner Kaggle-/Colab-Sitzung. Bei Colab und Kaggle liegen die Daten
während des Trainings auf Google- bzw. Kaggle-Servern.
"""
import argparse
import json
import math
import os
import random
import shutil
import subprocess
import sys
import time

START = time.time()
HIER = os.path.dirname(os.path.abspath(__file__))

BASIS_GPU = "unsloth/gemma-3-12b-it-unsloth-bnb-4bit"
BASIS_RAUCH = "HuggingFaceTB/SmolLM2-135M-Instruct"

# Gemma-3-Vorlage für Ollama, wie in der offiziellen gemma3-Modelfile.
GEMMA_TEMPLATE = '''{{- range $i, $_ := .Messages }}
{{- $last := eq (len (slice $.Messages $i)) 1 }}
{{- if or (eq .Role "user") (eq .Role "system") }}<start_of_turn>user
{{ .Content }}<end_of_turn>
{{ if $last }}<start_of_turn>model
{{ end }}
{{- else if eq .Role "assistant" }}<start_of_turn>model
{{ .Content }}{{ if not $last }}<end_of_turn>
{{ end }}
{{- end }}
{{- end }}'''


def lesen(pfad: str) -> list[dict]:
    return [json.loads(z) for z in open(pfad, encoding="utf-8") if z.strip()]


def modelfile(ziel: str, gguf: str, gemma: bool) -> str:
    text = f"FROM ./{os.path.basename(gguf)}\n"
    if gemma:
        text += f'TEMPLATE """{GEMMA_TEMPLATE}"""\n'
        text += 'PARAMETER stop "<end_of_turn>"\nPARAMETER temperature 1\nPARAMETER top_k 64\nPARAMETER top_p 0.95\n'
    text += "PARAMETER num_ctx 16384\n"
    pfad = os.path.join(ziel, "Modelfile")
    with open(pfad, "w", encoding="utf-8") as f:
        f.write(text)
    return pfad


# --- Weg 1: Unsloth auf der Grafikkarte -----------------------------------------------------------------------------

def unsloth_lauf(args, train: list[dict], pruef: list[dict], lr: float, epochen: float, nur_pruefen: bool):
    # Unsloth zuerst: Es passt trl und transformers beim Laden an.
    from unsloth import FastModel
    from unsloth.chat_templates import get_chat_template, train_on_responses_only
    from datasets import Dataset
    from transformers import TrainerCallback
    from trl import SFTConfig, SFTTrainer

    model, tokenizer = FastModel.from_pretrained(model_name=args.basis, max_seq_length=args.laenge,
                                                 load_in_4bit=True, full_finetuning=False)
    model = FastModel.get_peft_model(model, finetune_vision_layers=False, finetune_language_layers=True,
                                     finetune_attention_modules=True, finetune_mlp_modules=True,
                                     r=args.rang, lora_alpha=args.rang, lora_dropout=0, bias="none",
                                     random_state=3407)
    tokenizer = get_chat_template(tokenizer, chat_template="gemma-3")

    def text(beispiele):
        return {"text": [tokenizer.apply_chat_template(m, tokenize=False).removeprefix("<bos>")
                         for m in beispiele["messages"]]}

    zaehler = getattr(tokenizer, "tokenizer", tokenizer)

    def passt(beispiel) -> bool:
        """Zu lange Beispiele ganz weglassen: Abgeschnitten fehlt genau die Antwort, die gelernt werden soll."""
        return len(zaehler(beispiel["text"], add_special_tokens=False)["input_ids"]) < args.laenge

    ds = Dataset.from_list(train).map(text, batched=True).filter(passt)
    ev = Dataset.from_list(pruef).map(text, batched=True).filter(passt)
    print(f"Zu lang und weggelassen: {len(train) - len(ds)} im Training, {len(pruef) - len(ev)} im Prüfteil")
    # Mit `torchrun --nproc_per_node 2` hat jede Grafikkarte ihre eigene Kopie des Modells und beide rechnen gleichzeitig.
    # Ein Schritt umfasst immer 8 Beispiele, egal auf wie vielen Karten.
    karten = int(os.environ.get("WORLD_SIZE", "1"))
    stapel = args.stapel or (2 if karten == 1 else 1)
    schritte = math.ceil(len(ds) * epochen / 8)

    class Zeitbremse(TrainerCallback):
        """Hört nach --max-stunden auf, damit für Prüfung und Export genug Zeit bleibt."""

        def on_step_end(self, _args, state, control, **_kwargs):
            import torch
            um = torch.tensor([float(bool(args.max_stunden) and time.time() - START > args.max_stunden * 3600)]).cuda()
            if karten > 1:
                torch.distributed.all_reduce(um, op=torch.distributed.ReduceOp.MAX)  # alle Karten hören gemeinsam auf
            if um.item():
                print(f"Zeitgrenze erreicht, Training endet nach Schritt {state.global_step} von {state.max_steps}.")
                control.should_training_stop = True
            return control

    # Die Länge heißt je nach trl-Version anders. Ohne die Angabe schneidet trl nach 1024 Token ab.
    laenge = "max_length" if "max_length" in getattr(SFTConfig, "__dataclass_fields__", {}) else "max_seq_length"
    trainer = SFTTrainer(model=model, processing_class=tokenizer, train_dataset=ds, eval_dataset=ev, args=SFTConfig(
        dataset_text_field="text", per_device_train_batch_size=stapel,
        gradient_accumulation_steps=max(1, 8 // (stapel * karten)),
        warmup_steps=math.ceil(schritte * 0.05),
        num_train_epochs=epochen, learning_rate=lr, logging_steps=5, optim="adamw_8bit", weight_decay=0.01,
        lr_scheduler_type="cosine", seed=3407, eval_strategy="no", per_device_eval_batch_size=1,
        report_to="none", output_dir=os.path.join(args.ablage or args.ziel, "lauf"), save_strategy="no",
        ddp_find_unused_parameters=False if karten > 1 else None,
        **{laenge: args.laenge}), callbacks=[Zeitbremse()])
    trainer = train_on_responses_only(trainer, instruction_part="<start_of_turn>user\n",
                                      response_part="<start_of_turn>model\n")
    laengen = sorted(len(z["input_ids"]) for z in trainer.train_dataset)
    print(f"Token je Beispiel: Mitte {laengen[len(laengen) // 2]}, höchstens {laengen[-1]}, {len(laengen)} Beispiele")
    trainer.train()
    verlust = trainer.evaluate()["eval_loss"]
    if nur_pruefen or os.environ.get("RANK", "0") != "0":
        return verlust, None  # Verpacken macht nur die erste Karte.
    # Erst zusammengeführt in 16 Bit speichern, dann GGUF. Bei f16 quantisiert Ollama beim Anlegen auf q4_K_M;
    # mit --quant q4_k_m passiert das schon hier (Kaggle: 7 statt 24 GB zum Herunterladen).
    gguf_ordner = os.path.join(args.ablage or args.ziel, "gguf")
    try:
        model.save_pretrained_gguf(gguf_ordner, tokenizer, quantization_method=args.quant)
    except TypeError:
        model.save_pretrained_gguf(gguf_ordner, tokenizer, quantization_type=args.quant.upper())
    # Neuere Unsloth-Versionen legen die Datei in "<Ordner>_gguf" ab. mmproj ist der Bildteil, den braucht hier niemand.
    kandidaten = [os.path.join(o, n) for o in (gguf_ordner, gguf_ordner + "_gguf") if os.path.isdir(o)
                  for n in os.listdir(o) if n.endswith(".gguf") and "mmproj" not in n.lower()]
    passend = [k for k in kandidaten if args.quant.lower() in os.path.basename(k).lower()]
    return verlust, max(passend or kandidaten, key=os.path.getsize)


# --- Weg 2: transformers + PEFT auf der CPU (Rauchtest) -------------------------------------------------------------

def peft_lauf(args, train: list[dict], pruef: list[dict], lr: float, epochen: float, nur_pruefen: bool):
    import torch
    from peft import LoraConfig, get_peft_model
    from transformers import AutoModelForCausalLM, AutoTokenizer

    torch.manual_seed(3407)
    tokenizer = AutoTokenizer.from_pretrained(args.basis)
    model = AutoModelForCausalLM.from_pretrained(args.basis, torch_dtype=torch.float32)
    model = get_peft_model(model, LoraConfig(r=args.rang, lora_alpha=args.rang, lora_dropout=0.0,
                                             target_modules=["q_proj", "k_proj", "v_proj", "o_proj"],
                                             task_type="CAUSAL_LM"))

    def kodieren(b: dict):
        """Eingabe-IDs und Ziel-IDs; alles außer der Antwort zählt nicht zum Fehler (-100)."""
        anfrage = tokenizer.apply_chat_template(b["messages"][:-1], tokenize=False, add_generation_prompt=True)
        ganz = tokenizer.apply_chat_template(b["messages"], tokenize=False)
        a = tokenizer(anfrage, add_special_tokens=False)["input_ids"]
        g = tokenizer(ganz, add_special_tokens=False)["input_ids"]
        if len(g) > args.laenge:
            return None  # Antwort passt nicht mehr hinein: Das Beispiel würde nichts lehren.
        ziel = [-100] * len(a) + g[len(a):]
        return torch.tensor([g]), torch.tensor([ziel])

    zu_lang = sum(kodieren(b) is None for b in train + pruef)
    if zu_lang:
        print(f"{zu_lang} Beispiele länger als {args.laenge} Token, übersprungen.")
    train = [b for b in train if kodieren(b) is not None]
    pruef = [b for b in pruef if kodieren(b) is not None]
    if not train or not pruef:
        raise SystemExit("Kein Beispiel passt in die Länge. --laenge erhöhen.")

    def pruefverlust() -> float:
        model.eval()
        with torch.no_grad():
            werte = [model(input_ids=x, labels=y).loss.item() for x, y in map(kodieren, pruef)]
        model.train()
        return sum(werte) / len(werte)

    schritte = max(1, int(len(train) * epochen))
    if args.max_schritte:
        schritte = min(schritte, args.max_schritte)
    opt = torch.optim.AdamW([p for p in model.parameters() if p.requires_grad], lr=lr)
    rng = random.Random(3407)
    model.train()
    for schritt in range(schritte):
        b = train[rng.randrange(len(train))]
        x, y = kodieren(b)
        verlust = model(input_ids=x, labels=y).loss
        verlust.backward()
        opt.step()
        opt.zero_grad()
        if schritt % 10 == 0:
            print(f"  Schritt {schritt}/{schritte}: Fehler {verlust.item():.3f}")
    v = pruefverlust()
    if nur_pruefen:
        return v, None
    zusammen = os.path.join(args.ziel, "zusammengefuehrt")
    model.merge_and_unload().save_pretrained(zusammen)
    tokenizer.save_pretrained(zusammen)
    return v, gguf_mit_llamacpp(args, zusammen)


def gguf_mit_llamacpp(args, hf_ordner: str) -> str | None:
    """HF-Ordner → GGUF F16 mit dem Umwandler aus llama.cpp (--llamacpp zeigt auf einen Klon des Repos)."""
    if not args.llamacpp:
        print("Kein --llamacpp angegeben: GGUF-Umwandlung übersprungen.")
        return None
    ziel = os.path.join(args.ziel, "emils-stil-f16.gguf")
    subprocess.run([sys.executable, os.path.join(args.llamacpp, "convert_hf_to_gguf.py"), hf_ordner,
                    "--outfile", ziel, "--outtype", "f16"], check=True)
    return ziel


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--daten", default=os.path.join(HIER, "privat", "train.jsonl"))
    ap.add_argument("--pruef", default=os.path.join(HIER, "privat", "pruef.jsonl"))
    ap.add_argument("--ziel", default=os.path.join(HIER, "privat", "modell"))
    ap.add_argument("--basis", default=None, help=f"Basismodell (Standard: {BASIS_GPU}, beim Rauchtest {BASIS_RAUCH})")
    ap.add_argument("--rauchtest", action="store_true", help="CPU, winziges Modell, wenige Schritte")
    ap.add_argument("--suche", action="store_true", help="Lernrate am Prüfteil auswählen")
    ap.add_argument("--lr", type=float, default=1e-4)
    ap.add_argument("--epochen", type=float, default=2.0)
    ap.add_argument("--rang", type=int, default=16)
    ap.add_argument("--laenge", type=int, default=4096, help="höchstens so viele Token pro Beispiel")
    ap.add_argument("--max-schritte", type=int, default=0)
    ap.add_argument("--max-stunden", type=float, default=0, help="Training spätestens nach so vielen Stunden beenden (0 = nie)")
    ap.add_argument("--stapel", type=int, default=0,
                    help="Beispiele gleichzeitig je Grafikkarte (0 = von selbst; bei einzelnen Sätzen gehen 4)")
    ap.add_argument("--quant", default="f16", help="GGUF-Format: f16 (Ollama quantisiert) oder q4_k_m (fertig)")
    ap.add_argument("--ablage", default=None, help="Ordner für Zwischendateien (Standard: --ziel)")
    ap.add_argument("--llamacpp", default=None, help="Pfad zu einem llama.cpp-Klon (nur für den CPU-Weg)")
    args = ap.parse_args()
    args.basis = args.basis or (BASIS_RAUCH if args.rauchtest else BASIS_GPU)
    os.makedirs(args.ziel, exist_ok=True)

    train, pruef = lesen(args.daten), lesen(args.pruef)
    if args.rauchtest:
        train, pruef = train[:40], pruef[:8]
        args.laenge = min(args.laenge, 4096)
    lauf = peft_lauf if args.rauchtest else unsloth_lauf
    print(f"{len(train)} Trainingsbeispiele, {len(pruef)} Prüfbeispiele, Basis {args.basis}")

    lr = args.lr
    if args.suche:
        # Kurze Läufe auf einem Teil der Daten. Gewonnen hat der niedrigste Fehler auf ungesehenen Dokumenten.
        teil = train[: max(20, len(train) // 4)]
        ergebnisse = {}
        for kandidat in (5e-5, 1e-4, 2e-4):
            print(f"Suche: Lernrate {kandidat:g}")
            ergebnisse[kandidat], _ = lauf(args, teil, pruef, kandidat, 1.0 if not args.rauchtest else 0.5, True)
            print(f"  Prüffehler {ergebnisse[kandidat]:.4f}")
        lr = min(ergebnisse, key=ergebnisse.get)
        print(f"Gewählt: Lernrate {lr:g}")

    verlust, gguf = lauf(args, train, pruef, lr, args.epochen, False)
    if os.environ.get("RANK", "0") != "0":
        return
    bericht = {"basis": args.basis, "lernrate": lr, "epochen": args.epochen, "rang": args.rang,
               "pruef_fehler": verlust, "pruef_perplexitaet": math.exp(verlust), "gguf": gguf,
               "train": len(train), "pruef": len(pruef)}
    with open(os.path.join(args.ziel, "bericht.json"), "w", encoding="utf-8") as f:
        json.dump(bericht, f, indent=2, ensure_ascii=False)
    print(json.dumps(bericht, indent=2, ensure_ascii=False))
    if gguf:
        ziel_gguf = os.path.join(args.ziel, os.path.basename(gguf))
        if os.path.abspath(gguf) != os.path.abspath(ziel_gguf):
            shutil.move(gguf, ziel_gguf)
        mf = modelfile(args.ziel, ziel_gguf, gemma="gemma" in args.basis.lower())
        quant = "-q q4_K_M " if args.quant.lower() in ("f16", "bf16", "f32") else ""
        print(f"\nFertig. Jetzt in {args.ziel}:\n    ollama create emils-stil {quant}-f {os.path.basename(mf)}")
        print("Danach erscheint emils-stil in der Modell-Auswahl des Humanizers.")


if __name__ == "__main__":
    main()
