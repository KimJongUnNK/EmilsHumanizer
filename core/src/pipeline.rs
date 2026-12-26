//! Umschreiben Absatz für Absatz über ein Sprachmodell: Entwurf nach Bauplan, Satz-Reparatur, Rückfall auf
//! Originalsätze, Rhythmus. Gleicher Ablauf und dieselben Anfragen wie `humanizer.py`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::consts::*;
use crate::mt::PyRandom;
use crate::py::{self, wc};
use crate::text::*;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Msg {
    pub role: String,
    pub content: String,
}

impl Msg {
    pub fn new(role: &str, content: impl Into<String>) -> Msg {
        Msg {
            role: role.to_string(),
            content: content.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    /// Ollama nicht erreichbar oder meldet einen Fehler. Die Meldung ist für Menschen.
    Failed(String),
    /// Vom Nutzer abgebrochen.
    Cancelled,
}

impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ModelError::Failed(m) => f.write_str(m),
            ModelError::Cancelled => f.write_str("Abgebrochen."),
        }
    }
}

/// Ein Sprachmodell, das auf eine Unterhaltung antwortet (`_chat`). Die Antwort kommt schon getrimmt zurück.
pub trait Model {
    fn chat(&mut self, messages: &[Msg]) -> Result<String, ModelError>;

    /// Wie [`Model::chat`], aber ohne Zufall: für Korrektur und Vergleich.
    fn pruefen(&mut self, messages: &[Msg]) -> Result<String, ModelError> {
        self.chat(messages)
    }

    /// Wie [`Model::pruefen`], hört aber auf, sobald `genug` nach einer fertigen Zeile zustimmt.
    fn pruefen_bis(
        &mut self,
        messages: &[Msg],
        genug: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, ModelError> {
        let _ = genug;
        self.pruefen(messages)
    }
}

/// Ein Lauf: Modell, Zufall für die Baupläne und ein Schalter zum Abbrechen.
pub struct Run<'m> {
    pub model: &'m mut dyn Model,
    pub rng: PyRandom,
    pub cancel: Arc<AtomicBool>,
    /// Suchindex über die Texte des Pools (gleiche Reihenfolge). Ist er da, kommen die Vorbilder aus thematisch
    /// ähnlichen Absätzen ([`crate::korpus::sentence_plan_similar`]), sonst zufällig wie in der Python-Version.
    pub index: Option<Arc<crate::korpus::Bm25>>,
    /// Satz für Satz umschreiben und jeden Satz einzeln mit der Vorlage vergleichen ([`crate::satzweise`]). Aus: ganze
    /// Absätze wie in der Python-Version.
    pub satzweise: bool,
    /// Modell für Korrektur und Vergleich beim Umschreiben Satz für Satz. Ohne prüft das schreibende Modell selbst.
    pub pruefer: Option<&'m mut dyn Model>,
}

impl Run<'_> {
    pub(crate) fn chat(&mut self, messages: &[Msg]) -> Result<String, ModelError> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(ModelError::Cancelled);
        }
        self.model.chat(messages)
    }

    pub(crate) fn pruefen(&mut self, messages: &[Msg]) -> Result<String, ModelError> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(ModelError::Cancelled);
        }
        match self.pruefer.as_mut() {
            Some(p) => p.pruefen(messages),
            None => self.model.pruefen(messages),
        }
    }

    pub(crate) fn pruefen_bis(
        &mut self,
        messages: &[Msg],
        genug: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, ModelError> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(ModelError::Cancelled);
        }
        match self.pruefer.as_mut() {
            Some(p) => p.pruefen_bis(messages, genug),
            None => self.model.pruefen_bis(messages, genug),
        }
    }

    /// Fehler bei Reparaturen zählen wie in Python als "nichts geändert"; ein Abbruch läuft trotzdem durch.
    fn try_chat(&mut self, messages: &[Msg]) -> Result<Option<String>, ModelError> {
        match self.chat(messages) {
            Ok(r) => Ok(Some(r)),
            Err(ModelError::Cancelled) => Err(ModelError::Cancelled),
            Err(ModelError::Failed(_)) => Ok(None),
        }
    }
}

/// Suchindex für eigene Vorlagen, damit die Vorbilder zum Thema passen. Für die mitgelieferten Texte keiner: Die
/// stammen aus anderen Themen und Zeiten, dort zählt nur der Satzbau.
pub fn similarity_index(
    source: &str,
    own: &[String],
    pool: &[PoolEntry],
) -> Option<Arc<crate::korpus::Bm25>> {
    (source == "Meine Texte" && !own.is_empty() && !pool.is_empty())
        .then(|| Arc::new(crate::korpus::Bm25::new(pool.iter().map(|e| e.2.as_str()))))
}

