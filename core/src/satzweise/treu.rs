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
/// Verben, denen ohne "ein" am Ende etwas fehlt: "ordnet … ein", "setzt … ein".
const MIT_EIN: &[&str] = &[
    "ordnet",
    "ordnen",
    "ordnete",
    "ordneten",
    "setzt",
    "setzen",
    "setzte",
    "setzten",
    "führt",
    "führen",
    "führte",
    "führten",
    "stellt",
    "stellen",
    "stellte",
    "stellten",
    "teilt",
    "teilen",
    "teilte",
    "teilten",
    "nimmt",
    "nehmen",
    "nahm",
    "nahmen",
    "bringt",
    "bringen",
    "brachte",
    "brachten",
    "richtet",
    "richten",
    "richtete",
    "richteten",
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

/// "für ein wenig schön" → "für wenig schön": Ohne "ein" heißt es fast das Gegenteil.
fn ein_wenig_weg(alt: &[Wort], neu: &[Wort]) -> bool {
    let mit_ein = |w: &[Wort]| paare(w).filter(|p| *p == ("ein", "wenig")).count();
    let ohne_ein = |w: &[Wort]| zahl(w, "wenig") - mit_ein(w);
    mit_ein(neu) < mit_ein(alt) && ohne_ein(neu) > ohne_ein(alt)
}

/// "lief 1850" → "fand 1850": Ohne "statt" fehlt dem Verb etwas. "fand sich", "fand heraus" und "fand Korn" sind ganz.
fn fand_ohne_statt(alt: &[Wort], neu: &[Wort]) -> bool {
    let fand = ["findet", "finden", "fand", "fanden"];
    let wie_oft = |w: &[Wort]| fand.iter().map(|f| zahl(w, f)).sum::<usize>();
    wie_oft(alt) == 0
        && neu.iter().enumerate().any(|(i, x)| {
            // Bis zum Ende des Satzteils nur Zeit und Ort: Dann ist nichts da, was jemand gefunden hat.
            let rest: Vec<&Wort> = neu[i + 1..]
                .iter()
                .scan(false, |fertig, y| {
                    let war = *fertig;
                    *fertig |= y.ende;
                    (!war).then_some(y)
                })
                .collect();
            let angabe = |k: usize| {
                rest[..k].iter().rev().take(3).any(|y| {
                    VERHAELTNIS.contains(&y.w.as_str())
                        || ["im", "am", "beim"].contains(&y.w.as_str())
                })
            };
            fand.contains(&x.w.as_str())
                && !x.ende
                && !neu
                    .iter()
                    .any(|y| ["statt", "sich", "heraus"].contains(&y.w.as_str()))
                && rest.iter().enumerate().all(|(k, y)| !y.gross || angabe(k))
        })
}

/// "Davor lief es" → "Davor lief sie": Gemeint ist jetzt etwas anderes.
fn es_wird_sie(alt: &[Wort], neu: &[Wort]) -> bool {
    zahl(neu, "es") < zahl(alt, "es")
        && zahl(neu, "sie") > zahl(alt, "sie")
        // "es mahlt Korn" → "sie mahlt Korn" ist richtig, wenn die Mühle im selben Satz steht.
        && !alt.windows(2).any(|p| ["die", "eine"].contains(&p[0].w.as_str()) && p[1].gross)
}

/// Namen aus den Quellen des Absatzes, klein geschrieben und ohne Ämter und Vereine.
fn personen() -> Vec<String> {
    // Auch Ämter und Vereine stehen als Quelle da. "die Stadt" ist richtig.
    let amt = [
        "stadt",
        "land",
        "bund",
        "amt",
        "kammer",
        "verein",
        "verband",
        "festival",
        "ministerium",
        "universität",
        "zentrale",
        "zentrum",
        "institut",
        "gesellschaft",
        "zeitung",
        "standard",
        "falter",
        "kurier",
        "presse",
        "organisation",
        "museum",
    ];
    crate::text::active_names()
        .iter()
        .map(|n| crate::py::lower(n))
        .filter(|n| !amt.iter().any(|a| n.ends_with(a)))
        .collect()
}

/// "den Berger so nennt" → "den der Berger so nennt": Vor einen Namen aus den Quellen kommt kein Artikel.
fn artikel_vor_name(alt: &[Wort], neu: &[Wort]) -> bool {
    // ", den Berger so nennt": Nach dem Komma ist "den" ein Fürwort, kein Artikel.
    let mit_artikel = |w: &[Wort], name: &str| {
        (1..w.len()).any(|i| {
            let fuerwort = i > 1 && w[i - 2].ende && !w[i - 1].gross;
            w[i].w == name && !w[i - 1].ende && ARTIKEL.contains(&w[i - 1].w.as_str()) && !fuerwort
        })
    };
    personen()
        .iter()
        .any(|n| mit_artikel(neu, n) && !mit_artikel(alt, n))
}

/// "die Werte von Land und Kammer" → "die Werte Land und Kammer": Zwischen den Nomen fehlt das Verhältniswort.
fn verhaeltniswort_weg(alt: &[Wort], neu: &[Wort]) -> bool {
    let nebeneinander = |w: &[Wort]| -> Vec<(String, String)> {
        w.windows(2)
            .enumerate()
            .filter(|(i, p)| {
                let vorn = *i == 0 || w[i - 1].ende;
                p[0].gross && !p[0].ende && p[1].gross && !vorn
            })
            .map(|(_, p)| (p[0].w.clone(), p[1].w.clone()))
            .collect()
    };
    let vorher = nebeneinander(alt);
    nebeneinander(neu).iter().any(|p| {
        !vorher.contains(p)
            && zahl(alt, &p.1) == 1
            && paare(alt).any(|(v, y)| y == p.1 && VERHAELTNIS.contains(&v))
    })
}

/// "dass die Mühle stehe seit jeher still für ⟦Z1⟧": Nach "dass" gehört das Verb ans Ende.
fn verb_nicht_am_ende(alt: &str, neu: &str) -> bool {
    let dass = |t: &str| t.matches(" dass ").count();
    if dass(neu) <= dass(alt) {
        return false;
    }
    let Some((_, rest)) = neu.rsplit_once(" dass ") else {
        return false;
    };
    // Bis zum Ende des Satzes oder zur Quelle. Der Punkt in "St. Veit" beendet keinen Satz.
    let mut teil: Vec<&str> = Vec::new();
    for w in rest.split_whitespace() {
        if w.starts_with("⟦Q") {
            break;
        }
        // Hinter einem Einschub geht der Satz weiter: "dass es den Wunsch (oder das Bedürfnis) gibt"
        if w.starts_with('(') {
            return false;
        }
        teil.push(w);
        if w.ends_with([';', ':', '?', '!']) || w.ends_with('.') && w.chars().count() > 4 {
            break;
        }
    }
    let rest = teil.join(" ");
    // Nach einem Komma kann der Hauptsatz kommen, nach "als" und "wie" ein Vergleich.
    if rest.contains([',', '–']) || rest.contains(" als ") || rest.contains(" wie ") {
        return false;
    }
    rest.split_whitespace()
        .next_back()
        .is_some_and(|w| w.starts_with("⟦Z") || w.starts_with(char::is_uppercase))
}

/// "zog 1850 an den Bach" → "verlegte 1850 an den Bach": Verlegen kann man nur etwas.
fn verlegt_nichts(alt: &[Wort], neu: &[Wort]) -> bool {
    let zieht = [
        "zieht",
        "ziehen",
        "zog",
        "zogen",
        "wechselt",
        "wechseln",
        "wechselte",
        "wechselten",
    ];
    let verlegt = ["verlegt", "verlegen", "verlegte", "verlegten"];
    let wie_oft = |w: &[Wort], liste: &[&str]| liste.iter().map(|l| zahl(w, l)).sum::<usize>();
    wie_oft(alt, &zieht) > wie_oft(neu, &zieht)
        && wie_oft(neu, &verlegt) > wie_oft(alt, &verlegt)
        && !neu.iter().any(|x| {
            WERDEN.contains(&x.w.as_str())
                || ["worden", "sich", "seinen", "ihren", "sein", "ihr"].contains(&x.w.as_str())
        })
}

/// "der 1850 80 Säcke zählte" → "und zählte": Das Verb aus dem Nebensatz gehört jetzt zu etwas anderem.
fn verb_aus_nebensatz(alt: &[Wort], neu: &[Wort]) -> Option<String> {
    // "zeigt, dass sie 1850 begann und 80 Säcke hatte" → "zeigt: Sie begann 1850 und hatte 80 Säcke" ist in Ordnung.
    if zahl(neu, "dass") < zahl(alt, "dass") {
        return None;
    }
    let nach_und = |w: &[Wort], v: &str| paare(w).any(|p| p == ("und", v));
    let am_ende = |v: &str| alt.iter().any(|x| x.w == v && x.ende && !x.gross);
    paare(neu)
        .filter(|(u, v)| *u == "und" && (v.ends_with("te") || v.ends_with("ten")))
        .find(|(_, v)| {
            v.chars().count() >= 5 && zahl(alt, v) == 1 && am_ende(v) && !nach_und(alt, v)
        })
        .map(|(_, v)| v.to_string())
}

/// "In Krems liegen die Preise zwischen 40 und 49" → "Die Preise zwischen 40 und 49 liegen in Krems"
fn spanne_verrutscht(alt: &[Wort], neu: &[Wort]) -> bool {
    // Wo die Spanne steht und wo das Verb, das sie nennt.
    let stellen = |w: &[Wort]| {
        let spanne = w
            .windows(2)
            .position(|p| p[0].w == "zwischen" && ist_zahl(&p[1].w))?;
        let verb = w.iter().position(|x| {
            [
                "liegt",
                "liegen",
                "lag",
                "lagen",
                "schwankt",
                "schwanken",
                "schwankte",
                "schwankten",
            ]
            .contains(&x.w.as_str())
        })?;
        Some((spanne, verb))
    };
    let (Some((s, v)), Some((s2, v2))) = (stellen(alt), stellen(neu)) else {
        return false;
    };
    // "Zwischen 40 und 49 liegen die Preise" sagt dasselbe.
    v < s && v2 > s2 && s2 > 0 && !neu[s2 - 1].ende
}

/// "Die Zahlen sind Schätzungen, oft vom Müller" → "Schätzungen zu den Zahlen sind oft vom Müller": Was über die Zahlen
/// gesagt wurde, steht nur noch als Gegenstand da.
fn aussage_wird_gegenstand(alt: &[Wort], neu: &[Wort]) -> bool {
    let ist = |w: &[Wort]| w.iter().position(|x| IST.contains(&x.w.as_str()));
    let (Some(i), Some(k)) = (ist(alt), ist(neu)) else {
        return false;
    };
    let Some(was) = alt.get(i + 1).filter(|x| x.gross && !alt[i].ende) else {
        return false;
    };
    let Some(vorn) = neu[..k].iter().position(|x| x.w == was.w) else {
        return false;
    };
    neu[vorn + 1..k]
        .iter()
        .any(|x| VERHAELTNIS.contains(&x.w.as_str()) && zahl(neu, &x.w) > zahl(alt, &x.w))
}

/// "wertet die Ernte aus" → "bewertet die Ernte aus": Das Verb ist neu, die Vorsilbe am Ende gehört noch zum alten.
fn vorsilbe_vom_alten_verb(alt: &[Wort], neu: &[Wort]) -> bool {
    // Der Satzteil, den die Vorsilbe abschließt.
    let teil = |w: &[Wort], v: &str| -> Option<Vec<String>> {
        let ende = (0..w.len()).find(|i| {
            w[*i].w == v
                && !w[*i].gross
                && (w[*i].ende || w.get(i + 1).is_some_and(|y| y.w == "und" || y.w == "oder"))
        })?;
        let klein = w[..ende].iter().filter(|x| !x.gross);
        Some(klein.map(|x| x.w.clone()).collect())
    };
    let verb = |w: &str| {
        w.chars().count() >= 4
            && ![
                "nicht", "jetzt", "sonst", "selbst", "zuletzt", "fast", "damit", "somit", "seit",
                "heute",
            ]
            .contains(&w)
            && (w.ends_with('t') || w.ends_with("te") || ZEITFORMEN.iter().any(|(p, _)| *p == w))
    };
    VORSILBEN.iter().any(|v| {
        let (Some(a), Some(n)) = (teil(alt, v), teil(neu, v)) else {
            return false;
        };
        // "ordnet … zu" → "ordnete … zu" ist dasselbe Verb, "hält fest" und "stellt fest" sagen dasselbe.
        let bekannt = |x: &str| {
            let stamm: String = x.chars().take(4).collect();
            alt.iter().any(|y| y.w.starts_with(&stamm)) || *v == "fest" && x.starts_with("stell")
        };
        a.iter().any(|x| verb(x) && zahl(neu, x) == 0)
            && !n.iter().any(|x| verb(x) && bekannt(x))
            && n.iter().any(|x| verb(x))
    })
}

/// "Räder, Siebe und Karren als Ersatz für Esel" → "Als Ersatz für Esel Karren, Siebe und Räder": Vorn gilt das "als" für
/// die ganze Aufzählung.
fn als_gilt_fuer_alles(alt: &str, neu: &str) -> bool {
    let Some((davor, _)) = alt.split_once(" als ") else {
        return false;
    };
    neu.starts_with("Als ")
        && davor.contains(", ")
        && davor
            .rsplit_once(", ")
            .is_some_and(|(_, letztes)| letztes.contains(" und "))
}

/// "ein Rad": ein Nomen mit "ein" davor, höchstens ein Wort dazwischen.
fn mit_ein(w: &[Wort]) -> Vec<&str> {
    let ein = |x: &Wort| ["ein", "eine", "einen", "einem", "einer"].contains(&x.w.as_str());
    (1..w.len())
        .filter(|i| w[*i].gross && !w[i - 1].ende && !w[i - 1].gross)
        .filter(|i| ein(&w[i - 1]) || *i > 1 && !w[i - 2].ende && ein(&w[i - 2]))
        .map(|i| w[i].w.as_str())
        .collect()
}

/// Die Forschungsfrage steht an mehreren Stellen einer Arbeit und muss überall gleich lauten.
fn forschungsfrage(alt: &str) -> Option<String> {
    let klein = alt.to_lowercase();
    let ab = ["inwiefern ", "inwieweit "]
        .iter()
        .find_map(|w| klein.find(w));
    let frage = klein.contains("frage") && klein.trim_end().ends_with('?');
    let ab = ab.or_else(|| klein.rfind(": ").filter(|_| frage).map(|i| i + 2))?;
    Some(
        klein[ab..]
            .trim_end_matches(['.', '?', '!', ' '])
            .to_string(),
    )
}

/// "waren neben Berger unter anderem" → "waren neben Berger, unter anderem": ein Komma, wo vorher keins war.
fn komma_dazwischen(alt: &str, neu: &str) -> bool {
    let paare = |t: &str, komma: bool| -> Vec<(String, String)> {
        let w: Vec<&str> = t.split_whitespace().collect();
        w.windows(2)
            .filter(|p| p[0].ends_with(',') == komma && p[1].starts_with(char::is_alphabetic))
            .map(|p| {
                (
                    p[0].trim_end_matches(',').into(),
                    p[1].trim_end_matches([',', '.']).into(),
                )
            })
            .collect()
    };
    let ohne = paare(alt, false);
    paare(neu, true).iter().any(|p| ohne.contains(p))
}

/// Was in einer Arbeit mit Quellen beim Gegenlesen angestrichen wurde.
fn angestrichen(alt: &str, neu: &str, a: &[Wort], n: &[Wort]) -> Vec<&'static str> {
    let mut out = Vec::new();
    let summe = |w: &[Wort], liste: &[&str]| liste.iter().map(|l| zahl(w, l)).sum::<usize>();
    let mit = |w: &[Wort], stamm: &str| w.iter().filter(|x| x.w.starts_with(stamm)).count();
    let dazu = |stamm: &str| mit(n, stamm) > mit(a, stamm);
    if forschungsfrage(alt).is_some_and(|f| !neu.to_lowercase().contains(&f)) {
        out.push("Die Forschungsfrage muss Wort für Wort gleich bleiben.");
    }
    // "nennt Berger sie" → "nennt er sie": Ob Berger ein Mann ist, steht nirgends.
    let leute = personen();
    let person = |w: &[Wort]| w.iter().filter(|x| x.gross && leute.contains(&x.w)).count();
    let fuer = |w: &[Wort]| {
        summe(w, &["er", "sie", "ihm", "ihn", "ihr"])
            + w.iter()
                .filter(|x| ["seine", "ihre"].iter().any(|s| x.w.starts_with(s)))
                .count()
    };
    if person(a) > 0 && fuer(n) > fuer(a) {
        out.push("Schreib den Namen hin, kein \"er\" oder \"sie\" dafür.");
    }
    // ", so Berger 2010 (vgl. Berger, 2010)"
    let so = |w: &[Wort]| {
        let drei = w.windows(3);
        drei.filter(|p| p[0].ende && p[1].w == "so" && leute.contains(&p[2].w))
            .count()
    };
    if so(n) > so(a) && neu.contains("⟦Q") {
        out.push("Die Quelle steht schon da, häng kein \"so …\" mit dem Namen an.");
    }
    // "das Rad und die übrigen Teile": Übrig bleibt erst etwas, wenn das andere genannt ist.
    let davor = |w: &[Wort]| -> Option<Vec<String>> {
        let rest = [
            "übrige",
            "übrigen",
            "übriges",
            "übriger",
            "übrigem",
            "restliche",
            "restlichen",
        ];
        let i = w.iter().position(|x| rest.contains(&x.w.as_str()))?;
        Some(
            w[..i]
                .iter()
                .filter(|x| x.gross)
                .map(|x| x.w.clone())
                .collect(),
        )
    };
    if let (Some(x), Some(y)) = (davor(a), davor(n)) {
        if x.iter().any(|w| !y.contains(w) && zahl(n, w) > 0) {
            out.push("\"übrig\" darf erst nach dem kommen, was schon genannt ist.");
        }
    }
    // "führt Räder als Beispiel an" → "führt ein Rad als Beispiel an"
    let bisher = mit_ein(a);
    let mehrzahl = |w: &str| {
        (0..a.len()).any(|i| {
            let wessen =
                i > 0 && ["des", "eines", "dieses", "jedes"].contains(&a[i - 1].w.as_str());
            let endung = a[i].w.strip_prefix(w);
            a[i].gross
                && !wessen
                && endung.is_some_and(|e| ["s", "e", "n", "en", "er"].contains(&e))
        })
    };
    if mit_ein(n)
        .iter()
        .any(|w| !bisher.contains(w) && zahl(a, w) == 0 && mehrzahl(w))
    {
        out.push("Aus der Mehrzahl darf keine Einzahl werden.");
    }
    if neu.contains(" im Preis") && zahl(n, "inklusive") > 0 && !alt.contains(" im Preis") {
        out.push("\"im Preis\" und \"inklusive\" sagen dasselbe, schreib \"enthalten\".");
    }
    if komma_dazwischen(alt, neu) {
        out.push("Setz kein neues Komma zwischen zwei Wörter, die zusammengehören.");
    }
    let striche = |t: &str| t.matches(['–', '—']).count();
    if striche(neu) > striche(alt) {
        out.push("Setz keine Gedankenstriche.");
    }
    let letztes = |w: &[Wort], v: &str| (1..w.len()).any(|i| w[i].w == v && w[i - 1].w == "und");
    // "stritt, stimmte zu und band" → "stritt und stimmte zu, band": Das "und" gehört vor das letzte Glied.
    let und_vorn = (1..n.len()).any(|i| {
        let v = n[i].w.as_str();
        !n[i].gross
            && n[i - 1].ende
            && letztes(a, v)
            && !letztes(n, v)
            && n[..i].iter().any(|x| x.w == "und")
            && !n[i..].iter().any(|x| x.w == "und")
    });
    if und_vorn {
        out.push("Das \"und\" gehört vor das letzte Glied der Aufzählung.");
    }
    // "das Rad am Kamp und an der Brücke" → "das Rad am Kamp und das an der Brücke": Aus einem werden zwei.
    let noch_eins = |w: &[Wort]| {
        let drei = w
            .windows(3)
            .filter(|p| !p[0].ende && !p[1].ende && p[0].w == "und");
        drei.filter(|p| {
            ARTIKEL.contains(&p[1].w.as_str()) && VERHAELTNIS.contains(&p[2].w.as_str())
        })
        .count()
    };
    if noch_eins(n) > noch_eins(a) {
        out.push("Mach aus einer Sache nicht zwei.");
    }
    // "im Urteil von Bergers"
    let von_s = |w: &[Wort]| {
        paare(w).any(|(x, y)| {
            x == "von"
                && y.strip_suffix('s')
                    .is_some_and(|n| leute.iter().any(|l| l == n))
        })
    };
    if von_s(n) && !von_s(a) {
        out.push("Nach \"von\" kommt der Name ohne \"s\".");
    }
    // "soll es bleiben" → "soll dies gelten"
    let gilt = |w: &[Wort]| {
        ["gilt", "gelt", "galt", "gült"]
            .iter()
            .map(|s| mit(w, s))
            .sum::<usize>()
    };
    if gilt(n) > gilt(a) && zahl(n, "dies") > zahl(a, "dies") {
        out.push("Dass etwas gilt, steht nicht in der Vorlage.");
    }
    if mit(a, "bleib") > mit(n, "bleib") && (dazu("andauer") || dazu("dauer")) {
        out.push("Was irgendwo bleibt, dauert nicht an.");
    }
    if n.first().is_some_and(|x| x.w == "und") && a.first().is_some_and(|x| x.w != "und") {
        out.push("Fang den Satz nicht mit \"Und\" an.");
    }
    if zahl(n, "zusätzlich") > zahl(a, "zusätzlich") && zahl(n, "hinzu") > 0 {
        out.push("\"zusätzlich\" und \"hinzu\" sagen dasselbe.");
    }
    let tritt_auf = hinten(n, "auf") && summe(n, &["tritt", "treten", "trat", "traten"]) > 0;
    if mit(a, "stamm") > mit(n, "stamm") && (dazu("entst") || tritt_auf) {
        out.push("Zahlen und Angaben stammen von etwas, sie entstehen nicht.");
    }
    if dazu("entstamm") {
        out.push("Schreib \"stammt von\" oder \"stammt aus\".");
    }
    let stuetzt = ["stützt", "stützen", "stützte", "stützten"];
    if summe(a, &stuetzt) > summe(n, &stuetzt) && (dazu("bezieh") || dazu("bezog")) {
        out.push("Auf Quellen stützt man sich, man bezieht sich nicht nur darauf.");
    }
    if mit(a, "beleg") > mit(n, "beleg") && dazu("stütz") && zahl(n, "sich") == 0 {
        out.push("Begriffe belegt man, man stützt sie nicht.");
    }
    let these = [
        "these",
        "argument",
        "annahme",
        "hypothese",
        "aussage",
        "behauptung",
        "vermutung",
    ];
    if dazu("untermauer") && !these.iter().any(|w| alt.to_lowercase().contains(w)) {
        out.push("Untermauern kann man nur eine These, schreib \"belegt\".");
    }
    if dazu("schwank") && mit(a, "variier") == 0 {
        out.push("Dass die Werte schwanken, steht nicht in der Vorlage.");
    }
    // "hatten Sprüche auf Zetteln gedruckt" → "hatten Sprüche auf Zetteln stehen"
    if summe(n, &HABEN[..4]) > 0 && zahl(n, "stehen") > 0 && zahl(a, "stehen") == 0 {
        out.push("\"etwas stehen haben\" ist Umgangssprache, behalt das Verb.");
    }
    // "105 Gulden aus 1850 …" am Satzanfang. Ein Jahr darf vorn stehen.
    let ziffer = |t: &str| {
        let w = zerlege(t);
        w.first().is_some_and(|x| {
            ist_zahl(&x.w) && (jahr(&x.w).is_none() || w.get(1).is_some_and(|y| y.gross))
        })
    };
    let anzahl = |t: &str| {
        crate::text::sentences(t)
            .iter()
            .filter(|s| ziffer(s))
            .count()
    };
    if anzahl(neu) > anzahl(alt) {
        out.push("Fang den Satz nicht mit einer Ziffer an.");
    }
    // "An drei Tagen fand 1850 das Fest statt"
    let menge_vorn = |w: &[Wort]| {
        w.len() > 2
            && ["an", "in", "mit"].contains(&w[0].w.as_str())
            && (ZAHLWORT[5..].contains(&w[1].w.as_str())
                || ist_zahl(&w[1].w) && jahr(&w[1].w).is_none())
            && ["tagen", "wochen", "monaten", "jahren", "stunden"].contains(&w[2].w.as_str())
    };
    if menge_vorn(n) && !menge_vorn(a) {
        out.push("Stell die Dauer nicht an den Anfang.");
    }
    out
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
    if ein_wenig_weg(&a, &n) {
        out.push("\"ein wenig\" heißt etwas anderes als \"wenig\".".into());
    }
    if fand_ohne_statt(&a, &n) {
        out.push("Zu \"findet\" oder \"fand\" fehlt das \"statt\".".into());
    }
    if es_wird_sie(&a, &n) {
        out.push("Aus \"es\" darf kein \"sie\" werden.".into());
    }
    if artikel_vor_name(&a, &n) {
        out.push("Vor einen Namen kommt kein \"der\" oder \"die\".".into());
    }
    if verhaeltniswort_weg(&a, &n) {
        out.push("Zwischen zwei Nomen fehlt ein Wort wie \"von\" oder \"aus\".".into());
    }
    if verb_nicht_am_ende(alt, neu) {
        out.push("Nach \"dass\" steht das Verb am Ende.".into());
    }
    if verlegt_nichts(&a, &n) {
        out.push(
            "\"verlegt\" braucht etwas, das verlegt wird. Schreib \"wechselt\" oder \"zieht\"."
                .into(),
        );
    }
    if let Some(verb) = verb_aus_nebensatz(&a, &n) {
        out.push(format!("\"{verb}\" gehört in den Nebensatz."));
    }
    if vorsilbe_vom_alten_verb(&a, &n) {
        out.push("Das neue Verb passt nicht zur Vorsilbe am Ende.".into());
    }
    if als_gilt_fuer_alles(alt, neu) {
        out.push("Das \"als\" gehört nur zum letzten Teil der Aufzählung.".into());
    }
    let veranlasst = [
        "veranlasst",
        "veranlasste",
        "veranlassten",
        "bewirkt",
        "bewirkte",
        "bewirkten",
        "verursacht",
        "verursachte",
        "verursachten",
    ];
    if zahl(&n, "nach") < zahl(&a, "nach") && summe(&n, &veranlasst) > summe(&a, &veranlasst) {
        out.push("\"nach\" nennt nur die Zeit, keine Ursache.".into());
    }
    let einschraenkung = ["erst", "nur", "lediglich", "ausschließlich"];
    if zahl(&n, "erst") > 0 && summe(&a, &einschraenkung) == 0 {
        out.push("Setz kein \"erst\" dazu.".into());
    }
    if spanne_verrutscht(&a, &n) {
        out.push("\"zwischen … und …\" steht nach dem Verb.".into());
    }
    let nennt_nur = |w: &[Wort]| {
        let angefuehrt = hinten(w, "an") && summe(w, &["führt", "führen", "führte"]) > 0;
        summe(w, NENNT_NUR) + usize::from(angefuehrt)
    };
    if summe(&n, LEISTET) < summe(&a, LEISTET) && nennt_nur(&n) > nennt_nur(&a) {
        out.push("Etwas zu klären ist mehr, als es nur zu nennen.".into());
    }
    let richtet = ["richtet", "richten", "richtete", "richteten"];
    // "Nach Aussage des Müllers richtet sich der Preis an den Kosten": Dieses "nach" gehört nicht zum Verb.
    let wem = [
        "aussage",
        "angabe",
        "angaben",
        "ansicht",
        "meinung",
        "darstellung",
        "einschätzung",
    ];
    let nach = |w: &[Wort]| {
        zahl(w, "nach")
            - paare(w)
                .filter(|(x, y)| *x == "nach" && wem.contains(y))
                .count()
    };
    let orientiert = ["orientiert", "orientieren", "orientierte", "orientierten"];
    if summe(&n, &richtet) > 0
        && nach(&n) == 0
        && (summe(&a, &orientiert) > 0 || summe(&a, &richtet) > 0 && nach(&a) > 0)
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
    if streng() {
        out.extend(angestrichen(alt, neu, &a, &n).into_iter().map(String::from));
    }
    // Die folgenden Regeln verbieten auch Umbauten, die ein aufgeblasener KI-Satz braucht. Sie gelten darum nur in einer
    // Arbeit mit Quellen, wo ein verschobener Sinn mehr schadet als ein unveränderter Satz.
    if streng() && !super::klingt_nach_ki(alt) {
        let gedeckt = ersetzt(&a, &n);
        if aussage_wird_gegenstand(&a, &n) {
            out.push("Was nach dem \"ist\" steht, muss dort bleiben.".into());
        }
        let bietet = ["bietet", "bieten", "bot", "boten"];
        if summe(&n, &bietet) > summe(&a, &bietet) && nennt_nur(&a) > nennt_nur(&n) {
            out.push("Etwas zu nennen heißt nicht, es anzubieten.".into());
        }
        let braucht_ein = MIT_EIN.iter().any(|v| zahl(&a, v) > 0 && zahl(&n, v) > 0);
        for v in VORSILBEN.iter().filter(|v| hinten(&a, v)) {
            let v = *v;
            // "stimmt … zu" → "zugestimmt", "zustimmt", "Zustimmung"
            let da = n.iter().any(|y| {
                y.w.strip_prefix(v).is_some_and(|rest| {
                    let vorn: String = rest.chars().take(4).collect();
                    // "ein" ist meistens der Artikel. Steht das Verb noch da, zählt nur die Vorsilbe.
                    rest.is_empty() && (v != "ein" || hinten(&n, v) || !braucht_ein)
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
    fn luecken_aus_dem_vergleich_der_modelle() {
        // "ein wenig" ist nicht "wenig".
        let wenig = "Die Mühle hieß Goldbach, was Berger für ein wenig übertrieben hält.";
        abgelehnt(
            wenig,
            "Die Mühle hieß Goldbach, was Berger für wenig übertrieben hält.",
        );
        erlaubt(
            wenig,
            "Die Mühle hieß Goldbach, und Berger hält das für ein wenig übertrieben.",
        );

        // "fand" ohne "statt", "es" wird "sie"
        let lief = "Davor lief es 1850 in Krems und von 1852 bis 1858 am Kamp.";
        abgelehnt(
            lief,
            "Davor fand es 1850 in Krems und von 1852 bis 1858 am Kamp.",
        );
        abgelehnt(
            lief,
            "Davor lief sie 1850 in Krems und von 1852 bis 1858 am Kamp.",
        );
        erlaubt(
            lief,
            "Davor fand es 1850 in Krems und von 1852 bis 1858 am Kamp statt.",
        );
        erlaubt(
            "Der Müller entdeckte 1850 Gold.",
            "1850 fand der Müller Gold.",
        );
        erlaubt(
            "Es mahlte für die Bauern, denn die Mühle war groß.",
            "Sie mahlte für die Bauern, denn die Mühle war groß.",
        );

        // Zwischen zwei Nomen fehlt "von".
        let werte = "Die Zahl kommt vom Amt, die Werte der Ernte kommen von Land und Kammer.";
        abgelehnt(
            werte,
            "Die Zahl kommt vom Amt, die Werte der Ernte Land und Kammer.",
        );
        erlaubt(
            werte,
            "Vom Amt kommt die Zahl, von Land und Kammer kommen die Werte der Ernte.",
        );

        // Nach "dass" steht das Verb am Ende.
        let stehe = "Berger schrieb 1850, die Mühle stehe seit jeher für ⟦Z1⟧ ⟦Q1⟧.";
        abgelehnt(
            stehe,
            "1850 schrieb Berger, dass die Mühle stehe seit jeher für ⟦Z1⟧ ⟦Q1⟧.",
        );
        erlaubt(
            stehe,
            "1850 schrieb Berger, dass die Mühle seit jeher für ⟦Z1⟧ stehe ⟦Q1⟧.",
        );
        erlaubt(
            "Es gibt einen Vertrag, der die Mühle bis 1860 in St. Veit hält.",
            "Es gibt einen Vertrag, dass die Mühle bis 1860 in St. Veit bleibt.",
        );

        erlaubt(
            "Im Buch wird der Wunsch (oder die Not) behandelt, Korn zu mahlen.",
            "Im Buch steht, dass es den Wunsch (oder die Not) gibt, Korn zu mahlen.",
        );

        // Ein neues Verb mit der Vorsilbe des alten
        let wertet =
            "Kapitel 5 wertet die Ernte nach drei Regeln aus, und Kapitel 6 nennt die Preise.";
        abgelehnt(
            wertet,
            "Kapitel 5 bewertet die Ernte nach drei Regeln aus, und Kapitel 6 nennt die Preise.",
        );
        erlaubt(
            wertet,
            "Nach drei Regeln wertet Kapitel 5 die Ernte aus, und Kapitel 6 nennt die Preise.",
        );
        let zieht = "Für das Rad zieht der Müller das Buch von Berger heran.";
        abgelehnt(
            zieht,
            "Der Müller greift für das Rad auf das Buch von Berger heran.",
        );
        erlaubt(
            "Berger hält fest, das Rad sei neu.",
            "Berger stellt fest, das Rad sei neu.",
        );

        // "als Ersatz" gilt nur für die Karren.
        let karren = "1850 gab es Räder, Siebe und Karren als Ersatz für Esel.";
        abgelehnt(
            karren,
            "Als Ersatz für Esel gab es 1850 Karren, Siebe und Räder.",
        );
        erlaubt(
            karren,
            "Räder, Siebe und Karren als Ersatz für Esel gab es 1850.",
        );

        // Ein Preis richtet sich nach den Kosten.
        let preis = "Der Preis orientierte sich nach Aussage des Müllers ⟦Z1⟧ ⟦Q1⟧.";
        abgelehnt(
            preis,
            "Nach Aussage des Müllers richtete sich der Preis ⟦Z1⟧ ⟦Q1⟧.",
        );

        // Danach ist nicht deswegen, und "danach" nicht "erst danach".
        abgelehnt(
            "Nach dem Erfolg zog die Mühle an den Kamp, weil sie wachsen sollte.",
            "Der Erfolg veranlasste den Umzug der Mühle an den Kamp, weil sie wachsen sollte.",
        );
        abgelehnt("Danach stieg der Preis.", "Erst danach stieg der Preis.");

        // Verlegen kann man nur etwas.
        let zog = "Die Mühle wechselte 1850 an den Kamp, weil sie wachsen sollte.";
        abgelehnt(
            zog,
            "Die Mühle verlegte 1850 an den Kamp, weil sie wachsen sollte.",
        );
        erlaubt(
            zog,
            "Die Mühle wurde 1850 an den Kamp verlegt, weil sie wachsen sollte.",
        );

        // Das Verb aus dem Nebensatz gehört nicht zur Mühle.
        let dorf = "Die Mühle hatte 1850 schon 40 Gehilfen, in einem Dorf, das 600 Bauern zählte.";
        abgelehnt(
            dorf,
            "Die Mühle hatte 1850 schon 40 Gehilfen und zählte in einem Dorf, das 600 Bauern hatte.",
        );
        erlaubt(
            "Die Chronik zeigt, dass die Mühle 1850 klein begann und 1860 schon 40 Gehilfen hatte.",
            "Die Chronik zeigt: Die Mühle begann 1850 klein und hatte 1860 schon 40 Gehilfen.",
        );

        // Die Spanne gehört hinter das Verb, oder der Satz fängt damit an.
        let preise = "In Krems liegen die Preise zwischen 40 und 49 Gulden.";
        abgelehnt(
            preise,
            "Die Preise zwischen 40 und 49 Gulden liegen in Krems.",
        );
        erlaubt(
            preise,
            "Die Preise in Krems liegen zwischen 40 und 49 Gulden.",
        );
        erlaubt(
            preise,
            "Zwischen 40 und 49 Gulden liegen die Preise in Krems.",
        );
    }

    #[test]
    fn kein_artikel_vor_namen_aus_den_quellen() {
        let alt = "Die Mühle hieß Goldbach, was Berger übertrieben nennt.";
        let neu = "Die Mühle hieß Goldbach, was der Berger übertrieben nennt.";
        crate::text::set_context(Vec::new(), ["Berger".to_string()].into());
        abgelehnt(alt, neu);
        let den = "Die Mühle trug den Namen Goldbach ⟦Q1⟧, den Berger übertrieben nennt ⟦Q2⟧.";
        abgelehnt(den, &den.replace("den Berger", "den der Berger"));
        erlaubt(
            den,
            &den.replace("den Berger", "und den nennt Berger")
                .replace(" nennt ⟦", " ⟦"),
        );
        // Kein Name aus den Quellen: Dann kann es auch ein Beruf oder ein Ort sein.
        crate::text::set_context(Vec::new(), Default::default());
        erlaubt(alt, neu);
    }

    #[test]
    fn angestrichenes_kommt_nicht_wieder() {
        setze_streng(true);
        crate::text::set_context(Vec::new(), ["Berger".to_string()].into());
        let frage =
            "Die Fragestellung lautet: Inwiefern ist die Mühle seit 1850 zur Säge geworden?";
        abgelehnt(
            frage,
            "Die Fragestellung lautet: Inwiefern hat sich die Mühle seit 1850 zur Säge entwickelt?",
        );
        let inwiefern = "Diese Arbeit untersucht, inwiefern die Mühle zur Säge geworden ist.";
        erlaubt(
            inwiefern,
            "Inwiefern die Mühle zur Säge geworden ist, untersucht diese Arbeit.",
        );

        let grund = "1850 sieht Berger das Rad als Grund für den Lärm und in den übrigen Teilen keinen Fehler.";
        abgelehnt(grund, "1850 sieht Berger in den übrigen Teilen keinen Fehler und das Rad als Grund für den Lärm.");
        abgelehnt(grund, "Berger sieht 1850 das Rad als Grund für den Lärm, und er sieht in den übrigen Teilen keinen Fehler.");
        erlaubt(grund, "Berger sieht 1850 das Rad als Grund für den Lärm und in den übrigen Teilen keinen Fehler.");

        let anders = "1850 sieht Berger die Mühle deutlich verändert ⟦Q1⟧.";
        abgelehnt(
            anders,
            "Die Mühle hat sich deutlich verändert, so Berger 1850 ⟦Q1⟧.",
        );
        let druck = "Die Bauern hatten auf Zetteln den Preis gedruckt ⟦Q1⟧.";
        abgelehnt(
            druck,
            "Die Bauern hatten den Preis auf Zetteln stehen ⟦Q1⟧.",
        );
        erlaubt(
            druck,
            "Die Bauern hatten den Preis auf Zetteln gedruckt ⟦Q1⟧.",
        );
        let fest = "Die Kammer führt Mühlenfeste als Beispiel an ⟦Q1⟧.";
        abgelehnt(
            fest,
            "Die Kammer führt ein Mühlenfest als Beispiel an ⟦Q1⟧.",
        );
        erlaubt(fest, "Als Beispiel führt die Kammer Mühlenfeste an ⟦Q1⟧.");
        abgelehnt(
            "Das Mehl kostete 105 Gulden inklusive Fracht ⟦Q1⟧.",
            "Die Fracht war im Preis des Mehls inklusive, das 105 Gulden kostete ⟦Q1⟧.",
        );
        abgelehnt(
            "Die höchsten Zahlen stammen aus Jahren mit viel Regen ⟦Q1⟧.",
            "In Jahren mit viel Regen entstanden die höchsten Zahlen ⟦Q1⟧.",
        );
        abgelehnt(
            "Die Zahl stammt von der Kammer.",
            "Die Zahl entstammt der Kammer.",
        );
        abgelehnt(
            "Die Arbeit stützt sich auf Chroniken.",
            "Die Arbeit bezieht sich auf Chroniken.",
        );
        abgelehnt(
            "Die Begriffe belegt sie mit Chroniken.",
            "Sie untermauert die Begriffe mit Chroniken.",
        );
        let werte = "In Krems liegen die Werte zwischen 40 und 49 Gulden ⟦Q1⟧.";
        abgelehnt(
            werte,
            "Die Werte in Krems schwanken zwischen 40 und 49 Gulden ⟦Q1⟧.",
        );

        let partner = "Helfer waren neben Berger unter anderem die Bauern ⟦Q1⟧.";
        abgelehnt(
            partner,
            "Die Helfer waren neben Berger, unter anderem die Bauern ⟦Q1⟧.",
        );
        let regeln = "Die Regeln in Kapitel 5 stützen sich auf Angaben der Kammer.";
        abgelehnt(
            regeln,
            "Kapitel 5 – Die Regeln – stützt sich auf Angaben der Kammer.",
        );
        let raeder = "Die Räder am Kamp und an der Brücke liefen bis ein Uhr früh ⟦Q1⟧.";
        abgelehnt(
            raeder,
            "Das Rad am Kamp und das an der Brücke liefen bis ein Uhr früh ⟦Q1⟧.",
        );
        erlaubt(
            raeder,
            "Bis ein Uhr früh liefen die Räder am Kamp und an der Brücke ⟦Q1⟧.",
        );
        let urteil = "1850 überwiegt im Urteil Bergers der Lärm ⟦Q1⟧.";
        abgelehnt(
            urteil,
            "1850 überwiegt im Urteil von Bergers der Lärm ⟦Q1⟧.",
        );
        erlaubt(urteil, "1850 überwiegt im Urteil von Berger der Lärm ⟦Q1⟧.");
        let bleibt = "Die Mühle ist alt ⟦Q1⟧, und laut Kammer soll sie bis 1860 bleiben ⟦Q2⟧.";
        abgelehnt(
            bleibt,
            "Die Mühle ist alt ⟦Q1⟧, und laut Kammer soll dies bis 1860 gelten ⟦Q2⟧.",
        );
        abgelehnt(
            "1850 beschreibt Berger das Rad.",
            "Und 1850 beschreibt Berger das Rad.",
        );
        abgelehnt(
            "Später treten Siebe hinzu ⟦Q1⟧.",
            "Später treten Siebe zusätzlich hinzu ⟦Q1⟧.",
        );
        abgelehnt(
            "Die Begriffe belegt sie mit Chroniken.",
            "Sie stützt die Begriffe mit Chroniken.",
        );
        abgelehnt(
            "Die höchsten Zahlen stammen aus Jahren mit viel Regen ⟦Q1⟧.",
            "In Jahren mit viel Regen traten die höchsten Zahlen auf ⟦Q1⟧.",
        );

        abgelehnt(
            bleibt,
            "Die Mühle ist alt ⟦Q1⟧, und laut Kammer soll sie bis 1860 andauern ⟦Q2⟧.",
        );
        let rat = "1850 stritt der Rat, stimmte dann zu ⟦Q1⟧ und band das Geld an Regeln ⟦Q2⟧.";
        abgelehnt(
            rat,
            "1850 stritt der Rat und stimmte dann zu ⟦Q1⟧, band das Geld an Regeln ⟦Q2⟧.",
        );
        erlaubt(
            rat,
            "Der Rat stritt 1850, stimmte dann zu ⟦Q1⟧ und band das Geld an Regeln ⟦Q2⟧.",
        );
        let gulden = "Nach dem Index entsprechen die 105 Gulden heute rund 170 Euro ⟦Q1⟧.";
        abgelehnt(
            gulden,
            "105 Gulden entsprechen nach dem Index heute rund 170 Euro ⟦Q1⟧.",
        );
        erlaubt(
            gulden,
            "Die 105 Gulden entsprechen nach dem Index heute rund 170 Euro ⟦Q1⟧.",
        );
        erlaubt("Die Mühle stand 1850 still.", "1850 stand die Mühle still.");
        let markt = "1850 fand der Markt an drei Tagen statt ⟦Q1⟧.";
        abgelehnt(markt, "An drei Tagen fand 1850 der Markt statt ⟦Q1⟧.");
        erlaubt(markt, "Der Markt fand 1850 an drei Tagen statt ⟦Q1⟧.");
        crate::text::set_context(Vec::new(), Default::default());
        setze_streng(false);
    }

    #[test]
    fn aussagen_bleiben_aussagen_in_arbeiten_mit_quellen() {
        setze_streng(true);
        let sind = "Zahlen in der Chronik sind Schätzungen, häufig vom Müller.";
        abgelehnt(
            sind,
            "Schätzungen zu Zahlen in der Chronik sind häufig vom Müller.",
        );
        let fuehrt = "Die Chronik führt außerdem eine Säge an (Berger, 2010).";
        abgelehnt(
            fuehrt,
            "Außerdem bietet die Chronik eine Säge an (Berger, 2010).",
        );
        erlaubt(
            fuehrt,
            "Außerdem führt die Chronik eine Säge an (Berger, 2010).",
        );
        // "ein" ist hier der Artikel, die Vorsilbe fehlt.
        let ordnet = "Berger ordnet die Mühle 1850 als Säge ein und nennt ein altes Rad.";
        abgelehnt(
            ordnet,
            "Berger ordnet 1850 die Mühle als Säge zu und nennt ein altes Rad.",
        );
        let setzt = "Der Müller setzt seit 1850 ein neues Rad ein (Berger, 2010).";
        abgelehnt(
            setzt,
            "Seit 1850 setzt der Müller ein neues Rad (Berger, 2010).",
        );
        erlaubt(
            setzt,
            "Seit 1850 nutzt der Müller ein neues Rad (Berger, 2010).",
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
