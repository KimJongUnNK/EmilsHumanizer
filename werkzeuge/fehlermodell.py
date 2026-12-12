"""Deterministisches Ersatz-"Modell" für Aufnahme und Wiedergabe der Pipeline.

Es antwortet auf jede Anfrage der App so, wie ein schwaches lokales Modell antworten würde, nur reproduzierbar: Es stellt
Sätze um, baut Floskeln ein, verdoppelt Sätze, verändert Platzhalter ("[Qa]", "(vgl. ⟦Qa⟧)"), lässt Zahlen weg, erfindet
welche oder schreibt Meta-Sätze ("laut Vorlage"). Welcher Fehler kommt, hängt nur vom Hash der Anfrage ab. So läuft
jeder Reparaturpfad der App, und Python und Rust müssen dieselben Anfragen in derselben Reihenfolge stellen.
"""
import hashlib
import re

TELLS = ["Darüber hinaus", "Des Weiteren", "Zudem", "Letztendlich", "Außerdem"]


def _h(text: str, salt: str = "") -> int:
    return int(hashlib.sha256((salt + text).encode("utf-8")).hexdigest(), 16)


def _split(text: str) -> list[str]:
    return [s for s in re.split(r"(?<=[.!?])\s+", text.strip()) if s]


def _rotate(sentence: str, n: int) -> str:
    """Stellt einen Satz grob um: ein Satzteil nach vorn, ein Wort getauscht."""
    words = sentence.rstrip(".!?").split()
    if len(words) < 6:
        return sentence
    cut = 2 + n % (len(words) - 3)
    head, tail = words[:cut], words[cut:]
    out = tail + head
    first = out[0]
    if not re.match(r"⟦", first):
        out[0] = first[:1].upper() + first[1:]
    for i, w in enumerate(out[1:], start=1):
        if w[:1].isupper() and i < len(out) and w in head[:1] and not w.startswith("⟦"):
            out[i] = w[:1].lower() + w[1:] if w.lower() in ("der", "die", "das", "ein", "eine", "es", "sie", "er") else w
    return " ".join(out) + "."


def paragraph_answer(paragraph: str, plan_count: int, key: int) -> str:
    parts = _split(paragraph)
    if not parts:
        return paragraph
    kind = key % 11
    out = list(parts)
    if kind == 0:  # sauber umgestellt
        out = [_rotate(s, key >> 4) for s in parts]
    elif kind == 1:  # Floskel und Verknüpfung
        out = [_rotate(s, key >> 5) for s in parts]
        out[0] = TELLS[(key >> 8) % len(TELLS)] + " " + out[0][:1].lower() + out[0][1:]
        if len(out) > 1:
            out[1] = out[1].rstrip(".") + ", obwohl das selten gesagt wird."
    elif kind == 2:  # Satz verdoppelt
        out = parts + [parts[(key >> 6) % len(parts)]]
    elif kind == 3:  # Platzhalter verändert
        text = " ".join(parts)
        text = re.sub(r"⟦Q([a-z]+)⟧", lambda m: "(vgl. ⟦Q" + m.group(1) + "⟧)" if (key >> 7) % 2 else "[Q" + m.group(1) + "]",
                      text, count=1)
        return text
    elif kind == 4:  # Zahl weggelassen
        text = " ".join(_rotate(s, key >> 3) for s in parts)
        return re.sub(r"\b\d+(?:[.,]\d+)?\s?%?", "viele", text, count=1)
    elif kind == 5:  # Zahl erfunden
        out = list(parts)
        out[-1] = out[-1].rstrip(".") + " seit 2019."
    elif kind == 6:  # Meta-Satz
        out = list(parts) + ["Die Vorlage nennt dazu keine weiteren Platzhalter."]
    elif kind == 7:  # Sätze zusammengelegt
        if len(parts) >= 2:
            out = [parts[0].rstrip(".") + ", und " + parts[1][:1].lower() + parts[1][1:]] + parts[2:]
    elif kind == 8:  # Erfundener Satz ohne Grundlage
        out = [_rotate(s, key >> 9) for s in parts] + ["Das gilt für alle Bereiche der modernen Gesellschaft gleichermaßen."]
    elif kind == 9:  # Zeilenumbrüche und Quellenklammer
        return "\n".join(parts) + ("\n" if key % 2 else "")
    else:  # fast wörtlich
        out = list(parts)
    return " ".join(out)


def answer(messages: list[dict]) -> str:
    """Antwort auf eine /api/chat-Anfrage der App."""
    user = messages[-1]["content"]
    # Feste Feldreihenfolge: Rust (serde) schickt "content" vor "role", Python umgekehrt. Der Hash darf davon nicht abhängen.
    key = _h(repr([{"role": m["role"], "content": m["content"]} for m in messages]))
    if user.startswith("Formuliere diesen Satz neu."):
        sentence = user.rsplit("\n\nSatz: ", 1)[-1]
        kind = key % 6
        if kind == 0:
            return "Neuer Satz: " + _rotate(sentence, key >> 3)
        if kind == 1:
            return "„" + _rotate(sentence, key >> 4) + "“"
        if kind == 2:
            return sentence.replace("Darüber hinaus", "Außerdem").replace("wichtig", "nötig")
        if kind == 3:
            return _rotate(sentence, key >> 5) + "; 2015; 67."
        if kind == 4:
            return "Das ist kein Satz."
        return _rotate(sentence, key >> 6)
    if user.startswith("Teile diesen Satz"):
        sentence = user.rsplit("\n\nSatz: ", 1)[-1]
        words = sentence.split()
        if len(words) < 10 or key % 3 == 0:
            return sentence
        cut = 4 + key % 4
        first = " ".join(words[:cut]).rstrip(",") + "."
        rest = " ".join(words[cut:])
        return first + " " + "Das " + rest[:1].lower() + rest[1:]
    if user.startswith("Verbinde diese zwei Sätze"):
        pair = user.rsplit("\n\nSätze: ", 1)[-1]
        parts = _split(pair)
        if len(parts) < 2 or key % 4 == 0:
            return pair
        return parts[0].rstrip(".") + ", und " + parts[1][:1].lower() + parts[1][1:]
    if user.startswith("Das passt noch nicht"):
        first = next(m["content"] for m in messages if m["role"] == "user")
        paragraph = first.rsplit("Absatz:\n", 1)[-1]
        return paragraph_answer(paragraph, 0, key >> 2)
    paragraph = user.rsplit("Absatz:\n", 1)[-1]
    count = len(re.findall(r"^Satz \d+:", user, re.M))
    return paragraph_answer(paragraph, count, key)
