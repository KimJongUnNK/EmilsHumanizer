//! Word rein, Word raus: schreibt umgeschriebene Absätze zurück in eine Kopie der Original-.docx.
//!
//! Nur Absätze, die die App wirklich umgeschrieben hat, werden angefasst. Alles andere bleibt Byte für Byte
//! gleich: Formatvorlagen, Überschriften, Verzeichnisse, Tabellenaufbau, Bilder, Kopf- und Fußzeilen, Fußnoten,
//! Seitenränder. In einem umgeschriebenen Absatz bleiben die Absatzformatierung (`w:pPr`) und die Zeichenformatierung
//! des ersten Textstücks erhalten; Hervorhebungen einzelner Wörter (fett, kursiv) gehen in diesem Absatz verloren,
//! weil die Sätze neu gebaut sind. Bilder, Textfelder, Fußnotenzeichen und Textmarken im Absatz bleiben, rücken aber
//! an den Anfang oder das Ende des Absatzes. Felder (etwa Zitierfelder von Zotero oder Citavi) werden in
//! umgeschriebenen Absätzen zu festem Text.
//!
//! Zuordnung: Die App liest eine .docx als Folge von Absätzen (siehe [`crate::docs::docx_xml_text`]) und fasst
//! Zeilen zu Textblöcken zusammen. Zu jedem umgeschriebenen Block sucht diese Datei die Absätze (bzw. die durch
//! weiche Umbrüche getrennten Stücke eines Absatzes), deren Text zusammen genau dem Original des Blocks entspricht.
//! Wurde der Text im Eingabefeld vor dem Umschreiben von Hand geändert, findet sich der Block nicht; er bleibt dann
//! in der Word-Datei unverändert und wird gezählt.

use std::io::{Read, Write};
use std::path::Path;

use quick_xml::events::Event;

use crate::docs::DocumentError;

/// Ergebnis: wie viele Blöcke in der Word-Datei ersetzt wurden und wie viele sich nicht zuordnen ließen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DocxReport {
    pub replaced: usize,
    pub unmatched: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    PPr,
    Text,
    Keep,
}

#[derive(Debug)]
struct Child {
    start: usize,
    end: usize,
    kind: Kind,
}

#[derive(Debug, Default)]
struct Unit {
    start: usize,
    end: usize,
    open_end: usize,
    children: Vec<Child>,
    /// Text des Absatzes, an weichen Umbrüchen geteilt.
    segs: Vec<String>,
    /// Zu jedem Stück ab dem zweiten: das Umbruch-Element davor, wie im Original.
    brs: Vec<String>,
    /// Zeichenformatierung für den neuen Text: die des Textstücks mit den meisten Zeichen.
    rpr: Option<(usize, usize)>,
    /// Alle Textstücke (`w:r`): Lage ihres `w:rPr` und Zahl ihrer Zeichen.
    runs: Vec<(Option<(usize, usize)>, usize)>,
    /// Neuer Text je Stück: None = unverändert, Some("") = gelöscht.
    new: Vec<Option<String>>,
}

impl Unit {
    fn changed(&self) -> bool {
        self.new.iter().any(|n| n.is_some())
    }
}

