"""Minimaler Ollama-Ersatz über llama-cpp-python, nur für die Testreihe.

Aufruf: python ollama_shim.py MODELL.gguf PORT LOGDATEI
Spricht /api/tags, /api/ps, /api/generate und /api/chat (ohne Streaming). Sampling wie die Ollama-Voreinstellung für
Gemma 3: temperature 1.0, top_k 64, top_p 0.95.
Mit SHIM_PROTOKOLL=datei.jsonl schreibt der Shim jede Chat-Anfrage samt Antwort als JSON-Zeile mit (zum Vergleich
zweier Läufe Anfrage für Anfrage).
"""
import json
import os
import sys
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

from llama_cpp import Llama

path, port, log = sys.argv[1], int(sys.argv[2]), sys.argv[3]
protokoll = os.environ.get("SHIM_PROTOKOLL")
llm = Llama(model_path=path, n_ctx=6144, n_threads=os.cpu_count() or 4, n_batch=512, verbose=False)


class Handler(BaseHTTPRequestHandler):
    def _send(self, payload: dict) -> None:
        body = json.dumps(payload).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self) -> None:
        if self.path == "/api/ps":
            return self._send({"models": []})
        self._send({"models": [{"name": "gemma3:12b"}]})

    def do_POST(self) -> None:
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if self.path == "/api/generate":
            return self._send({"done": True})
        start = time.time()
        out = llm.create_chat_completion(messages=body["messages"], temperature=1.0, top_k=64, top_p=0.95, max_tokens=3000)
        usage = out["usage"]
        with open(log, "a") as f:
            f.write(f"{time.time() - start:.0f}s prompt={usage['prompt_tokens']} out={usage['completion_tokens']}\n")
        antwort = out["choices"][0]["message"]["content"]
        if protokoll:
            with open(protokoll, "a", encoding="utf-8") as f:
                f.write(json.dumps({"anfrage": body, "antwort": antwort}, ensure_ascii=False) + "\n")
        self._send({"message": {"role": "assistant", "content": antwort}, "done": True})

    def log_message(self, *args) -> None:
        pass


HTTPServer(("127.0.0.1", port), Handler).serve_forever()
