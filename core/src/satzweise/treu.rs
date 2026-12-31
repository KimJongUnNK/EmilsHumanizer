//! Zweite, strengere Kontrolle beim Umschreiben, gegen Fehlerarten, die in echten Läufen durchgerutscht sind: erfundene
//! Anführungszeichen, andere Zeitform, verschwundene kleine Wörter, angehängte Satzfetzen. Im Zweifel bleibt der alte Satz.
//! Manche Regeln gelten nur in Arbeiten mit Quellen und dort nur für Sätze, die nicht nach KI klingen.

use std::cell::Cell;

thread_local! {
    static STRENG: Cell<bool> = const { Cell::new(false) };
}

/// Gelten für die Arbeit, die gerade umgeschrieben wird, auch die vorsichtigen Regeln?
pub(super) fn setze_streng(an: bool) {
    STRENG.with(|s| s.set(an));
}

fn streng() -> bool {
    STRENG.with(Cell::get)
}

/// Kleine Wörter, ohne die sich die Aussage verschiebt.
const MUSS_BLEIBEN: &[&[&str]] = &[
    &["davor"],
    &["dazu"],
    &["dabei"],
    &["damit"],
    &["darüber"],
    &["daraus"],
    &["dass"],
    &["noch"],
    &["selbst"],
    &["auch"],
    &["erst"],
    &["eher"],
    &["schon", "bereits"],
    &["nur"],
    &["heute"],
    &["wieder"],
];
const IST: &[&str] = &["ist", "sind", "war", "waren"];
const WIE_IST: &[&str] = &[
    "ist", "sind", "war", "waren", "wird", "werden", "wurde", "wurden", "bleibt", "blieb", "sei",
    "seien",
];
/// Machen eine genaue Zahl ungenau und dürfen deshalb nicht dazukommen.
const UNGENAU: &[&str] = &["rund", "etwa", "circa", "zirka", "ungefähr"];
/// Vergangenheit und Gegenwart der häufigen starken Verben.
const ZEITFORMEN: &[(&str, &str)] = &[
    ("war", "ist"),
    ("waren", "sind"),
    ("hatte", "hat"),
    ("hatten", "haben"),
    ("wurde", "wird"),
    ("wurden", "werden"),
    ("gab", "gibt"),
    ("ging", "geht"),
    ("gingen", "gehen"),
    ("kam", "kommt"),
    ("kamen", "kommen"),
    ("lief", "läuft"),
    ("stand", "steht"),
    ("standen", "stehen"),
    ("fand", "findet"),
    ("fanden", "finden"),
    ("zog", "zieht"),
    ("sah", "sieht"),
    ("hielt", "hält"),
    ("begann", "beginnt"),
    ("blieb", "bleibt"),
    ("trug", "trägt"),
    ("ließ", "lässt"),
    ("sprach", "spricht"),
    ("trat", "tritt"),
    ("nahm", "nimmt"),
    ("stieg", "steigt"),
    ("schrieb", "schreibt"),
    ("stritt", "streitet"),
    ("rief", "ruft"),
    ("konnte", "kann"),
    ("musste", "muss"),
    ("sollte", "soll"),
    ("wollte", "will"),
];
/// Stehen sie vor einer Zahl, gehören sie zu ihr: "für 2019" ist nicht "im Jahr 2019".
const VOR_ZAHL: &[&str] = &[
    "für", "seit", "ab", "bis", "vor", "nach", "von", "um", "zwischen", "gegen",
];
/// Abtrennbare Vorsilben am Ende eines Satzteils: "gibt … an".
const VORSILBEN: &[&str] = &[
    "an", "ab", "auf", "aus", "ein", "hinzu", "dazu", "fest", "hervor", "vor", "statt", "zurück",
    "zusammen", "um", "zu", "mit", "nach", "durch", "los", "weg", "teil", "heran", "bei",
];
const ARTIKEL: &[&str] = &["der", "die", "das", "den", "dem"];
const DERSELBE: &[&str] = &["dieselbe", "derselbe", "dasselbe", "denselben", "demselben"];
/// Damit fängt ein Satz an, der an den vorigen anknüpft. Neu dazugesetzt, behauptet er einen Zusammenhang.
const ANKNUEPFEN: &[&str] = &["so", "also", "somit", "demnach", "dabei", "damit", "dann"];

