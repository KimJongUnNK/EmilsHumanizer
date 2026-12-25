//! Formate, die Python anders schreibt als Rust: `json.dumps`, `repr`, `float.__repr__`, Dateien im Textmodus und die
//! Teile von `random.Random`, die der Kern nicht braucht.

use std::io;
use std::path::Path;

use humanizer_core::mt::PyRandom;
use serde_json::ser::{Formatter, PrettyFormatter, Serializer};
use serde_json::Value;

humanizer_core::re!(NICHT_DRUCKBAR, r"[\p{C}\p{Z}]");

/// `repr(x)` einer Kommazahl.
pub fn zahl(x: f64) -> String {
    if !x.is_finite() {
        return if x.is_nan() {
            "nan".into()
        } else if x > 0.0 {
            "inf".into()
        } else {
            "-inf".into()
        };
    }
    let wissenschaftlich = format!("{x:e}");
    let (ziffern, hoch) = wissenschaftlich.split_once('e').unwrap_or(("0", "0"));
    let hoch: i32 = hoch.parse().unwrap_or(0);
    if x != 0.0 && !(-4..16).contains(&hoch) {
        let zeichen = if hoch < 0 { '-' } else { '+' };
        return format!("{ziffern}e{zeichen}{:02}", hoch.abs());
    }
    let s = format!("{x}");
    if s.contains('.') {
        s
    } else {
        s + ".0"
    }
}

/// `repr(s)` einer Zeichenkette: einfache Anführungszeichen, solange das geht, und nicht druckbare Zeichen als Code.
pub fn repr(s: &str) -> String {
    let rand = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(rand);
    let mut puffer = [0u8; 4];
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ' '..='~' => {
                if c == rand {
                    out.push('\\');
                }
                out.push(c);
            }
            _ if c.is_alphanumeric() || !NICHT_DRUCKBAR.is_match(c.encode_utf8(&mut puffer)) => {
                out.push(c)
            }
            _ => {
                let n = c as u32;
                out.push_str(&match n {
                    0..=0xff => format!("\\x{n:02x}"),
                    0x100..=0xffff => format!("\\u{n:04x}"),
                    _ => format!("\\U{n:08x}"),
                });
            }
        }
    }
    out.push(rand);
    out
}

/// `str(x)` eines JSON-Werts, wie ihn ein f-String ausgibt. Für Zeichenketten in Listen gilt [`repr`].
pub fn repr_wert(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) if n.is_f64() => zahl(n.as_f64().unwrap_or_default()),
        Value::Number(n) => n.to_string(),
        Value::String(s) => repr(s),
        Value::Array(a) => {
            let teile: Vec<String> = a.iter().map(repr_wert).collect();
            format!("[{}]", teile.join(", "))
        }
        Value::Object(o) => {
            let teile: Vec<String> = o
                .iter()
                .map(|(k, v)| format!("{}: {}", repr(k), repr_wert(v)))
                .collect();
            format!("{{{}}}", teile.join(", "))
        }
    }
}

/// Eine Zeile wie `json.dumps(v)`: Leerzeichen nach Komma und Doppelpunkt.
struct Zeile;

impl Formatter for Zeile {
    fn write_f64<W: ?Sized + io::Write>(&mut self, w: &mut W, x: f64) -> io::Result<()> {
        w.write_all(zahl(x).as_bytes())
    }
    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        w: &mut W,
        erster: bool,
    ) -> io::Result<()> {
        w.write_all(if erster { b"" } else { b", " })
    }
    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        w: &mut W,
        erster: bool,
    ) -> io::Result<()> {
        w.write_all(if erster { b"" } else { b", " })
    }
    fn begin_object_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b": ")
    }
}

/// `json.dumps(v, indent=n)`; eingerückt schreibt serde_json schon genauso, nur Kommazahlen nicht.
struct Eingerueckt<'a>(PrettyFormatter<'a>);

impl Formatter for Eingerueckt<'_> {
    fn write_f64<W: ?Sized + io::Write>(&mut self, w: &mut W, x: f64) -> io::Result<()> {
        w.write_all(zahl(x).as_bytes())
    }
    fn begin_array<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.begin_array(w)
    }
    fn end_array<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_array(w)
    }
    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        w: &mut W,
        erster: bool,
    ) -> io::Result<()> {
        self.0.begin_array_value(w, erster)
    }
    fn end_array_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_array_value(w)
    }
    fn begin_object<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.begin_object(w)
    }
    fn end_object<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_object(w)
    }
    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        w: &mut W,
        erster: bool,
    ) -> io::Result<()> {
        self.0.begin_object_key(w, erster)
    }
    fn begin_object_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.begin_object_value(w)
    }
    fn end_object_value<W: ?Sized + io::Write>(&mut self, w: &mut W) -> io::Result<()> {
        self.0.end_object_value(w)
    }
}

fn schreiben(v: &Value, f: impl Formatter) -> String {
    let mut out = Vec::new();
    let mut s = Serializer::with_formatter(&mut out, f);
    serde::Serialize::serialize(v, &mut s).expect("JSON-Werte lassen sich immer schreiben");
    String::from_utf8(out).expect("serde_json schreibt UTF-8")
}

