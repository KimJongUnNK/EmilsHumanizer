"""Ollama-Attrappe für Oberflächen-Tests, Screenshots und den Netzwerk-Nachweis in CI.

Aufruf: python werkzeuge/ollama_attrappe.py [PORT]   (Standard 11434)

Spricht die Teile der Ollama-API, die der Humanizer nutzt: /api/tags, /api/ps, /api/chat, /api/generate,
/api/pull (mit Fortschritt als Strom) und /api/delete. Die Antworten auf /api/chat kommen aus dem deterministischen
Fehlermodell (werkzeuge/fehlermodell.py), also reproduzierbar und ohne echtes Sprachmodell. Lauscht nur auf 127.0.0.1.
"""
import json
import os
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fehlermodell  # noqa: E402

installed = ["gemma3:12b", "gemma3:4b"]
DELAY = float(os.environ.get("ATTRAPPE_PAUSE", "0"))


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args) -> None:
        pass

    def _send(self, payload: dict, code: int = 200) -> None:
        body = json.dumps(payload).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def _body(self) -> dict:
        n = int(self.headers.get("Content-Length") or 0)
        return json.loads(self.rfile.read(n) or b"{}")

    def do_GET(self) -> None:
        if self.path == "/api/ps":
            return self._send({"models": [{"name": installed[0]}] if installed else []})
        self._send({"models": [{"name": n} for n in installed]})

    def do_DELETE(self) -> None:
        name = self._body().get("model") or ""
        if name in installed:
            installed.remove(name)
            return self._send({})
        self._send({"error": f"model '{name}' not found"}, 404)

    def do_POST(self) -> None:
        body = self._body()
        if self.path == "/api/generate":
            return self._send({"done": True})
        if self.path == "/api/pull":
            name = body.get("model", "")
            self.send_response(200)
            self.send_header("Content-Type", "application/x-ndjson")
            self.end_headers()
            for done in range(0, 101, 5):
                line = {"status": "pulling", "digest": "sha256:attrappe", "total": 100, "completed": done}
                self.wfile.write((json.dumps(line) + "\n").encode())
                self.wfile.flush()
                time.sleep(0.05)
            self.wfile.write(b'{"status":"success"}\n')
            if name not in installed:
                installed.append(name)
            return
        if self.path == "/api/chat":
            if DELAY:
                time.sleep(DELAY)
            return self._send({"message": {"role": "assistant", "content": fehlermodell.answer(body["messages"])},
                               "done": True})
        self._send({"error": "unbekannt"}, 404)


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 11434
    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
