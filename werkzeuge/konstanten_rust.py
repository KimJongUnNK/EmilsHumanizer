"""Erzeugt core/src/consts.rs aus humanizer.py: Prompts, Listen und alle Muster Zeichen für Zeichen.

Abgeschrieben wird hier nichts von Hand, damit kein Tippfehler den Port vom Original trennt.
Aufruf:  python werkzeuge/konstanten_rust.py
"""
import os
import re
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path.insert(0, os.path.join(ROOT, "referenz"))
import humanizer as h  # noqa: E402


def lit(s: str) -> str:
    out = []
    for ch in s:
        if ch == "\\":
            out.append("\\\\")
        elif ch == '"':
            out.append('\\"')
        elif ch == "\n":
            out.append("\\n")
        elif ch == "\t":
            out.append("\\t")
        elif ord(ch) < 32 or 0x7f <= ord(ch) < 0xa0:
            out.append("\\u{%x}" % ord(ch))
        else:
            out.append(ch)
    return '"' + "".join(out) + '"'


def strs(items) -> str:
    return "&[" + ", ".join(lit(i) for i in items) + "]"


def pattern(name: str, rx: re.Pattern) -> str:
    flag = ", i" if rx.flags & re.I else ""
    return f"crate::re!({name}, {lit(rx.pattern)}{flag});"


lines = ["//! Erzeugt von werkzeuge/konstanten_rust.py aus humanizer.py. Nicht von Hand ändern.", "#![allow(dead_code)]", ""]
for name in ("REPO", "PREFERRED_MODEL", "SYSTEM", "EXAMPLES_INTRO", "REPAIR_SYSTEM", "MONTHS", "ORDINAL_NOUNS", "UNITS",
             "BG", "PANEL", "FG", "MUTED", "ACCENT", "ADDED", "REMOVED", "GOOD"):
    lines.append(f"pub const {name}: &str = {lit(getattr(h, name))};")
lines.append(f"pub const OLLAMA_CONTEXT: u32 = {h.OLLAMA_CONTEXT};")
lines.append(f"pub const STYLE_SOURCES: &[&str] = {strs(h.STYLE_SOURCES)};")
lines.append("pub const STYLES: &[(&str, &str)] = &[" + ", ".join(f"({lit(k)}, {lit(v)})" for k, v in h.STYLES.items()) + "];")
lines.append("pub const STYLE_GROUPS: &[(&str, &[&str])] = &[" +
             ", ".join(f"({lit(k)}, {strs(v)})" for k, v in h.STYLE_GROUPS.items()) + "];")
lines.append(f"pub const AI_TELLS: &[&str] = {strs(h.AI_TELLS)};")
lines.append("pub const CATALOG: &[(&str, f64, u32, u32, &str)] = &[" +
             ", ".join(f"({lit(n)}, {float(s)!r}, {v}, {r}, {lit(t)})" for n, s, v, r, t in h.CATALOG) + "];")
lines.append("pub const NUMBER_WORDS: &[(&str, &str)] = &[" +
             ", ".join(f"({lit(k)}, {lit(v)})" for k, v in h.NUMBER_WORDS.items()) + "];")
lines.append("pub const SAME_UNIT: &[(&str, &str)] = &[" +
             ", ".join(f"({lit(k)}, {lit(v)})" for k, v in h.SAME_UNIT.items()) + "];")
lines.append(f"pub const STOPWORDS: &[&str] = {strs(sorted(h.STOPWORDS))};")
lines.append("pub const CONNECTORS: &[(&str, &[&str])] = &[" +
             ", ".join(f"({lit(k)}, {strs(v)})" for k, v in h.CONNECTORS.items()) + "];")
lines.append(f"pub const GENERIC_NOUNS: &[&str] = {strs(sorted(h.GENERIC_NOUNS))};")
lines.append("pub const HEDGE_GROUPS: &[(&str, &[&str])] = &[" +
             ", ".join(f"({lit(k)}, {strs(v)})" for k, v in h.HEDGE_GROUPS) + "];")
lines.append(f"pub const VERDICT_STEMS: &[&str] = {strs(h.VERDICT_STEMS)};")
lines.append(f"pub const STOCK_STEMS: &[&str] = {strs(h.STOCK_STEMS)};")
lines.append(f"pub const COMMA_SKIP: &[&str] = {strs(sorted(h._CommaSplice.SKIP))};")
lines.append("pub const HABIT_NAMES: &[&str] = " + strs([n for _, n in h.HABITS]) + ";")
lines.append("")
for name, value in sorted(vars(h).items()):
    if isinstance(value, re.Pattern):
        lines.append(pattern(name, value))
lines.append(pattern("COMMA_AFTER", h._CommaSplice.AFTER))
lines.append(pattern("COMMA_VERB", h._CommaSplice.VERB))
habit_patterns = [p for p, _ in h.HABITS if isinstance(p, re.Pattern)]
lines.append("pub static HABIT_PATTERNS: std::sync::LazyLock<Vec<crate::rx::Re>> = std::sync::LazyLock::new(|| vec![" +
             ", ".join(f"crate::rx::Re::new({lit(p.pattern)})" for p in habit_patterns) + "]);")
lines.append("pub static STOCK_PATTERNS: std::sync::LazyLock<Vec<crate::rx::Re>> = std::sync::LazyLock::new(|| vec![" +
             ", ".join(f"crate::rx::Re::new({lit(p.pattern)})" for p, _ in h.STOCK_WORDS) + "]);")
out = os.path.join(ROOT, "core", "src", "consts.rs")
with open(out, "w", encoding="utf-8") as f:
    f.write("\n".join(lines) + "\n")
print(out, len(lines), "Zeilen")