/// `json.dumps(v, ensure_ascii=False)`.
pub fn json(v: &Value) -> String {
    schreiben(v, Zeile)
}

/// `json.dumps(v)`: alles außerhalb von ASCII als `\uXXXX`.
pub fn json_ascii(v: &Value) -> String {
    let mut out = String::new();
    for c in json(v).chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            for n in c.encode_utf16(&mut [0; 2]) {
                out.push_str(&format!("\\u{n:04x}"));
            }
        }
    }
    out
}

/// `json.dumps(v, ensure_ascii=False, indent=n)`.
pub fn json_eingerueckt(v: &Value, n: usize) -> String {
    let leer = " ".repeat(n);
    schreiben(
        v,
        Eingerueckt(PrettyFormatter::with_indent(leer.as_bytes())),
    )
}

/// `open(pfad, encoding="utf-8").read()`: Zeilenenden werden zu `\n`.
pub fn lesen(pfad: &Path) -> io::Result<String> {
    let s = std::fs::read_to_string(pfad)?;
    Ok(if s.contains('\r') {
        s.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        s
    })
}

/// JSON-Zeilen einer Datei; leere Zeilen zählen nicht.
pub fn json_zeilen(pfad: &Path) -> Result<Vec<Value>, String> {
    let text = lesen(pfad).map_err(|e| format!("{}: {e}", pfad.display()))?;
    text.split('\n')
        .enumerate()
        .filter(|(_, z)| !z.trim().is_empty())
        .map(|(i, z)| {
            serde_json::from_str(z).map_err(|e| format!("{}, Zeile {}: {e}", pfad.display(), i + 1))
        })
        .collect()
}

/// `rng.random()`: 53 Bit aus zwei Ziehungen.
pub fn random(rng: &mut PyRandom) -> f64 {
    let a = (rng.genrand_u32() >> 5) as f64;
    let b = (rng.genrand_u32() >> 6) as f64;
    (a * 67108864.0 + b) * (1.0 / 9007199254740992.0)
}

/// `rng.choice(liste)`; die Liste darf nicht leer sein.
pub fn choice<'a, T>(rng: &mut PyRandom, liste: &'a [T]) -> &'a T {
    &liste[rng.randbelow(liste.len() as u64) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn zahlen_wie_repr() {
        for (x, s) in [
            (0.0, "0.0"),
            (2.0, "2.0"),
            (0.1, "0.1"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (1.5e-7, "1.5e-07"),
            (123456789012345680.0, "1.2345678901234568e+17"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (-0.35, "-0.35"),
        ] {
            assert_eq!(zahl(x), s);
        }
    }

    #[test]
    fn zeichenketten_wie_repr() {
        assert_eq!(repr("Größe ⟦Qa⟧ „x“"), "'Größe ⟦Qa⟧ „x“'");
        assert_eq!(repr("it's"), "\"it's\"");
        assert_eq!(repr("it's \"so\""), "'it\\'s \"so\"'");
        assert_eq!(
            repr("a\\b\n\t\r\x01\x7f\u{a0}\u{ad}\u{202f}\u{feff}\u{378}\u{f0000}"),
            "'a\\\\b\\n\\t\\r\\x01\\x7f\\xa0\\xad\\u202f\\ufeff\\u0378\\U000f0000'"
        );
        assert_eq!(repr("e\u{301} 😀 ²"), "'e\u{301} 😀 ²'");
        assert_eq!(
            repr_wert(&json!([1, 0.5, true, null, "a"])),
            "[1, 0.5, True, None, 'a']"
        );
    }

    #[test]
    fn json_wie_python() {
        let v = json!({"b": [1, 2.0, "ä\"\n\u{1}"], "a": {}, "c": [], "d": 1e-7, "e": "😀"});
        assert_eq!(
            json(&v),
            "{\"b\": [1, 2.0, \"ä\\\"\\n\\u0001\"], \"a\": {}, \"c\": [], \"d\": 1e-07, \"e\": \"😀\"}"
        );
        assert!(
            json_ascii(&v).contains("\\u00e4") && json_ascii(&v).ends_with("\"\\ud83d\\ude00\"}")
        );
        assert_eq!(
            json_eingerueckt(&json!({"a": [1, 0.5], "b": {}, "c": []}), 1),
            "{\n \"a\": [\n  1,\n  0.5\n ],\n \"b\": {},\n \"c\": []\n}"
        );
    }

    #[test]
    fn zufall_wie_python() {
        // r = random.Random(11); r.random(), r.random(), r.choice(range(10)), r.choice(range(1000))
        let mut r = PyRandom::new(11);
        assert_eq!(random(&mut r), 0.4523795535098186);
        assert_eq!(random(&mut r), 0.559772386080496);
        let zahlen: Vec<usize> = (0..1000).collect();
        assert_eq!(*choice(&mut r, &zahlen[..10]), 7);
        assert_eq!(*choice(&mut r, &zahlen), 462);
    }
}
