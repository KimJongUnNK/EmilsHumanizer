//! Prüft jeden Aufruf, der am Python-Original mitgeschnitten wurde: Rust muss für dieselbe
//! Eingabe (und denselben Absatz-Kontext `_ACTIVE`/`_NAMES`) genau dasselbe Ergebnis liefern.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};

use humanizer_core::text::{self as h, Issues, Mapping};
use serde_json::{json, Value};

fn fixtures(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

struct A<'a>(&'a serde_json::Map<String, Value>);

impl<'a> A<'a> {
    fn v(&self, k: &str) -> &'a Value {
        self.0
            .get(k)
            .unwrap_or_else(|| panic!("Argument {k} fehlt"))
    }
    fn s(&self, k: &str) -> &'a str {
        self.v(k).as_str().unwrap()
    }
    fn b(&self, k: &str) -> bool {
        self.v(k).as_bool().unwrap()
    }
    fn f(&self, k: &str) -> f64 {
        self.v(k).as_f64().unwrap()
    }
    fn u(&self, k: &str) -> usize {
        self.v(k).as_u64().unwrap() as usize
    }
    fn vs(&self, k: &str) -> Vec<String> {
        strs(self.v(k))
    }
    fn ovs(&self, k: &str) -> Option<Vec<String>> {
        let v = self.v(k);
        if v.is_null() {
            None
        } else {
            Some(strs(v))
        }
    }
    fn vi(&self, k: &str) -> Vec<i64> {
        self.v(k)
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_i64().unwrap())
            .collect()
    }
    fn set(&self, k: &str) -> BTreeSet<String> {
        strs(self.v(k)).into_iter().collect()
    }
    fn mapping(&self, k: &str) -> Mapping {
        mapping(self.v(k))
    }
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

fn mapping(v: &Value) -> Mapping {
    v.as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
        .collect()
}

fn map_json(m: &Mapping) -> Value {
    let mut o = serde_json::Map::new();
    for (k, v) in m {
        o.insert(k.clone(), json!(v));
    }
    Value::Object(o)
}