/// Wörter, die einen Zusammenhang behaupten, nach Bedeutung gruppiert. Keine Gruppe darf wachsen.
const VERBINDER: &[&[&str]] = &[
    &["außerdem", "zudem", "ferner", "hinaus"],
    &["also", "somit", "folglich", "demnach"],
    &["jedoch", "allerdings", "aber", "doch"],
    &["daher", "deshalb", "darum"],
];
/// Behauptet eine Ursache. "zur Folge haben" → "weil" braucht ein KI-Satz, sonst kommt damit etwas dazu.
const URSACHE: &[&str] = &["weil", "da", "denn", "aufgrund", "wegen", "grund"];
/// Aus der Mehrzahl darf keine Einzahl werden.
const ZAHLFORM: &[(&str, &str)] = &[
    ("standen", "stand"),
    ("stehen", "steht"),
    ("waren", "war"),
    ("sind", "ist"),
    ("liegen", "liegt"),
];
/// Wer etwas sagt oder so sieht. Fällt das weg, wird aus einer Ansicht eine Tatsache.
const SAGT: &[&str] = &[
    "sieht",
    "sah",
    "nennt",
    "nannte",
    "meint",
    "meinte",
    "betont",
    "betonte",
    "beschreibt",
    "beschrieb",
    "spricht",
    "sprach",
    "erwartet",
    "erwartete",
    "vermutet",
    "behauptet",
];

/// Ein Wort, klein geschrieben, und ob danach ein Satzteil endet.
struct Wort {
    w: String,
    ende: bool,
}

fn zerlege(text: &str) -> Vec<Wort> {
    let teile: Vec<&str> = text.split_whitespace().collect();
    let mut out = Vec::new();
    for (i, t) in teile.iter().enumerate() {
        let w = t.trim_matches(|c: char| !c.is_alphanumeric() && c != '⟦' && c != '⟧');
        if w.is_empty() {
            continue;
        }
        let ende = t.ends_with(['.', ',', ';', ':', '!', '?'])
            || teile
                .get(i + 1)
                .is_none_or(|n| n.starts_with('(') || n.starts_with("⟦Q"));
        out.push(Wort {
            w: w.to_lowercase(),
            ende,
        });
    }
    out
}

fn zahl(woerter: &[Wort], w: &str) -> usize {
    woerter.iter().filter(|x| x.w == w).count()
}

/// Zwei Wörter direkt hintereinander, ohne Satzzeichen dazwischen.
fn paare(woerter: &[Wort]) -> impl Iterator<Item = (&str, &str)> {
    woerter
        .windows(2)
        .filter(|p| !p[0].ende)
        .map(|p| (p[0].w.as_str(), p[1].w.as_str()))
}

fn doppelt(woerter: &[Wort]) -> usize {
    paare(woerter)
        .filter(|(a, b)| {
            a == b || ARTIKEL.contains(a) && (ARTIKEL.contains(b) || DERSELBE.contains(b))
        })
        .count()
}

/// Ein Komma vor der Quelle: "reißt“, (Müller, 2010)".
fn komma_vor_quelle(text: &str) -> usize {
    text.match_indices(',')
        .filter(|(i, _)| {
            let rest = text[i + 1..].trim_start();
            rest.starts_with('(') || rest.starts_with("⟦Q")
        })
        .count()
}

/// Verhältniswörter direkt vor einem wörtlichen Zitat.
fn vor_zitat(text: &str) -> Vec<String> {
    let teile: Vec<&str> = text.split_whitespace().collect();
    teile
        .windows(2)
        .filter(|p| p[1].starts_with("⟦Z") && ["an", "in", "auf", "mit", "von"].contains(&p[0]))
        .map(|p| p[0].to_string())
        .collect()
}

