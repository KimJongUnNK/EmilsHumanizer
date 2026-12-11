"""Netzwerk-Nachweis: Die App baut beim Umschreiben keine einzige Verbindung außerhalb dieses Rechners auf.

Aufruf (Linux, strace installiert):  python werkzeuge/netzwerk_nachweis.py target/release/Humanizer

Startet die Ollama-Attrappe auf 127.0.0.1, lässt die App einen Testtext komplett umschreiben und zeichnet dabei mit
strace jeden connect()-Aufruf aller Prozesse und Threads auf. Erlaubt sind nur Loopback-Adressen (127.0.0.0/8, ::1)
und lokale Sockets. Jede andere Adresse lässt den Nachweis scheitern. Zum Gegenbeweis wird zusätzlich ein Ziel
außerhalb versucht (OLLAMA_URL auf eine fremde Adresse): Die App muss ablehnen, ohne zu verbinden.
"""
import os
import re
import socket
import subprocess
import sys
import tempfile
import time

HIER = os.path.dirname(os.path.abspath(__file__))
CONNECT = re.compile(r"connect\(\d+, \{sa_family=(\w+)([^}]*)\}")
ADRESSE = re.compile(r'inet_addr\("([^"]+)"\)|inet_pton\(AF_INET6, "([^"]+)"')


def freier_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def verbindungen(log: str) -> list[tuple[str, str]]:
    funde = []
    for zeile in open(log, encoding="utf-8", errors="replace"):
        m = CONNECT.search(zeile)
        if m:
            a = ADRESSE.search(m.group(2))
            funde.append((m.group(1), (a.group(1) or a.group(2)) if a else ""))
    return funde


def fremd(funde: list[tuple[str, str]]) -> list[str]:
    schlecht = []
    for familie, adresse in funde:
        if familie in ("AF_UNIX", "AF_NETLINK", "AF_UNSPEC"):
            continue
        if familie == "AF_INET" and adresse.startswith("127."):
            continue
        if familie == "AF_INET6" and adresse in ("::1", "::ffff:127.0.0.1"):
            continue
        schlecht.append(f"{familie} {adresse}")
    return schlecht


def lauf(exe: str, url: str, text: str, log: str) -> subprocess.CompletedProcess:
    return subprocess.run(["strace", "-f", "-qq", "-e", "trace=connect", "-o", log, exe, "umschreiben", text,
                           "--stil", "Akademisch", "--seed", "1"],
                          capture_output=True, text=True, env={**os.environ, "OLLAMA_URL": url}, timeout=600)


def main() -> None:
    exe = os.path.abspath(sys.argv[1])
    port = freier_port()
    attrappe = subprocess.Popen([sys.executable, os.path.join(HIER, "ollama_attrappe.py"), str(port)])
    time.sleep(1.0)
    fehler = 0
    try:
        with tempfile.TemporaryDirectory() as tmp:
            text = os.path.join(HIER, "testtexte", "1_nachhaltigkeit.txt")
            log = os.path.join(tmp, "a.log")
            r = lauf(exe, f"http://127.0.0.1:{port}", text, log)
            funde = verbindungen(log)
            print(f"Umschreiben: Rückgabe {r.returncode}, {len(funde)} connect()-Aufrufe, {len(r.stdout)} Zeichen Text")
            if r.returncode != 0 or not r.stdout.strip():
                print(r.stderr)
                fehler += 1
            if not any(a.startswith("127.") for _, a in funde):
                print("Kein einziger Aufruf an 127.0.0.1: strace hat nichts gesehen, der Nachweis wäre wertlos.")
                fehler += 1
            schlecht = fremd(funde)
            for s in schlecht:
                print(f"FREMDE VERBINDUNG: {s}")
            fehler += len(schlecht)

            # Gegenbeweis: Ein fremdes Ollama-Ziel muss abgelehnt werden, bevor eine Verbindung entsteht.
            log = os.path.join(tmp, "b.log")
            r = lauf(exe, "http://203.0.113.7:11434", text, log)
            schlecht = fremd(verbindungen(log))
            print(f"Fremdes Ziel: Rückgabe {r.returncode}, Meldung: {r.stderr.strip()[:120]}")
            if r.returncode == 0 or schlecht:
                print(f"Fremdes Ziel wurde nicht blockiert: {schlecht}")
                fehler += 1
    finally:
        attrappe.terminate()
    if fehler:
        sys.exit(f"Nachweis gescheitert ({fehler} Fehler).")
    print("Nachweis bestanden: nur Loopback, fremde Ziele werden abgelehnt.")


if __name__ == "__main__":
    main()