pub fn plan_pool(
    source: &str,
    style: &str,
    own: &[String],
    pool_of: &dyn Fn(&str) -> Arc<Vec<PoolEntry>>,
) -> (Vec<PoolEntry>, String) {
    if source == "Aus" {
        return (Vec::new(), String::new());
    }
    if source == "Meine Texte" && !own.is_empty() {
        return (paragraph_pool(own), String::new());
    }
    let mut pool = Vec::new();
    for group in style_groups(style) {
        pool.extend(pool_of(group).iter().cloned());
    }
    let note = if source == "Meine Texte" {
        "Im Ordner \"Meine Texte\" liegt noch nichts, ich habe die mitgelieferten Texte genommen."
    } else {
        ""
    };
    (pool, note.to_string())
}

pub fn repair_sentences(
    run: &mut Run,
    source: &str,
    mut parts: Vec<String>,
    qualifiers: &[String],
    tries: usize,
) -> Result<(Vec<String>, usize), ModelError> {
    let mut done = 0;
    for i in 0..parts.len() {
        let mut sentence = parts[i].clone();
        let mut issues = sentence_issues(source, &sentence);
        if !issues.floskel.is_empty() {
            let stripped = strip_stock_words(source, &sentence, qualifiers);
            if stripped != sentence {
                parts[i] = stripped.clone();
                sentence = stripped;
                issues = sentence_issues(source, &sentence);
                done += 1;
            }
        }
        let rounds =
            tries + usize::from(!issues.floskel.is_empty() || !issues.woertlich.is_empty());
        for attempt in 0..rounds {
            if issues.is_empty() {
                break;
            }
            let request = [
                Msg::new("system", REPAIR_SYSTEM),
                Msg::new("user", repair_request(&sentence, &issues)),
            ];
            let Some(reply) = run.try_chat(&request)? else {
                break;
            };
            let candidate = clean_reply(&reply);
            let new_issues = sentence_issues(source, &candidate);
            let loose = attempt == rounds - 1 && rounds > tries;
            let invents_link = new_issues.verknuepfung.len() > issues.verknuepfung.len();
            if keeps_content(source, &sentence, &candidate, qualifiers, loose)
                && !invents_link
                && issue_score(&new_issues) < issue_score(&issues)
            {
                parts[i] = candidate.clone();
                sentence = candidate;
                issues = new_issues;
                done += 1;
            }
        }
    }
    Ok((parts, done))
}

pub fn split_longest(
    run: &mut Run,
    source: &str,
    parts: &[String],
    qualifiers: &[String],
) -> Result<(Vec<String>, usize), ModelError> {
    let lengths: Vec<i64> = parts.iter().map(|p| wc(p) as i64).collect();
    let max = *lengths.iter().max().unwrap();
    let i = lengths.iter().position(|&l| l == max).unwrap();
    if lengths[i] < 16 {
        return Ok((parts.to_vec(), 0));
    }
    let request = format!(
        "Teile diesen Satz in genau zwei Sätze: einen kurzen mit höchstens 8 Wörtern und einen längeren. Beide sind \
         vollständige Sätze. Kein \"obwohl\", \"sodass\", \"daher\", \"weil\", \"da\". Alle Zahlen und Quellenangaben \
         bleiben wörtlich.\n\nSatz: {}",
        parts[i]
    );
    let Some(reply) =
        run.try_chat(&[Msg::new("system", REPAIR_SYSTEM), Msg::new("user", request)])?
    else {
        return Ok((parts.to_vec(), 0));
    };
    let reply = clean_reply(&reply);
    let pieces = raw_sentences(&reply);
    let mut new_lengths: Vec<i64> = lengths[..i].to_vec();
    new_lengths.extend(pieces.iter().map(|p| wc(p) as i64));
    new_lengths.extend_from_slice(&lengths[i + 1..]);
    let fine = pieces.len() == 2
        && fragments(&reply).is_empty()
        && keeps_content(source, &parts[i], &reply, qualifiers, false)
        && spread(&new_lengths) > spread(&lengths)
        && issue_score(&sentence_issues(source, &reply))
            <= issue_score(&sentence_issues(source, &parts[i]));
    if fine {
        let mut out = parts[..i].to_vec();
        out.extend(pieces);
        out.extend_from_slice(&parts[i + 1..]);
        Ok((out, 1))
    } else {
        Ok((parts.to_vec(), 0))
    }
}