/// Der letzte Satzteil nach einem Komma, falls er ein kurzer Nachtrag ist ("…, unter anderem.").
fn nachtrag(text: &str) -> Option<String> {
    let mut t = text.trim().trim_end_matches('.').trim_end();
    while t.ends_with('⟧') || t.ends_with(')') {
        let auf = if t.ends_with('⟧') { '⟦' } else { '(' };
        t = t[..t.rfind(auf)?].trim_end();
    }
    let (_, rest) = t.rsplit_once(", ")?;
    let w: Vec<&str> = rest.split_whitespace().collect();
    let erstes = w.first()?.to_lowercase();
    let vorn = [
        "unter", "neben", "nach", "mit", "in", "bei", "für", "auf", "zu", "ohne",
    ];
    (w.len() <= 4 && vorn.contains(&erstes.as_str())).then_some(erstes)
}

/// Endet der Satz mit seiner Quelle?
fn quelle_am_ende(text: &str) -> bool {
    let t = text.trim_end_matches(['.', '!', '?', ' ']);
    t.ends_with('⟧') && t.rfind('⟦').is_some_and(|i| t[i..].starts_with("⟦Q"))
}

/// "nach seiner Darstellung", "nach eigener Aussage".
fn nach_wem(woerter: &[Wort]) -> bool {
    woerter.windows(3).any(|w| {
        w[0].w == "nach"
            && ["seiner", "ihrer", "eigener", "dessen", "deren"].contains(&w[1].w.as_str())
            && ["darstellung", "aussage", "angabe", "meinung", "ansicht"].contains(&w[2].w.as_str())
    })
}

/// Orte und Namen direkt nach "in": "in Krems" darf nicht "zu Krems" werden.
fn in_name(text: &str) -> Vec<String> {
    let teile: Vec<&str> = text.split_whitespace().collect();
    teile
        .windows(2)
        .filter(|p| p[0].eq_ignore_ascii_case("in") && p[1].starts_with(char::is_uppercase))
        .map(|p| {
            p[1].trim_end_matches(['.', ',', ';', ':', '!', '?'])
                .to_string()
        })
        .collect()
}