fn call(f: &str, a: &A) -> Value {
    match f {
        "_has_any" => {
            let w = a.vs("words");
            let w: Vec<&str> = w.iter().map(|s| s.as_str()).collect();
            json!(h::_has_any(&w, a.s("text")))
        }
        "_mask" => json!(h::_mask(a.s("text"))),
        "_names_in" => json!(h::_names_in(a.s("sentence"), &a.set("names"))),
        "_negations" => json!(h::_negations(a.s("text"))),
        "_searchable" => json!(h::_searchable(a.s("text"))),
        "_token" => json!(h::_token(a.s("kind"), a.u("i"))),
        "added_facts" => json!(h::added_facts(a.s("source"), a.s("result"))),
        "added_negations" => json!(h::added_negations(a.s("source"), a.s("result"))),
        "aligned_blocks" => json!(h::aligned_blocks(a.s("source"), a.s("result"))),
        "author_names" => json!(h::author_names(a.s("text"))),
        "backup_path" => json!(h::backup_path(a.s("executable"))),
        "bare_reference" => json!(h::bare_reference(a.s("sentence"))),
        "burstiness" => json!(h::burstiness(a.s("text"))),
        "changed_share" => {
            let added: Vec<(usize, usize)> = a
                .v("added")
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    (
                        p[0].as_u64().unwrap() as usize,
                        p[1].as_u64().unwrap() as usize,
                    )
                })
                .collect();
            json!(h::changed_share(a.s("new"), &added))
        }
        "chunks" => json!(h::chunks(a.s("paragraph"))),
        "citation_parts" => json!(h::citation_parts(a.s("citation"))),
        "citations_not_in_sources" => {
            json!(h::citations_not_in_sources(a.s("text"), &a.vs("sources")))
        }
        "clean_reply" => json!(h::clean_reply(a.s("reply"))),
        "clumped_citations" => json!(h::clumped_citations(a.s("source"), a.s("sentence"))),
        "connector_name" => json!(h::connector_name(a.s("pattern"))),
        "core_stems" => json!(h::core_stems(a.s("text"))),
        "covered_by_rest" => json!(h::covered_by_rest(
            a.s("sentence"),
            a.s("rest"),
            a.f("share")
        )),
        "crutches" => json!(h::crutches(a.s("result"))),
        "_drop_token" => json!(h::_drop_token(a.s("sentence"), a.s("token"))),
        "dedupe_tokens" => json!(h::dedupe_tokens(&a.vs("parts"))),
        "diff_spans" => json!(h::diff_spans(a.s("old"), a.s("new"))),
        "doubled_citations" => json!(h::doubled_citations(a.s("source"), a.s("result"))),
        "doubled_clauses" => json!(h::doubled_clauses(a.s("sentence"))),
        "drop_repeats" => json!(h::drop_repeats(&a.vs("parts"))),
        "drop_unfounded" => json!(h::drop_unfounded(
            a.s("source"),
            &a.vs("parts"),
            a.b("strict")
        )),
        "dropped_statements" => json!(h::dropped_statements(a.s("source"), a.s("result"))),
        "echo_pairs" => json!(h::echo_pairs(a.s("result"))),
        "extract_hedges" => json!(h::extract_hedges(a.s("paragraph"))),
        "extract_qualifiers" => json!(h::extract_qualifiers(a.s("paragraph"))),
        "facts" => json!(h::facts(a.s("text"))),
        "fallback_plan" => json!(h::fallback_plan(a.u("words"), a.b("strict"))),
        "filler_sentences" => json!(h::filler_sentences(a.s("result"))),
        "fix_nested_citations" => json!(h::fix_nested_citations(a.s("text"))),
        "flatten" => json!(h::flatten(a.s("paragraph"))),
        "fragments" => json!(h::fragments(a.s("text"))),
        "habits" => json!(h::habits(a.s("text"))),
        "invented_citations" => json!(h::invented_citations(a.s("source"), a.s("result"))),
        "is_heading" => json!(h::is_heading(a.s("line"))),
        "is_structural" => json!(h::is_structural(a.s("line"))),
        "issue_score" => json!(h::issue_score(&Issues::from_json(a.v("issues")))),
        "keeps_content" => {
            json!(h::keeps_content(
                a.s("source"),
                a.s("old"),
                a.s("new"),
                &a.vs("qualifiers"),
                a.b("loose")
            ))
        }
        "keeps_statement" => json!(h::keeps_statement(a.s("old"), a.s("new"))),
        "merge_doubled" => json!(h::merge_doubled(a.s("sentence"))),
        "meta_talk" => json!(h::meta_talk(a.s("source"), a.s("text"))),
        "misplaced_citations" => json!(h::misplaced_citations(a.s("source"), a.s("result"))),
        "missing_attributions" => {
            let names = if a.v("names").is_null() {
                None
            } else {
                Some(a.set("names"))
            };
            json!(h::missing_attributions(
                a.s("source"),
                a.s("result"),
                names.as_ref()
            ))
        }
        "missing_citations" => json!(h::missing_citations(a.s("source"), a.s("result"))),
        "missing_facts" => json!(h::missing_facts(a.s("source"), a.s("result"))),
        "missing_hedges" => json!(h::missing_hedges(&a.vs("hedges"), a.s("result"))),
        "missing_negations" => json!(h::missing_negations(a.s("source"), a.s("result"))),
        "missing_qualifiers" => json!(h::missing_qualifiers(&a.vs("qualifiers"), a.s("result"))),
        "missing_subjunctive" => json!(h::missing_subjunctive(a.s("source"), a.s("result"))),
        "narrative_citation" => json!(h::narrative_citation(a.s("citation"), a.s("result"))),
        "needs_rewrite" => json!(h::needs_rewrite(a.s("paragraph"))),
        "new_citations" => json!(h::new_citations(a.s("sentence"), a.s("rest"))),
        "new_connectors" => json!(h::new_connectors(a.s("source"), a.s("result"))),
        "normalize_tokens" => {
            let m = if a.v("mapping").is_null() {
                None
            } else {
                Some(a.mapping("mapping"))
            };
            json!(h::normalize_tokens(a.s("text"), m.as_ref()))
        }
        "original_hints" => json!(h::original_hints(a.s("text"))),
        "overlap" => json!(h::overlap(a.s("a"), a.s("b"))),
        "paragraph_badness" => json!(h::paragraph_badness(
            a.s("source"),
            a.s("result"),
            &a.vi("plan"),
            a.ovs("avoid").as_deref(),
            a.ovs("qualifiers").as_deref(),
            a.b("strict")
        )),
        "paragraph_problems" => json!(h::paragraph_problems(
            a.s("source"),
            a.s("result"),
            &a.vi("plan"),
            a.ovs("avoid").as_deref(),
            a.ovs("qualifiers").as_deref(),
            a.b("strict")
        )),
        "paragraph_request" => json!(h::paragraph_request(
            a.s("paragraph"),
            &a.vi("plan"),
            a.ovs("avoid").as_deref(),
            a.ovs("qualifiers").as_deref()
        )),
        "paragraphs" => json!(h::paragraphs(a.s("text"))),
        "plan_fit" => json!(h::plan_fit(&a.vi("plan"), a.s("result"))),
        "protect" => {
            let (t, m) = h::protect(a.s("text"));
            json!([t, map_json(&m)])
        }
        "protected_blocks" => json!(h::protected_blocks(&a.vs("blocks"))),
        "quotes_not_in_sources" => json!(h::quotes_not_in_sources(a.s("text"), &a.vs("sources"))),
        "raw_paragraphs" => json!(h::raw_paragraphs(a.s("text"))),
        "raw_sentences" => json!(h::raw_sentences(a.s("text"))),
        "repair_request" => json!(h::repair_request(
            a.s("sentence"),
            &Issues::from_json(a.v("issues"))
        )),
        "repeated_sentences" => json!(h::repeated_sentences(a.s("result"))),
        "restore_facts" => json!(h::restore_facts(
            a.s("source"),
            &a.vs("parts"),
            a.b("complete")
        )),
        "rewritten_pairs" => json!(h::rewritten_pairs(a.s("source"), a.s("result"))),
        "sentence_issues" => h::sentence_issues(a.s("source"), a.s("sentence")).to_json(),
        "sentences" => json!(h::sentences(a.s("text"))),
        "shrinkage" => json!(h::shrinkage(a.s("source"), a.s("result"))),
        "source_hints" => json!(h::source_hints(a.s("text"), &a.vs("sources"))),
        "split_blocks" => json!(h::split_blocks(a.s("text"))),
        "statement_stems" => json!(h::statement_stems(a.s("sentence"))),
        "strip_list_echo" => json!(h::strip_list_echo(a.s("text"))),
        "strip_placeholders" => json!(h::strip_placeholders(a.s("text"))),
        "strip_quote_echo" => json!(h::strip_quote_echo(&a.vs("parts"), &a.mapping("mapping"))),
        "strip_stock_words" => json!(h::strip_stock_words(
            a.s("source"),
            a.s("sentence"),
            &a.vs("qualifiers")
        )),
        "strip_stray_parens" => json!(h::strip_stray_parens(a.s("source"), a.s("text"))),
        "strip_token_debris" => json!(h::strip_token_debris(
            a.s("source"),
            a.s("text"),
            &a.mapping("mapping")
        )),
        "system_prompt" => json!(h::system_prompt(a.s("style"), &a.vs("examples"))),
        "tell_count" => json!(h::tell_count(a.s("text"))),
        "unchanged_sentences" => json!(h::unchanged_sentences(
            a.s("source"),
            a.s("result"),
            a.f("threshold")
        )),
        "unprotect" => json!(h::unprotect(a.s("text"), &a.mapping("mapping"))),
        "unsupported_clauses" => json!(h::unsupported_clauses(a.s("source"), a.s("result"))),
        "unsupported_sentences" => json!(h::unsupported_sentences(
            a.s("source"),
            a.s("result"),
            a.f("share")
        )),
        "unwrap_cited_tokens" => json!(h::unwrap_cited_tokens(a.s("text"))),
        "usable_plan" => json!(h::usable_plan(&a.vi("plan"), a.b("strict"))),
        "verdict" => json!(h::verdict(
            a.f("need_vram"),
            a.f("need_ram"),
            a.v("ram").as_f64(),
            a.v("vram").as_f64()
        )),
        "warnings" => json!(h::warnings(
            a.s("source"),
            a.s("result"),
            a.ovs("qualifiers").as_deref(),
            a.b("strict")
        )),
        "year_as_publication" => json!(h::year_as_publication(a.s("source"), a.s("result"))),
        other => panic!("Funktion {other} hat im Test keine Zuordnung"),
    }
}

