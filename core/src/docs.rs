//! Texte aus Dateien: .txt, .docx (ZIP mit XML, ohne Zusatzpaket) und .pdf.
//!
//! Der Word-Leser geht wie Word selbst vor: jeder Absatz (`w:p`) eine Zeile, Tabulatoren als Tab, weiche Umbrüche
//! (`w:br`, `w:cr`) als Zeilenumbruch. Textfelder (`w:txbxContent`) kommen als eigene Absätze nach dem Absatz, in
//! dem sie verankert sind, und nur einmal: Die Ersatzdarstellung für alte Word-Versionen (`mc:Fallback`) wird
//! übersprungen. Feldbefehle (`w:instrText`, etwa beim Inhaltsverzeichnis) und gelöschter Text bleiben draußen,
//! Tabstopp-Definitionen (`w:tabs`) zählen nicht als Tabulator.

use std::io::Read;
use std::path::Path;

use quick_xml::events::Event;

use crate::py;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentError(pub String);

impl std::fmt::Display for DocumentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn basename(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Text aus dem XML von `word/document.xml`.
pub fn docx_xml_text(xml: &str) -> Result<String, String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut lines: Vec<String> = Vec::new();
    let mut open: Vec<usize> = Vec::new(); // offene Absätze: Index in lines
    let mut in_text = 0usize; // innerhalb von w:t
    let mut skip = 0usize; // innerhalb von mc:Fallback
    let mut in_tabs = 0usize; // innerhalb von w:tabs (Tabstopp-Definitionen)
    let push = |lines: &mut Vec<String>, open: &[usize], s: &str| {
        if let Some(&i) = open.last() {
            lines[i].push_str(s);
        }
    };
    loop {
        let event = reader.read_event().map_err(|e| e.to_string())?;
        match event {
            Event::Start(e) => {
                let qname = e.name();
                let name: &str = qname.as_ref();
                if skip > 0 {
                    if name == "mc:Fallback" {
                        skip += 1;
                    }
                    continue;
                }
                match name {
                    "mc:Fallback" => skip += 1,
                    "w:p" => {
                        lines.push(String::new());
                        open.push(lines.len() - 1);
                    }
                    "w:t" => in_text += 1,
                    "w:tabs" => in_tabs += 1,
                    _ => {}
                }
            }
            Event::Empty(e) => {
                if skip > 0 {
                    continue;
                }
                match e.name().as_ref() {
                    "w:p" => lines.push(String::new()),
                    "w:tab" if in_tabs == 0 => push(&mut lines, &open, "\t"),
                    "w:br" | "w:cr" => push(&mut lines, &open, "\n"),
                    "w:noBreakHyphen" => push(&mut lines, &open, "-"),
                    _ => {}
                }
            }
            Event::End(e) => {
                let qname = e.name();
                let name: &str = qname.as_ref();
                if skip > 0 {
                    if name == "mc:Fallback" {
                        skip -= 1;
                    }
                    continue;
                }
                match name {
                    "w:p" => {
                        open.pop();
                    }
                    "w:t" => in_text = in_text.saturating_sub(1),
                    "w:tabs" => in_tabs = in_tabs.saturating_sub(1),
                    _ => {}
                }
            }
            Event::Text(t) if in_text > 0 && skip == 0 => {
                let s = t.xml10_content();
                push(&mut lines, &open, &s);
            }
            Event::CData(t) if in_text > 0 && skip == 0 => {
                let s = t.into_inner();
                push(&mut lines, &open, &s);
            }
            Event::GeneralRef(r) if in_text > 0 && skip == 0 => {
                let s = match r.resolve_char_ref().map_err(|e| e.to_string())? {
                    Some(c) => c.to_string(),
                    None => match r.into_inner().as_ref() {
                        "amp" => "&".into(),
                        "lt" => "<".into(),
                        "gt" => ">".into(),
                        "quot" => "\"".into(),
                        "apos" => "'".into(),
                        other => format!("&{other};"),
                    },
                };
                push(&mut lines, &open, &s);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(py::strip(&lines.join("\n")).to_string())
}

pub fn read_docx(path: &Path) -> Result<String, DocumentError> {
    let fail = |e: String| {
        DocumentError(format!(
            "{} ist keine lesbare Word-Datei ({e}).",
            basename(path)
        ))
    };
    let file = std::fs::File::open(path).map_err(|e| fail(e.to_string()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| fail(e.to_string()))?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .map_err(|e| fail(e.to_string()))?
        .read_to_string(&mut xml)
        .map_err(|e| fail(e.to_string()))?;
    docx_xml_text(&xml).map_err(fail)
}

/// Führt `f` aus und macht aus einer Panik der PDF-Bibliothek einen Fehler, ohne Meldung auf der Konsole.
fn quiet<T>(f: impl FnOnce() -> T) -> Option<T> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok();
    std::panic::set_hook(hook);
    result
}

/// Liest ein PDF Seite für Seite. Eine defekte Seite (kaputter Inhaltsstrom, exotische Schrift) wird übersprungen,
/// statt das ganze Dokument scheitern zu lassen. Gibt den Text und die Zahl der übersprungenen Seiten zurück.
pub fn read_pdf_pages(bytes: &[u8]) -> Result<(Vec<String>, usize), String> {
    use pdf_extract::{output_doc_page, Document, PlainTextOutput};
    let doc = match quiet(|| Document::load_mem(bytes)) {
        Some(Ok(d)) => d,
        Some(Err(e)) => return Err(e.to_string()),
        None => return Err("unbekanntes PDF-Format".into()),
    };
    let mut doc = doc;
    if doc.is_encrypted() && doc.decrypt("").is_err() {
        return Err("die Datei ist mit einem Passwort geschützt".into());
    }
    let numbers: Vec<u32> = doc.get_pages().keys().copied().collect();
    let (mut pages, mut skipped) = (Vec::with_capacity(numbers.len()), 0);
    for n in numbers {
        let page = quiet(|| {
            let mut text = String::new();
            let mut out = PlainTextOutput::new(&mut text);
            output_doc_page(&doc, &mut out, n).map(|_| text)
        });
        match page {
            Some(Ok(t)) => pages.push(t),
            _ => skipped += 1,
        }
    }
    Ok((pages, skipped))
}

pub fn read_pdf(path: &Path) -> Result<String, DocumentError> {
    let name = basename(path);
    let bytes = std::fs::read(path)
        .map_err(|e| DocumentError(format!("{name} ließ sich nicht lesen ({e}).")))?;
    let (pages, _skipped) = read_pdf_pages(&bytes)
        .map_err(|e| DocumentError(format!("{name} ließ sich nicht lesen ({e}).")))?;
    let text = pages.join("\n");
    if py::strip(&text).is_empty() {
        return Err(DocumentError(format!(
            "In {name} ist kein Text gefunden worden, vermutlich ein Scan."
        )));
    }
    Ok(text)
}

/// Text aus .txt, .docx oder .pdf.
pub fn read_document(path: &Path) -> Result<String, DocumentError> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "docx" => read_docx(path),
        "pdf" => read_pdf(path),
        "txt" | "md" | "" => std::fs::read(path)
            .map(|raw| crate::store::decode_text(&raw))
            .map_err(|e| DocumentError(format!("{} ließ sich nicht lesen ({e}).", basename(path)))),
        _ => Err(DocumentError(format!(
            "{}: Dieses Format kann die App nicht lesen (nur .txt, .docx, .pdf).",
            basename(path)
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006""#;

    #[test]
    fn absaetze_tabs_und_umbrueche() {
        let xml = format!(
            r#"<w:document {W}><w:body>
            <w:p><w:pPr><w:tabs><w:tab w:val="left" w:pos="720"/></w:tabs></w:pPr><w:r><w:t>Eins</w:t><w:tab/><w:t>Zwei &amp; drei</w:t></w:r></w:p>
            <w:p><w:r><w:t xml:space="preserve">Gemeinsam.</w:t><w:br w:type="page"/><w:t>1 Einleitung</w:t></w:r></w:p>
            <w:p><w:r><w:fldChar w:fldCharType="begin"/><w:instrText>TOC \o "1-3"</w:instrText><w:t>Inhalt</w:t></w:r></w:p>
            <w:p/>
            </w:body></w:document>"#
        );
        assert_eq!(
            docx_xml_text(&xml).unwrap(),
            "Eins\tZwei & drei\nGemeinsam.\n1 Einleitung\nInhalt"
        );
    }

    #[test]
    fn textfelder_nur_einmal() {
        let xml = format!(
            r#"<w:document {W}><w:body><w:p><w:r><w:t>Vor dem Feld</w:t></w:r><w:r><mc:AlternateContent>
            <mc:Choice Requires="wps"><w:drawing><w:txbxContent><w:p><w:r><w:t>Im Textfeld</w:t></w:r></w:p></w:txbxContent></w:drawing></mc:Choice>
            <mc:Fallback><w:pict><w:txbxContent><w:p><w:r><w:t>Im Textfeld</w:t></w:r></w:p></w:txbxContent></w:pict></mc:Fallback>
            </mc:AlternateContent></w:r><w:r><w:t> danach.</w:t></w:r></w:p></w:body></w:document>"#
        );
        assert_eq!(
            docx_xml_text(&xml).unwrap(),
            "Vor dem Feld danach.\nIm Textfeld"
        );
    }
}