/// Leerraum zusammenfassen, für den Textvergleich.
fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Findet alle Absätze im Haupttext (auch in Tabellen), nicht die in Textfeldern.
fn units(xml: &str) -> Result<Vec<Unit>, String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut out: Vec<Unit> = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut cur: Option<Unit> = None;
    let mut unit_depth = 0usize;
    let mut child_start = 0usize;
    let mut child_text = false;
    let mut child_special = false;
    let (mut skip, mut txbx, mut in_t, mut in_tabs) = (0usize, 0usize, 0usize, 0usize);
    let mut child_name = String::new();
    loop {
        let pos = reader.buffer_position() as usize;
        let event = reader.read_event().map_err(|e| e.to_string())?;
        let after = reader.buffer_position() as usize;
        match event {
            Event::Start(e) => {
                let qname = e.name();
                let name: String = AsRef::<str>::as_ref(&qname).to_string();
                let direct = cur.is_some() && stack.len() == unit_depth;
                if direct {
                    child_start = pos;
                    child_text = false;
                    child_special = false;
                    child_name = name.clone();
                }
                match name.as_str() {
                    "mc:Fallback" => skip += 1,
                    "w:txbxContent" => txbx += 1,
                    "w:p" if cur.is_none() && skip == 0 && txbx == 0 => {
                        cur = Some(Unit {
                            start: pos,
                            open_end: after,
                            segs: vec![String::new()],
                            ..Default::default()
                        });
                        stack.push(name);
                        unit_depth = stack.len();
                        continue;
                    }
                    "w:t" if skip == 0 && txbx == 0 => in_t += 1,
                    "w:tabs" => in_tabs += 1,
                    "w:instrText" | "w:fldChar" | "w:fldSimple" | "w:hyperlink" | "w:smartTag" => {
                        child_text = true
                    }
                    "w:drawing" | "w:pict" | "mc:AlternateContent" | "w:object" => {
                        child_special = true
                    }
                    "w:r" if skip == 0 && txbx == 0 && child_name != "w:pPr" => {
                        if let Some(u) = cur.as_mut() {
                            u.runs.push((None, 0));
                        }
                    }
                    "w:rPr"
                        if skip == 0 && txbx == 0 && stack.last().is_some_and(|t| t == "w:r") =>
                    {
                        if let Some(run) = cur.as_mut().and_then(|u| u.runs.last_mut()) {
                            run.0 = Some((pos, 0));
                        }
                    }
                    _ => {}
                }
                if name == "w:t" && skip == 0 && txbx == 0 {
                    child_text = true;
                }
                stack.push(name);
            }
            Event::Empty(e) => {
                let qname = e.name();
                let name: String = AsRef::<str>::as_ref(&qname).to_string();
                if name == "w:p" && cur.is_none() {
                    continue; // leerer Absatz: nichts umzuschreiben
                }
                let Some(u) = cur.as_mut() else { continue };
                let direct = stack.len() == unit_depth;
                if skip == 0 && txbx == 0 {
                    match name.as_str() {
                        "w:tab" if in_tabs == 0 => {
                            u.segs.last_mut().unwrap().push('\t');
                            child_text = true;
                        }
                        "w:br" | "w:cr" => {
                            u.segs.push(String::new());
                            u.brs.push(xml[pos..after].to_string());
                            child_text = true;
                        }
                        "w:noBreakHyphen" => {
                            u.segs.last_mut().unwrap().push('-');
                            child_text = true;
                        }
                        "w:fldChar" | "w:instrText" => child_text = true,
                        "w:footnoteReference" | "w:endnoteReference" | "w:drawing" | "w:object" => {
                            child_special = true
                        }
                        _ => {}
                    }
                }
                if direct {
                    let kind = if name == "w:pPr" {
                        Kind::PPr
                    } else if matches!(name.as_str(), "w:tab" | "w:br" | "w:cr") {
                        Kind::Text
                    } else {
                        Kind::Keep
                    };
                    u.children.push(Child {
                        start: pos,
                        end: after,
                        kind,
                    });
                }
            }
            Event::End(e) => {
                let qname = e.name();
                let name: String = AsRef::<str>::as_ref(&qname).to_string();
                stack.pop();
                match name.as_str() {
                    "mc:Fallback" => skip = skip.saturating_sub(1),
                    "w:txbxContent" => txbx = txbx.saturating_sub(1),
                    "w:t" if skip == 0 && txbx == 0 => in_t = in_t.saturating_sub(1),
                    "w:tabs" => in_tabs = in_tabs.saturating_sub(1),
                    "w:rPr" => {
                        if let Some(run) = cur.as_mut().and_then(|u| u.runs.last_mut()) {
                            if let Some((s, 0)) = run.0 {
                                run.0 = Some((s, after));
                            }
                        }
                    }
                    _ => {}
                }
                if let Some(u) = cur.as_mut() {
                    if name == "w:p" && stack.len() + 1 == unit_depth {
                        u.end = after;
                        u.new = vec![None; u.segs.len()];
                        out.push(cur.take().unwrap());
                        continue;
                    }
                    if stack.len() == unit_depth {
                        let kind = if child_name == "w:pPr" {
                            Kind::PPr
                        } else if child_text {
                            Kind::Text
                        } else {
                            Kind::Keep
                        };
                        let _ = child_special; // Sonderinhalt ohne Text bleibt als Keep erhalten
                        u.children.push(Child {
                            start: child_start,
                            end: after,
                            kind,
                        });
                    }
                }
            }
            Event::Text(t) if in_t > 0 && skip == 0 && txbx == 0 => {
                if let Some(u) = cur.as_mut() {
                    let t = t.xml10_content();
                    if let Some(run) = u.runs.last_mut() {
                        run.1 += t.chars().count();
                    }
                    u.segs.last_mut().unwrap().push_str(&t);
                }
            }
            Event::CData(t) if in_t > 0 && skip == 0 && txbx == 0 => {
                if let Some(u) = cur.as_mut() {
                    let raw = t.into_inner();
                    u.segs.last_mut().unwrap().push_str(&raw);
                }
            }
            Event::GeneralRef(r) if in_t > 0 && skip == 0 && txbx == 0 => {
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
                if let Some(u) = cur.as_mut() {
                    u.segs.last_mut().unwrap().push_str(&s);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    // Die Formatierung, die im Absatz überwiegt: ein fett gesetzter Einstieg soll nicht den ganzen Absatz fett machen.
    for u in &mut out {
        let mut best: Option<&(Option<(usize, usize)>, usize)> = None;
        for run in &u.runs {
            if run.1 > best.map_or(0, |b| b.1) {
                best = Some(run);
            }
        }
        u.rpr = best.and_then(|b| b.0).filter(|&(s, e)| {
            e > s
                && u.children
                    .iter()
                    .any(|c| c.kind == Kind::Text && c.start <= s && e <= c.end)
        });
    }
    Ok(out)
}

/// Ordnet die umgeschriebenen Blöcke den Absatzstücken zu. Gibt (ersetzt, nicht gefunden) zurück.
fn assign(units: &mut [Unit], blocks: &[(String, String)]) -> (usize, usize) {
    // Alle nicht leeren Stücke in Dokumentreihenfolge.
    let flat: Vec<(usize, usize, String)> = units
        .iter()
        .enumerate()
        .flat_map(|(ui, u)| {
            u.segs
                .iter()
                .enumerate()
                .map(move |(si, s)| (ui, si, norm(s)))
                .filter(|(_, _, s)| !s.is_empty())
        })
        .collect();
    let (mut replaced, mut unmatched, mut cursor) = (0, 0, 0usize);
    for (orig, new) in blocks {
        if norm(orig) == norm(new) {
            continue;
        }
        let target = norm(orig);
        if target.is_empty() {
            continue;
        }
        let mut found = None;
        'search: for start in cursor..flat.len() {
            if !target.starts_with(flat[start].2.as_str()) {
                continue;
            }
            let mut acc = String::new();
            for (end, item) in flat.iter().enumerate().skip(start) {
                if !acc.is_empty() {
                    acc.push(' ');
                }
                acc.push_str(&item.2);
                if acc == target {
                    found = Some((start, end));
                    break 'search;
                }
                if acc.len() >= target.len() || !target.starts_with(acc.as_str()) {
                    break;
                }
            }
        }
        match found {
            Some((start, end)) => {
                let text = norm(new);
                for (k, (ui, si, _)) in flat[start..=end].iter().enumerate() {
                    units[*ui].new[*si] = Some(if k == 0 { text.clone() } else { String::new() });
                }
                cursor = end + 1;
                replaced += 1;
            }
            None => unmatched += 1,
        }
    }
    (replaced, unmatched)
}

fn render(xml: &str, u: &Unit) -> String {
    let rpr = u.rpr.map(|(s, e)| &xml[s..e]).unwrap_or("");
    // Neue Stücke: geänderte Texte, unveränderte Stücke wie gehabt, gelöschte fallen samt Umbruch davor weg.
    let mut pieces: Vec<(Option<&str>, String)> = Vec::new(); // (Umbruch davor, Text)
    for (i, seg) in u.segs.iter().enumerate() {
        let text = match &u.new[i] {
            Some(t) if t.is_empty() => continue,
            Some(t) => t.clone(),
            None => seg.clone(),
        };
        let br = if i == 0 {
            None
        } else {
            Some(u.brs[i - 1].as_str())
        };
        pieces.push((br, text));
    }
    if let Some(first) = pieces.first_mut() {
        first.0 = None; // kein Umbruch am Absatzanfang
    }
    let mut runs = String::new();
    for (br, text) in &pieces {
        if let Some(br) = br {
            runs.push_str(&format!("<w:r>{rpr}{br}</w:r>"));
        }
        if text.is_empty() {
            continue;
        }
        runs.push_str("<w:r>");
        runs.push_str(rpr);
        for (k, part) in text.split('\t').enumerate() {
            if k > 0 {
                runs.push_str("<w:tab/>");
            }
            if !part.is_empty() {
                runs.push_str(&format!(r#"<w:t xml:space="preserve">{}</w:t>"#, esc(part)));
            }
        }
        runs.push_str("</w:r>");
    }
    let has_keep = u.children.iter().any(|c| c.kind == Kind::Keep);
    if runs.is_empty() && !has_keep {
        return String::new(); // ganz in einen anderen Absatz aufgegangen
    }
    let first_text = u.children.iter().position(|c| c.kind == Kind::Text);
    let mut out = String::from(&xml[u.start..u.open_end]);
    for c in u.children.iter().filter(|c| c.kind == Kind::PPr) {
        out.push_str(&xml[c.start..c.end]);
    }
    let mut placed = false;
    for (i, c) in u.children.iter().enumerate() {
        if c.kind == Kind::Keep {
            if !placed && first_text.is_some_and(|f| i > f) {
                out.push_str(&runs);
                placed = true;
            }
            out.push_str(&xml[c.start..c.end]);
        }
    }
    if !placed {
        out.push_str(&runs);
    }
    out.push_str("</w:p>");
    out
}

/// `word/document.xml` mit den umgeschriebenen Blöcken. `blocks` sind Paare (Original, neu) in Textreihenfolge.
pub fn rewrite_document_xml(
    xml: &str,
    blocks: &[(String, String)],
) -> Result<(String, DocxReport), String> {
    let mut list = units(xml)?;
    let (replaced, unmatched) = assign(&mut list, blocks);
    let mut out = String::with_capacity(xml.len() + 1024);
    let mut last = 0;
    for u in list.iter().filter(|u| u.changed()) {
        out.push_str(&xml[last..u.start]);
        out.push_str(&render(xml, u));
        last = u.end;
    }
    out.push_str(&xml[last..]);
    Ok((
        out,
        DocxReport {
            replaced,
            unmatched,
        },
    ))
}

/// Schreibt `dst` als Kopie von `src`, in der die umgeschriebenen Blöcke ersetzt sind. Alle anderen Teile der Datei
/// werden unverändert übernommen.
pub fn write_docx(
    src: &Path,
    dst: &Path,
    blocks: &[(String, String)],
) -> Result<DocxReport, DocumentError> {
    let fail = |e: String| DocumentError(format!("Word-Datei ließ sich nicht schreiben ({e})."));
    let bytes = std::fs::read(src).map_err(|e| fail(e.to_string()))?;
    let out = rewrite_docx_bytes(&bytes, blocks).map_err(fail)?;
    if src == dst {
        return Err(fail("Ziel und Original sind dieselbe Datei".into()));
    }
    std::fs::write(dst, out.0).map_err(|e| fail(e.to_string()))?;
    Ok(out.1)
}

/// Wie [`write_docx`], im Speicher.
pub fn rewrite_docx_bytes(
    bytes: &[u8],
    blocks: &[(String, String)],
) -> Result<(Vec<u8>, DocxReport), String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .map_err(|e| e.to_string())?
        .read_to_string(&mut xml)
        .map_err(|e| e.to_string())?;
    let (new_xml, report) = rewrite_document_xml(&xml, blocks)?;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut buf);
        for i in 0..zip.len() {
            let file = zip.by_index_raw(i).map_err(|e| e.to_string())?;
            let name = file.name().map_err(|e| e.to_string())?.to_string();
            if name == "word/document.xml" {
                drop(file);
                let opts = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated);
                w.start_file(name, opts).map_err(|e| e.to_string())?;
                w.write_all(new_xml.as_bytes()).map_err(|e| e.to_string())?;
            } else {
                w.raw_copy_file(file).map_err(|e| e.to_string())?;
            }
        }
        w.finish().map_err(|e| e.to_string())?;
    }
    Ok((buf.into_inner(), report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::docx_xml_text;

    const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006""#;

    fn doc(body: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W}><w:body>{body}<w:sectPr/></w:body></w:document>"#
        )
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.to_string(), b.to_string())
    }

    #[test]
    fn ersetzt_nur_umgeschriebene_absaetze_und_behaelt_formatierung() {
        let xml = doc(concat!(
            r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>1 Einleitung</w:t></w:r></w:p>"#,
            r#"<w:p w14:paraId="1"><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Arial"/></w:rPr><w:t>Alter </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>Satz</w:t></w:r><w:r><w:t> hier.</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>Bleibt &amp; so.</w:t></w:r></w:p>"#,
        ));
        let (out, rep) = rewrite_document_xml(
            &xml,
            &[pair("Alter Satz hier.", "Neuer Satz mit <Zeichen> & mehr.")],
        )
        .unwrap();
        assert_eq!(
            rep,
            DocxReport {
                replaced: 1,
                unmatched: 0
            }
        );
        assert!(out.contains(r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>1 Einleitung</w:t></w:r></w:p>"#));
        assert!(out.contains(r#"<w:p><w:r><w:t>Bleibt &amp; so.</w:t></w:r></w:p>"#));
        assert!(out.contains(r#"<w:p w14:paraId="1"><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Arial"/></w:rPr><w:t xml:space="preserve">Neuer Satz mit &lt;Zeichen&gt; &amp; mehr.</w:t></w:r></w:p>"#));
        assert_eq!(
            docx_xml_text(&out).unwrap(),
            "1 Einleitung\nNeuer Satz mit <Zeichen> & mehr.\nBleibt & so."
        );
    }

    #[test]
    fn ueberwiegende_formatierung_statt_fettem_einstieg() {
        let xml = doc(concat!(
            r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Kurz: </w:t></w:r>"#,
            r#"<w:r><w:rPr><w:i/></w:rPr><w:t>ein deutlich längerer Rest des Absatzes.</w:t></w:r></w:p>"#,
        ));
        let (out, _) = rewrite_document_xml(
            &xml,
            &[pair(
                "Kurz: ein deutlich längerer Rest des Absatzes.",
                "Neu.",
            )],
        )
        .unwrap();
        assert!(
            out.contains(r#"<w:r><w:rPr><w:i/></w:rPr><w:t xml:space="preserve">Neu.</w:t></w:r>"#)
        );
        assert!(!out.contains("<w:b/>"));
    }

    #[test]
    fn block_ueber_mehrere_absaetze_und_weiche_umbrueche() {
        // Ein Block aus zwei Zeilen (zweiter Absatz geht im ersten auf), ein Absatz mit zwei Blöcken (Seitenumbruch).
        let xml = doc(concat!(
            r#"<w:p><w:r><w:t>Das ist ein langer Satz, der</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>hier weitergeht.</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t>Erster Teil.</w:t><w:br w:type="page"/><w:t>Zweiter Teil.</w:t></w:r></w:p>"#,
        ));
        let blocks = [
            pair(
                "Das ist ein langer Satz, der hier weitergeht.",
                "Der lange Satz geht hier weiter.",
            ),
            pair("Erster Teil.", "Teil eins."),
            pair("Zweiter Teil.", "Zweiter Teil."),
        ];
        let (out, rep) = rewrite_document_xml(&xml, &blocks).unwrap();
        assert_eq!(
            rep,
            DocxReport {
                replaced: 2,
                unmatched: 0
            }
        );
        assert!(!out.contains("hier weitergeht"));
        assert!(out.contains(r#"<w:br w:type="page"/>"#));
        assert_eq!(
            docx_xml_text(&out).unwrap(),
            "Der lange Satz geht hier weiter.\nTeil eins.\nZweiter Teil."
        );
    }

    #[test]
    fn bilder_fussnoten_und_textfelder_bleiben() {
        let xml = doc(concat!(
            r#"<w:p><w:bookmarkStart w:id="0" w:name="a"/><w:r><w:t>Alt mit Fußnote.</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:rStyle w:val="FootnoteReference"/></w:rPr><w:footnoteReference w:id="2"/></w:r>"#,
            r#"<w:r><mc:AlternateContent><mc:Choice><w:drawing><w:txbxContent><w:p><w:r><w:t>Feld</w:t></w:r></w:p></w:txbxContent></w:drawing></mc:Choice>"#,
            r#"<mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent></w:r><w:bookmarkEnd w:id="0"/></w:p>"#,
        ));
        let (out, rep) =
            rewrite_document_xml(&xml, &[pair("Alt mit Fußnote.", "Neu mit Fußnote.")]).unwrap();
        assert_eq!(rep.replaced, 1);
        assert!(out.contains(r#"<w:footnoteReference w:id="2"/>"#));
        assert!(out.contains("<w:t>Feld</w:t>"));
        assert!(out.contains(r#"<w:bookmarkStart w:id="0" w:name="a"/>"#));
        let neu = out.find("Neu mit Fußnote.").unwrap();
        assert!(
            out.find("<w:bookmarkStart").unwrap() < neu
                && neu < out.find("<w:footnoteReference").unwrap()
        );
        assert_eq!(docx_xml_text(&out).unwrap(), "Neu mit Fußnote.\nFeld");
    }

    #[test]
    fn felder_und_tabellen() {
        let xml = doc(concat!(
            r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Zelle alt.</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            r#"<w:p><w:r><w:t xml:space="preserve">Laut </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            r#"<w:r><w:instrText>ADDIN ZOTERO</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            r#"<w:r><w:t>(Meier 2010)</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t xml:space="preserve"> stimmt das.</w:t></w:r></w:p>"#,
        ));
        let blocks = [
            pair("Zelle alt.", "Zelle neu."),
            pair(
                "Laut (Meier 2010) stimmt das.",
                "Das stimmt laut (Meier 2010).",
            ),
        ];
        let (out, rep) = rewrite_document_xml(&xml, &blocks).unwrap();
        assert_eq!(rep.replaced, 2);
        assert!(!out.contains("fldChar") && !out.contains("instrText"));
        assert!(out.contains("<w:tbl><w:tr><w:tc><w:p>"));
        assert_eq!(
            docx_xml_text(&out).unwrap(),
            "Zelle neu.\nDas stimmt laut (Meier 2010)."
        );
    }

    #[test]
    fn unbekannter_block_bleibt_und_wird_gezaehlt() {
        let xml = doc(r#"<w:p><w:r><w:t>Original.</w:t></w:r></w:p>"#);
        let (out, rep) = rewrite_document_xml(&xml, &[pair("Von Hand geändert.", "Neu.")]).unwrap();
        assert_eq!(
            rep,
            DocxReport {
                replaced: 0,
                unmatched: 1
            }
        );
        assert_eq!(out, xml);
    }

    #[test]
    fn ganze_datei_im_speicher() {
        let xml = doc(r#"<w:p><w:r><w:t>Alt.</w:t></w:r></w:p>"#);
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            w.start_file("[Content_Types].xml", o).unwrap();
            w.write_all(b"<Types/>").unwrap();
            w.start_file("word/document.xml", o).unwrap();
            w.write_all(xml.as_bytes()).unwrap();
            w.start_file("word/styles.xml", o).unwrap();
            w.write_all(b"<w:styles/>").unwrap();
            w.finish().unwrap();
        }
        let (bytes, rep) = rewrite_docx_bytes(buf.get_ref(), &[pair("Alt.", "Neu.")]).unwrap();
        assert_eq!(rep.replaced, 1);
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let names: Vec<String> = (0..zip.len())
            .map(|i| zip.by_index(i).unwrap().name().unwrap().to_string())
            .collect();
        assert_eq!(
            names,
            [
                "[Content_Types].xml",
                "word/document.xml",
                "word/styles.xml"
            ]
        );
        let mut s = String::new();
        zip.by_name("word/styles.xml")
            .unwrap()
            .read_to_string(&mut s)
            .unwrap();
        assert_eq!(s, "<w:styles/>");
        let mut d = String::new();
        zip.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut d)
            .unwrap();
        assert_eq!(docx_xml_text(&d).unwrap(), "Neu.");
    }
}
