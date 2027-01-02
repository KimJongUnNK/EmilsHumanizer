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
    &["fast", "beinahe", "nahezu"],
];
const IST: &[&str] = &["ist", "sind", "war", "waren"];
const WIE_IST: &[&str] = &[
    "ist", "sind", "war", "waren", "wird", "werden", "wurde", "wurden", "bleibt", "blieb", "sei",
    "seien",
];
/// Machen eine genaue Zahl ungenau und dürfen deshalb nicht dazukommen.
const UNGENAU: &[&str] = &["rund", "etwa", "circa", "zirka", "ungefähr"];
const ZAHLWORT: &[&str] = &[
    "ein", "eine", "einem", "einen", "einer", "zwei", "drei", "vier", "fünf", "sechs", "sieben",
    "acht", "neun", "zehn", "elf", "zwölf", "zwanzig", "dreißig", "fünfzig", "hundert", "tausend",
];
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
/// Stehen sie vor einer Zahl, gehören sie zu ihr: "für 1850" ist nicht "im Jahr 1850".
const VOR_ZAHL: &[&str] = &[
    "für", "seit", "ab", "bis", "vor", "nach", "von", "um", "zwischen", "gegen",
];
/// Kommt eines davon neu vor eine Zahl, gilt die Aussage für eine andere Zeit oder Menge: "1850" ist nicht "seit 1850".
const NEU_VOR_ZAHL: &[&str] = &["seit", "ab", "bis", "vor", "gegen"];
/// Stehen zwischen dem Verhältniswort und der Zahl: "seit dem Herbst 1850".
const VOR_JAHR: &[&str] = &[
    "dem",
    "den",
    "jahr",
    "jahre",
    "anfang",
    "mitte",
    "ende",
    "frühjahr",
    "frühling",
    "sommer",
    "herbst",
    "winter",
    "jänner",
    "januar",
    "februar",
    "märz",
    "april",
    "mai",
    "juni",
    "juli",
    "august",
    "september",
    "oktober",
    "november",
    "dezember",
];
/// Abtrennbare Vorsilben am Ende eines Satzteils: "gibt … an".
const VORSILBEN: &[&str] = &[
    "an", "ab", "auf", "aus", "ein", "hinzu", "dazu", "fest", "hervor", "vor", "statt", "zurück",
    "zusammen", "um", "zu", "mit", "nach", "durch", "los", "weg", "teil", "heran", "bei",
];
const ARTIKEL: &[&str] = &["der", "die", "das", "den", "dem"];
/// Stehen vor dem Fürwort, das einen Nebensatz einleitet: "die Zeit, in der die Mühle stand".
const VERHAELTNIS: &[&str] = &[
    "in", "an", "auf", "aus", "bei", "durch", "für", "gegen", "hinter", "mit", "nach", "neben",
    "ohne", "seit", "über", "um", "unter", "von", "vor", "während", "wegen", "zu", "zwischen",
];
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
/// Sagen auch ohne diese Wörter, dass eines aus dem anderen folgt.
const SCHON_URSACHE: &[&str] = &[
    "folge",
    "zurückzuführen",
    "dadurch",
    "daher",
    "deshalb",
    "darum",
];
const ZEITLICH: &[&str] = &["nach", "seit", "während", "bei", "beim"];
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
const HILFSVERB: &[&str] = &["worden", "werde", "hat", "haben", "hatte", "hatten", "sein"];
/// Vorsilben, die am Verb bleiben.
const UNTRENNBAR: &[&str] = &[
    "be", "ver", "er", "ent", "zer", "über", "unter", "wider", "ge", "miss",
];
const MODAL: &[&str] = &[
    "kann", "können", "konnte", "konnten", "könnte", "könnten", "muss", "müssen", "musste",
    "mussten", "soll", "sollen", "sollte", "sollten", "will", "wollen", "wollte", "wollten",
    "darf", "dürfen", "durfte", "durften",
];
/// Damit steht ebenfalls da, wer es sagt. Was jemand heute so sieht, darf er aber nicht nur früher gesagt haben.
const SAGT_AUCH: &[&str] = &[
    "bezeichnet",
    "erkennt",
    "sagt",
    "hält",
    "schreibt",
    "listet",
    "zufolge",
];
const SAGTE_AUCH: &[&str] = &[
    "bezeichnete",
    "erkannte",
    "sagte",
    "hielt",
    "schrieb",
    "listete",
];
const SAGTE: &[&str] = &[
    "sah",
    "nannte",
    "meinte",
    "betonte",
    "beschrieb",
    "sprach",
    "erwartete",
    "führte",
];
/// Ein Kapitel, das etwas klärt, tut mehr, als es nur zu nennen.
const LEISTET: &[&str] = &[
    "klärt",
    "klären",
    "klärte",
    "erklärt",
    "erklären",
    "erklärte",
    "erläutert",
    "erläutern",
    "erläuterte",
    "definiert",
    "definieren",
    "definierte",
    "bestimmt",
    "bestimmen",
    "bestimmte",
    "beantwortet",
    "beantworten",
    "beantwortete",
    "vergleicht",
    "vergleichen",
    "verglich",
    "untersucht",
    "untersuchen",
    "untersuchte",
    "prüft",
    "prüfen",
    "prüfte",
    "bewertet",
    "bewerten",
    "bewertete",
    "analysiert",
    "analysieren",
    "analysierte",
    "begründet",
    "begründen",
    "begründete",
];
const NENNT_NUR: &[&str] = &[
    "nennt",
    "nennen",
    "nannte",
    "erwähnt",
    "erwähnen",
    "erwähnte",
    "listet",
    "listen",
    "listete",
];
/// Vor einem Nomen heißen sie: Gemeint sind bestimmte oder schon bekannte.
const BEGLEITER: &[&str] = &[
    "der", "die", "das", "den", "dem", "des", "im", "am", "zum", "zur", "vom", "beim", "alle",
    "allen", "beide", "beiden",
];
const BEGLEITER_ANFANG: &[&str] = &[
    "ein", "kein", "mein", "sein", "ihr", "unser", "dies", "jen", "welch",
];
/// Wörter, die etwas herausheben. Was gemeint ist, steht gleich dahinter.
const HEBT_HERVOR: &[&[&str]] = &[&["nur", "lediglich", "ausschließlich"], &["erst"]];
/// Teile einer Arbeit: "In Kapitel 2 geht es um das Rad" → "Kapitel 2 behandelt das Rad"
const TEIL_DER_ARBEIT: &[&str] = &["Kapitel", "Abschnitt", "Tabelle", "Abbildung"];
/// Verben, die nur ein Nomen tragen: was weg darf, woran die Wendung zu erkennen ist und was dafür dastehen muss.
/// "erfolgt" → "wird …", "ist mit Lärm verbunden" → "verursacht Lärm"
type Ersatz = (
    &'static [&'static str],
    &'static str,
    &'static [&'static str],
);
const ERSATZ: &[Ersatz] = &[
    (
        &["erfolgt", "erfolgen", "erfolgte", "erfolgten"],
        "",
        WERDEN,
    ),
    (
        &["findet", "finden", "fand", "fanden", "statt"],
        "statt",
        WERDEN,
    ),
    (&["führt", "führte", "führen", "geführt"], "zu", FUEHRT_ZU),
    (&["führt", "führte", "führen", "geführt"], "zur", FUEHRT_ZU),
    (
        &["verfügt", "verfügen", "verfügte", "verfügten"],
        "über",
        HABEN,
    ),
    (
        &["zeichnet", "zeichnen", "zeichnete", "sich", "aus"],
        "aus",
        HABEN,
    ),
    (&["gestaltet", "sich"], "sich", IST),
    (
        &["verbunden", "mit", "ist"],
        "mit",
        &[
            "bringt",
            "bringen",
            "brachte",
            "brachten",
            "bedeutet",
            "bedeutete",
            "kostet",
            "kostete",
            "verursacht",
            "verursachte",
            "verlangt",
            "verlangte",
            "braucht",
            "brauchte",
            "erfordert",
            "erforderte",
        ],
    ),
    (
        &["zurückzuführen", "ist"],
        "auf",
        &[
            "weil",
            "da",
            "denn",
            "wegen",
            "aufgrund",
            "durch",
            "verursacht",
            "verursachte",
        ],
    ),
    (
        &["möglich", "ist"],
        "",
        &[
            "kann",
            "können",
            "konnte",
            "konnten",
            "lässt",
            "lassen",
            "ermöglicht",
            "erlaubt",
        ],
    ),
    (
        &["trägt", "tragen", "trug", "trugen", "bei"],
        "bei",
        &[
            "hängt",
            "hängen",
            "hilft",
            "helfen",
            "half",
            "beeinflusst",
            "beeinflussen",
            "prägt",
            "prägen",
        ],
    ),
    (
        &[
            "befasst",
            "befassen",
            "beschäftigt",
            "beschäftigen",
            "sich",
            "mit",
        ],
        "mit",
        &[
            "behandelt",
            "behandeln",
            "untersucht",
            "untersuchen",
            "geht",
        ],
    ),
];
const WERDEN: &[&str] = &["wird", "werden", "wurde", "wurden"];
const HABEN: &[&str] = &["hat", "haben", "hatte", "hatten", "besitzt", "besitzen"];
const FUEHRT_ZU: &[&str] = &[
    "durch", "weil", "wegen", "sorgt", "sorgen", "sorgte", "bewirkt", "bewirkte",
];