pub fn merge_pair(
    run: &mut Run,
    source: &str,
    parts: &[String],
    i: usize,
    qualifiers: &[String],
) -> Result<(Vec<String>, usize), ModelError> {
    let pair = format!("{} {}", parts[i], parts[i + 1]);
    let request = format!(
        "Verbinde diese zwei Sätze zu einem einzigen Satz. Verbinde neutral: mit \"und\", einem Relativsatz, einem \
         Doppelpunkt oder einem Semikolon. Kein \"obwohl\", \"sodass\", \"daher\", \"weil\", \"da\". Alle Zahlen und \
         Quellenangaben bleiben wörtlich.\n\nSätze: {pair}"
    );
    let Some(merged) =
        run.try_chat(&[Msg::new("system", REPAIR_SYSTEM), Msg::new("user", request)])?
    else {
        return Ok((parts.to_vec(), 0));
    };
    let merged = clean_reply(&merged);
    let fine = raw_sentences(&merged).len() == 1
        && keeps_content(source, &pair, &merged, qualifiers, false)
        && issue_score(&sentence_issues(source, &merged))
            <= issue_score(&sentence_issues(source, &parts[i]))
                + issue_score(&sentence_issues(source, &parts[i + 1]));
    if fine {
        let mut out = parts[..i].to_vec();
        out.push(merged);
        out.extend_from_slice(&parts[i + 2..]);
        Ok((out, 1))
    } else {
        Ok((parts.to_vec(), 0))
    }
}

pub fn vary_rhythm(
    run: &mut Run,
    source: &str,
    parts: &[String],
    qualifiers: &[String],
    attempts: usize,
) -> Result<(Vec<String>, usize), ModelError> {
    let lengths: Vec<i64> = parts.iter().map(|p| wc(p) as i64).collect();
    if parts.len() < 2 || spread(&lengths) >= 0.50 {
        return Ok((parts.to_vec(), 0));
    }
    let base = spread(&lengths);
    let mut options: Vec<(f64, usize)> = Vec::new();
    if parts.len() >= 3 {
        for i in 0..parts.len() - 1 {
            if lengths[i] + lengths[i + 1] <= 45 {
                let mut merged = lengths[..i].to_vec();
                merged.push(lengths[i] + lengths[i + 1]);
                merged.extend_from_slice(&lengths[i + 2..]);
                options.push((spread(&merged), i));
            }
        }
        // sorted(..., reverse=True) über (Streuung, Index): bei gleicher Streuung der höhere Index zuerst.
        options.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap().then(b.1.cmp(&a.1)));
    }
    enum Step {
        Merge(usize),
        Split,
    }
    let mut steps: Vec<Step> = options
        .iter()
        .filter(|(gain, _)| *gain > base)
        .map(|&(_, i)| Step::Merge(i))
        .collect();
    let at = if steps.is_empty() { 0 } else { 1 };
    steps.insert(at, Step::Split);
    for step in steps.iter().take(attempts) {
        let (new, done) = match step {
            Step::Merge(i) => merge_pair(run, source, parts, *i, qualifiers)?,
            Step::Split => split_longest(run, source, parts, qualifiers)?,
        };
        if done > 0 {
            return Ok((new, done));
        }
    }
    Ok((parts.to_vec(), 0))
}

const LEGEND: &str = "Die Zeichen ⟦Qa⟧, ⟦Qb⟧ … stehen für Quellenangaben, ⟦Za⟧, ⟦Zb⟧ … für wörtliche Zitate. Setze jedes \
Zeichen genau einmal und unverändert in den Satz mit derselben Aussage. Schreib den Zitattext nie selbst hin und \
erwähne diese Zeichen oder diese Anweisung nicht im Text. So lauten die Zitate:\n";

/// Setzt den Absatz-Kontext und räumt ihn auch bei einem Fehler wieder ab (`try … finally`).
pub(crate) struct ContextGuard;

impl Drop for ContextGuard {
    fn drop(&mut self) {
        set_context(Vec::new(), Default::default());
    }
}

/// Die Erklärung der Platzhalter vor der Anfrage, mit dem Wortlaut der Zitate.
pub fn legend_for(mapping: &Mapping) -> String {
    if mapping.is_empty() {
        return String::new();
    }
    let quotes: Vec<String> = mapping
        .iter()
        .filter(|(t, _)| t.starts_with("⟦Z"))
        .map(|(t, o)| format!("{t} = {o}"))
        .collect();
    format!("{LEGEND}{}\n\n", quotes.join("\n"))
}