/// Zahlen einheitlich als f64 vergleichen (Python 3 und 3.0 sind beide "gleich", JSON unterscheidet sie).
fn norm(v: &Value) -> Value {
    match v {
        Value::Number(n) => json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        other => other.clone(),
    }
}

#[test]
fn jede_funktion_wie_python() {
    let file = std::fs::File::open(fixtures("aufrufe.jsonl.gz"))
        .expect("Fixtures fehlen in core/tests/fixtures");
    let reader = BufReader::new(flate2::read::GzDecoder::new(file));
    let only = std::env::var("ORAKEL_NUR").ok();
    let mut total: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut shown: BTreeMap<String, usize> = BTreeMap::new();
    for line in reader.lines() {
        let line = line.unwrap();
        let entry: Value = serde_json::from_str(&line).unwrap();
        let f = entry["f"].as_str().unwrap().to_string();
        if only.as_ref().is_some_and(|o| !o.split(',').any(|x| x == f)) {
            continue;
        }
        let ctx = &entry["c"];
        h::set_context(
            mapping(&ctx["active"]),
            strs(&ctx["names"]).into_iter().collect(),
        );
        let args = A(entry["a"].as_object().unwrap());
        let got = norm(&call(&f, &args));
        let want = norm(&entry["r"]);
        let slot = total.entry(f.clone()).or_default();
        slot.0 += 1;
        if got != want {
            slot.1 += 1;
            let n = shown.entry(f.clone()).or_default();
            if *n < 2 {
                *n += 1;
                eprintln!(
                    "\n=== {f} weicht ab\nArgumente: {}\nPython: {}\nRust:   {}",
                    serde_json::to_string(&entry["a"])
                        .unwrap()
                        .chars()
                        .take(1500)
                        .collect::<String>(),
                    serde_json::to_string(&want)
                        .unwrap()
                        .chars()
                        .take(1500)
                        .collect::<String>(),
                    serde_json::to_string(&got)
                        .unwrap()
                        .chars()
                        .take(1500)
                        .collect::<String>()
                );
            }
        }
    }
    let bad: Vec<String> = total
        .iter()
        .filter(|(_, (_, b))| *b > 0)
        .map(|(f, (n, b))| format!("{f}: {b}/{n}"))
        .collect();
    let calls: usize = total.values().map(|t| t.0).sum();
    eprintln!("{} Funktionen, {calls} Aufrufe geprüft", total.len());
    assert!(bad.is_empty(), "Abweichungen: {}", bad.join(", "));
}