/// Ein Wort, klein geschrieben, und ob danach ein Satzteil endet.
struct Wort {
    w: String,
    gross: bool,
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
            gross: w.starts_with(char::is_uppercase),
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
    (1..woerter.len())
        .filter(|i| !woerter[i - 1].ende)
        .filter(|i| {
            let (a, b) = (woerter[i - 1].w.as_str(), woerter[*i].w.as_str());
            a == b || ARTIKEL.contains(&a) && (ARTIKEL.contains(&b) || DERSELBE.contains(&b))
        })
        // "die Zeit, in der die Mühle stand", "der Müller, der das Rad baute": Das erste leitet den Nebensatz ein.
        .filter(|i| {
            // Groß geschrieben fängt ein neuer Satz an, kein Nebensatz.
            let neben = |k: usize| k > 0 && woerter[k - 1].ende && !woerter[k].gross;
            let mit_wort =
                *i > 1 && neben(i - 2) && VERHAELTNIS.contains(&woerter[i - 2].w.as_str());
            !(ARTIKEL.contains(&woerter[i - 1].w.as_str()) && (neben(i - 1) || mit_wort))
        })
        .count()
}

/// Wörter, die eine Angabe ungenau machen. "rund um das Rad" und "etwa" für "zum Beispiel" zählen nicht.
fn ungenau(w: &[Wort]) -> usize {
    (0..w.len())
        .filter(|i| UNGENAU.contains(&w[*i].w.as_str()))
        // "rund um 50 Gulden" ist ungenau, "rund um das Rad" nicht.
        .filter(|i| {
            w.get(i + 1).is_none_or(|x| x.w != "um") || w.get(i + 2).is_some_and(|x| ist_zahl(&x.w))
        })
        .filter(|i| {
            w[*i].w != "etwa"
                || w[i + 1..]
                    .iter()
                    .take(2)
                    .any(|x| ist_zahl(&x.w) || ZAHLWORT.contains(&x.w.as_str()))
        })
        .count()
}