/// Die erste Anfrage für einen (maskierten) Absatz: Systemtext mit Stil und Vorbild, dann Absatz mit Bauplan. Dieselbe
/// Form nutzt das Training, damit ein nachtrainiertes Modell genau das Format sieht, das die App schickt.
pub fn first_request(
    masked: &str,
    legend: &str,
    style: &str,
    plan: &[i64],
    examples: &[String],
    avoid: &[String],
    qualifiers: &[String],
) -> Vec<Msg> {
    vec![
        Msg::new("system", system_prompt(style, examples)),
        Msg::new(
            "user",
            format!(
                "{legend}{}",
                paragraph_request(masked, plan, Some(avoid), Some(qualifiers))
            ),
        ),
    ]
}

pub fn rewrite_paragraph(
    run: &mut Run,
    paragraph: &str,
    style: &str,
    pool: &[PoolEntry],
    retries: usize,
    avoid: &[String],
) -> Result<(String, usize, Vec<String>), ModelError> {
    let (masked, mapping) = protect(paragraph);
    let legend = legend_for(&mapping);
    let result = {
        set_context(mapping.clone(), author_names(paragraph));
        let _guard = ContextGuard;
        rewrite_masked(run, &masked, style, pool, retries, avoid, &legend, &mapping)?
    };
    let (text, extra, qualifiers) = result;
    let qualifiers: Vec<String> = qualifiers.iter().map(|q| unprotect(q, &mapping)).collect();
    let text = strip_token_debris(&masked, &normalize_tokens(&text, Some(&mapping)), &mapping);
    if py::strip(&text).is_empty() || mapping.iter().any(|(t, _)| !text.contains(t.as_str())) {
        return Ok((paragraph.to_string(), extra, qualifiers));
    }
    Ok((
        fix_nested_citations(&unprotect(&text, &mapping)),
        extra,
        qualifiers,
    ))
}

#[allow(clippy::too_many_arguments)]
fn rewrite_masked(
    run: &mut Run,
    paragraph: &str,
    style: &str,
    pool: &[PoolEntry],
    retries: usize,
    avoid: &[String],
    legend: &str,
    mapping: &Mapping,
) -> Result<(String, usize, Vec<String>), ModelError> {
    let qualifiers = extract_qualifiers(paragraph);
    let strict = style == "Akademisch";
    let (plan, example) = match run.index.clone() {
        Some(index) => {
            crate::korpus::sentence_plan_similar(paragraph, pool, &index, &mut run.rng, strict)
        }
        None => sentence_plan(paragraph, pool, &mut run.rng, strict),
    };
    let examples = if example.is_empty() {
        vec![]
    } else {
        vec![example]
    };
    let messages = first_request(
        paragraph,
        legend,
        style,
        &plan,
        &examples,
        avoid,
        &qualifiers,
    );
    let mut draft = flatten(&run.chat(&messages)?);
    let badness =
        |d: &str| paragraph_badness(paragraph, d, &plan, Some(avoid), Some(&qualifiers), strict);
    let mut score = badness(&draft);
    let mut extra = 0;
    for _ in 0..retries {
        if score < 60.0 {
            break;
        }
        let issues = paragraph_problems(
            paragraph,
            &draft,
            &plan,
            Some(avoid),
            Some(&qualifiers),
            strict,
        );
        let mut again_msgs = messages.clone();
        again_msgs.push(Msg::new("assistant", draft.clone()));
        again_msgs.push(Msg::new(
            "user",
            format!(
                "Das passt noch nicht:\n- {}\n\nGib nur den verbesserten Absatz aus.",
                issues.join("\n- ")
            ),
        ));
        let again = flatten(&run.chat(&again_msgs)?);
        extra += 1;
        if badness(&again) < score {
            score = badness(&again);
            draft = again;
        }
    }

    let parts = drop_unfounded(paragraph, &raw_sentences(&draft), strict);
    let (mut parts, mut repaired) = repair_sentences(run, paragraph, parts, &qualifiers, 2)?;
    let (p, restored) = restore_facts(paragraph, &parts, true);
    parts = p;
    if restored > 0 {
        let (p, more) = repair_sentences(run, paragraph, parts, &qualifiers, 2)?;
        parts = p;
        repaired += more;
    }
    let (p, mut merged) = vary_rhythm(run, paragraph, &parts, &qualifiers, 3)?;
    parts = p;
    let echoes: Vec<(String, String)> = echo_pairs(&parts.join(" ")).into_iter().take(2).collect();
    for (a, b) in echoes {
        let ia = parts.iter().position(|p| *p == a);
        let ib = parts.iter().position(|p| *p == b);
        if let (Some(ia), Some(ib)) = (ia, ib) {
            if ib == ia + 1 {
                let (p, done) = merge_pair(run, paragraph, &parts, ia, &qualifiers)?;
                parts = p;
                merged += done;
            }
        }
    }
    let (parts, mut again) = restore_facts(paragraph, &parts, false);
    let cleaned: Vec<String> = parts
        .iter()
        .map(|p| {
            strip_list_echo(&strip_stray_parens(
                paragraph,
                &merge_doubled(&strip_placeholders(&strip_stock_words(
                    paragraph,
                    p,
                    &qualifiers,
                ))),
            ))
        })
        .collect();
    let stripped = drop_repeats(&strip_quote_echo(&dedupe_tokens(&cleaned), mapping));
    again += stripped
        .iter()
        .zip(parts.iter())
        .filter(|(a, b)| a != b)
        .count()
        + (parts.len() as i64 - stripped.len() as i64).unsigned_abs() as usize;
    Ok((
        stripped.join(" "),
        extra + repaired + restored + merged + again,
        qualifiers,
    ))
}