/// Wörter, die dasselbe sagen: Ihr Tausch ist kein Verlust.
fn gleich(text: &str) -> String {
    let tausch = [("falls", "wenn"), ("etwa", "rund"), ("bereits", "schon")];
    text.split(' ')
        .map(|w| tausch.iter().find(|(a, _)| *a == w).map_or(w, |(_, b)| b))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Was an `neu` gegenüber `alt` verdächtig ist. Leer heißt: keine dieser Fehlerarten.
pub(super) fn verfaelscht(alt: &str, neu: &str) -> Vec<String> {
    let (a, n) = (zerlege(alt), zerlege(neu));
    let mut out: Vec<String> = Vec::new();
    let summe = |w: &[Wort], liste: &[&str]| liste.iter().map(|l| zahl(w, l)).sum::<usize>();
    // "Die Forschung zeigt, dass …" → "Laut der Forschung …" braucht kein "dass" mehr, "lässt sich senken" → "kann senken"
    // kein "sich".
    let laut = summe(&n, &["laut", "zufolge"]) > summe(&a, &["laut", "zufolge"]);
    let kann = summe(&a, &["lässt", "lassen"]) > 0
        && summe(&n, &["kann", "können"]) > summe(&a, &["kann", "können"]);
    let mehr = |z: char| neu.matches(z).count() > alt.matches(z).count();
    if mehr('„') || mehr('"') {
        out.push("Setz keine neuen Anführungszeichen.".into());
    }
    // "Die Studie zeigt, dass …" → "Die Studie zeigt: …" ist in Ordnung.
    let statt_dass = mehr(':') && zahl(&n, "dass") < zahl(&a, "dass");
    if mehr(':') && !statt_dass || mehr(';') {
        out.push("Bilde keinen Doppelpunkt und keinen Strichpunkt.".into());
    }
    if komma_vor_quelle(neu) > komma_vor_quelle(alt) {
        out.push("Vor der Quelle steht kein Komma.".into());
    }
    if doppelt(&n) > doppelt(&a) {
        out.push("Zwei Wörter stehen doppelt hintereinander.".into());
    }
    let zitat_alt = vor_zitat(alt);
    if vor_zitat(neu).iter().any(|w| !zitat_alt.contains(w)) {
        out.push("Vor dem Zitat steht ein Wort, das schon im Zitat steckt.".into());
    }
    if let (Some(erstes), Some(vorher)) = (n.first(), a.first()) {
        let bedeutet = |w: &[Wort]| w.len() > 1 && w[0].w == "das" && w[1].w == "bedeutet";
        if ANKNUEPFEN.contains(&erstes.w.as_str()) && erstes.w != vorher.w
            || bedeutet(&n) && !bedeutet(&a)
        {
            out.push("Fang den Satz nicht mit einem neuen Anschlusswort an.".into());
        }
    }
    let form = |p: &str, g: &str| zahl(&a, p) > zahl(&n, p) && zahl(&n, g) > zahl(&a, g);
    let schwach = a.iter().any(|x| {
        let (stamm, endung) = match (x.w.strip_suffix("ten"), x.w.strip_suffix("te")) {
            (Some(s), _) => (s, "en"),
            (None, Some(s)) => (s, "t"),
            _ => return false,
        };
        stamm.chars().count() >= 3 && form(&x.w, &format!("{stamm}{endung}"))
    });
    if schwach || ZEITFORMEN.iter().any(|(p, g)| form(p, g) || form(g, p)) {
        out.push("Die Zeitform muss gleich bleiben.".into());
    }
    let vor_zahl = |w: &[Wort]| -> Vec<(String, String)> {
        let ohne: Vec<Wort> = w
            .iter()
            .filter(|x| !UNGENAU.contains(&x.w.as_str()))
            .map(|x| Wort {
                w: x.w.clone(),
                ende: x.ende,
            })
            .collect();
        paare(&ohne)
            .filter(|(p, z)| VOR_ZAHL.contains(p) && z.starts_with(|c: char| c.is_ascii_digit()))
            .map(|(p, z)| (p.to_string(), z.to_string()))
            .collect()
    };
    let neue_zahlen = vor_zahl(&n);
    for (p, z) in vor_zahl(&a) {
        if !neue_zahlen.contains(&(p.clone(), z.clone())) {
            out.push(format!("\"{p} {z}\" muss so stehen bleiben."));
        }
    }
    let ihr = ["ihr", "ihre", "ihrem", "ihren", "ihrer", "ihres"];
    let sein = ["seine", "seinem", "seinen", "seiner", "seines"];
    let getauscht = |weg: &[&str], da: &[&str]| {
        summe(&a, weg) > summe(&n, weg) && summe(&n, da) > summe(&a, da)
    };
    if getauscht(&ihr, &sein) || getauscht(&sein, &ihr) {
        out.push("\"ihr\" und \"sein\" sind vertauscht.".into());
    }
    let es_gibt = |w: &[Wort]| {
        paare(w).any(|(x, y)| {
            x == "es" && ["gab", "gibt"].contains(&y) || y == "es" && ["gab", "gibt"].contains(&x)
        })
    };
    if es_gibt(&a) && !es_gibt(&n) {
        out.push("\"es gibt\" oder \"es gab\" muss bleiben.".into());
    }
    let weg: Vec<&str> = MUSS_BLEIBEN
        .iter()
        .filter(|g| {
            !(g[0] == "dass" && (laut || statt_dass || zahl(&a[..a.len().min(1)], "es") > 0))
        })
        // "sowohl … als auch" und "nicht nur …, sondern auch" kommen ohne "auch" aus, "darüber hinaus" heißt "außerdem".
        .filter(|g| !(g[0] == "auch" && (zahl(&a, "sowohl") > 0 || zahl(&a, "sondern") > 0)))
        .filter(|g| !(g[0] == "darüber" && zahl(&a, "hinaus") > 0))
        // "dazu beitragen" heißt "helfen".
        .filter(|g| {
            let beitragen = ["beitragen", "beiträgt", "beigetragen", "beizutragen"];
            !(g[0] == "dazu" && summe(&a, &beitragen) > 0)
        })
        .filter(|g| summe(&n, g) < summe(&a, g))
        .map(|g| g[0])
        .collect();
    if !weg.is_empty() {
        out.push(format!(
            "Das fehlt und muss wieder hinein: {}.",
            weg.join(", ")
        ));
    }
    let knapp = |w: &[Wort]| {
        paare(w)
            .filter(|(u, z)| {
                ["knapp", "fast"].contains(u) && z.starts_with(|c: char| c.is_ascii_digit())
            })
            .count()
    };
    if summe(&n, UNGENAU) > summe(&a, UNGENAU) || knapp(&n) > knapp(&a) {
        out.push("Mach keine genaue Angabe ungenau.".into());
    }
    if quelle_am_ende(alt) && !quelle_am_ende(neu) {
        out.push("Die Quelle bleibt am Ende des Satzes.".into());
    }
    if VERBINDER.iter().any(|g| summe(&n, g) > summe(&a, g)) {
        out.push("Setz kein neues Verbindungswort dazu.".into());
    }
    if paare(&n).any(|p| p == ("gestaltet", "sich"))
        && !paare(&a).any(|p| p == ("gestaltet", "sich"))
    {
        out.push("Schreib nicht \"gestaltet sich\".".into());
    }
    if nach_wem(&a)
        && !nach_wem(&n)
        && summe(&n, &["laut", "zufolge"]) <= summe(&a, &["laut", "zufolge"])
    {
        out.push("Sag weiter, nach wessen Darstellung das so ist.".into());
    }
    // "gibt … an" heißt "sagt", "meldet … an" nicht.
    let angeben = ["gibt", "gab", "angibt", "angab", "nennt", "nannte", "laut"];
    if a.iter().any(|x| x.ende && x.w == "an")
        && summe(&a, &["gibt", "gab"]) > 0
        && summe(&n, &angeben) == 0
    {
        out.push("Aus \"gibt … an\" darf kein anderes Verb werden.".into());
    }
    // Ein neues Verb auf "-iert" vor einer alten Vorsilbe: "analysiert diese aus".
    if n.iter()
        .any(|x| x.ende && VORSILBEN.contains(&x.w.as_str()))
        && n.iter()
            .any(|x| x.w.ends_with("iert") && zahl(&a, &x.w) == 0)
        && a.iter()
            .any(|x| x.ende && VORSILBEN.contains(&x.w.as_str()))
    {
        out.push("Das Verb passt nicht mehr zur Vorsilbe am Ende.".into());
    }
    if let Some(wort) = nachtrag(neu) {
        if nachtrag(alt).as_deref() != Some(wort.as_str()) {
            out.push("Häng nichts mit Komma hinten an.".into());
        }
    }
    // Die folgenden Regeln verbieten auch Umbauten, die ein aufgeblasener KI-Satz braucht. Sie gelten darum nur in einer
    // Arbeit mit Quellen, wo ein verschobener Sinn mehr schadet als ein unveränderter Satz.
    if streng() && !super::klingt_nach_ki(alt) {
        for x in a
            .iter()
            .filter(|x| x.ende && VORSILBEN.contains(&x.w.as_str()))
        {
            let v = &x.w;
            let da = n.iter().any(|y| {
                y.w == *v
                    || y.w.starts_with(&format!("{v}ge"))
                    || y.w.starts_with(&format!("{v}zu"))
            });
            if !da {
                out.push(format!("Das \"{v}\" am Ende gehört zum Verb und fehlt."));
            }
        }
        if zahl(&n, "sich") < zahl(&a, "sich") && !kann {
            out.push("Behalt das Verb mit \"sich\".".into());
        }
        if summe(&a, IST) > 0 && summe(&n, WIE_IST) == 0 && zahl(&a, "geworden") == 0 {
            out.push("Aus einem \"ist\" darf kein anderes Verb werden.".into());
        }
        if summe(&a, SAGT) > 0
            && summe(&n, SAGT) == 0
            && summe(&n, &["laut"]) <= summe(&a, &["laut"])
        {
            out.push("Sag weiter, wer das so sieht oder sagt.".into());
        }
        if ZAHLFORM
            .iter()
            .any(|(m, e)| zahl(&n, m) < zahl(&a, m) && zahl(&n, e) > zahl(&a, e))
        {
            out.push("Aus der Mehrzahl darf keine Einzahl werden.".into());
        }
        if summe(&n, URSACHE) > summe(&a, URSACHE) {
            out.push("Erfinde keine Begründung.".into());
        }
        let neue_orte = in_name(neu);
        if in_name(alt).iter().any(|o| !neue_orte.contains(o)) {
            out.push("\"in\" und das Wort danach bleiben zusammen.".into());
        }
        if zahl(&n, "und") < zahl(&a, "und") {
            out.push("Zähl auf wie in der Vorlage, mit \"und\".".into());
        }
        if zahl(&n, "mit") < zahl(&a, "mit") {
            out.push("Das \"mit\" muss bleiben.".into());
        }
        out.extend(super::umbau::verloren(&gleich(alt), &gleich(neu)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn abgelehnt(alt: &str, neu: &str) {
        assert!(!verfaelscht(alt, neu).is_empty(), "{neu}");
    }

    fn erlaubt(alt: &str, neu: &str) {
        assert_eq!(verfaelscht(alt, neu), Vec::<String>::new(), "{neu}");
    }

    #[test]
    fn harte_fehler() {
        let alt = "Die Mühle mahlte für 1850 Höfe das Korn (Berger, 2010).";
        abgelehnt(
            alt,
            "Die „Mühle“ mahlte für 1850 Höfe das Korn (Berger, 2010).",
        );
        abgelehnt(
            alt,
            "Die Mühle mahlt für 1850 Höfe das Korn (Berger, 2010).",
        );
        abgelehnt(
            alt,
            "Die Mühle mahlte im Jahr 1850 das Korn der Höfe (Berger, 2010).",
        );
        abgelehnt(
            alt,
            "Die Mühle mahlte für 1850 Höfe das Korn, (Berger, 2010).",
        );
        abgelehnt(
            alt,
            "Die die Mühle mahlte für 1850 Höfe das Korn (Berger, 2010).",
        );
        abgelehnt(
            alt,
            "So mahlte die Mühle für 1850 Höfe das Korn (Berger, 2010).",
        );
        abgelehnt(
            "Der Müller nahm davor wenig Lohn.",
            "Der Müller nahm wenig Lohn.",
        );
        abgelehnt(
            "Die Mühle brachte 280 Gulden ein.",
            "Die Mühle brachte etwa 280 Gulden ein.",
        );
        erlaubt(
            alt,
            "Für 1850 Höfe mahlte die Mühle das Korn (Berger, 2010).",
        );
        erlaubt(
            "Darüber hinaus mahlte sie Salz.",
            "Außerdem mahlte sie Salz.",
        );
        erlaubt(
            "Die Untersuchung zeigt, dass der Wind reicht.",
            "Die Untersuchung zeigt: Der Wind reicht.",
        );
    }

    #[test]
    fn vorsichtige_regeln_nur_bei_arbeiten_mit_quellen() {
        let alt = "Der Müller sieht in der Mühle den Stolz des Dorfes.";
        let neu = "Die Mühle ist der Stolz des Dorfes.";
        let ist = "Die Mühle ist der Stolz des Dorfes.";
        let anders = "Die Mühle bildet den Stolz des Dorfes.";
        setze_streng(false);
        erlaubt(ist, anders);
        setze_streng(true);
        abgelehnt(ist, anders);
        abgelehnt(alt, neu);
        setze_streng(false);
    }

    #[test]
    fn luecken_aus_dem_dritten_lauf() {
        setze_streng(true);
        abgelehnt(
            "Die Beiträge zur Mühle kamen dazu.",
            "Die Beiträge zur Mühle kamen.",
        );
        abgelehnt(
            "Der Sack kostet ab rund 280 Gulden.",
            "Ab 1850 kostet der Sack rund 280 Gulden.",
        );
        abgelehnt("1850 zog der Müller um ⟦Qa⟧.", "Der Müller zog 1850 ⟦Qa⟧.");
        abgelehnt(
            "Der Wind trieb das Rad ⟦Qa⟧.",
            "Das Rad ⟦Qa⟧ trieb der Wind.",
        );
        abgelehnt(
            "Nach dem Sturm baute er neu.",
            "Wegen des Sturms baute er neu.",
        );
        abgelehnt("In Krems mahlte er Salz.", "Zu Krems mahlte er Salz.");
        abgelehnt("Die Räder standen still.", "Die Räder stand still.");
        abgelehnt(
            "Der Müller sieht das Rad als Zierde.",
            "Das Rad ist für den Müller eine Zierde.",
        );
        erlaubt(
            "Der Wind trieb das Rad ⟦Qa⟧.",
            "Das Rad trieb der Wind ⟦Qa⟧.",
        );
        setze_streng(false);
    }
}