/// "dazu, dass": Hier kündigt das Wort nur den Nebensatz an. "Er sagte nur, dass" tut das nicht.
fn nur_ankuendigung(w: &[Wort], wort: &str) -> usize {
    if !["davor", "dazu", "dabei", "damit", "darüber", "daraus"].contains(&wort) {
        return 0;
    }
    w.windows(2)
        .filter(|p| p[0].w == wort && p[0].ende && p[1].w == "dass")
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

/// Steht die Vorsilbe am Ende eines Satzteils, auch vor "und"? "führt die Gründe an und …"
fn hinten(w: &[Wort], v: &str) -> bool {
    w.iter().enumerate().any(|(i, x)| {
        x.w == v
            && (x.ende
                || w.get(i + 1)
                    .is_some_and(|y| ["und", "oder", "sowie"].contains(&y.w.as_str())))
    })
}

fn ist_zahl(w: &str) -> bool {
    w.starts_with(|c: char| c.is_ascii_digit())
}

/// Jahreszahlen schreibt niemand mit Punkt, Mengen ab 1000 oft schon.
fn jahr(w: &str) -> Option<u32> {
    w.parse().ok().filter(|j| (1000..2100).contains(j))
}

/// Steht im Satz ein Jahr? "1850 Höfe" ist eine Menge.
fn nennt_jahr(w: &[Wort]) -> bool {
    w.iter().enumerate().any(|(i, x)| {
        jahr(&x.w).is_some() && (x.ende || w.get(i + 1).is_none_or(|folgt| !folgt.gross))
    })
}

/// Dasselbe Wort, vielleicht in einem anderen Fall: "Bauer", "Bauern". Zahlen müssen gleich sein.
fn verwandt(a: &str, b: &str) -> bool {
    if ist_zahl(a) || ist_zahl(b) {
        return a == b;
    }
    let gleich = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let kurz = a.chars().count().min(b.chars().count());
    gleich >= kurz.min(4) && gleich + 2 >= kurz
}

fn begleitet(w: &str) -> bool {
    let gebeugt = |b: &&str| {
        w.strip_prefix(*b)
            .is_some_and(|rest| ["", "e", "em", "en", "er", "es"].contains(&rest))
    };
    BEGLEITER.contains(&w) || BEGLEITER_ANFANG.iter().any(gebeugt)
}

/// Gehört das Wort an dieser Stelle zu einem der Hilfsverben? Dann steht es am Ende des Satzteils oder direkt davor:
/// "wurde im Herbst verkauft", "verkauft worden".
fn haengt_an(w: &[Wort], i: usize, hilfe: impl Fn(&str) -> bool) -> bool {
    let folgt = w.get(i + 1).filter(|_| !w[i].ende).map(|x| x.w.as_str());
    let am_ende = folgt.is_none_or(|f| ["und", "oder", "sowie"].contains(&f));
    folgt.is_some_and(&hilfe)
        || am_ende
            && w[..i]
                .iter()
                .rev()
                .take_while(|x| !x.ende)
                .any(|x| hilfe(&x.w))
}

/// "wurde verkauft": dieselbe Form wie "er verkauft", aber keine Gegenwart.
fn partizip(w: &[Wort], form: &str) -> bool {
    (UNTRENNBAR.iter().any(|v| form.starts_with(v)) || form.ends_with("iert"))
        && w.iter().enumerate().any(|(i, x)| {
            x.w == form && haengt_an(w, i, |h| WIE_IST.contains(&h) || HILFSVERB.contains(&h))
        })
}

/// "eine direkte Rinne": kein Verb auf "-te". In "Das bedeutete Arbeit" ist "das" kein Begleiter.
fn eigenschaft(w: &[Wort], i: usize) -> bool {
    if i == 0 || w[i - 1].ende || !w.get(i + 1).is_some_and(|x| x.gross) {
        return false;
    }
    let davor = w[i - 1].w.as_str();
    let vorn = i == 1
        || w[i - 2].ende
        || ["und", "oder", "aber", "doch", "denn", "sondern"].contains(&w[i - 2].w.as_str());
    let allein = ["d", "jen", "welch", "alle", "beide"]
        .iter()
        .any(|a| davor.starts_with(a));
    begleitet(davor) && !(vorn && allein)
}

/// "konnte gemahlen werden", "zu kommen": die Nennform, nicht "sie werden", "sie kommen".
fn nennform(w: &[Wort], form: &str) -> bool {
    form.ends_with("en")
        && w.iter().enumerate().any(|(i, x)| {
            x.w == form && (i > 0 && w[i - 1].w == "zu" || haengt_an(w, i, |h| MODAL.contains(&h)))
        })
}

/// "junge Bauern" → "die jungen Bauern": Aus irgendwelchen werden bestimmte. Zu sehen ist das an der Endung.
fn bestimmt_geworden(alt: &[Wort], neu: &[Wort]) -> Option<String> {
    let davor = |w: &[Wort], i: usize| {
        i.checked_sub(1)
            .filter(|v| !w[*v].ende)
            .map(|v| w[v].w.clone())
    };
    neu.iter().enumerate().find_map(|(i, x)| {
        if x.gross || davor(neu, i).as_deref() != Some("die") || !x.w.ends_with("en") {
            return None;
        }
        let stark = &x.w[..x.w.len() - 1];
        let vorher = |form: &str, artikel: bool| {
            (0..alt.len()).any(|k| {
                alt[k].w == form && davor(alt, k).is_some_and(|v| begleitet(&v)) == artikel
            })
        };
        (vorher(stark, false) && !vorher(&x.w, true)).then(|| stark.to_string())
    })
}

/// Worauf sich ein hervorhebendes Wort bezieht: die Nomen und Zahlen danach im selben Satzteil.
fn gemeint(w: &[Wort], ab: usize) -> Vec<&str> {
    let mut out = Vec::new();
    for x in &w[ab..] {
        if x.gross || ist_zahl(&x.w) {
            out.push(x.w.as_str());
        }
        if x.ende {
            break;
        }
    }
    out
}

/// "auch nach dem Sturm" → "auch die Mühle": Jetzt ist etwas anderes gemeint.
fn hervorhebung_verrutscht(
    gruppen: &[&[&'static str]],
    alt: &[Wort],
    neu: &[Wort],
) -> Option<&'static str> {
    let stellen = |w: &[Wort], g: &[&str]| -> Vec<usize> {
        (0..w.len())
            .filter(|i| g.contains(&w[*i].w.as_str()) && !w[*i].ende)
            .collect()
    };
    gruppen.iter().find_map(|g| {
        // "sowohl … als auch", "nicht nur …, sondern auch"
        if zahl(alt, "sowohl") + zahl(alt, "sondern") > 0 {
            return None;
        }
        let (orte_alt, orte_neu) = (stellen(alt, g), stellen(neu, g));
        let (&[a], &[n]) = (orte_alt.as_slice(), orte_neu.as_slice()) else {
            return None;
        };
        // "auch heute noch" bleibt "auch heute noch", egal was danach kommt.
        let folgt = (alt.get(a + 1)?, neu.get(n + 1)?);
        let klein = |w: &str| begleitet(w) || w.chars().count() <= 3;
        if folgt.0.w == folgt.1.w && !klein(&folgt.0.w) {
            return None;
        }
        let (vorher, jetzt) = (gemeint(alt, a + 1), gemeint(neu, n + 1));
        let erstes = jetzt.first()?;
        (!vorher.is_empty() && !verwandt(vorher[0], erstes)).then_some(g[0])
    })
}

/// Hinter "unter anderem" steht, was nur ein Teil ist. Danach darf nichts anderes kommen als in der Vorlage.
fn auswahl_verrutscht(alt: &[Wort], neu: &[Wort]) -> bool {
    let stelle = |w: &[Wort]| {
        w.windows(2)
            .position(|p| p[0].w == "unter" && p[1].w == "anderem")
    };
    let (Some(a), Some(n)) = (stelle(alt), stelle(neu)) else {
        return false;
    };
    let vorher: Vec<&str> = alt[a + 2..]
        .iter()
        .filter(|x| x.gross || ist_zahl(&x.w))
        .map(|x| x.w.as_str())
        .collect();
    !vorher.is_empty()
        && (neu[n + 1].ende
            || !gemeint(neu, n + 2)
                .first()
                .is_some_and(|e| vorher.iter().any(|v| verwandt(v, e))))
}

/// Das Verhältniswort, das zu einem Nomen gehört: "aus drei alten Tälern" → ("aus", "tälern").
fn verhaeltnisse(w: &[Wort]) -> Vec<(&'static str, &str)> {
    let mut out = Vec::new();
    for (i, x) in w.iter().enumerate().filter(|(_, x)| x.gross) {
        for v in w[i.saturating_sub(4)..i].iter().rev() {
            let wort = match v.w.as_str() {
                _ if v.ende => break,
                "aus" => "aus",
                "in" | "im" => "in",
                _ if v.gross => break,
                _ => continue,
            };
            out.push((wort, x.w.as_str()));
            break;
        }
    }
    out
}

/// "Bauern aus drei Tälern" → "Bauern in drei Tälern": Aus der Herkunft wird ein Ort oder umgekehrt.
fn herkunft_wird_ort(alt: &[Wort], neu: &[Wort]) -> bool {
    let (a, n) = (verhaeltnisse(alt), verhaeltnisse(neu));
    // "aus drei Tälern" → "in drei Täler": Der Fall darf anders sein.
    let hat = |liste: &[(&str, &str)], p: &str, w: &str, gleiches: bool| {
        liste
            .iter()
            .any(|(q, v)| (*q == p) == gleiches && verwandt(v, w))
    };
    a.iter().any(|(p, w)| {
        // "aus dem Jahr 1850 stammen" heißt "im Jahr 1850 entstehen".
        !w.starts_with("jahr")
            && !hat(&n, p, w, true)
            && hat(&n, p, w, false)
            && !hat(&a, p, w, false)
    })
}

/// Steht vor einer Zahl ein Wort, das ihr in der Vorlage fehlt? "1850" → "seit 1850", "für 1850"
fn zahl_verschoben(alt: &[Wort], neu: &[Wort]) -> Option<String> {
    let davor = |w: &[Wort], i: usize| {
        let v = w[..i]
            .iter()
            .rev()
            .find(|x| x.ende || !VOR_JAHR.contains(&x.w.as_str()));
        v.filter(|x| !x.ende).map_or(String::new(), |x| x.w.clone())
    };
    neu.iter()
        .enumerate()
        .filter(|(_, x)| ist_zahl(&x.w))
        .find_map(|(i, x)| {
            let v = davor(neu, i);
            let wort = v.as_str();
            let verschiebt = NEU_VOR_ZAHL.contains(&wort)
                || ["für", "nach"].contains(&wort) && jahr(&x.w).is_some();
            let vorher: Vec<String> = (0..alt.len())
                .filter(|k| alt[*k].w == x.w)
                .map(|k| davor(alt, k))
                .collect();
            (verschiebt && !vorher.is_empty() && !vorher.contains(&v))
                .then(|| format!("{v} {}", x.w))
        })
}

/// "mehr als 500", "über 500": ob es mehr oder weniger sind und die Zahl dazu.
fn grenzen(w: &[Wort]) -> Vec<(bool, &str)> {
    (1..w.len())
        .filter(|i| ist_zahl(&w[*i].w) && !w[i - 1].ende)
        .filter_map(|i| {
            let mehr = match w[i - 1].w.as_str() {
                "über" => true,
                "unter" => false,
                "als" if i > 1 && w[i - 2].w == "mehr" => true,
                "als" if i > 1 && w[i - 2].w == "weniger" => false,
                _ => return None,
            };
            Some((mehr, w[i].w.as_str()))
        })
        .collect()
}

/// Ein Komma vor dem Zitat leitet einen Nebensatz ein: "eine Mühle, „die nie schläft“".
fn zitat_ohne_komma(alt: &str, neu: &str) -> bool {
    let davor = |t: &str| t.split_once("⟦Z").map(|(v, _)| v.trim_end().to_string());
    alt.matches("⟦Z").count() == 1
        && davor(alt).is_some_and(|v| v.ends_with(','))
        && davor(neu).is_some_and(|v| v.ends_with(char::is_alphanumeric))
}

/// Wörter, die dasselbe sagen: Ihr Tausch ist kein Verlust.
fn gleich(text: &str) -> String {
    let tausch = [
        ("falls", "wenn"),
        ("etwa", "rund"),
        ("bereits", "schon"),
        ("aufgrund", "wegen"),
        ("Aufgrund", "wegen"),
        ("Wegen", "wegen"),
        ("einander", "sich"),
    ];
    text.split(' ')
        .map(|w| tausch.iter().find(|(a, _)| *a == w).map_or(w, |(_, b)| b))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Steht ein Nomen der Vorlage jetzt als Verb da? "führt zu einer Erneuerung des Rads" → "erneuert das Rad"
fn nomen_wird_verb(a: &[Wort], n: &[Wort]) -> bool {
    a.iter()
        .filter(|x| x.gross)
        .filter_map(|x| x.w.strip_suffix("ung"))
        .any(|stamm| {
            stamm.chars().count() >= 5
                && n.iter()
                    .any(|y| !y.gross && y.w.starts_with(stamm) && zahl(a, &y.w) == 0)
        })
}

/// Welche Wörter leerer Wendungen fehlen dürfen, weil in der Fassung ein Ersatz steht.
fn ersetzt(a: &[Wort], n: &[Wort]) -> Vec<&'static str> {
    let da = |w: &[Wort], liste: &[&str]| w.iter().any(|x| liste.contains(&x.w.as_str()));
    // "geht den Kosten nach", "es geht um die Kosten", aber nicht "geht von den Kosten aus"
    let geht = |e: &str| e != "geht" || hinten(n, "nach") || da(n, &["um"]);
    ERSATZ
        .iter()
        .filter(|(weg, _, _)| {
            // "sich", "mit" und "ist" allein machen noch keine Wendung.
            weg.iter().any(|w| {
                !["sich", "mit", "ist", "aus", "bei", "statt"].contains(w) && zahl(a, w) > 0
            })
        })
        .filter(|(_, kenn, _)| match *kenn {
            "" => true,
            // Diese Vorsilben stehen hinten.
            "statt" | "aus" | "bei" => hinten(a, kenn),
            _ => zahl(a, kenn) > 0,
        })
        .filter(|(weg, _, dafuer)| {
            n.iter()
                .any(|x| dafuer.contains(&x.w.as_str()) && geht(&x.w) && zahl(a, &x.w) == 0)
                || (dafuer == &WERDEN || dafuer == &FUEHRT_ZU) && nomen_wird_verb(a, n)
                || weg[0] == "gestaltet" && da(n, IST)
        })
        .flat_map(|(weg, _, _)| weg.iter().copied())
        .collect()
}

/// Die Vorlage ohne das, was wegfallen darf, weil es in der Fassung anders dasteht.
fn ohne_entbehrliches(alt: &str, neu: &str, n: &[Wort], gedeckt: &[&str], laut: bool) -> String {
    // "setzt trockenes Korn voraus" → "trockenes Korn ist nötig"
    let noetig = super::VERLANGT.is_match(alt)
        && (super::VERLANGT.is_match(neu) || super::MUSS.is_match(neu));
    let verlangt = [
        "setzt",
        "setzen",
        "setzte",
        "voraus",
        "erfordert",
        "erfordern",
        "erforderte",
    ];
    alt.split(' ')
        .filter(|t| {
            let w = t
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase();
            let w = w.as_str();
            let weg = gedeckt.contains(&w)
                // Ob verneint wird, zählt eine andere Regel.
                || w.starts_with("kein")
                || w == "insbesondere" && n.windows(2).any(|p| p[0].w == "vor" && p[1].w == "allem")
                || w.starts_with("vorliegend") && n.iter().any(|x| x.w.starts_with("dies"))
                || noetig && verlangt.contains(&w)
                || laut && (SAGT.contains(&w) || SAGT_AUCH.contains(&w));
            !weg
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Was an `neu` gegenüber `alt` verdächtig ist. Leer heißt: keine dieser Fehlerarten.
pub(super) fn verfaelscht(alt: &str, neu: &str) -> Vec<String> {
    // Ein leerer Vorspann ("Es lässt sich feststellen, dass") darf weg.
    let alt = super::ohne_leeres(alt, neu);
    let alt = alt.as_str();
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
        let heisst = paare(&a).any(|p| p == ("heißt", "das") || p == ("das", "heißt"));
        if ANKNUEPFEN.contains(&erstes.w.as_str()) && zahl(&a, &erstes.w) == 0
            || erstes.w == "so" && vorher.w != "so"
            || bedeutet(&n) && !bedeutet(&a) && !heisst
        {
            out.push("Fang den Satz nicht mit einem neuen Anschlusswort an.".into());
        }
    }
    let form = |p: &str, g: &str| zahl(&a, p) > zahl(&n, p) && zahl(&n, g) > zahl(&a, g);
    let schwach = |w: &str| {
        let (stamm, endung) = match (w.strip_suffix("ten"), w.strip_suffix("te")) {
            (Some(s), _) => (s, "en"),
            (None, Some(s)) => (s, "t"),
            _ => return None,
        };
        (stamm.chars().count() >= 3).then(|| format!("{stamm}{endung}"))
    };
    // "1850 ordnet er die Mühle zu" erzählt Vergangenes in der Gegenwart. Steht kein Jahr dabei, gilt es bis heute.
    let erzaehlt = nennt_jahr(&a)
        && summe(
            &a,
            &["seit", "heute", "derzeit", "bis", "seither", "seitdem"],
        ) == 0;
    let gekippt =
        |p: &str, g: &str| form(p, g) && !nennform(&n, g) || form(g, p) && !nennform(&a, g);
    // "bestand" und "besteht", "widersprach" und "widerspricht"
    let abgeleitet = UNTRENNBAR.iter().any(|v| {
        ZEITFORMEN.iter().any(|(p, g)| {
            let (p, g) = (format!("{v}{p}"), format!("{v}{g}"));
            gekippt(&p, &g) && !partizip(&a, &p) && !partizip(&n, &p)
        })
    });
    let schwach = a.iter().enumerate().any(|(i, x)| {
        schwach(&x.w).is_some_and(|g| form(&x.w, &g) && !partizip(&n, &g) && !eigenschaft(&a, i))
    }) || !erzaehlt
        && n.iter()
            .any(|x| schwach(&x.w).is_some_and(|g| form(&g, &x.w) && !partizip(&a, &g)));
    if schwach || ZEITFORMEN.iter().any(|(p, g)| gekippt(p, g)) || abgeleitet {
        out.push("Die Zeitform muss gleich bleiben.".into());
    }
    let vor_zahl = |w: &[Wort]| -> Vec<(String, String)> {
        let ohne: Vec<Wort> = w
            .iter()
            .filter(|x| !UNGENAU.contains(&x.w.as_str()))
            .map(|x| Wort {
                w: x.w.clone(),
                gross: x.gross,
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
    if let Some(was) = zahl_verschoben(&a, &n) {
        out.push(format!("\"{was}\" steht so nicht in der Vorlage."));
    }
    if let Some(wort) = bestimmt_geworden(&a, &n) {
        out.push(format!(
            "Vor \"{wort}\" steht kein \"die\", gemeint sind nicht alle."
        ));
    }
    if let Some(wort) = hervorhebung_verrutscht(HEBT_HERVOR, &a, &n) {
        out.push(format!(
            "\"{wort}\" muss vor demselben Wort stehen wie in der Vorlage."
        ));
    }
    if auswahl_verrutscht(&a, &n) {
        out.push("\"unter anderem\" muss vor derselben Aufzählung stehen.".into());
    }
    if herkunft_wird_ort(&a, &n) {
        out.push("\"aus\" und \"in\" sind vertauscht.".into());
    }
    if zitat_ohne_komma(alt, neu) {
        out.push("Vor dem Zitat fehlt das Komma.".into());
    }
    let nennt_nur = |w: &[Wort]| {
        let angefuehrt = hinten(w, "an") && summe(w, &["führt", "führen", "führte"]) > 0;
        summe(w, NENNT_NUR) + usize::from(angefuehrt)
    };
    if summe(&n, LEISTET) < summe(&a, LEISTET) && nennt_nur(&n) > nennt_nur(&a) {
        out.push("Etwas zu klären ist mehr, als es nur zu nennen.".into());
    }
    let richtet = ["richtet", "richten", "richtete", "richteten"];
    let orientiert = ["orientiert", "orientieren", "orientierte", "orientierten"];
    if summe(&n, &richtet) > 0
        && zahl(&n, "nach") == 0
        && (summe(&a, &orientiert) > 0 || summe(&a, &richtet) > 0 && zahl(&a, "nach") > 0)
    {
        out.push("Etwas richtet sich nach etwas, nicht an etwas.".into());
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
        .filter(|g| summe(&n, g) < summe(&a, g) - nur_ankuendigung(&a, g[0]))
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
    if ungenau(&n) > ungenau(&a) || knapp(&n) > knapp(&a) {
        out.push("Mach keine genaue Angabe ungenau.".into());
    }
    let (grenzen_alt, grenzen_neu) = (grenzen(&a), grenzen(&n));
    if grenzen_neu.iter().any(|g| !grenzen_alt.contains(g)) {
        out.push("Mach keine genaue Angabe ungenau.".into());
    }
    if grenzen_alt.iter().any(|g| !grenzen_neu.contains(g)) {
        out.push("Das \"mehr als\" oder \"weniger als\" vor der Zahl muss bleiben.".into());
    }
    let etwa = |w: &[Wort]| {
        paare(w)
            .filter(|(u, z)| UNGENAU.contains(u) && ist_zahl(z))
            .count()
    };
    if etwa(&n) + knapp(&n) < etwa(&a) && summe(&n, UNGENAU) < summe(&a, UNGENAU) {
        out.push("Das \"rund\" vor der Zahl fehlt.".into());
    }
    if quelle_am_ende(alt) && !quelle_am_ende(neu) {
        out.push("Die Quelle bleibt am Ende des Satzes.".into());
    }
    // "Es geht darum, … zu" begründet nichts.
    let geht_darum = if summe(&n, &["geht", "ging", "handelt"]) > 0 {
        n.iter().filter(|x| x.w == "darum" && x.ende).count()
    } else {
        0
    };
    if VERBINDER.iter().any(|g| {
        let ohne = if g.contains(&"darum") { geht_darum } else { 0 };
        summe(&n, g) > summe(&a, g) + ohne
    }) {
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
        let gedeckt = ersetzt(&a, &n);
        for v in VORSILBEN.iter().filter(|v| hinten(&a, v)) {
            let v = *v;
            // "stimmt … zu" → "zugestimmt", "zustimmt", "Zustimmung"
            let da = n.iter().any(|y| {
                y.w.strip_prefix(v).is_some_and(|rest| {
                    let vorn: String = rest.chars().take(4).collect();
                    rest.is_empty()
                        || rest.starts_with("ge")
                        || rest.starts_with("zu")
                        || vorn.chars().count() == 4 && a.iter().any(|x| x.w.starts_with(&vorn))
                })
            });
            let da = da || gedeckt.contains(&v);
            if !da {
                out.push(format!("Das \"{v}\" am Ende gehört zum Verb und fehlt."));
            }
        }
        // Eine Wendung deckt nur ihr eigenes "sich" oder "mit", nicht jedes im Satz.
        let fehlt_wort = |w: &str| zahl(&n, w) + usize::from(gedeckt.contains(&w)) < zahl(&a, w);
        if fehlt_wort("sich") && !kann {
            out.push("Behalt das Verb mit \"sich\".".into());
        }
        if hervorhebung_verrutscht(&[&["auch"]], &a, &n).is_some() {
            out.push("\"auch\" muss vor demselben Wort stehen wie in der Vorlage.".into());
        }
        let kein_ist = gedeckt.contains(&"ist") || zahl(&a, "geworden") > 0;
        if summe(&a, IST) > 0 && summe(&n, WIE_IST) == 0 && !kein_ist {
            out.push("Aus einem \"ist\" darf kein anderes Verb werden.".into());
        }
        // "führt unter den Gästen auch den Müller" sagt nur, wer auf der Liste steht.
        let listet = summe(&a, &["führt", "führte"]) > 0
            && zahl(&a, "unter") > 0
            && summe(&n, &["führt", "führte"]) == 0;
        // "beschreibt den Umbau der Mühle" → "stellt den Umbau der Mühle dar"
        let stellt_dar = zahl(&a, "beschreibt") > 0 && hinten(&n, "dar");
        // "…, so Berger"
        let so_wer = n
            .windows(3)
            .any(|p| p[0].ende && p[1].w == "so" && p[2].gross);
        if (summe(&a, SAGT) > 0 || listet)
            && summe(&n, SAGT) + summe(&n, SAGT_AUCH) == 0
            && !(summe(&a, SAGTE) > 0 && summe(&n, SAGTE_AUCH) > 0)
            && !so_wer
            && !stellt_dar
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
        // "führt ein Buch, um Korn zu sparen" nennt keine Folge.
        let zu_etwas = a
            .windows(2)
            .any(|p| p[0].w == "zur" || p[0].w == "zu" && (p[1].gross || !p[1].ende));
        let fuehrt_zu = summe(&a, &["führt", "führte", "führen", "geführt"]) > 0 && zu_etwas;
        let schon = fuehrt_zu || summe(&a, SCHON_URSACHE) > 0;
        let durch = ["durch", "infolge", "dank"];
        let zeit_weg =
            summe(&n, ZEITLICH) < summe(&a, ZEITLICH) && summe(&n, &durch) > summe(&a, &durch);
        if (summe(&n, URSACHE) > summe(&a, URSACHE) || zeit_weg) && !schon {
            out.push("Erfinde keine Begründung.".into());
        }
        let neue_orte = in_name(neu);
        let fest = |o: &str| {
            !TEIL_DER_ARBEIT.contains(&o) && !(o == "Anspruch" && alt.contains(" nimmt "))
        };
        if in_name(alt)
            .iter()
            .any(|o| fest(o) && !neue_orte.contains(o))
        {
            out.push("\"in\" und das Wort danach bleiben zusammen.".into());
        }
        // "A, B und C sowie D" → "A, B, C sowie D"
        let sowie = zahl(&a, "sowie") > 0 && zahl(&n, "sowie") == zahl(&a, "sowie");
        if zahl(&n, "und") + usize::from(sowie) < zahl(&a, "und") {
            out.push("Zähl auf wie in der Vorlage, mit \"und\".".into());
        }
        if fehlt_wort("mit") {
            out.push("Das \"mit\" muss bleiben.".into());
        }
        let rest = ohne_entbehrliches(alt, neu, &n, &gedeckt, laut);
        out.extend(super::umbau::verloren(&gleich(&rest), &gleich(neu)));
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

    #[test]
    fn worauf_sich_ein_wort_bezieht() {
        abgelehnt(
            "Am Wehr stritten alte Müller, junge schwiegen.",
            "Am Wehr stritten die alten Müller, die jungen schwiegen.",
        );
        erlaubt(
            "Die alten Müller stritten am Wehr.",
            "Am Wehr stritten die alten Müller.",
        );
        abgelehnt(
            "Gemahlen wurden unter anderem Roggen und Hafer.",
            "Roggen und Hafer wurden unter anderem gemahlen.",
        );
        erlaubt(
            "Gemahlen wurden unter anderem Roggen und Hafer.",
            "Unter anderem Roggen und Hafer wurden gemahlen.",
        );
        abgelehnt(
            "Das Rad dreht sich nur bei Hochwasser.",
            "Nur das Rad dreht sich bei Hochwasser.",
        );
        erlaubt(
            "Das Rad dreht sich nur bei Hochwasser.",
            "Nur bei Hochwasser dreht sich das Rad.",
        );
        let auch = "Die Mühle war auch nach dem Sturm die größte.";
        setze_streng(true);
        abgelehnt(auch, "Nach dem Sturm war auch die Mühle die größte.");
        erlaubt(auch, "Auch nach dem Sturm war die Mühle die größte.");
        setze_streng(false);
        abgelehnt(
            "Die Säcke kamen aus dem Speicher.",
            "Die Säcke kamen in den Speicher.",
        );
    }

    #[test]
    fn zahlen_und_zeiten() {
        let alt = "Der Müller verkaufte 1890 das Haus.";
        abgelehnt(alt, "Der Müller verkaufte seit 1890 das Haus.");
        abgelehnt(alt, "Der Müller verkaufte das Haus vor dem Herbst 1890.");
        erlaubt(alt, "1890 verkaufte der Müller das Haus.");
        abgelehnt(
            "Die Mühle mahlte rund 500 Säcke.",
            "Die Mühle mahlte 500 Säcke.",
        );
        abgelehnt(
            "Die Mühle mahlte 500 Säcke.",
            "Die Mühle mahlte mehr als 500 Säcke.",
        );
        abgelehnt("Dem Dorf fehlt ein Bäcker.", "Dem Dorf fehlte ein Bäcker.");
        abgelehnt("Das Wehr besteht aus Holz.", "Das Wehr bestand aus Holz.");
        // Wer 1890 in der Gegenwart erzählt, darf auch die Vergangenheit nehmen.
        erlaubt("1890 fehlt ein Bäcker.", "Ein Bäcker fehlte 1890.");
        // Ein Partizip oder eine Nennform ist keine andere Zeit.
        erlaubt("Das Korn wurde verkauft.", "Er verkaufte das Korn.");
        erlaubt(
            "Eine direkte Rinne versorgt sie.",
            "Sie versorgt direkt eine Rinne.",
        );
    }

    #[test]
    fn verben_und_ihre_woerter() {
        abgelehnt(
            "Kapitel 2 erklärt den Mahlgang.",
            "Kapitel 2 erwähnt den Mahlgang.",
        );
        erlaubt(
            "Kapitel 2 erklärt den Mahlgang.",
            "Den Mahlgang erläutert Kapitel 2.",
        );
        abgelehnt(
            "Der Lohn orientierte sich am Korn.",
            "Der Lohn richtete sich am Korn.",
        );
        abgelehnt(
            "Er beschreibt eine Mühle, ⟦Za⟧ ⟦Qa⟧.",
            "Er beschreibt eine Mühle ⟦Za⟧ ⟦Qa⟧.",
        );
        erlaubt(
            "Das war die Zeit, in der die Mühle stand.",
            "In dieser Zeit, in der die Mühle stand, war das so.",
        );
    }

    #[test]
    fn leere_verben_brauchen_einen_ersatz() {
        setze_streng(true);
        let laerm = "Das Mahlen war mit großem Lärm verbunden.";
        erlaubt(laerm, "Das Mahlen verursachte großen Lärm.");
        abgelehnt(laerm, "Das Mahlen dämpfte großen Lärm.");
        let schau = "Die Vorführung der Steine findet im Sommer statt.";
        erlaubt(schau, "Die Steine werden im Sommer vorgeführt.");
        abgelehnt(schau, "Die Vorführung der Steine endet im Sommer.");
        let thema = "Die Arbeit befasst sich mit den Kosten der Mühle.";
        erlaubt(thema, "Die Arbeit geht den Kosten der Mühle nach.");
        abgelehnt(thema, "Die Arbeit geht von den Kosten der Mühle aus.");
        erlaubt(
            "Der Müller stimmte dem Bau zu.",
            "Der Müller hat dem Bau zugestimmt.",
        );
        abgelehnt(
            "Der Müller stimmte dem Bau zu.",
            "Der Müller bestimmte den Bau.",
        );
        abgelehnt(
            "Seit dem Sturm kommen weniger Bauern.",
            "Durch den Sturm kommen weniger Bauern.",
        );
        abgelehnt(
            "Der Wirt führt unter den Gästen auch den Müller.",
            "Unter den Gästen des Wirts ist auch der Müller.",
        );
        setze_streng(false);
    }

    #[test]
    fn ausnahmen_gelten_nicht_zu_weit() {
        // "nur" und "auch" kündigen keinen Nebensatz an, "dazu" schon.
        abgelehnt(
            "Der Müller sagte nur, dass das Rad steht.",
            "Der Müller sagte, dass das Rad steht.",
        );
        abgelehnt(
            "Der Müller wusste auch, dass das Rad steht.",
            "Der Müller wusste, dass das Rad steht.",
        );
        // Ein Hilfsverb im Nebensatz macht aus dem Verb im Hauptsatz kein Partizip.
        abgelehnt(
            "Der Müller verkaufte das Korn, das gemahlen worden war.",
            "Der Müller verkauft das Korn, das gemahlen worden war.",
        );
        abgelehnt(
            "Die Bauern kamen und konnten mahlen.",
            "Die Bauern kommen und konnten mahlen.",
        );
        erlaubt(
            "Das Korn wurde im Herbst verkauft.",
            "Im Herbst verkaufte der Müller das Korn.",
        );
        // "das" und "einst" sind hier keine Begleiter.
        abgelehnt("Das bedeutete Arbeit.", "Arbeit bedeutet das.");
        abgelehnt("Einst mahlte Anna Korn.", "Anna mahlt einst Korn.");
        // Doppelte Artikel nach "dass" und am Satzanfang.
        abgelehnt(
            "Die Bauern wussten, dass die Mühle steht.",
            "Die Bauern wussten, dass die die Mühle steht.",
        );
        abgelehnt(
            "Das Rad steht. Die Mühle mahlt.",
            "Das Rad steht. Die die Mühle mahlt.",
        );
        erlaubt(
            "Den Bauern, die die Mühle besaßen, gehörte das Korn.",
            "Das Korn gehörte den Bauern, die die Mühle besaßen.",
        );
        abgelehnt(
            "Die Säcke kamen aus drei Dörfern.",
            "Die Säcke kamen in drei Dörfer.",
        );
    }

    #[test]
    fn grenzen_von_zahlen() {
        let mehr = "Die Mühle mahlte mehr als 500 Säcke.";
        abgelehnt(mehr, "500 Säcke mahlte die Mühle.");
        abgelehnt(mehr, "Weniger als 500 Säcke mahlte die Mühle.");
        erlaubt(mehr, "Über 500 Säcke mahlte die Mühle.");
        abgelehnt(
            "Die Mühle mahlte über 500 Säcke.",
            "Unter 500 Säcke mahlte die Mühle.",
        );
        abgelehnt(
            "Die Mühle mahlte rund 500 Säcke für rund 30 Höfe.",
            "Für 30 Höfe mahlte die Mühle rund 500 Säcke.",
        );
        abgelehnt(
            "Der Lohn stieg um 50 Gulden.",
            "Der Lohn stieg rund um 50 Gulden.",
        );
        abgelehnt(
            "Die Mühle mahlte seit dem Herbst 1890 Korn.",
            "Vor dem Herbst 1890 mahlte die Mühle Korn.",
        );
        abgelehnt(
            "Nur 5 Müller mahlten 50 Säcke.",
            "5 Müller mahlten nur 50 Säcke.",
        );
        // "1850 Höfe" ist kein Jahr.
        abgelehnt(
            "Die Mühle versorgt 1850 Höfe.",
            "1850 Höfe versorgte die Mühle.",
        );
    }

    #[test]
    fn eine_wendung_deckt_nur_sich_selbst() {
        setze_streng(true);
        abgelehnt(
            "Das Mahlen war mit Lärm verbunden und mit Staub.",
            "Das Mahlen verursachte Lärm und Staub.",
        );
        abgelehnt(
            "Roggen und Hafer und Gerste kamen sowie Mehl.",
            "Roggen, Hafer, Gerste kamen sowie Mehl.",
        );
        abgelehnt(
            "Seit dem Sturm führt der Müller ein Buch, um Korn zu sparen.",
            "Durch den Sturm führt der Müller ein Buch, um Korn zu sparen.",
        );
        abgelehnt(
            "Berger sieht in der Mühle den Stolz des Dorfes ⟦Qa⟧.",
            "Der Stolz des Dorfes ist so Berger die Mühle ⟦Qa⟧.",
        );
        setze_streng(false);
    }

    #[test]
    fn seltsame_eingaben_stuerzen_nicht_ab() {
        let stuecke = [
            "ß",
            "İ",
            "ẞen",
            "ßen",
            "en",
            "te",
            "⟦Qa⟧",
            "⟦Za⟧",
            "⟦",
            "⟧",
            "(",
            ")",
            ",",
            ", ",
            "–",
            "„",
            "“",
            ".",
            "é",
            "🙂",
            "\u{301}",
            "nur",
            "auch",
            "die",
            "unter",
            "anderem",
            "1890",
            "500.",
            "mehr als",
            "seit",
            "aus",
            "in",
            "zu",
            "Korn",
            "dazu, dass",
            "",
        ];
        let mut z: u64 = 7;
        let mut satz = || {
            let mut s = String::new();
            for _ in 0..8 {
                z = z
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                s.push_str(stuecke[(z >> 33) as usize % stuecke.len()]);
                if (z >> 60) & 3 != 0 {
                    s.push(' ');
                }
            }
            s
        };
        setze_streng(true);
        for _ in 0..3000 {
            verfaelscht(&satz(), &satz());
        }
        setze_streng(false);
    }
}