pub fn rewrite_block(
    run: &mut Run,
    paragraph: &str,
    style: &str,
    pool: &[PoolEntry],
    retries: usize,
    avoid: &[String],
) -> Result<(String, usize, Vec<String>), ModelError> {
    let mut avoid = avoid.to_vec();
    let (mut texts, mut extra, mut qualifiers) = (Vec::new(), 0, Vec::new());
    for piece in chunks(paragraph) {
        if !needs_rewrite(&piece) {
            texts.push(piece);
            continue;
        }
        let (text, more, found) = rewrite_paragraph(run, &piece, style, pool, retries, &avoid)?;
        for h in habits(&text) {
            if !avoid.contains(&h) {
                avoid.push(h);
            }
        }
        texts.push(text);
        extra += more;
        qualifiers.extend(found);
    }
    Ok((texts.join(" "), extra, qualifiers))
}

/// Ergebnis eines ganzen Laufs: Text, 1 + Zahl der Nachbesserungen, Einschränkungen, die bleiben sollten.
pub struct Humanized {
    pub text: String,
    pub passes: usize,
    pub qualifiers: Vec<String>,
    /// Jeder Textblock als (Original, Ergebnis), in Textreihenfolge. Damit schreibt die App eine Word-Datei zurück.
    pub blocks: Vec<(String, String)>,
}

pub fn humanize_checked(
    run: &mut Run,
    text: &str,
    style: &str,
    pool: &[PoolEntry],
    retries: usize,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Humanized, ModelError> {
    let (paras, seps) = split_blocks(text);
    let skip = protected_blocks(&paras);
    let todo: Vec<usize> = paras
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            (needs_rewrite(p) || run.satzweise && einzelner_satz(p)) && !skip.contains(i)
        })
        .map(|(i, _)| i)
        .collect();
    let mut out = paras.clone();
    let mut extra = 0;
    let mut used: Vec<String> = HABIT_NAMES.iter().map(|s| s.to_string()).collect();
    let mut qualifiers = Vec::new();
    if run.satzweise {
        let texte: Vec<&str> = todo.iter().map(|&i| paras[i].as_str()).collect();
        let fertig = crate::satzweise::rewrite_all(run, &texte, style, pool, &used, progress)?;
        for (&i, (t, more, found)) in todo.iter().zip(fertig) {
            out[i] = t;
            extra += more;
            qualifiers.extend(found);
        }
    }
    let absatzweise: &[usize] = if run.satzweise { &[] } else { &todo };
    for (step, &i) in absatzweise.iter().enumerate() {
        progress(step + 1, todo.len());
        let (t, more, found) = rewrite_block(run, &paras[i], style, pool, retries, &used)?;
        out[i] = t;
        extra += more;
        qualifiers.extend(found);
        for h in habits(&out[i]) {
            if !used.contains(&h) {
                used.push(h);
            }
        }
    }
    let joined: String = out
        .iter()
        .zip(seps.iter())
        .map(|(p, s)| format!("{p}{s}"))
        .collect();
    Ok(Humanized {
        text: py::strip(&joined).to_string(),
        passes: 1 + extra,
        qualifiers,
        blocks: paras.into_iter().zip(out).collect(),
    })
}
