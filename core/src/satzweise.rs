//! Umschreiben Satz für Satz. Jeder Satz der Vorlage geht einzeln ans Modell, und jede Antwort wird mit genau diesem
//! Satz verglichen. Fehlt etwas oder kommt etwas dazu, gibt es einen neuen Versuch. Danach korrigiert ein Prüfmodell die
//! Grammatik und gibt eine Note. Klappt kein Versuch, bleibt der Satz wie in der Vorlage. Beim Umschreiben ganzer
//! Absätze waren dagegen manchmal Aussagen verschwunden.

use std::collections::BTreeSet;

use crate::consts::{CONNECTORS, GENERIC_NOUNS, HEDGE_GROUPS, STOPWORDS, SUBJUNCTIVE, TOKEN};
use crate::pipeline::{first_request, legend_for, ContextGuard, ModelError, Msg, Run};
use crate::py::{self, wc};
use crate::text::*;

mod treu;
mod umbau;

/// Zeigt beim Entwickeln, was das Modell vorschlägt und woran es scheitert. In der fertigen App gibt es das nicht.
fn protokoll(zeile: impl FnOnce() -> String) {
    if cfg!(debug_assertions) && std::env::var_os("HUMANIZER_PROTOKOLL").is_some() {
        eprintln!("{}", zeile());
    }
}

/// Versuche je Satz, bevor der Satz der Vorlage stehen bleibt.
const VERSUCHE: usize = 8;

/// So viele gute Fassungen reichen. Das Prüfmodell nimmt die mit der besten Note.
const FASSUNGEN: usize = 2;
/// So oft darf das Modell eine Antwort wiederholen, bevor Schluss ist.
const WIEDERHOLUNGEN: usize = 2;

/// Allgemeine Wörter, die man gegen andere allgemeine Wörter tauschen darf ("Komponenten" → "Teile").
const ALLGEMEIN: &[&str] = &[
    "anlage",
    "art",
    "anwendung",
    "aspekt",
    "aufbau",
    "aufgabe",
    "aufnahme",
    "ausführung",
    "bauteil",
    "bauweise",
    "bedeutung",
    "beispiel",
    "einheit",
    "einsatz",
    "element",
    "fähigkeit",
    "form",
    "gerät",
    "grund",
    "hilfe",
    "komponente",
    "komponenten",
    "konstruktion",
    "möglichkeit",
    "nutzung",
    "rolle",
    "seite",
    "system",
    "teil",
    "teile",
    "teilen",
    "umstand",
    "verfahren",
    "verwendung",
    "vorgang",
    "vorrichtung",
];

/// Wörter, die am Satzanfang groß stehen, ohne ein Nomen zu sein. Dazu kommen [`STOPWORDS`].
const SATZANFANG: &[&str] = &[
    "allerdings",
    "alternativ",
    "anschließend",
    "aufgrund",
    "ausgehend",
    "außerdem",
    "beide",
    "beim",
    "bereits",
    "besonders",
    "bestimmte",
    "bislang",
    "bisher",
    "da",
    "dabei",
    "dadurch",
    "dafür",
    "dagegen",
    "daher",
    "damals",
    "danach",
    "daneben",
    "daraus",
    "darin",
    "darüber",
    "dazu",
    "dementsprechend",
    "denn",
    "dennoch",
    "deren",
    "deshalb",
    "dessen",
    "dies",
    "doch",
    "eben",
    "ebenfalls",
    "ebenso",
    "einerseits",
    "einige",
    "entsprechend",
    "er",
    "erst",
    "es",
    "etwa",
    "ferner",
    "folglich",
    "generell",
    "gerade",
    "gleichzeitig",
    "grundsätzlich",
    "heutzutage",
    "hierbei",
    "hierfür",
    "hingegen",
    "hinzu",
    "ihr",
    "ihre",
    "ihren",
    "ihrer",
    "im",
    "in",
    "infolge",
    "infolgedessen",
    "inzwischen",
    "insbesondere",
    "insgesamt",
    "jedoch",
    "jene",
    "kein",
    "keine",
    "lediglich",
    "man",
    "manche",
    "mehrere",
    "meist",
    "meistens",
    "mithilfe",
    "mittels",
    "möchte",
    "nachdem",
    "obwohl",
    "ob",
    "oft",
    "schließlich",
    "sein",
    "seine",
    "seinen",
    "seiner",
    "seitdem",
    "sie",
    "so",
    "sobald",
    "sofern",
    "solange",
    "solche",
    "solcher",
    "sollte",
    "soll",
    "sowohl",
    "später",
    "statt",
    "stattdessen",
    "trotz",
    "trotzdem",
    "typischerweise",
    "üblicherweise",
    "umgekehrt",
    "verschiedene",
    "viele",
    "vielmehr",
    "während",
    "wegen",
    "weiterhin",
    "weiters",
    "welche",
    "welcher",
    "wer",
    "wir",
    "wo",
    "zuerst",
    "zudem",
    "zugleich",
    "zuletzt",
    "zunächst",
    "zusätzlich",
    "zuvor",
    "zwar",
    "zwei",
    "drei",
    "vier",
    "fünf",
    "anfangs",
    "anfänglich",
    "ursprünglich",
    "mittlerweile",
    "darunter",
    "hierzu",
    "hierdurch",
    "hiermit",
    "somit",
    "dort",
    "heute",
    "früher",
    "erneut",
    "nun",
    "anhand",
    "anstelle",
    "überdies",
    "zumeist",
    "häufig",
    "manchmal",
    "vorher",
    "indem",
    "falls",
    "sodass",
    "laut",
    "dank",
    "gemäß",
    "beispielsweise",
    "überwiegend",
    "vorwiegend",
    "hauptsächlich",
    "größtenteils",
    "normalerweise",
    "gewöhnlich",
    "seither",
    "zusammen",
    "daraufhin",
    "demnach",
    "derzeit",
    "einst",
    "nachfolgend",
    "zeitgleich",
    "parallel",
    "dahinter",
    "davor",
    "darauf",
    "daran",
    "davon",
    "damit",
];

/// Artikel, Fürwörter und Verhältniswörter, die wie ein gebeugtes Eigenschaftswort vor einem Nomen stehen können.
const BEGLEITER: &[&str] = &[
    "aller", "andere", "anderen", "anderer", "anderes", "beide", "beiden", "beider", "deren",
    "dessen", "ihre", "ihrem", "ihren", "ihrer", "ihres", "jede", "jene", "jenem", "jenen",
    "jener", "keine", "keinem", "keinen", "keiner", "seine", "seinem", "seinen", "seiner",
    "seines", "solche", "solchen", "solcher", "sowie", "welche", "welchem", "welchen", "welcher",
    "neben", "wegen", "sobald", "bilden", "bieten", "bilde", "biete",
];

/// Kleine Wörter mit großer Wirkung: Kommt eine Gruppe nur auf einer Seite vor, hat sich die Aussage verschoben.
const GEWICHTIG: &[(&str, &[&str])] = &[
    ("zwischen", &["zwischen"]),
    ("oder", &["oder", "bzw", "beziehungsweise", "entweder"]),
    (
        "nur",
        &["nur", "lediglich", "ausschließlich", "bloß", "allein"],
    ),
    ("immer", &["immer", "stets", "jederzeit"]),
    (
        "in der Regel",
        &[
            "allgemeinen",
            "generell",
            "grundsätzlich",
            "üblicherweise",
            "regel",
            "normalerweise",
            "meist",
            "meistens",
            "gewöhnlich",
            "überwiegend",
        ],
    ),
    (
        "insbesondere",
        &[
            "insbesondere",
            "besonders",
            "besonderer",
            "allem",
            "hauptsächlich",
        ],
    ),
    // "nicht zwingend nötig" ist etwas anderes als "nicht nötig"
    (
        "zwingend",
        &["zwingend", "unbedingt", "notwendigerweise", "zwangsläufig"],
    ),
    (
        "maximal",
        &[
            "maximal",
            "maximale",
            "maximalen",
            "maximaler",
            "maximales",
            "höchstens",
            "größtmögliche",
            "größtmöglichen",
        ],
    ),
    (
        "mindestens",
        &[
            "mindestens",
            "minimal",
            "minimale",
            "minimalen",
            "wenigstens",
        ],
    ),
    (
        "alle",
        &[
            "alle",
            "allen",
            "aller",
            "alles",
            "sämtliche",
            "sämtlichen",
            "sämtlicher",
            "jede",
            "jeder",
            "jedes",
            "jeden",
            "jedem",
        ],
    ),
    ("sondern", &["sondern"]),
    // "während sie sich dreht" → "in der sie sich dreht"
    ("während", &["während", "solange", "wohingegen"]),
];

/// "Die Wartung der Maschinen erfolgt jährlich" → "Die Maschinen warten jährlich": Aus dem Objekt wurde das Subjekt.
fn tut_es_selbst(alt: &str, neu: &str) -> bool {
    if !WIRD_VOLLZOGEN.is_match(alt) || NICHT_SELBST.is_match(neu) {
        return false;
    }
    let Some(vorn) = VORN_TUT.search(neu) else {
        return false;
    };
    let (wer, tut) = (stamm(&py::lower(vorn.g(1))), vorn.g(2).to_string());
    TAT_AN
        .find_iter(alt)
        .iter()
        .any(|m| stamm(&py::lower(m.g(2))) == wer && tut.starts_with(&py::lower(m.g(1))))
}

/// "Das Korn wird über ein Rad bewegt, das mit der Achse verbunden ist" → "Das Korn ist über ein Rad mit der Achse
/// verbunden": Die Aussage des Hauptsatzes ist weg, nur die des Nebensatzes steht noch da. Umgekehrt genauso: "über ein
/// Rad bewegt, das neben der Tür angebracht ist" → "Ein Rad bewegt das Korn neben der Tür".
fn aussage_weg(alt: &str, neu: &str) -> Option<String> {
    let zwei = ZWEI_AUSSAGEN.search(alt)?;
    if NEBENSATZ_DER.is_match(neu) {
        return None;
    }
    let (wovon, haupt, wo, neben) = (zwei.g(1), zwei.g(2), zwei.g(3), zwei.g(4));
    let fehlt = |wort: &str| {
        let kern = falten(wort);
        let kern = kern
            .strip_suffix("en")
            .or_else(|| kern.strip_suffix('t'))
            .unwrap_or(&kern);
        !falten(neu).contains(kern.strip_prefix("ge").unwrap_or(kern))
    };
    if fehlt(haupt)
        && LETZTES_PARTIZIP
            .search(neu)
            .is_some_and(|m| m.g(1) == neben)
    {
        return Some(haupt.to_string());
    }
    // "Ein Rad neben der Tür bewegt das Korn" stimmt, "Ein Rad bewegt das Korn neben der Tür" nicht.
    let (davor, _) = neu.split_once(wo)?;
    (fehlt(neben) && !davor.trim_end().ends_with(wovon)).then(|| neben.to_string())
}

/// "A hat B zur Folge" → "Weil A, B": Im Nebensatz mit "weil" muss A stehen und darf B nicht stehen.
fn folge_wird_grund(alt: &str, neu: &str) -> bool {
    let (Some(folge), Some(weil)) = (HAT_ZUR_FOLGE.search(alt), WEIL_TEIL.search(neu)) else {
        return false;
    };
    let nomen = |t: &str| -> BTreeSet<String> {
        woerter(t)
            .iter()
            .filter(|(w, _)| ist_gross(w) && w != "Folge" && !ist_stoppwort(&py::lower(w)))
            .map(|(w, _)| stamm(&py::lower(w)))
            .collect()
    };
    let grund = nomen(weil.g(1));
    !grund.is_disjoint(&nomen(folge.g(1))) && grund.is_disjoint(&nomen(folge.g(2)))
}

/// Gegensätze: Steht in der Vorlage nur die eine Seite und in der Antwort nur die andere, hat sich der Sinn gedreht.
/// Verglichen wird der Wortanfang, bei kurzen Wörtern (bis vier Zeichen) das ganze Wort.
const GEGENSATZ: &[(&[&str], &[&str])] = &[
    (
        &[
            "steig",
            "stieg",
            "zunahme",
            "erhöh",
            "vergrößer",
            "wächst",
            "anstieg",
        ],
        &[
            "sinkt",
            "sinken",
            "sanken",
            "gesunken",
            "abnahme",
            "verringer",
            "reduzier",
            "senkt",
            "senken",
            "senkung",
            "gesenkt",
            "verminder",
            "verkleiner",
            "rückgang",
        ],
    ),
    (
        &["verhinder", "vermeid", "erschwer"],
        &["förder", "ermöglich", "erleichter", "verursach"],
    ),
    (&["größer", "höher"], &["kleiner", "niedriger", "geringer"]),
    (&["mehr"], &["weniger"]),
    (&["länger"], &["kürzer"]),
    (&["schneller"], &["langsamer"]),
    (&["stärker"], &["schwächer"]),
    (&["schwerer"], &["leichter"]),
    (&["früher"], &["später"]),
    (&["vor", "vorher", "zuvor"], &["nach", "nachher", "danach"]),
    (
        &["oben", "oberhalb", "obere"],
        &["unten", "unterhalb", "untere"],
    ),
    (&["links", "linke"], &["rechts", "rechte"]),
    (
        &["innen", "innerhalb", "innere"],
        &["außen", "außerhalb", "äußere"],
    ),
    (
        &["vorne", "vordere", "vorwärts"],
        &["hinten", "hintere", "rückwärts"],
    ),
    (
        &["vertikal", "senkrecht"],
        &["horizontal", "waagerecht", "waagrecht"],
    ),
    (&["öffn", "geöffnet"], &["schließ", "geschlossen"]),
    (&["beschleunig"], &["brems", "verlangsam", "verzöger"]),
    (&["vorteil"], &["nachteil"]),
    (
        &["viel", "viele", "vielen", "vieler"],
        &["wenig", "wenige", "wenigen", "weniger"],
    ),
    (&["erheblich", "beträchtlich"], &["gering", "niedrig"]),
    (&["trocken"], &["feucht", "nass", "nasse", "nassen"]),
    (
        &["warm", "warme", "warmen", "warmer"],
        &["kalt", "kalte", "kalten", "kalter", "kühl"],
    ),
    (
        &["neu", "neue", "neuen", "neuer", "neues"],
        &["alt", "alte", "alten", "alter", "altes"],
    ),
    (
        &["groß", "große", "großen", "großer", "großes"],
        &["klein", "kleine", "kleinen", "kleiner", "kleines"],
    ),
    (
        &["aufgrund", "wegen", "weil", "dank", "infolge"],
        &["trotz", "obwohl"],
    ),
    (&["positiv"], &["negativ"]),
    (&["statisch"], &["dynamisch"]),
    (
        &["stationär", "feststehend", "ortsfest"],
        &["rotierend", "beweglich", "mobil"],
    ),
    (
        &["hoch", "hohe", "hoher", "hohen", "hohes"],
        &["gering", "niedrig"],
    ),
    (&["lang", "lange", "langen", "langer"], &["kurz"]),
    (&["schnell"], &["langsam"]),
    (&["stark", "starke"], &["schwach"]),
    (&["immer", "stets"], &["selten", "manchmal", "gelegentlich"]),
    (&["häufig", "oft"], &["selten", "manchmal"]),
    (
        &["erst", "erste", "ersten", "erster", "erstes"],
        &["letzte"],
    ),
    (&["mit"], &["ohne"]),
];

/// Wie viele es sind. Aus "viele" darf weder "einige" noch "die meisten" werden.
const MENGE: &[&[&str]] = &[
    &[
        "viele",
        "vielen",
        "vieler",
        "zahlreiche",
        "zahlreichen",
        "zahlreicher",
    ],
    &[
        "einige", "einigen", "einiger", "manche", "manchen", "mancher",
    ],
    &["wenige", "wenigen", "weniger"],
    &["mehrere", "mehreren", "mehrerer"],
    &["meisten", "mehrheit", "großteil"],
];

/// Wörter, die in Sachtexten dasselbe sagen. Verglichen wird der Wortanfang, damit jede Beugung passt.
const GLEICHWERTIG: &[&[&str]] = &[
    &["häufig", "oft", "vielfach"],
    &["vergleichbar", "ähnlich"],
    &["hauptfunktion", "hauptaufgabe"],
    &["geeignet", "passend"],
    &[
        "auswahl",
        "wahl",
        "auswähl",
        "wählt",
        "gewählt",
        "ausgewählt",
        "auszuwählen",
    ],
    &["verbreitet", "weitverbreitet", "gängig", "üblich", "häufig"],
    &["erforderlich", "notwendig", "nötig", "benötigt"],
    &["berücksichtig", "beachte", "einbezieh", "einbezogen"],
    &["einwirkend", "wirkend"],
    &[
        "kontinuierlich",
        "ständig",
        "konstant",
        "dauerhaft",
        "durchgehend",
        "ununterbrochen",
    ],
    &["stationär", "feststehend", "fest", "ortsfest"],
    &["rotierend", "drehend"],
    &[
        "rotation",
        "rotier",
        "drehung",
        "drehbewegung",
        "drehen",
        "dreht",
    ],
    &["gesamt", "ganz"],
    &["wesentlich", "wichtig"],
    &["maßgeblich", "entscheidend", "wesentlich"],
    &[
        "relevanz",
        "bedeutung",
        "bedeutsam",
        "wichtig",
        "wichtigkeit",
    ],
    &[
        "reduzier",
        "reduktion",
        "verringer",
        "senkung",
        "senken",
        "senkt",
        "gesenkt",
        "senkte",
    ],
    &["optimier", "verbesser", "besser"],
    &["verkürz", "kürzer"],
    &["beschleunig", "schneller"],
    &["hoch", "hohe"],
    &[
        "steig",
        "stieg",
        "gestiegen",
        "erhöht",
        "zunahme",
        "zunimmt",
        "zunehmen",
    ],
    &["vergabe", "vergeben", "vergibt", "vergab"],
    &["ausgabe", "ausgegeben", "ausgeben"],
    &["abnahme", "abnimmt", "abnehmen", "sinkt", "sinken"],
    &["verlänger", "länger"],
    &["vergrößer", "größer"],
    &["sicherstellung", "sichern", "sichert", "gesichert"],
    &["erheblich", "beträchtlich", "stark"],
    &["gleichmäßig", "gleichförmig"],
    &["unmittelbar", "direkt"],
    &["vergleichsweise", "relativ", "verhältnismäßig"],
    &["speziell", "eigens"],
    &["kostengünstig", "günstig", "preiswert"],
    &["präzise", "genau", "exakt"],
    &["unterschiedlich", "verschieden"],
    &["gering", "niedrig", "klein", "wenig"],
    &["schnell", "rasch"],
    &["entwicklung", "wandel", "veränder", "verändert"],
    &["manuell", "hand"],
    &[
        "konstruktionselement",
        "komponente",
        "bauteil",
        "element",
        "teil",
    ],
    &["frage", "fragt"],
    &["ursprung", "ursprünge", "ursprünglich", "stammt"],
    &[
        "antrieb",
        "antreib",
        "angetrieben",
        "anzutreiben",
        "treibt",
        "treiben",
    ],
];

/// Ungebeugte Eigenschaftswörter ohne typische Endung.
const SCHLICHT: &[&str] = &[
    "direkt", "einfach", "exakt", "genau", "gering", "groß", "hoch", "klein", "konstant", "kurz",
    "lang", "leicht", "niedrig", "präzise", "schnell", "schwach", "schwer", "stark",
];

/// Was außer den Wörtern in [`CONNECTORS`] noch eine Folge oder einen Grund ausdrückt.
const FOLGE: &[&str] = &["so", "damit", "also", "wodurch", "womit"];
const GEGENSATZ_WORT: &[&str] = &[
    "jedoch",
    "allerdings",
    "aber",
    "während",
    "dennoch",
    "trotzdem",
    "doch",
    "obwohl",
    "sondern",
    "anders",
];
crate::re!(
    VERWEIS_WORT,
    r#"\b(?:[Dd]abei|[Hh]ierbei|[Dd]adurch|[Hh]ierdurch|[Dd]aher|[Dd]eshalb|[Dd]amit|[Hh]iermit)\b"#
);
crate::re!(BEISPIEL_NOMEN, r#"\bBeispiel\b"#);
const GEGENUEBER: &[&str] = &["hingegen", "dagegen", "andererseits", "demgegenüber"];
const GRUND: &[&str] = &["aufgrund", "wegen", "dank", "durch"];

/// Wörter, die nicht dazukommen dürfen, weil sie einen Bezug oder eine Wahl behaupten ("Auch hier …", "A bzw. B").
const BEZUG: &[&[&str]] = &[
    &["manchmal", "gelegentlich", "teilweise"],
    &["oft", "häufig"],
    &["beliebt", "beliebtes", "beliebter", "beliebte"],
    &["auch", "ebenfalls", "ebenso"],
    &["wieder", "erneut"],
    &["weitere", "weiterer", "weiteres", "weiteren", "weiterem"],
    &["bzw", "beziehungsweise"],
    &["dort", "hier"],
    &["dazu"], // "Parallel entwickelten sich" → "Parallel dazu entwickelten sich"
];

// "führt dazu, dass", "gehört mehr dazu": Hier zeigt "dazu" nicht auf den Satz davor.
crate::re!(
    DAZU_FEST,
    r#"\bdazu\s+(?:führ|dien|beitr|beiz|gehör|zähl|genutzt|benutzt|verwendet)|\b(?:führ|dien|gehör|zähl|trag|träg|nutz|verwend)\w*\b[^.;]*\bdazu\b"#
);
crate::re!(PARALLEL_DAZU, r#"\b[Pp]arallel dazu\b"#);
crate::re!(WO, r#"\bwo\b"#);
// "darüber hinaus" knüpft an, "geht über die Auswahl hinaus" nicht.
crate::re!(UEBER_HINAUS, r#"\b[Üü]ber\s[^.;]*\bhinaus\b"#);
crate::re!(
    ZUSAETZLICH,
    r#"\b(?:zusätzlich|weitere)[nmrs]?e?[nmrs]?\b"#,
    i
);
// "Während A zunächst …, kam später B" → "A war anfangs …, später kam B": Vorher und nachher stehen beide da.
crate::re!(
    SPAETER,
    r#"\b(?:später\w*|danach|dann|heute|inzwischen|mittlerweile|nun|anschließend|schließlich)\b"#,
    i
);
crate::re!(
    UNTERSUCHT,
    r#"\b(?:untersuch|erforsch|analysier|beleuchte|betrachte|klär|erläuter|erörter)\w*"#
);
crate::re!(
    BIS_ZU_ZAHL,
    r#"\bbis zu (?:\d|ein|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|zwölf|hundert|tausend|mehrere)"#,
    i
);
// "muss vorhanden sein" → "braucht"
crate::re!(
    BRAUCHT,
    r#"\b(?:benötig(?:t|en|te|ten)|brauch(?:t|en|te|ten)|erforder(?:t|n|te|ten)|verlang(?:t|en|te|ten))\b"#
);
crate::re!(
    IST_EINZUPLANEN,
    r#"\b(?:ist|sind|war|waren)\b(?:(?!, (?:um|ohne|statt|dass)\b|\bes,|\b(?:Ziel|Zweck|Aufgabe|Absicht)\b)[^;.])*\b[a-zäöüß]{2,}zu[a-zäöüß]+en\s*(?:⟦\w+⟧)?[.!]?$"#
);
crate::re!(
    VOR_ALLEM,
    r#"\b(?:überwiegend|vorwiegend|hauptsächlich|vor allem|größtenteils)\b"#,
    i
);
// "abhängig von den Anforderungen" ↔ "je nach Anforderung" ↔ "hängt von den Anforderungen ab"
crate::re!(ABHAENGIG, r#"\babhängig\b|\bin Abhängigkeit\b"#, i);
crate::re!(
    JE_NACH,
    r#"\bje nach(?:dem)?\b|\babh(?:ängt|ängen|ing|ingen)\b|\b(?:hängt|hängen|hing|hingen)\b[^.;]*\bab\b|\bricht\w* sich\b[^.;]*\bnach\b"#,
    i
);
crate::re!(BESONDERE, r#"\bbesondere[nmrs]?\b"#);
// "liegt in ihrer Fähigkeit, …" → "weil sie …": Der Grund steht schon in der Vorlage.
crate::re!(
    LIEGT_IN,
    r#"\b(?:liegt|liegen|lag|lagen)\b[^.;]*\bin\b[^.;]*\b(?:Fähigkeit|Möglichkeit|Tatsache|Umstand|Eigenschaft)|\b(?:beruht|beruhen|beruhte|beruhten)\b[^.;]*\bauf\b|\bverdank\w*|\bergib\w* sich aus\b"#
);
// "Die Wartung der Maschinen erfolgt …": Die Maschinen werden gewartet, sie warten nicht selbst.
crate::re!(
    TAT_AN,
    r#"\b([A-ZÄÖÜ][a-zäöüß]{2,}?)(?:ung|ion|e)\s+(?:der|des|von)\s+(?:[a-zäöüß]+\s+)?([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]{3,})"#
);
crate::re!(
    WIRD_VOLLZOGEN,
    r#"\b(?:erfolg(?:t|en|te|ten)|gewährleistet|sichergestellt|durchgeführt|ermöglicht|stattfinden|find(?:et|en) [^.;]*\bstatt|fand(?:en)? [^.;]*\bstatt|zu erfolgen)\b"#
);
crate::re!(
    VORN_TUT,
    r#"^(?:Die|Der|Das)\s+(?:[a-zäöüß]+\s+)?([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+)\s+([a-zäöüß]+)\b"#
);
crate::re!(
    NICHT_SELBST,
    r#"\b(?:wird|werden|wurden?|sich|lässt|lassen)\b"#
);
// "A hat B zur Folge", "A führt zu B": Daraus darf "Weil A …, B …" werden, aber nicht umgekehrt.
crate::re!(
    HAT_ZUR_FOLGE,
    r#"^(.+?)\s(?:hat|haben|hatte|hatten|führt|führen|führte|führten)\s(.+\bzur Folge\b|(?:[a-zäöüß]+\s+)?(?:zu|zum|zur)\s.+)"#
);
crate::re!(WEIL_TEIL, r#"\b[Ww]eil\s+([^,.;]+)"#);
crate::re!(
    GEGENUEBERGESTELLT,
    r#"\b[Ee]iner?\s+(?:Seite|Hälfte|Gruppe)\b[^.;]*(?:,|\bund)\s+(?:auf |an |bei )?(?:die|der)\s+(?:andere|gegenüberliegende|zweite)n?\b"#
);
// "Später kam …": Die Zeitangabe knüpft an den Satz davor an.
crate::re!(
    SPAETER_ANFANG,
    r#"^(?:Später|Danach|Anschließend|Zuletzt|Zuvor)\b"#
);
crate::re!(
    ODER_ANDERE,
    r#"\b(?:oder|und|sowie)\s+(?:[a-zäöüß]+\s+)?andere[nrms]?\b"#
);
crate::re!(
    ANDERE,
    r#"\b(?:andere[nrms]?|anderweitig\w*|sonstige\w*|weitere\w*|ähnliche\w*|vergleichbare\w*|sonst)\b"#,
    i
);
// "Das Korn wird über ein Rad bewegt, das mit der Achse verbunden ist": Hier stehen zwei Aussagen.
crate::re!(
    ZWEI_AUSSAGEN,
    r#"\b(?:wird|werden|wurden?|kann|können|muss|müssen)\b[^,;]*\b([A-ZÄÖÜ][\w-]+)(?: [a-zäöüß]+)* ((?:ge[a-zäöüß]{2,}(?:t|en)|(?:be|ver|er|ent|zer|über|unter|[a-zäöüß]{2,5}ge)[a-zäöüß]{2,}(?:t|en)|[a-zäöüß]+iert))(?: werden)?, (?:der|die|das|dem|den|deren|dessen|welche[nmrs]?) ([^,;]+) ((?:ge[a-zäöüß]{2,}(?:t|en)|(?:be|ver|er|ent|zer|über|unter|[a-zäöüß]{2,5}ge)[a-zäöüß]{2,}(?:t|en)|[a-zäöüß]+iert)) (?:ist|sind|war|waren|wird|werden|wurden?)\b"#
);
crate::re!(
    LETZTES_PARTIZIP,
    r#"\b(?:ist|sind|war|waren|wird|werden|wurden?)\b[^,;]*\b((?:ge[a-zäöüß]{2,}(?:t|en)|(?:be|ver|er|ent|zer|über|unter|[a-zäöüß]{2,5}ge)[a-zäöüß]{2,}(?:t|en)|[a-zäöüß]+iert))(?: ⟦\w+⟧)?[.!]?$"#
);
crate::re!(
    NEBENSATZ_DER,
    r#", (?:der|die|das|dem|den|deren|dessen|welche[nmrs]?|wobei|wodurch|womit|indem)\b"#
);
// "mahlt täglich Korn": Vor dem Nomen steht weder Artikel noch Beiwort.
crate::re!(
    BLOSSES_NOMEN,
    r#"\b[a-zäöüß]{3,}(?:isch|lich|ig) ([A-ZÄÖÜ][a-zäöüß]{3,})\b"#
);
// "wird auch als Achse bezeichnet" → "gilt auch als Achse" stimmt, "dient als Achse" nicht.
crate::re!(
    AUCH_ALS,
    r#"\bauch\b[^.;]*\bals\b|\b(?:gilt|gelten|galt|galten)\b[^.;]*\bals\b"#
);
crate::re!(
    DIENT_ALS,
    r#"\b(?:fungier|dien|agier|wirk|arbeit)(?:t|en|te|ten)\b"#
);
// "Dazu gehören die Größe, die Eignung für Korn und der Preis"
crate::re!(
    ZAEHLT_AUF,
    r#"\b(?:gehör|zähl)(?:t|en|te|ten)\b[^.;]*,[^.;]*\b(?:sowie|und)\b"#
);
crate::re!(DAS_SICH, r#", (?:der|die|das) sich\b"#);
crate::re!(
    GUT_GEEIGNET,
    r#"\b(?:gut|besonders|hervorragend|bestens|sehr|ideal|optimal)\b[^.;,]*\b(?:ge)?eign"#,
    i
);
// Über Geld kann man verfügen, über Kosten nicht.
crate::re!(
    VERFUEGT_KOSTEN,
    r#"\bverfüg\w*\s+über\b[^.;,]*[Kk]osten\b|\büber\b[^.;,]*[Kk]osten\s+verfüg"#
);
crate::re!(ENTWEDER, r#"\b[Ee]ntweder\b"#);
crate::re!(MOEGLICHKEIT, r#"\bMöglichkeit(?:en)?\b"#);
crate::re!(BEEINTRAECHTIGT, r#"\bbeeinträchtig\w*"#, i);
crate::re!(
    SCHADET,
    r#"beeinträchtig|verringer|verminder|minder|stör|behinder|schad|schäd|schlechter|einschränk|eingeschränkt|negativ"#,
    i
);
crate::re!(SOFORT, r#"\bsofort\b"#, i);
crate::re!(
    SOGLEICH,
    r#"\b(?:sofort\w*|unmittelbar\w*|direkt\w*|gleich|umgehend|augenblicklich)\b"#,
    i
);
crate::re!(SOBALD, r#"\bsobald\b"#, i);
// "die durch das Rad ausgeübte Kraft" ↔ "die ausgeübte Kraft durch das Rad"
crate::re!(
    DURCH_WEN,
    r#"\b(?:durch|von)\s+(?:das|die|den|dem|der|eine?[nmr]?)\s+[A-ZÄÖÜ][\w-]+\s+([a-zäöüß]+(?:t|en))e[nmrs]?\s+([A-ZÄÖÜ][\w-]+)"#
);
// "einen schlichten, konstruktiven Aufbau"
crate::re!(
    BEIWORT_KOMMA,
    r#"\b([a-zäöüß]+(?:en|er|es|em|e)), ([a-zäöüß]+(?:en|er|es|em|e)) (?=[A-ZÄÖÜ])"#
);
// "Besucher können beim Mahlen zusehen, Brot probieren und …": "beim Mahlen" gehört nur zum Zusehen. Am Satzanfang
// gälte es für die ganze Aufzählung.
crate::re!(
    NUR_ZUM_ERSTEN,
    r#"\b((?:beim|bei|an|auf|über|nach|mit|von|vor) (?:(?:de[rnm]|die|das|eine?[nmr]?) )?[A-ZÄÖÜ][\w-]*) [a-zäöüß]+n, [^.;:]*\bund\b"#
);
// "Das Fest der Mühle: Ein Ereignis, das …": Vor dem Doppelpunkt fehlt das Verb.
crate::re!(
    NUR_NAME_VOR_DOPPELPUNKT,
    r#"^(?:(?:[A-ZÄÖÜ][\w-]*|de[rnms]|die|das|eine?[nmrs]?|und|in|im|am|an|auf|von|vom|zu[rm]?|für|mit|bei|beim|über)\s+)*[A-ZÄÖÜ][\w-]*: "#
);
crate::re!(SEHR, r#"\bsehr ([a-zäöüß]{4,})\b"#);
crate::re!(
    VERSTAERKT,
    r#"\b(?:sehr|besonders|überaus|enorm|höchst|extrem|stark|äußerst|ausge(?:sprochen|prägt))"#,
    i
);
// "Das Fehlen einer starren Verbindung" → "Eine fehlende, starre Verbindung"
crate::re!(
    FEHLEND_KOMMA,
    r#"\b([Ff]ehlende[nrsm]?), (?=[a-zäöüß]+e[nrsm]? )"#
);
crate::re!(NEUES_KOMMA, r#"\b([a-zäöüß]{3,}), ([a-zäöüß]{3,})\b"#);
// "eine einfache technische Lösung": Das zweite Wort sagt nur, um welche Art Lösung es geht.
crate::re!(
    FACHWORT,
    r#"\b(?!(?:k?ein|dies|jen|jed|sein|ihr|unser|manch|solch|welch)e)[a-zäöüß]{4,}e[nrsm]? (technisch|mechanisch|organisatorisch|methodisch|handwerklich|rechtlich|finanziell|fachlich)e[nrsm]? (?=[A-ZÄÖÜ])"#
);
// Rotieren kann nur etwas von selbst, eine Plattform "zu rotieren" geht nicht.
crate::re!(
    ETWAS_ROTIEREN,
    r#"\bum ((?:die|den|das|eine|einen|ein|diese|diesen|dieses) [^,.;]*)\bzu rotieren\b"#
);
crate::re!(KAM_ZUM_EINSATZ, r#"\bzum Einsatz\b"#);
crate::re!(
    KAM_ES_ZU,
    r#"\bk(?:am|amen|ommt|ommen) (?:es zu|man auf)\b"#
);
crate::re!(ZUGLEICH, r#"\bzugleich\b"#, i);
crate::re!(
    LAESST_SICH,
    r#"\b(?:lässt|lassen|ließ|ließen) sich\b|\bsich\b[^.;]*\b(?:lässt|lassen|ließ|ließen)\b"#
);
crate::re!(
    IST_EIN,
    r#"^(?:Der|Die|Das|Ein|Eine)\s+([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+)\s+ist\s+eine?\b"#
);
crate::re!(
    BEISPIEL_IST,
    r#"\bBeispiel\b[^.;,]*\bist\s+(?:eine?|der|die|das)\s+([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+)"#
);
// Verben, die nur aussehen wie Eigenschaftswörter auf -ig oder -lich
crate::re!(
    TUWORT_AUF_IG,
    r#"^(?:(?:mit)?be(?:nöt|rücksicht|einträcht|schäft|stät|wält|seit|günst|schäd|will|tät|fest)ig|vernachlässig|verteidig|veröffentlich|vereinheitlich|verwirklich|erled|kündig|rein|sättig|schädig)(?:ig)?(?:en|t|te|ten)$"#
);

crate::re!(ERMOEGLICHT, r#"\bermöglich(?:t|en|te|ten)\b"#);
crate::re!(ERLAUBT, r#"\berlaub(?:t|en|te|ten)\b"#);
crate::re!(
    BEI_DIESEM_HIER,
    r#"\b(?:[Bb]ei|[Ii]n) diese[mrn] [A-ZÄÖÜ][\wäöüß-]+"#
);

crate::re!(WORT, r#"[A-Za-zÄÖÜäöüß]+(?:-[A-Za-zÄÖÜäöüß]+)*"#);
crate::re!(
    EIGENSCHAFT,
    r#"^[a-zäöüß]{3,}(?:ig|lich|isch|bar|sam|los|haft|iv|iell|weise|frei|voll|arm|reich)(?:e|en|er|es|em)?$"#
);
crate::re!(
    FACHLICH,
    r#"(?:isch|iert|al|är)(?:e|en|er|es|em)?$|^(?:inner|äußer|ober|unter|link|recht|vorder|hinter)e[nrsm]?$"#
);
crate::re!(
    ZU_WENIG,
    r#"\b(?:nicht|kaum)\s+(?:\w+\s+)?(?:ausreich\w*|genügend|genug|hoch|groß|stark)|\bnicht\s+(?:aus|ge)\w*reich\w*"#,
    i
);
crate::re!(
    ZU_GERING,
    r#"\bzu\s+(?:gering|klein|niedrig|wenig|schwach)\w*|\b(?:unzureichend|ungenügend|mangelnd)\w*"#,
    i
);
// "Systeme wie DMX und Ethernet": Beispiele sind keine vollständige Aufzählung.
crate::re!(
    BEISPIELE,
    r#"\b(?:wie|etwa|beispielsweise|z\.\s?B\.)\s+(?:[a-zäöüß]+\s+)?[A-ZÄÖÜ]"#
);
crate::re!(
    BEISPIEL,
    r#"\b(?:wie|etwa|beispiel\w*|z\.\s?B\.|darunter)"#,
    i
);
// Andere Arten, "kann" zu sagen
crate::re!(
    MOEGLICH,
    r#"\b(?:lässt|lassen|ließ|ließen)\b[^.;]*\bsich\b|\bsich\b[^.;]*\b(?:lässt|lassen|ließ|ließen)\b|\bermöglich\w*|\bmöglich\b|\bin der Lage\b|\bFähigkeit\w*|\b(?!schein|offen|unmittel|mittel|vergleich|sicht|sonder)[a-zäöüß]{5,}bar\b"#,
    i
);
// "kann auf X zurückgeführt werden" heißt nichts anderes als "ist auf X zurückzuführen", hier drückt "kann" keinen
// Zweifel aus.
crate::re!(
    KANN_ZURUECK,
    r#"\b(?:kann|können)\b[^.;]*\bzurückgeführt werden\b"#,
    i
);
crate::re!(
    FUEHRT_ZURUECK,
    r#"\bzurückzuführen\b|\b(?:geht|gehen|ging|gingen)\b[^.;]*\bauf\b[^.;]*\bzurück\b"#,
    i
);
// "kann auf X zurückgeführt werden" → "ist auf X zurückzuführen" klingt bestimmter, "lässt sich … zurückführen" nicht.
crate::re!(
    IST_ZURUECKZUFUEHREN,
    r#"\b(ist|sind)\b([^.;]*)\bzurückzuführen\b"#
);
crate::re!(BEISPIEL_WORT, r#"\bbeispiel\w*"#, i);
crate::re!(KANN, r#"\b(?:kann|können|könnte|könnten)\b"#, i);
// Wörter, zu denen Modelle greifen, wo Menschen einfachere nehmen
crate::re!(
    GESTELZT,
    r#"\b(?:implementier|initiier|integrier|limitier|charakterisier|generier|divers|signifikant|essenziell|maßgeblich)\w*"#,
    i
);
// Wendungen, die KI-Fassungen viel öfter haben als die Sätze von Menschen daneben (gemessen an 15.267 Satzpaaren,
// "wobei" etwa 786 zu 102). Neu dazugekommen fallen sie auf, in der Vorlage dürfen sie stehen. Echte Sätze trifft
// das in 0,3 % der Fälle.
crate::re!(KI_WOBEI, r#"\b[Ww]obei\b"#);
crate::re!(KI_RESULTIERT, r#"\bresultier(?:t|en|te|ten)\b"#);
crate::re!(
    KI_ERMOEGLICHT,
    r#"\bermöglicht (?:wird|werden|wurden?)\b|\b(?:wird|werden|wurden?)\b[^.;,]*\bermöglicht\b"#
);
crate::re!(KI_GEWAEHRLEISTET, r#"\bgewährleiste(?:t|te|ten)\b"#);
crate::re!(KI_ERFORDERLICH, r#"\berforderlich\b"#);
crate::re!(KI_MANIFESTIERT, r#"\b[Mm]anifestier"#);
crate::re!(KI_NUTZUNG, r#"\bNutzung\b"#);
crate::re!(KI_ENTSCHEIDEND, r#"\b[Ee]ntscheidend"#);
crate::re!(KI_VERDEUTLICHT, r#"\bverdeutlich(?:t|en|te|ten)\b"#);
crate::re!(KI_BEMERKENSWERT, r#"\b[Bb]emerkenswert"#);
crate::re!(
    KI_ZU_BEACHTEN,
    r#"\b(?:ist|sind|gilt|bleibt)\b[^.!?;]{0,80}\bzu beachten\b|\b[Zz]u beachten (?:ist|sind|gilt|bleibt)\b"#
);
crate::re!(KI_ZU_BETONEN, r#"\bzu betonen\b"#);
crate::re!(KI_ES_IST_WICHTIG, r#"\b[Ee]s ist (?:\w+ )?wichtig\b"#);
crate::re!(
    KI_WAS_ZEIGT,
    r#", was\b[^.;,]{0,100}\b(?:unterstreicht|belegt|verdeutlicht|bestätigt|beweist|zeigt|hervorhebt|widerspiegelt|hinweist|hindeutet)\b"#
);

crate::re!(KI_UMFASST, r#"\bumfass(?:t|en|te|ten)\b"#);
crate::re!(KI_BEINHALTET, r#"\bbeinhalte\w*"#);
crate::re!(KI_ERMOEGLICHUNG, r#"\bErmöglichung\b"#);
crate::re!(KI_FOKUSSIERT, r#"\bfokussier\w*"#);

/// Wendungen aus der Liste oben, die erst die Fassung mitbringt. Der Wortstamm reicht: Steht in der Vorlage
/// "gewährleisten", darf die Fassung "gewährleistet" sagen.
fn ki_wendungen(alt: &str, neu: &str) -> Vec<&'static str> {
    let liste: [(&crate::rx::Re, &str, &'static str); 18] = [
        (&KI_UMFASST, "umfass", "umfasst"),
        (&KI_BEINHALTET, "einhalt", "beinhaltet"),
        (&KI_ERMOEGLICHUNG, "rmöglichung", "Ermöglichung"),
        (&KI_FOKUSSIERT, "okussier", "fokussiert sich auf"),
        (&KI_WOBEI, "obei", "wobei"),
        (&KI_RESULTIERT, "resultier", "resultiert"),
        (&KI_ERMOEGLICHT, "", "wird … ermöglicht"),
        (&KI_GEWAEHRLEISTET, "gewährleist", "gewährleistet"),
        (&KI_ERFORDERLICH, "erforderlich", "erforderlich"),
        (&KI_MANIFESTIERT, "anifest", "manifestiert"),
        (&KI_NUTZUNG, "utzung", "Nutzung"),
        (&KI_ENTSCHEIDEND, "ntscheidend", "entscheidend"),
        (&KI_VERDEUTLICHT, "verdeutlich", "verdeutlicht"),
        (&KI_BEMERKENSWERT, "emerkenswert", "bemerkenswert"),
        (&KI_ZU_BEACHTEN, "beachte", "ist zu beachten"),
        (&KI_ZU_BETONEN, "beton", "ist zu betonen"),
        (&KI_ES_IST_WICHTIG, "", "es ist wichtig"),
        (&KI_WAS_ZEIGT, "", ", was … zeigt"),
    ];
    liste
        .into_iter()
        .filter(|(re, stamm, _)| {
            re.is_match(neu) && !re.is_match(alt) && (stamm.is_empty() || !alt.contains(stamm))
        })
        .map(|(_, _, name)| name)
        .collect()
}

// "Dieser wird … durchgeführt" ohne Nomen, auf das sich "dieser" beziehen könnte
crate::re!(
    DIESER_WIRD,
    r#"^Diese[rs]?\s+(?:wird|werden|ist|sind|hat|haben|kann|erfolgt)\b"#
);
// "Ihre Ursprünge liegen in …" → "Sie haben ihre Ursprünge in …": Ob "ihre" eine oder mehrere meint, sagt der Satz nicht.
crate::re!(IHRE_ANFANG, r#"^Ihre?[nmrs]?\s"#);
crate::re!(
    SIE_MEHRERE,
    r#"^Sie\s+(?:haben|hatten|sind|waren|werden|wurden|können|müssen|sollen|stammen|liegen|gehen|kommen)\b"#
);
// Satz bricht mit einem Bindewort ab: "…, während."
crate::re!(
    BRICHT_AB,
    r#"\b(?:während|und|oder|weil|da|dass|wenn|sowie|sobald|sofern|wobei|wodurch|der|die|das|den|dem|eine|einen|einer|einem)\s*[.!?]$"#
);
// "hängt ab von der Kraft" statt "hängt von der Kraft ab"
crate::re!(AB_VON, r#"\bhäng(?:t|en)\b[^,.;:]*\bab\s+von\b"#);
crate::re!(
    EBENFALLS_ANFANG,
    r#"^(?:Ebenfalls|Ebenso|Auch)\s+(?:muss|müssen|kann|können|ist|sind|wird|werden|soll|sollen)\b"#
);
// "an etwas anpassen", nicht "auf etwas anpassen"
crate::re!(
    ANPASSEN,
    r#"\b(?:angepass|anpass|anzupass)\w*|\bpass(?:t|en)\b[^.;]*\ban\b"#
);
// "Zu den Vorteilen zählen A und B" nennt einige, "Die Vorteile sind A und B" alle.
crate::re!(
    ZAEHLT_ZU,
    r#"\b(?:da)?zu[mr]?\b[^.;:]*\b(?:zähl|gehör)(?:t|en|te|ten)\b|\b(?:zähl|gehör)(?:t|en|te|ten)\b[^.;:]*\bzu[mr]?\b"#,
    i
);
crate::re!(
    TEILWEISE,
    r#"\b(?:zähl|gehör|umfass)\w*|\bunter anderem\b|\bu\. ?a\.|\b(?:etwa|darunter|beispielsweise)\b"#,
    i
);
// "… werden berücksichtigt: den Druck" statt "der Druck"
crate::re!(LISTE_WER, r#":\s+(?:der|ein)\s"#);
crate::re!(
    LISTE_WEN,
    r#"\b(?:wird|werden|wurden?|ist|sind|waren?)\b[^:]*:\s+(?:den|einen)\s"#
);
crate::re!(
    ERMOEGLICHT_ES,
    r#"\bermöglich(?:t|en|te|ten)\b(?![^,]*\bes\b)[^,]*,[^,;.]*\b(?:zu\s+[a-zäöüß]+n|[a-zäöüß]{2,}zu[a-zäöüß]+en)\b"#
);
crate::re!(
    NACH_DAS,
    r#"\b[Dd]as\s+(?:[a-zäöüß-]+e\s+)?([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+)"#
);
crate::re!(
    NACH_DER,
    r#"\b[Dd](?:er|en|ie)\s+(?:[a-zäöüß-]+en?\s+)?([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+)"#
);
// "(Zugtrum)": Was in Klammern steht, erklärt genau das Wort davor.
crate::re!(KLAMMER, r#"\(([^()]+)\)"#);
// "…, gehören dazu." am Ende einer langen Aufzählung
crate::re!(DAZU_ANFANG, r#"^(?:Dazu|Hierzu)\s"#);
crate::re!(DAZU_ENDE, r#"\b(?:dazu|hierzu)\s*[.!?]$"#);
// "und sofern nötig, auch …": Das erste Komma fehlt.
crate::re!(
    KOMMA_HALB,
    r#"\b(?:und|oder|sowie)\s+(?:sofern|falls|soweit|wenn)\s+(?:[a-zäöüß]+\s+)?[a-zäöüß]+,"#
);
// "auch als Verteiler genannt": Es heißt "Verteiler genannt" oder "als Verteiler bezeichnet".
crate::re!(ALS_BEZEICHNET, r#"\bals\b[^.;]*\bbezeichnet\b"#);
crate::re!(ALS_GENANNT, r#"\bals\b[^.;,]*\bgenannt\b"#);
crate::re!(
    IM_WESENTLICHEN,
    r#"\b[Ii]m (?:Wesentlichen|Grunde|Prinzip)\b"#
);
crate::re!(
    UNGEFAEHR_SO,
    r#"\b(?:im|Im) (?:Wesentlichen|Grunde|Prinzip|Kern)\b|\b(?:[Gg]rundsätzlich|[Hh]auptsächlich|[Pp]rinzipiell|[Üü]berwiegend|[Vv]or allem|[Pp]rimär|[Gg]rob)\b"#
);
// "Seile, Ketten, Riemen." ohne "und" vor dem letzten
crate::re!(
    LISTE_OHNE_UND,
    r#",\s+[A-ZÄÖÜ][\wäöüß-]+,\s+[A-ZÄÖÜ][\wäöüß-]+\s*[.!?]$"#
);
crate::re!(VERBINDET, r#"\b(?:und|oder|sowie|bzw|beziehungsweise)\b"#);
// "Zeiten, Wege, Brems- und Ladezeiten": Vor dem letzten Glied fehlt "sowie".
crate::re!(
    STRICH_UND,
    r#"([,\wäöüß])\s+[\wäöüßÄÖÜ]+-\s+und\s+[\wäöüßÄÖÜ]+"#
);
crate::re!(BESTEHT, r#"\b(?:besteh(?:t|en)|bestand(?:en)?)\s+aus\b"#);
// "genug Platz vorhanden sein" → "genug Platz sein"
crate::re!(
    VORHANDEN_SEIN,
    r#"\bvorhanden\s+(?:sein|ist|sind|war|waren)\b"#
);
crate::re!(
    BLOSS_SEIN,
    r#"\b(?:muss|müssen|soll|sollen|kann|können)\b[^.;]*[^\w\s]?\s+sein\b"#
);
crate::re!(
    DA_SEIN,
    r#"\b(?:vorhanden|da|frei|verfügbar|bleiben|geben|gibt)\b"#
);
// "wodurch sich der Lärm senken lässt" sagt, was geht, "wodurch der Lärm sinkt", was ist.
crate::re!(
    WODURCH_LASSEN,
    r#"\bwodurch\s+sich\b[^.;]*\b(?:lässt|lassen)\b"#
);
crate::re!(
    KOENNTE,
    r#"\b(?:k(?:ann|önnen|önnten?)|lässt|lassen|möglich)\b"#
);
crate::re!(DABEI_HANDELT, r#"^(?:Dabei|Hierbei) handelt es sich\b"#);
crate::re!(ES_HANDELT, r#"^Es handelt sich\b"#);
crate::re!(DABEI, r#"\b(?:dabei|hierbei)\b"#);
// ": Höhe und Breite, das Gewicht": Der erste Artikel fehlt, die anderen stehen da.
crate::re!(LISTE_ARTIKEL, r#":\s+(?:der|die|das|den)\s"#);
crate::re!(LISTE_HALB, r#":\s+[A-ZÄÖÜ][^.]*,\s+(?:der|die|das|den)\s"#);
// "Bei dieser Bauart …" verweist auf den Satz davor.
crate::re!(
    BEI_DIESEM,
    r#"^(?:Bei|In|Mit|Durch|Für) diese[mrn]? ([A-ZÄÖÜ][\wäöüß-]+)"#
);
crate::re!(
    VERWEIST,
    r#"\b(?:[Dd]iese\w*|[Hh]ier\w*|[Dd]a(?:bei|durch|mit|für|rin)|[Ss]o|[Ss]olche\w*)\b"#
);
crate::re!(ERFOLGT, r#"\berfolg(?:t|en|te|ten)\b"#);
crate::re!(OHNE_ANFANG, r#"^Ohne\s"#);
crate::re!(GLEICHZEITIG_ANFANG, r#"^(?:Gleichzeitig|Zugleich)\s"#);
crate::re!(AUF, r#"\bauf\b"#, i);
// Woran man sieht, dass ein Nomen auf -e in der Einzahl steht: "eine Rolle", "die Rolle ist"
crate::re!(
    EINZAHL_E,
    r#"\b(?:[Ee]ine[rs]?|[Jj]ede[rsn]?|[Kk]eine[r]?)\s+(?:[a-zäöüß-]+\s+)?([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+e)\b|\b[Dd]ie\s+(?:[a-zäöüß-]+e\s+)?([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+e)\s+(?:ist|war|wird|wurde|hat|hatte|kann|muss|soll|darf|liegt|besteht|dient|bildet|steht)\b|\b(?:ist|war|wurde)\s+die\s+([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+e)\b"#
);
// Beginnt ein Satz so, knüpft er an den davor an. Als Ersatz ist dann auch "auch" erlaubt.
const DAZU_KOMMT: &[&str] = &[
    "außerdem",
    "zudem",
    "hinaus",
    "weiteren",
    "ferner",
    "überdies",
    "zusätzlich",
    "ebenfalls",
    "ebenso",
    "weiterhin",
    "hinzu",
    "daneben",
];
// "muss berücksichtigt werden" ↔ "ist zu berücksichtigen"
crate::re!(
    IST_ZU,
    r#"\b(?:ist|sind|war|waren)\b[^,;.]*\b(?:zu\s+[a-zäöüß]+n|[a-zäöüß]{2,}zu[a-zäöüß]+en)\b|^Zu\s+[a-zäöüß]+n\s+(?:ist|sind|war|waren)\b"#
);
// "ebenso A wie B" zählt auf, ein Beispiel ist das nicht.
crate::re!(
    EBENSO_WIE,
    r#"\b(?:ebenso|genauso|sowohl|so|gleich\w*)\b[^.;]*\bwie\b"#
);
// "…, wodurch sich der Lärm verringert" → "…, was den Lärm verringert"
crate::re!(WAS_FOLGT, r#",\s+was\s"#);
crate::re!(UND_AUCH, r#"\b(?:sowie|und|wie)\b"#);
crate::re!(DIESE_ANFANG, r#"^Diese[rsmn]?\s+[A-ZÄÖÜ]"#);
crate::re!(DIESE, r#"\bdies(?:e[rsmn]?)?\b"#, i);
crate::re!(OHNE, r#"\bohne\b"#, i);
crate::re!(GEBEUGT, r#"^[a-zäöüß]{4,}(?:e|en|er|es|em)$"#);

crate::re!(
    KURZ_GEBEUGT,
    r#"^(?:neu|gut|alt|hoh|groß|besser)(?:e|en|er|es|em)$"#
);
// Hauptwort plus blasses Verb: Daraus wird ein kurzes, richtiges Verb, der Satz schrumpft dabei stark.
crate::re!(
    GESTRECKT,
    r#"\b(?:erfolg(?:t|en|te|ten)|zu erfolgen|ermöglich(?:t|en|te|ten)|gewährleistet|sichergestellt|erzielt|zurückzuführen|zurückgeführt|durchgeführt|geführt|erreicht|führ(?:t|en|te|ten) zu|zeichne[nt]\w* sich|gewinn(?:t|en) (?:zunehmend )?an Bedeutung|mithilfe|Es lässt sich|Nutzung|Einsatz|Verwendung|Anwendung)\b"#
);
crate::re!(
    NUR_ERFOLGT,
    r#"\b(?:erfolg(?:t|en|te|ten)|zu erfolgen|erfolgt)\b"#
);
// Andere Arten, "muss" zu sagen
crate::re!(
    VERLANGT,
    r#"\b(?:erforder(?:t|n|te|ten)|benötig(?:t|en|te|ten)|verlang(?:t|en|te|ten)|setz(?:t|en|te|ten)\b[^,;.]*\bvoraus|notwendig|nötig|erforderlich|unerlässlich|unverzichtbar)\b|\bVoraussetzung|\b(?:hat|haben|hatte|hatten)\b[^,;.]*\bzu [a-zäöüß]+en\b"#
);
crate::re!(MUSS, r#"\b(?:muss|müssen|musste|mussten)\b"#);
crate::re!(
    SO_OFT,
    r#"\b(?:zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|mehr)\s?mal\b|\beinmal (?:pro|im|am|täglich|jährlich|wöchentlich|monatlich)\b"#,
    i
);
crate::re!(
    ABSTRAKT_VORN,
    r#"^[A-ZÄÖÜ][a-zäöüß]+e\s+[A-ZÄÖÜ][a-zäöüß]+(?:ung|keit|heit|arbeit)\b"#
);
crate::re!(VON_BEDEUTUNG, r#"\bvon [a-zäöüß]+er Bedeutung\b"#);
crate::re!(
    VON_GROSSER,
    r#"^(?:groß|hoh|entscheidend|zentral|wesentlich)er$"#
);
crate::re!(ZITAT_IN_KOMMAS, r#",\s*⟦Z[a-z]+⟧,\s*(?:und|oder|sowie)\b"#);
crate::re!(KOMMA_ZITAT, r#",\s*⟦Z"#);
crate::re!(
    SO_LANGE,
    r#"\bso (?:lange|viele|große|hohe|starke|kurze|weite|schnelle)n?\s+[A-ZÄÖÜ]"#
);
crate::re!(
    LAESST_TUN,
    r#"\b(?:lässt|lassen|ließ|ließen)\b[^,;.]*\b[a-zäöüß]{3,}(?:en|ern|eln)\b"#
);
// "zunächst von Hand bedient": Ohne das Wort klingt es, als wäre es immer so gewesen.
crate::re!(ZUNAECHST, r#"\b(?:zunächst|anfangs|anfänglich)\b"#, i);
crate::re!(
    AM_ANFANG,
    r#"\b(?:zunächst|anfangs|anfänglich\w*|erst|erste[nrs]?|erstmal|zuerst|zuvor|vorerst|früher|ursprünglich\w*|(?:am|zum|zu)\s+(?:Anfang|Beginn)|einst|damals)\b"#,
    i
);
// Bei diesen Verben sieht "sie wurden betrieben" ohne "wurden" aus wie "sie betrieben (etwas)".
crate::re!(
    WIE_VERGANGENHEIT,
    r#"\b(?:(?:be|ver|um|unter|zu)?(?:trieben|schrieben)|(?:unter|ent)?schieden|vermieden|verliehen|(?:ver|miss)?standen|verstanden|(?:ver)?boten|verloren|(?:be|ver|er|ent|über|voll)(?:zogen|trogen|hoben|schoben|wogen|schlossen|gossen|schossen|wiesen|griffen|glichen|stritten|litten|schritten|schnitten|rissen|bogen|logen|warben))\b"#
);
crate::re!(
    HILFSVERB,
    r#"\b(?:wird|wurden?|werden|worden|wäre[n]?|waren?|sind|ist|sei(?:en)?|ha(?:t|ben|tten?)|hätten?|geworden|blieb(?:en)?|bleib(?:t|en)|galt(?:en)?|gelten|gilt)\b"#
);
crate::re!(MIT_TAETER, r#"\b(?:von|vom|durch|seitens)\b"#, i);
// "wird untersucht, wie sich der Antrieb verändert hat" ist eine Frage der Arbeit, keine Tatsache.
crate::re!(
    FRAGT_WIE,
    r#"\b(?:untersuch|analysier|erforsch|überprüf|geprüft|gefragt|geklärt|erläuter|erörter|ermittel)\w*,\s+(?:wie|ob|warum|wieso|weshalb|was|welche[nmrs]?|inwie\w+|wo\w*)\b"#,
    i
);
crate::re!(
    FRAGE_BLEIBT,
    r#"untersuch|analys|forsch|prüf|frag|klär|erläuter|erörter|ermittel|betracht|beleucht|befass|beschäftig|behandel|widme|nachgeh|nachgegangen|herausgearbeitet|\bgeht\b|\bging\b|zeig|darstell|dargestellt|beschreib|beschrieb|blick|mittelpunkt|fokus|thema|\b(?:wie|ob|warum|wieso|weshalb|inwie\w+)\b"#,
    i
);
// "Seine Hauptfunktion" zeigt auf ein Wort im Satz davor. "Ihre Hauptfunktion" zeigt auf ein anderes.
crate::re!(SEIN_VORN, r#"^Seine?[nmrs]?\s+[a-zäöüßA-ZÄÖÜ]"#);
crate::re!(IHR_VORN, r#"^Ihre?[nmrs]?\s+[a-zäöüßA-ZÄÖÜ]"#);
crate::re!(SEIN_IRGENDWO, r#"\b[Ss]eine[nmrs]?\b|\bSein\b"#);
crate::re!(IHR_IRGENDWO, r#"\b[Ii]hre?[nmrs]?\b"#);
crate::re!(AUCH_VORN, r#"^Auch\s(?!wenn\b|ohne\b)"#);
crate::re!(
    AUCH_ERSATZ,
    r#"\b(?:auch|sowohl|gleichermaßen|gleichfalls|genauso|selbst|sogar|weitere\w*|sowie)\b"#,
    i
);
crate::re!(WEIT_VERBREITET, r#"\bweit\s?verbreitet\w*"#, i);
crate::re!(
    OFT_ZU_FINDEN,
    r#"\bweit\b|\bweitverbreitet|\b(?:sehr|besonders|stark)\s+(?:verbreitet|häufig|beliebt)|\b(?:häufig|oft|gängig|üblich|überall|vielerorts|meist)\w*"#,
    i
);
// "dass Strom und Wasser übertragen werden können": Mehrere Dinge brauchen die Mehrzahl.
crate::re!(
    WERDEN_KOENNEN,
    r#"\b([a-zäöüß]+)\s+werden\s+(?:können|müssen|sollen|dürfen)\b"#
);
crate::re!(
    WERDEN_KANN,
    r#"\bund\b[^,;.]*\b([a-zäöüß]+)\s+werden\s+(?:kann|muss|soll|darf)\b"#
);
crate::re!(VERMIEDEN, r#"\bverm(?:ied|eid)\w*"#);
crate::re!(
    AUSGESCHLOSSEN,
    r#"\bausgeschlossen\b|\bausschließ\w*|\bauszuschließen\b"#
);
crate::re!(WICHTIG, r#"\b(?:wichtig|entscheidend|wesentlich)\b"#);
crate::re!(LEISTET, r#"\b(?:leiste[nt]\w*)\b[^,;.]*\bBeitrag\b"#);
crate::re!(
    HILFT,
    r#"\b(?:hilft|helfen|half|halfen|trägt|tragen|trug|unterstütz\w+)\b"#
);
crate::re!(DIENT, r#"\bdien(?:t|en|te|ten)\b|\b(?:Ziel|Zweck)\b"#);
crate::re!(MODAL_DAMALS, r#"\b(?:musste|mussten|konnte|konnten)\b"#);
crate::re!(IMMER_MEHR, r#"\bimmer [a-zäöüß]+er\b"#);
crate::re!(ZUNEHMEND, r#"\bzunehmend\b"#);
crate::re!(VORLIEGEND, r#"\b[Vv]orliegende[nr]?\b"#);
crate::re!(
    GRUND_WORT,
    r#"\b(?:[Aa]ufgrund|[Ww]egen|[Dd]ank|[Ii]nfolge)\b"#
);
crate::re!(REGELMAESSIG_ABSTAND, r#"\bregelmäßigen Abständen\b"#);

fn falten(wort: &str) -> String {
    let mut out = String::new();
    for c in py::lower(wort).chars() {
        match c {
            'ä' => out.push('a'),
            'ö' => out.push('o'),
            'ü' => out.push('u'),
            'ß' => out.push_str("ss"),
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn stamm(wort: &str) -> String {
    let w = falten(wort);
    for ende in [
        "ungen", "ung", "en", "er", "es", "em", "ns", "e", "n", "s", "t",
    ] {
        if let Some(rest) = w.strip_suffix(ende) {
            if rest.len() >= 4 {
                return rest.to_string();
            }
        }
    }
    w
}

fn ist_gross(wort: &str) -> bool {
    wort.chars().next().is_some_and(|c| c.is_uppercase())
}

pub(crate) fn ist_stoppwort(low: &str) -> bool {
    STOPWORDS.binary_search(&low).is_ok()
}

// Hier ist der Satz noch nicht zu Ende: "im 19. Jh. wurde", "max. 500 kg", "50 v. Chr. baute", "Hr. Müller".
crate::re!(
    OFFEN,
    r#"(?:^|[\s(/„"–-])(?:\d{1,3}|[a-zäöü]|Jh|Jhdt|Jhs|Chr|max|min|mind|Art|Hr|Hrn|Fr|allg|insb|insbes|bzgl|bez|gem|lt|zzt|zzgl|einschl|entspr|urspr|ehem|jew|od|wg|Anm|Bsp|Ziff|Pkt|Fig|Taf|Univ|geb|gest|gegr|techn|elektr|mech|österr|dt|engl|franz|frz|ital|lat|Kl|Sek|Verl|Übers|Red|T|B|R)\.$"#
);

/// Wie [`raw_sentences`], fügt aber wieder zusammen, was nur wegen einer Abkürzung oder Ordnungszahl getrennt wurde.
/// Im Zweifel sind zwei Sätze einer: Ein Bruchstück allein umzuschreiben, macht den Satz kaputt.
pub(crate) fn saetze(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in raw_sentences(text) {
        let klein = s.chars().next().is_some_and(|c| c.is_lowercase());
        match out.last_mut() {
            Some(letzter) if klein || OFFEN.is_match(letzter) => {
                letzter.push(' ');
                letzter.push_str(&s);
            }
            _ => out.push(s),
        }
    }
    out
}

const ANFUEHRUNG: &[char] = &['"', '„', '“', '”', '«', '»', '‚', '‘', '‹', '›'];
// 19"-Rack
crate::re!(ZOLL, r#"(?<=\d)"(?=[-\s.,;)])"#);

/// Wie viele Anführungszeichen übrig sind, die zu keinem versiegelten Zitat gehören.
fn lose_zeichen(masked: &str) -> usize {
    ZOLL.sub(masked, "").matches(ANFUEHRUNG).count()
}

/// Welche Sätze stehen bleiben, weil sie zu einem Zitat gehören, das nicht versiegelt werden konnte: andere Zeichen,
/// zu lang oder über mehrere Sätze. Ist unklar, wo es aufhört, bleibt der ganze Absatz.
fn unversiegelt(saetze: &[String]) -> Vec<bool> {
    let lose: Vec<usize> = saetze.iter().map(|s| lose_zeichen(s)).collect();
    if lose.iter().sum::<usize>() % 2 == 1 {
        return vec![true; saetze.len()];
    }
    let einfach: Vec<bool> = saetze.iter().map(|s| EINFACH_ZITAT.is_match(s)).collect();
    if !einfach.contains(&true) && EINFACH_ZITAT.is_match(&saetze.join(" ")) {
        return vec![true; saetze.len()];
    }
    let erster = lose.iter().position(|n| *n > 0);
    let letzter = lose.iter().rposition(|n| *n > 0);
    (0..saetze.len())
        .map(|i| einfach[i] || erster.is_some_and(|a| a <= i) && letzter.is_some_and(|b| i <= b))
        .collect()
}

crate::re!(
    ZAHL_WORT,
    r#"(?<![\d.,])(\d+(?:[.,:/-]\d+)*)(?:\s?(%|°C|°F|°|€|[A-Za-zÄÖÜäöüßµΩ²³/]+))?"#
);
const EINHEITEN: &[(&str, &str)] = &[
    ("%", "prozent"),
    ("°", "grad"),
    ("°c", "grad"),
    ("€", "euro"),
    ("eur", "euro"),
    ("kg", "kilogramm"),
    ("g", "gramm"),
    ("t", "tonne"),
    ("tonnen", "tonne"),
    ("mm", "millimeter"),
    ("cm", "zentimeter"),
    ("dm", "dezimeter"),
    ("m", "meter"),
    ("metern", "meter"),
    ("km", "kilometer"),
    ("m²", "quadratmeter"),
    ("m³", "kubikmeter"),
    ("m/s", "meter pro sekunde"),
    ("km/h", "stundenkilometer"),
    ("s", "sekunde"),
    ("sekunden", "sekunde"),
    ("ms", "millisekunde"),
    ("min", "minute"),
    ("minuten", "minute"),
    ("h", "stunde"),
    ("stunden", "stunde"),
    ("n", "newton"),
    ("kn", "kilonewton"),
    ("nm", "newtonmeter"),
    ("w", "watt"),
    ("kw", "kilowatt"),
    ("mw", "megawatt"),
    ("v", "volt"),
    ("kv", "kilovolt"),
    ("a", "ampere"),
    ("hz", "hertz"),
    ("khz", "kilohertz"),
    ("mhz", "megahertz"),
    ("ghz", "gigahertz"),
    ("db", "dezibel"),
    ("bar", "bar"),
    ("pa", "pascal"),
    ("kpa", "kilopascal"),
    ("mpa", "megapascal"),
    ("l", "liter"),
    ("litern", "liter"),
    ("ml", "milliliter"),
    ("kb", "kilobyte"),
    ("mb", "megabyte"),
    ("gb", "gigabyte"),
    ("tb", "terabyte"),
    ("°f", "fahrenheit"),
    ("lm", "lumen"),
    ("lx", "lux"),
    ("va", "voltampere"),
    ("kva", "kilovoltampere"),
    ("ω", "ohm"),
    ("kω", "kiloohm"),
    ("j", "joule"),
    ("kj", "kilojoule"),
    ("k", "kelvin"),
    ("ma", "milliampere"),
    ("mv", "millivolt"),
    ("wh", "wattstunde"),
    ("kwh", "kilowattstunde"),
    ("ps", "pferdestärke"),
    ("µm", "mikrometer"),
    ("u/min", "umdrehungen pro minute"),
];

/// Jede Zahl mit dem, was sie zählt: ("500", "kilogramm"). Ohne Einheit und ohne Nomen dahinter ist das zweite Feld leer.
fn zahlen(text: &str) -> Vec<(String, String)> {
    ZAHL_WORT
        .find_iter(&TOKEN.sub(text, " "))
        .into_iter()
        .map(|m| {
            let ganz = m.as_str();
            let ende = ganz
                .find(|c: char| !(c.is_ascii_digit() || ".,:/-".contains(c)))
                .unwrap_or(ganz.len());
            let zahl = ganz[..ende].trim_end_matches(['.', ',', ':', '/', '-']);
            let rest = py::strip(&ganz[ende..]);
            let low = py::lower(rest);
            let was = match EINHEITEN
                .iter()
                .find(|(kurz, lang)| low == *kurz || low == *lang)
            {
                Some((_, lang)) => lang.to_string(),
                None if ist_gross(rest) && py::clen(rest) >= 3 => stamm(rest),
                None => String::new(),
            };
            (zahl.to_string(), was)
        })
        .collect()
}

/// Was sich an Richtung, Menge, Zuordnung oder Redeform gedreht hat. Das sieht man nicht daran, ob Wörter fehlen.
/// "der Motor" → "das Motor": Was in der Vorlage "das" ist, ist nicht "der/die/den", und umgekehrt.
fn artikel_falsch(alt: &str, neu: &str) -> Vec<String> {
    let nach = |re: &crate::rx::Re, t: &str| re.findall(t);
    let (das_alt, andere_alt) = (nach(&NACH_DAS, alt), nach(&NACH_DER, alt));
    let (das_neu, andere_neu) = (nach(&NACH_DAS, neu), nach(&NACH_DER, neu));
    let mut out: Vec<String> = das_neu
        .into_iter()
        .filter(|w| andere_alt.contains(w) && !das_alt.contains(w))
        .collect();
    out.extend(
        andere_neu
            .into_iter()
            .filter(|w| das_alt.contains(w) && !andere_alt.contains(w)),
    );
    py::unique(out)
}

fn ist_hoch(w: &str) -> bool {
    ["hoch", "hohe", "höher", "groß", "größ", "stark"]
        .iter()
        .any(|s| w.starts_with(s))
}

fn ist_gering(w: &str) -> bool {
    ["gering", "niedrig", "klein", "schwach", "wenig"]
        .iter()
        .any(|s| w.starts_with(s))
}

fn verdreht(alt: &str, neu: &str) -> Vec<String> {
    let mut out = Vec::new();
    let klein =
        |t: &str| -> Vec<String> { woerter(t).into_iter().map(|(w, _)| py::lower(&w)).collect() };
    let (k_alt, k_neu) = (klein(alt), klein(neu));
    // "nicht ausreichend hoch" → "zu gering" ist keine Umkehrung, wenn sonst nichts Hohes oder Niedriges im Satz steht.
    let zu_wenig = ZU_WENIG.is_match(alt)
        && ZU_GERING.is_match(neu)
        && k_alt.iter().filter(|w| ist_hoch(w)).count() <= 1
        && k_neu.iter().all(|w| !ist_hoch(w));
    let hat = |liste: &[String], seite: &[&str]| {
        liste.iter().any(|w| {
            seite
                .iter()
                .any(|s| w == s || (py::clen(s) > 4 && w.starts_with(s)))
        })
    };
    for (a, b) in GEGENSATZ {
        for (von, nach) in [(a, b), (b, a)] {
            if zu_wenig && nach.iter().any(|w| ist_gering(w)) {
                continue;
            }
            if hat(&k_alt, von) && !hat(&k_alt, nach) && hat(&k_neu, nach) && !hat(&k_neu, von) {
                out.push(format!(
                    "Der Sinn hat sich umgedreht: In der Vorlage steht \"{}\", nicht das Gegenteil.",
                    von[0]
                ));
            }
        }
    }
    let menge = |liste: &[String]| -> Vec<usize> {
        (0..MENGE.len())
            .filter(|i| liste.iter().any(|w| MENGE[*i].contains(&w.as_str())))
            .collect()
    };
    let (m_alt, m_neu) = (menge(&k_alt), menge(&k_neu));
    if m_alt != m_neu && !(m_alt.is_empty() && m_neu == [3]) {
        out.push(
            "Die Menge (viele, einige, wenige, mehrere) muss bleiben wie in der Vorlage.".into(),
        );
    }
    let mal = |t: &str| {
        let mut m: Vec<String> = SO_OFT
            .findall(t)
            .iter()
            .map(|w| py::lower(w).replace(' ', ""))
            .collect();
        m.sort();
        m
    };
    if mal(alt) != mal(neu) {
        out.push("Wie oft etwas passiert (einmal, zweimal …), muss bleiben.".into());
    }
    // "geeignet" → "ungeeignet"
    let un = |a: &[String], b: &[String]| {
        a.iter().any(|w| {
            w.strip_prefix("un").is_some_and(|rest| {
                let s = stamm(rest);
                py::clen(rest) >= 5
                    && b.iter().any(|x| stamm(x) == s)
                    && !b.iter().any(|x| stamm(x) == stamm(w))
            })
        })
    };
    if un(&k_alt, &k_neu) || un(&k_neu, &k_alt) {
        out.push("Ein Wort mit \"un-\" ist ins Gegenteil gekippt.".into());
    }
    // "nicht A, sondern B" ↔ "nicht B, sondern A"
    let danach = |liste: &[String]| -> Option<Vec<String>> {
        let i = liste.iter().rposition(|w| w == "sondern")?;
        Some(
            liste[i + 1..]
                .iter()
                .filter(|w| !ist_stoppwort(w) && py::clen(w) >= 4)
                .map(|w| stamm(w))
                .collect(),
        )
    };
    if let (Some(a), Some(b)) = (danach(&k_alt), danach(&k_neu)) {
        if !a.is_empty() && !a.iter().any(|w| b.contains(w)) {
            out.push("Nach \"sondern\" steht etwas anderes als in der Vorlage.".into());
        }
    }

    // Zahlen mit ihrer Einheit, einzelne Zahlen in ihrer Reihenfolge
    let (z_alt, z_neu) = (zahlen(alt), zahlen(neu));
    for (zahl, was) in z_alt.iter().filter(|(_, w)| !w.is_empty()) {
        let einheit = EINHEITEN.iter().any(|(_, lang)| lang == was);
        let gleiche: Vec<&String> = z_neu
            .iter()
            .filter(|(z, _)| z == zahl)
            .map(|(_, w)| w)
            .collect();
        let da = gleiche.contains(&was);
        if !da && !gleiche.is_empty() && (einheit || gleiche.iter().all(|w| !w.is_empty())) {
            out.push(format!(
                "Bei der Zahl {zahl} stimmt nicht mehr, was sie angibt."
            ));
        }
    }
    let einzeln = |liste: &[(String, String)]| -> Vec<String> {
        liste
            .iter()
            .filter(|(_, w)| w.is_empty())
            .map(|(z, _)| z.clone())
            .collect()
    };
    let (e_alt, e_neu) = (einzeln(&z_alt), einzeln(&z_neu));
    if e_alt.len() > 1 && e_alt != e_neu {
        out.push("Die Zahlen müssen in derselben Reihenfolge stehen.".into());
    }

    // Wer sagt was: Quellen und Namen in derselben Reihenfolge
    let namen = active_names();
    let folge = |t: &str| -> Vec<String> {
        let mut liste: Vec<(usize, String)> = namen
            .iter()
            .filter_map(|n| t.find(n.as_str()).map(|i| (i, n.clone())))
            .collect();
        liste.sort();
        liste.into_iter().map(|(_, n)| n).collect()
    };
    let (n_alt, n_neu) = (folge(alt), folge(neu));
    if TOKEN.findall(alt) != TOKEN.findall(neu) || (n_alt.len() > 1 && n_alt != n_neu) {
        out.push("Zeichen wie ⟦Qa⟧ und Namen müssen in derselben Reihenfolge stehen.".into());
    }

    if alt.contains('?') != neu.contains('?') {
        out.push("Eine Frage bleibt eine Frage, eine Aussage bleibt eine Aussage.".into());
    }
    let fussnoten = |t: &str| -> String {
        t.chars().filter(|c| "⁰¹²³⁴⁵⁶⁷⁸⁹".contains(*c)).collect()
    };
    if fussnoten(alt) != fussnoten(neu) {
        out.push("Die hochgestellten Ziffern müssen bleiben.".into());
    }
    if SUBJUNCTIVE.is_match(alt) != SUBJUNCTIVE.is_match(neu) {
        out.push(
            "Der Konjunktiv (\"sei\", \"habe\", \"biete\") muss bleiben wie in der Vorlage.".into(),
        );
    }
    out
}

/// Zahlwörter mit ihrem Wert. "zwei Motoren" darf "2 Motoren" oder "beide Motoren" werden, nicht "drei Motoren".
const ZAHLWOERTER: &[(&str, &[&str])] = &[
    ("2", &["zwei", "zweier", "beide", "beiden", "beider"]),
    ("3", &["drei", "dreier"]),
    ("4", &["vier"]),
    ("5", &["fünf"]),
    ("6", &["sechs"]),
    ("7", &["sieben"]),
    ("8", &["acht"]),
    ("9", &["neun"]),
    ("10", &["zehn"]),
    ("11", &["elf"]),
    ("12", &["zwölf"]),
    ("13", &["dreizehn"]),
    ("14", &["vierzehn"]),
    ("15", &["fünfzehn"]),
    ("16", &["sechzehn"]),
    ("17", &["siebzehn"]),
    ("18", &["achtzehn"]),
    ("19", &["neunzehn"]),
    ("20", &["zwanzig"]),
    ("30", &["dreißig"]),
    ("40", &["vierzig"]),
    ("50", &["fünfzig"]),
    ("60", &["sechzig"]),
    ("70", &["siebzig"]),
    ("80", &["achtzig"]),
    ("90", &["neunzig"]),
    ("100", &["hundert", "einhundert"]),
    ("1000", &["tausend", "eintausend"]),
];

fn zahlwort(low: &str) -> Option<&'static str> {
    ZAHLWOERTER
        .iter()
        .find(|(_, w)| w.contains(&low))
        .map(|(n, _)| *n)
}

// Jede Zahl, auch mit angehängter Einheit ("230V", "1990er"), samt Vorzeichen oder Vergleichszeichen ("-20", "≤ 5").
crate::re!(
    JEDE_ZAHL,
    r#"(?:([<>≤≥≈~±])\s?|(?<![\w.,)–-])([-−–]))?(\d+(?:[.,:/-]\d+)*)"#
);
// Quellen als Nummer: "[3]", "[2, 5]", "[4, S. 12]"
crate::re!(ECKIG, r#"\[[^\]\n]*\d[^\]\n]*\]"#);
// Ein Zitat in einfachen geraden Zeichen: 'das Herz der Anlage'. "Newton's" und "geht's" sind keins.
crate::re!(
    EINFACH_ZITAT,
    r#"(?<![\wäöüÄÖÜß])'[^'\n]{2,400}'(?![\wäöüÄÖÜß])"#
);
// Kurze Wörter, die auch mitten im Satz groß stehen können, etwa nach einem Doppelpunkt
const KURZ_KLEIN: &[&str] = &[
    "ab", "am", "an", "da", "er", "es", "im", "in", "ja", "je", "ob", "so", "um", "wo", "zu",
];

/// Zahlen, Quellen und Kürzel, die sich zwischen Vorlage und Fassung unterscheiden. Hier zählt jedes einzelne Vorkommen.
fn genau_gleich(alt: &str, neu: &str) -> Vec<String> {
    let mut out = Vec::new();
    let ziffern = |t: &str| -> Vec<String> {
        let mut z: Vec<String> = JEDE_ZAHL
            .find_iter(&TOKEN.sub(t, " "))
            .iter()
            .map(|m| {
                let minus = if m.g(2).is_empty() { "" } else { "-" };
                format!("{}{minus}{}", m.g(1), m.g(3))
            })
            .collect();
        z.sort();
        z
    };
    let worte = |t: &str| -> BTreeSet<&'static str> {
        woerter(t)
            .iter()
            .filter_map(|(w, _)| zahlwort(&py::lower(w)))
            .collect()
    };
    let (mut z_alt, mut z_neu) = (ziffern(alt), ziffern(neu));
    let (mut w_alt, mut w_neu) = (worte(alt), worte(neu));
    // "3 Motoren" ↔ "drei Motoren"
    for (ziffer, wort) in [(&mut z_alt, &mut w_neu), (&mut z_neu, &mut w_alt)] {
        ziffer.retain(|z| !wort.remove(z.as_str()));
    }
    let (ziffern_alt, ziffern_neu) = (ziffern(alt), ziffern(neu));
    // Wer eine Ziffer ausschreibt, hat das Wort danach auf beiden Seiten nur einmal.
    w_alt.retain(|w| !ziffern_neu.iter().any(|z| z == w));
    w_neu.retain(|w| !ziffern_alt.iter().any(|z| z == w));
    if z_alt != z_neu || w_alt != w_neu {
        out.push(
            "Jede Zahl muss genau so oft und mit demselben Vorzeichen vorkommen wie in der Vorlage."
                .into(),
        );
    }
    let eckig = |t: &str| {
        let mut k = ECKIG.findall(t);
        k.sort();
        k
    };
    if eckig(alt) != eckig(neu) {
        out.push("Die Quellen in eckigen Klammern müssen genau so bleiben.".into());
    }
    // "Öl", "EU", "UV", "F": zu kurz für den Vergleich der Nomen
    let kurz = |t: &str| -> BTreeSet<String> {
        woerter(t)
            .into_iter()
            .filter(|(w, _)| {
                ist_gross(w) && py::clen(w) <= 2 && !KURZ_KLEIN.contains(&py::lower(w).as_str())
            })
            .map(|(w, _)| w)
            .collect()
    };
    let (k_alt, k_neu) = (kurz(alt), kurz(neu));
    for w in k_alt.symmetric_difference(&k_neu) {
        out.push(format!("\"{w}\" muss genau so bleiben wie in der Vorlage."));
    }
    if alt.ends_with([':', ';']) && py::last_char(alt) != py::last_char(neu) {
        out.push("Der Satz muss mit demselben Zeichen enden wie in der Vorlage.".into());
    }
    out
}

// Was eine Aussage einschränkt. Kommt eins dazu, behauptet der Satz weniger als die Vorlage.
crate::re!(
    SCHRAENKT_EIN,
    r#"\b(?:in der Regel|im Allgemeinen|im Normalfall|meist(?:ens)?|oft|häufig|normalerweise|üblicherweise|grundsätzlich|überwiegend|typischerweise|gewöhnlich|vielfach)\b"#,
    i
);
crate::re!(
    WIRD_BEWEGT,
    r#"\bin (?:Bewegung|Rotation|Drehung|Schwingung) (?:ge|ver)?setz(?:t|en)\b|\bsetz(?:t|en)\b[^.;]*\bin (?:Bewegung|Rotation|Drehung|Schwingung)\b"#
);
crate::re!(
    IST_BEWEGT,
    r#"\b(?:ist|sind)\b[^.;]*\bin (?:Bewegung|Rotation|Drehung|Schwingung)\b"#
);
crate::re!(FRAGE_NACH, r#"\bFrage\b[^.;]*\bnach\b"#);
crate::re!(FRAGE_STELLEN, r#"\bstell(?:t|en|te|ten)\b[^.;]*\bFrage\b"#);
crate::re!(
    ALS_BETRACHTET,
    r#"^Als\s.{60,}\b(?:betrachtet|angesehen|bezeichnet|verstanden) (?:werden|wird)\.?$"#
);
crate::re!(ZU_DEN_ANFANG, r#"^Zu (?:den|seinen|ihren|diesen)\b"#);
crate::re!(
    ZU_DEN_ENDE,
    r#".{110,}\b(?:zählen|gehören) zu (?:den|seinen|ihren|diesen)\b"#
);
crate::re!(UND_DIENT, r#"\bund dien(?:t|en) (?:zu[mr]?|de[mrn])\b"#);

crate::re!(PERSON_VORN, r#"^(?:Er|Sie)\s"#);
crate::re!(
    PERSON,
    r#"\b(?:er|sie|es|ihm|ihr|ihn|ihnen|ihre[mnrs]?|seine?[mnrs]?|Er|Sie|Es|Ihre?|Seine?)\b"#
);
crate::re!(
    AUCH_GENANNT,
    r#"\bals\b.*\b(?:bezeichnet|bekannt|genannt)\b"#
);
crate::re!(
    HEISST_SO,
    r#"bezeichne|bekannt|\b(?:sogenannt|genannt|nennt|heißt|heißen)|\bsprich\b|\balso\b|\(auch "#
);
crate::re!(GLEICHZEITIG, r#"\b(?:[Gg]leichzeitig|[Zz]ugleich)\b"#);
crate::re!(
    ZUR_SELBEN_ZEIT,
    r#"\b(?:[Gg]leichzeitig\w*|[Zz]ugleich|[Ww]ährend|[Pp]arallel|[Dd]abei|[Zz]eitgleich|[Ss]owohl)\b"#
);
crate::re!(DESSEN, r#"\bdessen\b"#);
crate::re!(DEREN, r#"\bderen\b"#);
crate::re!(
    FOLGERUNG,
    r#"\b(?:[Dd]ies|[Dd]as) (?:bedeutet|heißt|zeigt)\b[^,.;]{0,30}, dass\b"#
);
crate::re!(
    AUSGEHEN,
    r#"\bdavon aus(?:zu)?gehen\b|\bgeht .*\bdavon aus\b"#
);
crate::re!(VERSETZT, r#"\bversetz(?:t|en|te|ten)\b"#);
crate::re!(VERSETZT_IN, r#"\b(?:in|mit|ins)\b"#);
crate::re!(
    VERGANGEN,
    r#"\b(?:wurden?|war|waren|gab|hatten?|konnten?|mussten?)\b"#
);
crate::re!(
    GEGENWART,
    r#"\b(?:gibt|ist|sind|wird|werden|hat|haben|kann|können|muss|müssen)\b"#
);
crate::re!(
    JETZT_GEGENWART,
    r#"\b(?:gibt|wird|werden|(?:ist|sind) es)\b"#
);
crate::re!(BIS_ZURUECK, r#"\bbis (?:in|ins|zu|zum|zur)\b.*\bzurück"#);
crate::re!(BIS_IN, r#"\b[Bb]is (?:in|ins|zu|zum|zur)\b"#);
crate::re!(
    WANDEL_VERB,
    r#"\b(?:verändert\w*|änderten?|geändert|gewandelt|wandelten?|entwickelt\w*)\b"#
);
crate::re!(WANDEL, r#"änder|wandel|entwick"#, i);
crate::re!(FUERWORT_ANFANG, r#"^(Er|Sie|Es)\s"#);
crate::re!(
    DIESE_VORN,
    r#"^Dies(?:er|e|es|en|em)?\s+(?:[a-zäöüß]+\s+)?[A-ZÄÖÜ]"#
);
crate::re!(
    KNUEPFT_AN,
    r#"\b(?:[Dd]ies\w*|[Hh]ier\w*|[Dd]abei|[Dd]amit|[Dd]adurch|[Dd]afür|[Dd]aran|[Dd]arin|[Dd]avon|[Dd]azu|[Ss]olche\w*|[Ee]r|[Ss]ie|[Ee]s|[Ii]hr\w*|[Ss]ein(?:e[mnrs]?)?|deren|dessen)\b"#
);
crate::re!(WIRD_GETAN, r#"\b(?:wird|werden)\b"#);
crate::re!(IST_GETAN, r#"\b(?:ist|sind)\b"#);
// Holprig oder falsch, und in Texten von Menschen selten
const HOLPRIG: &[(&str, &str)] = &[
    (
        ", sowie ",
        "Vor \"sowie\" steht in einer Aufzählung kein Komma.",
    ),
    (
        ", womit ",
        "Nimm \"wodurch\" oder \"sodass\" statt \"womit\".",
    ),
    (
        "dass es möglich ist",
        "Schreib \"dass man … kann\" statt \"dass es möglich ist\".",
    ),
    (
        "ung davon",
        "Schreib nicht \"die …ung davon\", nimm \"deren\" oder \"dessen\".",
    ),
    (" sind: ", "Direkt nach \"sind\" steht kein Doppelpunkt."),
    (" ist: ", "Direkt nach \"ist\" steht kein Doppelpunkt."),
];

/// Was der Lektor in den letzten Läufen beanstandet hat.
fn sinn_verschoben(alt: &str, neu: &str) -> Vec<String> {
    let mut out = Vec::new();
    if SCHRAENKT_EIN.count(neu) > SCHRAENKT_EIN.count(alt) {
        out.push(
            "Eine Einschränkung wie \"in der Regel\" oder \"meist\" steht nicht in der Vorlage."
                .into(),
        );
    }
    if WIRD_BEWEGT.is_match(alt) && IST_BEWEGT.is_match(neu) && !WIRD_BEWEGT.is_match(neu) {
        out.push("Etwas wird in Bewegung versetzt. Dass es in Bewegung ist, reicht nicht.".into());
    }
    if FRAGE_NACH.is_match(alt) && FRAGE_STELLEN.is_match(neu) && !FRAGE_STELLEN.is_match(alt) {
        out.push("\"Der Frage nachgehen\" heißt untersuchen, nicht bloß fragen.".into());
    }
    if ALS_BETRACHTET.is_match(neu) && !ALS_BETRACHTET.is_match(alt) {
        out.push("\"Als\" und \"betrachtet werden\" stehen zu weit auseinander.".into());
    }
    if ZU_DEN_ANFANG.is_match(alt) && ZU_DEN_ENDE.is_match(neu) {
        out.push("Sag zuerst, wozu die Dinge gehören, dann zähl sie auf.".into());
    }
    // "reicht bis in die Antike zurück" → "entwickelte sich bis in die Antike": Aus dem Anfang wird das Ende.
    if BIS_ZURUECK.is_match(alt) && BIS_IN.is_match(neu) && !neu.contains("zurück") {
        out.push(
            "\"Bis in … zurück\" meint den Anfang. Ohne \"zurück\" wird daraus das Ende.".into(),
        );
    }
    // "Die Bewegung wird … übertragen." → "Sie überträgt …": Wer ist "sie"?
    if PERSON_VORN.is_match(neu) && !PERSON.is_match(alt) {
        out.push("Fang nicht mit \"Er\" oder \"Sie\" an, nenn das Nomen.".into());
    }
    if DESSEN.count(alt) > DESSEN.count(neu) && DEREN.count(neu) > DEREN.count(alt)
        || DEREN.count(alt) > DEREN.count(neu) && DESSEN.count(neu) > DESSEN.count(alt)
    {
        out.push("\"dessen\" und \"deren\" sind vertauscht.".into());
    }
    // "eine Welle, die auch als Achse bezeichnet wird" → "eine Welle oder eine Achse": Aus einem Ding werden zwei.
    if AUCH_GENANNT.is_match(alt)
        && !HEISST_SO.is_match(neu)
        && (!AUCH_ALS.is_match(neu) || DIENT_ALS.is_match(neu))
    {
        out.push("Es fehlt, dass das nur ein anderer Name dafür ist (\"auch … genannt\").".into());
    }
    if GLEICHZEITIG.is_match(alt) && !ZUR_SELBEN_ZEIT.is_match(neu) {
        out.push("Das fehlt und muss wieder hinein: \"gleichzeitig\".".into());
    }
    if FOLGERUNG.is_match(neu) && !FOLGERUNG.is_match(alt) {
        out.push("\"Dies bedeutet, dass\" steht nicht in der Vorlage.".into());
    }
    // "die Größe, die Eignung für Korn und der Preis" → "die Größe, die sich für Korn eignet, und der Preis": Ein Punkt
    // der Aufzählung ist weg.
    if ZAEHLT_AUF.is_match(alt) && DAS_SICH.is_match(neu) && !DAS_SICH.is_match(alt) {
        out.push("Jeder Punkt der Aufzählung muss für sich stehen bleiben.".into());
    }
    if GUT_GEEIGNET.is_match(neu) && !GUT_GEEIGNET.is_match(alt) {
        out.push("Wie gut es sich eignet, steht nicht in der Vorlage.".into());
    }
    if VERFUEGT_KOSTEN.is_match(neu) {
        out.push("Über Kosten verfügt man nicht, sie sind hoch oder niedrig.".into());
    }
    if ENTWEDER.is_match(neu) && !ENTWEDER.is_match(alt) {
        out.push("\"entweder\" steht nicht in der Vorlage.".into());
    }
    // "die Möglichkeit, Räder einzubauen" → "der Einbau der Räder": Aus "kann" wird "ist".
    if MOEGLICHKEIT.is_match(alt)
        && ![&*MOEGLICHKEIT, &*MOEGLICH, &*KANN]
            .iter()
            .any(|re| re.is_match(neu))
    {
        out.push("Das fehlt und muss wieder hinein: \"Möglichkeit\".".into());
    }
    if BEEINTRAECHTIGT.is_match(neu) && !SCHADET.is_match(alt) {
        out.push("\"beeinträchtigen\" steht nicht in der Vorlage.".into());
    }
    if SOFORT.is_match(neu)
        && !SOGLEICH.is_match(alt)
        && (!SOBALD.is_match(alt) || SOBALD.is_match(neu))
    {
        out.push("\"sofort\" steht nicht in der Vorlage.".into());
    }
    if let Some(m) = DURCH_WEN.search(alt) {
        let (tat, was) = (m.g(1), m.g(2));
        if ["e", "en", "er", "es", "em"].iter().any(|ende| {
            ["durch", "von"]
                .iter()
                .any(|d| neu.contains(&format!("{tat}{ende} {was} {d} ")))
        }) {
            out.push(format!(
                "Schreib \"durch … {tat}e {was}\" in dieser Reihenfolge."
            ));
        }
    }
    if let Some(wort) = aussage_weg(alt, neu) {
        out.push(format!("Das fehlt und muss wieder hinein: \"{wort}\"."));
    }
    if tut_es_selbst(alt, neu) {
        out.push("Vertauscht: Das wird damit getan, es tut es nicht selbst.".into());
    }
    if SPAETER_ANFANG.is_match(alt)
        && !SPAETER.is_match(neu.split(',').next().unwrap_or(neu))
        && neu.contains(',')
    {
        out.push("\"Später\" gehört an den Anfang, es knüpft an den Satz davor an.".into());
    }
    if KAM_ZUM_EINSATZ.is_match(alt) && KAM_ES_ZU.is_match(neu) {
        out.push("Schreib \"wurde genutzt\" oder \"kam zum Einsatz\", nicht \"kam es zu\".".into());
    }
    if AUSGEHEN.is_match(neu) && !AUSGEHEN.is_match(alt) {
        out.push("\"davon ausgehen\" steht nicht in der Vorlage.".into());
    }
    if VERSETZT.is_match(neu) && !VERSETZT_IN.is_match(neu) {
        out.push("\"versetzt\" braucht \"in Bewegung\" oder etwas Ähnliches.".into());
    }
    // "…, der Bau sowie die Tatsache, dass" → "…, der Bau, die Tatsache, dass"
    if neu.contains(", die Tatsache") && !alt.contains(", die Tatsache") {
        out.push("Vor \"die Tatsache\" fehlt \"und\".".into());
    }
    // "1950 waren es 7 Mühlen" → "1950 gibt es 7 Mühlen". Das Perfekt ("hat ersetzt") bleibt Vergangenheit.
    if VERGANGEN.is_match(alt)
        && !GEGENWART.is_match(alt)
        && JETZT_GEGENWART.is_match(neu)
        && !MODAL_DAMALS.is_match(neu)
    {
        out.push("Die Vorlage steht in der Vergangenheit, dabei bleibt es.".into());
    }
    if WANDEL_VERB.is_match(alt) && !WANDEL.is_match(neu) {
        out.push("Es fehlt, dass sich etwas verändert oder entwickelt hat.".into());
    }
    // "Der Ring dreht sich. Er …" → "Es …"
    let vorn = |t: &str| FUERWORT_ANFANG.findall(t).first().cloned();
    if let (Some(a), Some(b)) = (vorn(alt), vorn(neu)) {
        if a != b && b != "Es" || a == "Er" && b == "Es" {
            out.push(format!("Der Satz beginnt mit \"{a}\", nicht mit \"{b}\"."));
        }
    }
    if DIESE_VORN.is_match(alt) && !KNUEPFT_AN.is_match(neu) {
        out.push("Der Bezug auf den Satz davor (\"Diese …\") fehlt.".into());
    }
    // "werden festgelegt" ist ein Vorgang, "sind festgelegt" ein Zustand.
    if WIRD_GETAN.is_match(alt)
        && !WIRD_GETAN.is_match(neu)
        && !IST_ZU.is_match(neu)
        && IST_GETAN.count(neu) > IST_GETAN.count(alt)
    {
        let partizip = |t: &str| -> BTreeSet<String> {
            PARTIZIP
                .find_iter(t)
                .iter()
                .map(|m| m.as_str().to_string())
                .collect()
        };
        if partizip(alt).intersection(&partizip(neu)).next().is_some() {
            out.push("Aus \"wird getan\" ist \"ist getan\" geworden. Bleib beim Vorgang.".into());
        }
    }
    // "war „das Herz des Dorfes“ und" → "war, „das Herz des Dorfes“, und"
    if ZITAT_IN_KOMMAS.is_match(neu) && !KOMMA_ZITAT.is_match(alt) {
        out.push("Vor und hinter dem Zitat gehört kein Komma.".into());
    }
    // "musste erweitert werden" → "Die Nachfrage ließ das Angebot erweitern"
    if MUSS.is_match(alt)
        && !MUSS.is_match(neu)
        && LAESST_TUN.is_match(neu)
        && !LAESST_TUN.is_match(alt)
        && !neu.contains("sich")
    {
        out.push("\"ließ … erweitern\" ist schief, nimm \"musste\" oder ein direktes Verb.".into());
    }
    // "lange Wege vermeiden" → "so lange Wege vermeiden"
    if SO_LANGE.is_match(neu) && !SO_LANGE.is_match(alt) {
        out.push(
            "Schreib kein \"so\" vor das Eigenschaftswort, das klingt nach \"so sehr\".".into(),
        );
    }
    // "1850 wurden 48 Mühlen betrieben" → "1850 betrieben 48 Mühlen": Jetzt fehlt, wer da etwas betreibt.
    let teile = |t: &str| -> Vec<String> { t.split([',', ';', ':']).map(str::to_string).collect() };
    for teil in teile(neu) {
        let Some(verb) = WIE_VERGANGENHEIT
            .search(&teil)
            .map(|m| m.as_str().to_string())
        else {
            continue;
        };
        // Am Ende des Teilsatzes gehört es zu einem Hilfsverb davor: "nicht als Krise gesehen, sondern als Hilfe verstanden".
        if !teil.trim_end_matches(['.', '!', '?', ' ']).ends_with(&verb)
            && !HILFSVERB.is_match(&teil)
            && !teil.contains(" zu ")
            && teile(alt).iter().any(|a| {
                PASSIV_WIRD.is_match(a)
                    && !MIT_TAETER.is_match(a)
                    && WIE_VERGANGENHEIT
                        .search(a)
                        .is_some_and(|m| m.as_str() == verb)
            })
        {
            out.push(format!(
                "Vor \"{verb}\" fehlt \"wurden\", sonst weiß man nicht, wer das tut."
            ));
        }
    }
    if FRAGT_WIE.is_match(alt) && !FRAGE_BLEIBT.is_match(neu) {
        out.push("Es muss dabei bleiben, dass das untersucht wird. Es ist keine Tatsache.".into());
    }
    let sein = (SEIN_IRGENDWO.is_match(alt), SEIN_IRGENDWO.is_match(neu));
    let ihr = (IHR_IRGENDWO.is_match(alt), IHR_IRGENDWO.is_match(neu));
    if (SEIN_VORN.is_match(alt) && ihr == (false, true) && !sein.1)
        || (IHR_VORN.is_match(alt) && sein == (false, true) && !ihr.1)
    {
        out.push(
            "\"Seine\" und \"ihre\" darfst du nicht tauschen, sie zeigen auf den Satz davor."
                .into(),
        );
    }
    if let (Some(a), Some(n)) = (WERDEN_KOENNEN.search(alt), WERDEN_KANN.search(neu)) {
        if a.g(1) == n.g(1) {
            out.push("Mehrere Dinge brauchen die Mehrzahl, wie in der Vorlage: \"können\" statt \"kann\".".into());
        }
    }
    if VERMIEDEN.is_match(alt) && AUSGESCHLOSSEN.is_match(neu) && !AUSGESCHLOSSEN.is_match(alt) {
        out.push("\"Vermeiden\" ist nicht dasselbe wie \"ausschließen\".".into());
    }
    for (stelle, hinweis) in HOLPRIG {
        if neu.contains(stelle) && !alt.contains(stelle) {
            out.push((*hinweis).into());
        }
    }
    if VERBINDET.is_match(alt) && !VERBINDET.is_match(neu) && neu.matches(", ").count() >= 2 {
        out.push("In der Aufzählung fehlt \"und\" vor dem letzten Teil.".into());
    }
    if UND_DIENT.is_match(neu) && !UND_DIENT.is_match(alt) {
        out.push("Häng den Zweck nicht mit \"und dient zu\" an.".into());
    }
    out
}

/// Tätigkeiten im Satz: klein geschriebene Verbformen, die nicht vor einem Nomen stehen.
fn verben(text: &str) -> usize {
    let alle = woerter(text);
    alle.iter()
        .enumerate()
        .filter(|(i, (w, _))| {
            let low = py::lower(w);
            !ist_gross(w)
                && py::clen(w) >= 5
                && (low.ends_with('t') || low.ends_with("en") || low.ends_with("ern"))
                && !ist_stoppwort(&low)
                && !SATZANFANG.contains(&low.as_str())
                && !BEGLEITER.contains(&low.as_str())
                && !EIGENSCHAFT.is_match(&low)
                && !alle.get(i + 1).is_some_and(|(n, a)| ist_gross(n) && !a)
        })
        .count()
}

/// Die Wörter eines Textes ohne Platzhalter, je mit der Angabe, ob sie einen Satz beginnen.
pub(crate) fn woerter(text: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for satz in saetze(&TOKEN.sub(text, " ")) {
        for (i, m) in WORT.find_iter(&satz).into_iter().enumerate() {
            out.push((m.as_str().to_string(), i == 0));
        }
    }
    out
}

fn nomen(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (w, anfang) in woerter(text) {
        let low = py::lower(&w);
        let verdacht = anfang
            && (SATZANFANG.contains(&low.as_str())
                || EIGENSCHAFT.is_match(&low)
                || KURZ_GEBEUGT.is_match(&low)
                || GEBEUGT.is_match(&low) && BEGLEITER.contains(&low.as_str()));
        if ist_gross(&w) && py::clen(&w) >= 3 && !ist_stoppwort(&low) && !verdacht {
            out.push(w);
        }
    }
    py::unique(out)
}

fn eigenschaften(text: &str) -> Vec<String> {
    let alle = woerter(text);
    let mut out = Vec::new();
    for (i, (w, anfang)) in alle.iter().enumerate() {
        let low = py::lower(w);
        if (ist_gross(w) && !anfang)
            || ist_stoppwort(&low)
            || BEGLEITER.contains(&low.as_str())
            || SATZANFANG.contains(&low.as_str())
            || GEWICHTIG.iter().any(|(_, g)| g.contains(&low.as_str()))
            || zahlwort(&low).is_some()
        {
            continue;
        }
        let nomen_an = |i: usize| alle.get(i).is_some_and(|(n, a)| ist_gross(n) && !a);
        // "einer starren mechanischen Verbindung": Das erste von zwei Eigenschaftswörtern hat dieselbe Endung.
        let vor_zweitem = alle.get(i + 1).is_some_and(|(n, _)| {
            !ist_gross(n)
                && EIGENSCHAFT.is_match(n)
                && GEBEUGT.is_match(n)
                && ["en", "er", "es", "em", "e"]
                    .iter()
                    .find(|e| n.ends_with(**e))
                    .is_some_and(|e| low.ends_with(*e))
        }) && nomen_an(i + 2);
        // "zu beachten: Winkel und Höhe": Hinter dem Doppelpunkt fängt etwas Neues an.
        let vor_nomen = (nomen_an(i + 1) || vor_zweitem) && !text.contains(&format!("{w}:"));
        if TUWORT_AUF_IG.is_match(&low)
            || ["ermöglich", "verdeutlich", "ausreich", "sogenannt"]
                .iter()
                .any(|a| low.starts_with(a))
        {
            continue;
        }
        if EIGENSCHAFT.is_match(&low)
            || SCHLICHT.contains(&low.as_str())
            || (!anfang && vor_nomen && GEBEUGT.is_match(&low))
        {
            out.push(low);
        }
    }
    py::unique(out)
}

/// Steht das Wort (in irgendeiner Beugung oder als Teil eines längeren Worts) im Text?
fn kommt_vor(wort: &str, text: &[(String, bool)]) -> bool {
    let ganz = falten(wort);
    let kurz = stamm(wort);
    let low = py::lower(wort);
    let faengt_an = |w: &str, a: &str| {
        // Nur Beugung, sonst träfe "hand" auch "handelt" und "antrieb" auch "Antriebsmechanismus"
        w.strip_prefix(a)
            .is_some_and(|rest| py::clen(rest) <= if py::clen(a) >= 6 { 3 } else { 2 })
    };
    let gleichwertig: Vec<&str> = GLEICHWERTIG
        .iter()
        .filter(|g| g.iter().any(|a| faengt_an(&low, a)))
        .flat_map(|g| g.iter().copied())
        .collect();
    // "Radarantennensysteme" → "Radarantennen"
    let ohne_system = ganz
        .split_once("system")
        .map(|(vorn, _)| vorn.trim_end_matches(['s', 'n']).to_string())
        .filter(|vorn| vorn.len() >= 6);
    text.iter().any(|(w, _)| {
        let f = falten(w);
        let l = py::lower(w);
        if gleichwertig.iter().any(|a| faengt_an(&l, a))
            || ohne_system.as_ref().is_some_and(|v| f.starts_with(v))
        {
            return true;
        }
        // Kurze Nomen stecken zufällig in anderen Wörtern: "Tor" in "Motor", "Rad" in "gerade".
        let steckt_drin = f.find(&ganz).is_some_and(|i| {
            ganz.len() > 4
                || !ist_gross(wort)
                || i == 0 && f.len() == ganz.len()
                || ist_gross(w) && (i == 0 || i >= 3)
        });
        if steckt_drin || (kurz.len() >= 6 && f.contains(&kurz)) {
            return true;
        }
        // "Drehung" → "dreht": Aus dem Nomen darf ein Verb werden, aber kein anderes Nomen ("Drehbühne").
        if ganz.ends_with("ung") || ganz.ends_with("ungen") {
            // "Entwicklung" → "entwickelte", "Steuerung" → "steuern"
            let wurzel = kurz.trim_end_matches(['l', 'r']);
            // "Einführung" → "eingeführt"
            if !ist_gross(w) && getrennt(&kurz, &f, text) {
                return true;
            }
            return !ist_gross(w) && f.contains(if wurzel.len() >= 5 { wurzel } else { &kurz });
        }
        // "Kombination" → "kombiniert", "faszinierend" → "Faszination"
        let ohne_ation = |a: &str, b: &str| {
            a.strip_suffix("ation")
                .is_some_and(|v| v.len() >= 5 && b.starts_with(&format!("{v}ier")))
        };
        if ohne_ation(&ganz, &f) || ohne_ation(&f, &ganz) {
            return true;
        }
        // "nachteilig" → "Nachteil"
        if let Some(rest) = ["ig", "lich"].iter().find_map(|e| kurz.strip_suffix(e)) {
            if rest.len() >= 5 && f.contains(rest) {
                return true;
            }
        }
        // "installiert" ↔ "Installation": Nomen und Verb mit demselben langen Anfang
        if ist_gross(w) != ist_gross(wort) {
            let gleich = f
                .bytes()
                .zip(ganz.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            if gleich >= 7 {
                return true;
            }
        }
        stamm(w) == kurz
    })
}

const VORSILBEN: &[&str] = &[
    "ein", "auf", "aus", "ab", "an", "um", "sicher", "her", "vor", "zu", "fest", "bereit", "durch",
    "dar", "bei", "nach", "weiter",
];

const ABLAUT: &[(&str, &str)] = &[
    ("bind", "bund"),
    ("schreib", "schrieb"),
    ("heb", "hob"),
    ("zieh", "zog"),
    ("werb", "worb"),
    ("treib", "trieb"),
    ("schieb", "schob"),
];

/// "Einführung" → "eingeführt", "einzuführen" oder "führt … ein". `verb` ist ein gefaltetes Wort aus dem Text.
fn getrennt(nomen: &str, verb: &str, text: &[(String, bool)]) -> bool {
    // "Einbindung" → "eingebunden", "Beschreibung" → "beschrieben"
    let ablaut = ABLAUT
        .iter()
        .find_map(|(a, b)| nomen.strip_suffix(a).map(|vorn| format!("{vorn}{b}")));
    if ablaut
        .as_ref()
        .is_some_and(|n| verb.starts_with(n.as_str()) || getrennt(n, verb, text))
    {
        return true;
    }
    VORSILBEN.iter().any(|v| {
        nomen.strip_prefix(v).is_some_and(|rest| {
            rest.len() >= 4
                && (verb.starts_with(&format!("{v}ge{rest}"))
                    || verb.starts_with(&format!("{v}zu{rest}"))
                    || verb.starts_with(rest) && text.iter().any(|(w, _)| falten(w) == *v))
        })
    })
}

/// "Energieverbrauch" → "verbrauchen … Energie": Beide Hälften stehen einzeln im Text.
fn zerlegt(wort: &str, text: &[(String, bool)]) -> bool {
    let f = falten(wort);
    let staemme: Vec<String> = text
        .iter()
        .filter(|(w, _)| !ist_stoppwort(&py::lower(w)))
        .map(|(w, _)| stamm(w))
        .filter(|s| s.len() >= 5)
        .collect();
    staemme.iter().any(|a| {
        f.strip_prefix(a.as_str()).is_some_and(|rest| {
            staemme
                .iter()
                .any(|b| rest.len() <= b.len() + 3 && rest.contains(b.as_str()))
        })
    })
}

// "auf technische Probleme", "an den Bedürfnissen"
crate::re!(
    VERHAELTNIS,
    r#"\b(?:([Aa]uf|[Aa]n|[Aa]m|[Zz]um|[Zz]ur|[Ff]ür)\s+(?:(?:die|das|ein|[a-zäöüß]+e[nrm]?)\s+){0,3}|([Zz]u)\s+(?:de[rnm]|eine[rm])\s+(?:[a-zäöüß]+e[nrm]\s+)?)([A-ZÄÖÜ][a-zäöüß]{3,})"#
);
// "Die Prüfung der Unterlagen nimmt": erstes Hauptwort ohne Verhältniswort davor, dann das Verb
crate::re!(
    WER_TUT,
    r#"^(?:(?:Die|Das|Der|Eine?|Diese[rs]?)\s+)?(?:[A-Za-zäöüß]+e[nrs]?\s+){0,2}?([A-ZÄÖÜ][a-zäöüß]{3,})\s+(?:(?:der|des|eine[rs])\s+(?:[a-zäöüß]+e[nrs]\s+)?[A-ZÄÖÜ][a-zäöüß]+\s+|[a-zäöüß]+er\s+[A-ZÄÖÜ][a-zäöüß]+\s+)?([a-zäöüß]{4,})\b"#
);

/// "X war auf Y zurückzuführen" → "Y war auf X zurückzuführen" und "X fördert Y" → "Y fördert X".
fn rollen_vertauscht(alt: &str, neu: &str) -> Option<String> {
    let lang = |p: &str| match py::lower(p).as_str() {
        "am" => "an".to_string(),
        "zum" | "zur" => "zu".to_string(),
        p => p.to_string(),
    };
    let nach = |t: &str| -> Vec<(String, String)> {
        VERHAELTNIS
            .findall_groups(t)
            .into_iter()
            .map(|g| (lang(&format!("{}{}", g[0], g[1])), stamm(&g[2])))
            .collect()
    };
    let (p_alt, p_neu) = (nach(alt), nach(neu));
    let hat = |t: &str, s: &str| nomen(t).iter().any(|n| stamm(n) == s);
    for (p, y) in &p_neu {
        let bei_p: Vec<&String> = p_alt
            .iter()
            .filter(|(q, _)| q == p)
            .map(|(_, x)| x)
            .collect();
        if let [x] = bei_p[..] {
            // Y stand vorher frei im Satz, X steht jetzt frei: Die beiden haben getauscht.
            if x != y
                && hat(alt, y)
                && hat(neu, x)
                && !p_alt.iter().any(|(_, n)| n == y)
                && !p_neu.iter().any(|(_, n)| n == x)
            {
                return Some(format!("{p} … {y}"));
            }
        }
    }
    let (a, b) = (WER_TUT.search(alt)?, WER_TUT.search(neu)?);
    let (wer_alt, wer_neu) = (stamm(a.g(1)), stamm(b.g(1)));
    let verb = py::lower(a.g(2));
    // "Eine Rolle spielt die Musik" → "Die Musik spielt eine Rolle" ist kein Tausch, "zeigt" → "zeigt sich" auch nicht.
    if WENDUNG_VERB.is_match(&verb) || alt.contains(" sich ") != neu.contains(" sich ") {
        return None;
    }
    (stamm(&verb) == stamm(&py::lower(b.g(2)))
        && !ist_stoppwort(&verb)
        && wer_alt != wer_neu
        && hat(alt, &wer_neu)
        && hat(neu, &wer_alt))
    .then(|| format!("{} {}", b.g(1), b.g(2)))
}

crate::re!(
    WENDUNG_VERB,
    r#"^(?:spiel|nimm|nehm|nahm|erfähr|erfahr|erfuhr|konnt|könn|soll|muss|müss|dien|gilt|gelt|steh|steht|bilde)"#
);

// "die Steuerung der Anlage", "die Auswahl geeigneter Materialien"
crate::re!(
    WESSEN,
    r#"\b([A-ZÄÖÜ][a-zäöüß]{3,})\s+(?:(?:der|des|eine[rs]|diese[rs])\s+(?:[a-zäöüß]+e[nrs]\s+)?|[a-zäöüß]{3,}er\s+)([A-ZÄÖÜ][a-zäöüß]{3,})"#
);

/// "die Steuerung der Anlage durch Software" → "die Steuerung der Software durch die Anlage": Zwei Dinge aus dem Satz
/// haben die Plätze getauscht.
fn wessen_vertauscht(alt: &str, neu: &str) -> Option<String> {
    let paare = |t: &str| -> Vec<(String, String)> {
        WESSEN
            .findall_groups(t)
            .into_iter()
            .filter(|g| g.len() >= 2)
            .map(|g| (g[g.len() - 2].clone(), g[g.len() - 1].clone()))
            .collect()
    };
    let vorher = paare(alt);
    let w_alt = woerter(alt);
    paare(neu).into_iter().find_map(|(kopf, wessen)| {
        let gleich: Vec<&String> = vorher
            .iter()
            .filter(|(k, _)| stamm(k) == stamm(&kopf))
            .map(|(_, w)| w)
            .collect();
        let anderes = !gleich.is_empty()
            && gleich.iter().all(|w| stamm(w) != stamm(&wessen))
            && w_alt.iter().any(|(w, _)| stamm(w) == stamm(&wessen));
        anderes.then(|| format!("{kopf} … {wessen}"))
    })
}

/// Ist das Wort nur aus Wörtern des Textes zusammengesetzt ("Bühnenbewegung" aus "die Bühne bewegt sich")?
fn zusammengesetzt(wort: &str, text: &[(String, bool)]) -> bool {
    let f = falten(wort);
    let staemme: Vec<String> = text
        .iter()
        .filter(|(w, _)| !ist_stoppwort(&py::lower(w)))
        .map(|(w, _)| stamm(w))
        .filter(|s| s.len() >= 4)
        .collect();
    // "Art des Antriebs" → "Antriebsart"
    let art = f.strip_suffix("art").filter(|_| {
        text.iter()
            .any(|(w, _)| ["Art", "Arten"].contains(&w.as_str()))
    });
    staemme.iter().any(|a| {
        art.is_some_and(|vorn| vorn.starts_with(a.as_str()) && vorn.len() <= a.len() + 2)
            || f.strip_prefix(a.as_str())
                .is_some_and(|rest| staemme.iter().any(|b| b != a && rest.contains(b.as_str())))
    })
}

fn allgemein(wort: &str) -> bool {
    let low = py::lower(wort);
    GENERIC_NOUNS.contains(&low.as_str())
        || ALLGEMEIN
            .iter()
            .any(|a| *a == low || (low.starts_with(a) && py::clen(&low) <= py::clen(a) + 2))
}

fn gruppen(text: &str) -> Vec<(String, usize)> {
    CONNECTORS
        .iter()
        .map(|(name, liste)| {
            let gefunden = new_connectors("", text);
            let n = gefunden
                .iter()
                .filter(|(w, _, _)| liste.iter().any(|l| connector_name(l) == *w))
                .map(|(_, n, _)| n)
                .sum();
            (name.to_string(), n)
        })
        .collect()
}

fn liste(woerter: &[String]) -> String {
    woerter
        .iter()
        .take(6)
        .map(|w| format!("\"{w}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

// "Die Wahl des Materials hat Einfluss auf die Stabilität"
crate::re!(
    EINFLUSS_AUF,
    r#"^([^,;:]+?)\s+(?:(?:hat|haben|hatte|hatten|nimmt|nehmen|übt|üben)\b[^,;:]*\bEinfluss\b|(?:trägt|tragen|trug|trugen)\b[^,;:]*\bbei\b|(?:spielt|spielen|spielte|spielten)\b[^,;:]*\bRolle für\b|(?:ist|sind|war|waren)\b[^,;:]*\b(?:Bedeutung|Voraussetzung|wichtig|entscheidend|wesentlich) für\b)"#
);
crate::re!(
    HAENGT_AB,
    r#"\b(?:hängt|hängen|hing|hingen)\b[^,;:]*?\b(?:vom|von)\b([^,;:]*)\bab\b"#
);
crate::re!(
    WIRKT_AUF,
    r#"^([^,;:]+?)\s+(?:beeinfluss|bestimm|prägt|prägen|wirk\w* sich\b[^,;:]*\baus\b|(?:trägt|tragen)\b[^,;:]*\bbei\b|(?:ist|sind|war|waren)\b[^,;:]*\b(?:Bedeutung|Voraussetzung|wichtig|entscheidend|wesentlich) für\b)"#
);

crate::re!(
    UMSTAND_VORN,
    r#"^(?:Nach|Laut|Für|Auf|In|Im|Bei|Beim|Mit|Durch|An|Am|Zu|Zum|Zur|Von|Vom|Seit|Vor|Aus|Über|Unter|Aufgrund|Wegen|Neben|Zwischen|Hier|Dabei|Damit|Dafür|Dort|Heute|Früher|Somit|Dennoch|Darüber|Außerdem|Zudem|Ferner|Insbesondere|Besonders|Es|Dies|Das (?:hat|ist|war))\b"#
);

/// "X hat Einfluss auf Y" darf "Y hängt von X ab" oder "X beeinflusst Y" werden. `Some(false)`: Ursache und Wirkung
/// sind vertauscht. `None`: Es geht gar nicht um so einen Satz.
fn einfluss_bleibt(alt: &str, neu: &str) -> Option<bool> {
    let ursache = EINFLUSS_AUF.search(alt)?.g(1).to_string();
    let quelle = HAENGT_AB
        .search(neu)
        .or_else(|| WIRKT_AUF.search(neu))?
        .g(1)
        .to_string();
    // "Nach Berger war die Mühle wichtig für …": Vor dem Verb steht hier nicht die Ursache.
    if UMSTAND_VORN.is_match(&ursache) || UMSTAND_VORN.is_match(&quelle) {
        return None;
    }
    let w = woerter(&quelle);
    let erstes = nomen(&ursache).first().cloned()?;
    Some(
        kommt_vor(&erstes, &w)
            || nomen(&quelle)
                .iter()
                .any(|n| kommt_vor(n, &woerter(&ursache))),
    )
}

crate::re!(
    UNBESTIMMT,
    r#"\b[Ee]in(?:e[mnrs]?)?\s+([A-Za-zÄÖÜäöüß]{4,})"#
);
crate::re!(
    BESTIMMT,
    r#"\b(?:[Dd](?:er|ie|as|en|em|es)|[Ii]m|[Zz]u[mr]|[Bb]eim|[Vv]om)\s+([A-Za-zÄÖÜäöüß]{4,})"#
);
crate::re!(
    WIRD_KOENNEN,
    r#"\b(?:wird|werden)\b[^,.;:]*\b[a-zäöüß]+en können\b"#
);
crate::re!(
    WIRD_MEHRERE,
    r#"\bwird (?:[a-zäöüß]+ )?[A-ZÄÖÜ][a-zäöüß]+ und (?:[a-zäöüß]+ )?[A-ZÄÖÜ]"#
);

crate::re!(
    OHNE_ARTIKEL,
    r#"\b(?:[Bb]ei|[Dd]urch|[Mm]it|[Ff]ür|[Üü]ber|[Aa]uf|[Aa]n|[Vv]on|[Zz]u|[Aa]us|[Ii]n|(?<![Jj]e )[Nn]ach|[Uu]nter)\s+([A-ZÄÖÜ][A-Za-zÄÖÜäöüß]{3,})"#
);

/// Kleine Wörter, die zweimal in einem Satz auffallen.
const DOPPELT_STOERT: &[&str] = &[
    "zudem",
    "außerdem",
    "jedoch",
    "dabei",
    "daher",
    "dadurch",
    "hierbei",
    "somit",
    "ebenfalls",
    "allerdings",
    "insbesondere",
    "zusätzlich",
];

/// Typische Schnitzer der Modelle, die sich ohne Sprachverständnis finden lassen.
fn schnitzer(alt: &str, neu: &str) -> Vec<String> {
    let mut out = Vec::new();
    let staemme = |t: &str| -> Vec<String> {
        woerter(t)
            .into_iter()
            .map(|(w, _)| py::lower(&w))
            .filter(|w| !ist_stoppwort(w) && !SATZANFANG.contains(&w.as_str()) && py::clen(w) >= 6)
            .map(|w| stamm(&w))
            .collect()
    };
    // "bewegt sich in Bewegung"
    let (s_alt, s_neu) = (staemme(alt), staemme(neu));
    let zahl = |liste: &[String], s: &str| liste.iter().filter(|x| *x == s).count();
    for s in py::unique(s_neu.clone()) {
        if zahl(&s_neu, &s) > zahl(&s_alt, &s).max(1) {
            let wort = woerter(neu)
                .into_iter()
                .map(|(w, _)| w)
                .find(|w| stamm(w) == s)
                .unwrap_or(s);
            out.push(format!("\"{wort}\" steht doppelt, benutze es nur einmal."));
        }
    }
    // "zudem … zudem"
    let klein = |t: &str, wort: &str| {
        woerter(t)
            .iter()
            .filter(|(w, _)| py::lower(w) == wort)
            .count()
    };
    for wort in DOPPELT_STOERT {
        if klein(neu, wort) > klein(alt, wort).max(1) {
            out.push(format!("\"{wort}\" steht doppelt, benutze es nur einmal."));
        }
    }
    // "Bei Drehbewegung findet …", wo die Vorlage "bei einer Drehbewegung" hat
    for wort in OHNE_ARTIKEL.findall(neu) {
        let artikel = |re: &crate::rx::Re| re.findall(alt).contains(&wort);
        if (artikel(&BESTIMMT) || artikel(&UNBESTIMMT))
            && !OHNE_ARTIKEL.findall(alt).contains(&wort)
        {
            out.push(format!("Vor \"{wort}\" fehlt der Artikel."));
        }
    }
    // "Drehbewegung wird übertragen", wo die Vorlage "Die Drehbewegung" hat
    if let Some((erstes, _)) = woerter(neu).first() {
        let mit_artikel = |re: &crate::rx::Re| {
            re.findall(alt)
                .iter()
                .any(|w| py::lower(w) == py::lower(erstes))
        };
        // "Durch eine gezielte Bewässerung" → "Gezielte Bewässerung": Was man nicht zählt, geht ohne "eine".
        let ungezaehlt = ABSTRAKT_VORN.is_match(neu) && !mit_artikel(&BESTIMMT);
        if (mit_artikel(&BESTIMMT) || mit_artikel(&UNBESTIMMT)) && !ungezaehlt {
            out.push(format!("Vor \"{erstes}\" fehlt der Artikel."));
        }
    }
    // "Die Entwicklung der Drehbühne" → "Diese Entwicklung": zeigt auf etwas, das vorher gar nicht vorkam
    // Auch nicht aus "bei diesem System wird die Bewegung" ein "Diese Bewegung" machen: "dieses" gehört zum System.
    let vertauscht = DIESE_ANFANG.is_match(neu)
        && neu.split_whitespace().nth(1).is_some_and(|nomen| {
            let davor: Vec<_> = alt
                .split_whitespace()
                .zip(alt.split_whitespace().skip(1))
                .filter(|(_, w)| {
                    w.trim_end_matches([',', '.', ';', ':'])
                        == nomen.trim_end_matches([',', '.', ';', ':'])
                })
                .map(|(v, _)| py::lower(v))
                .collect();
            davor
                .iter()
                .any(|v| ["der", "die", "das", "den", "dem", "des"].contains(&v.as_str()))
                && !davor.iter().any(|v| v.starts_with("dies"))
        });
    if vertauscht || DIESE_ANFANG.is_match(neu) && !DIESE.is_match(alt) && !VORLIEGEND.is_match(alt)
    {
        out.push("Kein \"dieser/diese/dieses\", wo die Vorlage keins hat.".into());
    }
    if DIESER_WIRD.is_match(neu) && !DIESER_WIRD.is_match(alt) {
        out.push("Am Satzanfang ist unklar, worauf sich \"dieser\" bezieht.".into());
    }
    if IHRE_ANFANG.is_match(alt) && SIE_MEHRERE.is_match(neu) {
        out.push("Am Satzanfang ist unklar, wen \"Sie\" meint. Bleib bei \"Ihre\".".into());
    }
    if BRICHT_AB.is_match(neu) && !BRICHT_AB.is_match(alt) {
        out.push("Der Satz bricht am Ende ab.".into());
    }
    if AB_VON.is_match(neu) && !AB_VON.is_match(alt) {
        out.push("Schreib \"hängt von … ab\", mit \"ab\" am Ende.".into());
    }
    if EBENFALLS_ANFANG.is_match(neu) && !EBENFALLS_ANFANG.is_match(alt) {
        out.push("Fang nicht mit \"Ebenfalls\" oder \"Auch\" an.".into());
    }
    if ANPASSEN.is_match(alt) && ANPASSEN.is_match(neu) && AUF.count(neu) > AUF.count(alt) {
        out.push("Etwas wird an etwas angepasst, nicht auf etwas.".into());
    }
    if ZAEHLT_ZU.is_match(alt) && !TEILWEISE.is_match(neu) {
        out.push("\"Zu … gehören\" muss bleiben, sonst klingt die Aufzählung vollständig.".into());
    }
    if NUR_ZUM_ERSTEN.find_iter(alt).into_iter().any(|m| {
        neu.contains(',') && py::lower(neu).starts_with(&format!("{} ", py::lower(m.g(1))))
    }) {
        out.push(
            "Der Satzanfang gilt jetzt für die ganze Aufzählung, vorher nur für den ersten Teil."
                .into(),
        );
    }
    if NUR_NAME_VOR_DOPPELPUNKT.is_match(neu) && !NUR_NAME_VOR_DOPPELPUNKT.is_match(alt) {
        out.push("Vor dem Doppelpunkt fehlt das Verb. Schreib einen ganzen Satz.".into());
    }
    if LISTE_WER.is_match(alt) && LISTE_WEN.is_match(neu) {
        out.push("Hinter dem Doppelpunkt muss es \"der\" heißen, nicht \"den\".".into());
    }
    if ERMOEGLICHT_ES.is_match(neu) && !ERMOEGLICHT_ES.is_match(alt) {
        out.push("Es fehlt \"es\": \"ermöglicht es, … zu …\".".into());
    }
    for wendung in ki_wendungen(alt, neu) {
        out.push(format!("Schreib nicht \"{wendung}\", das klingt nach KI."));
    }
    let klammern = |t: &str| -> Vec<String> {
        let mut k: Vec<String> = KLAMMER.findall(t).iter().map(|w| py::lower(w)).collect();
        k.sort();
        k
    };
    if klammern(alt) != klammern(neu) {
        out.push("In den Klammern muss genau dasselbe stehen wie in der Vorlage.".into());
    }
    if DAZU_ANFANG.is_match(alt) && DAZU_ENDE.is_match(neu) {
        out.push("\"Dazu\" bleibt am Satzanfang.".into());
    }
    if KOMMA_HALB.is_match(neu) && !KOMMA_HALB.is_match(alt) {
        out.push("Vor \"sofern\" fehlt ein Komma.".into());
    }
    if ALS_BEZEICHNET.is_match(alt) && ALS_GENANNT.is_match(neu) {
        out.push(
            "Es heißt \"als … bezeichnet\" oder \"… genannt\", nicht \"als … genannt\".".into(),
        );
    }
    if IM_WESENTLICHEN.is_match(neu) && !UNGEFAEHR_SO.is_match(alt) {
        out.push("\"Im Wesentlichen\" steht nicht in der Vorlage, lass es weg.".into());
    }
    if LISTE_OHNE_UND.is_match(neu) && !VERBINDET.is_match(neu) && VERBINDET.is_match(alt) {
        out.push("Vor dem letzten Wort der Aufzählung fehlt \"und\".".into());
    }
    let ohne_sowie = |t: &str| STRICH_UND.findall(t).iter().any(|z| z == ",");
    if ohne_sowie(neu) && !ohne_sowie(alt) && VERBINDET.count(neu) < VERBINDET.count(alt) {
        out.push("In der Aufzählung fehlt \"sowie\" vor dem letzten Teil.".into());
    }
    if BESTEHT.is_match(neu) && !BESTEHT.is_match(alt) {
        out.push("\"Besteht aus\" steht nicht in der Vorlage.".into());
    }
    if VORHANDEN_SEIN.is_match(alt) && BLOSS_SEIN.is_match(neu) && !DA_SEIN.is_match(neu) {
        out.push("\"vorhanden\" fehlt.".into());
    }
    // Steht das "kann" schon im Hauptsatz, gilt es für die Folge mit: "kann weiter weg stehen, was den Lärm senkt".
    let vorn_kann = |t: &str| KANN.is_match(t.split(',').next().unwrap_or(t));
    if WODURCH_LASSEN.is_match(alt)
        && !KOENNTE.is_match(neu.rsplit(',').next().unwrap_or(neu))
        && !(vorn_kann(alt) && vorn_kann(neu))
    {
        out.push("Aus einer Möglichkeit (\"lassen\") ist eine Tatsache geworden.".into());
    }
    if DABEI_HANDELT.is_match(alt) && ES_HANDELT.is_match(neu) && !DABEI.is_match(neu) {
        out.push("\"Dabei\" fehlt, der Satz knüpft an den davor an.".into());
    }
    if LISTE_ARTIKEL.is_match(alt) && LISTE_HALB.is_match(neu) && !LISTE_ARTIKEL.is_match(neu) {
        out.push("In der Aufzählung fehlt der erste Artikel.".into());
    }
    if BEI_DIESEM.is_match(alt) && !VERWEIST.is_match(neu) {
        let bezug = BEI_DIESEM
            .search(alt)
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
        out.push(format!(
            "Der Bezug auf den Satz davor fehlt, schreib wieder \"{bezug}\" hin."
        ));
    }
    if ERFOLGT.count(neu) > ERFOLGT.count(alt) {
        out.push("Nimm ein richtiges Verb statt \"erfolgt\".".into());
    }
    if OHNE_ANFANG.is_match(neu) && !OHNE_ANFANG.is_match(alt) {
        out.push("Fang nicht mit \"Ohne\" an, das klingt wie eine Bedingung.".into());
    }
    // "zugleich" sagt auch mitten im Satz "außerdem", "gleichzeitig" dort nur "zur selben Zeit".
    if GLEICHZEITIG_ANFANG.is_match(alt)
        && !GLEICHZEITIG_ANFANG.is_match(neu)
        && !ZUGLEICH.is_match(neu)
    {
        out.push("\"Gleichzeitig\" bleibt am Satzanfang.".into());
    }
    for wort in artikel_falsch(alt, neu) {
        out.push(format!("Vor \"{wort}\" steht der falsche Artikel."));
    }
    for (a, b) in zahl_gekippt(alt, neu) {
        out.push(format!(
            "Aus \"{a}\" darf nicht \"{b}\" werden, Einzahl und Mehrzahl bleiben gleich."
        ));
    }
    if (WIRD_KOENNEN.is_match(neu) && !WIRD_KOENNEN.is_match(alt))
        || (WIRD_MEHRERE.is_match(neu) && !WIRD_MEHRERE.is_match(alt))
    {
        out.push("Das Verb passt nicht zum Satz.".into());
    }
    out
}

/// Nomen, die von der Einzahl in die Mehrzahl gerutscht sind oder umgekehrt ("die Plattform" → "die Plattformen").
/// Erkannt werden nur die Fälle, in denen die Endung eindeutig ist: "Systemen" kann auch bloß der Dativ sein.
fn zahl_gekippt(alt: &str, neu: &str) -> Vec<(String, String)> {
    let nomen = |t: &str| -> BTreeSet<String> {
        woerter(t)
            .into_iter()
            .map(|(w, _)| w)
            .filter(|w| ist_gross(w) && py::clen(w) >= 4)
            .collect()
    };
    let einzahl = |t: &str, wort: &str| {
        EINZAHL_E
            .find_iter(t)
            .iter()
            .any(|m| py::split(m.as_str()).contains(&wort))
    };
    let (n_alt, n_neu) = (nomen(alt), nomen(neu));
    let mut out = Vec::new();
    for a in n_alt.difference(&n_neu) {
        for b in n_neu.difference(&n_alt) {
            let (kurz, lang, text) = if a.len() < b.len() {
                (a, b, alt)
            } else {
                (b, a, neu)
            };
            // "stellt vor Herausforderungen" ↔ "ist eine Herausforderung"
            if kurz == "Herausforderung" {
                continue;
            }
            let gekippt = if kurz.ends_with('e') {
                *lang == format!("{kurz}n") && einzahl(text, kurz)
            } else {
                // "des Koeffizienten" ist nur ein anderer Fall.
                *lang == format!("{kurz}en")
                    && !["ent", "ant", "ist", "at", "et", "ensch", "err", "eld"]
                        .iter()
                        .any(|e| kurz.ends_with(e))
            };
            if gekippt {
                out.push((a.clone(), b.clone()));
            }
        }
    }
    out
}

/// "Ein Vorteil" ist einer von mehreren, "der Vorteil" der einzige. Das darf nicht kippen.
fn artikel_gekippt(alt: &str, neu: &str) -> Vec<String> {
    let nach = |re: &crate::rx::Re, t: &str| -> Vec<String> {
        re.findall(t).iter().map(|w| stamm(w)).collect()
    };
    let (ein_alt, der_alt) = (nach(&UNBESTIMMT, alt), nach(&BESTIMMT, alt));
    let (ein_neu, der_neu) = (nach(&UNBESTIMMT, neu), nach(&BESTIMMT, neu));
    // "Der Kollergang ist ein Mahlwerk" ↔ "Ein Kollergang ist ein Mahlwerk", "Ein Beispiel ist eine Mühle" ↔ "die Mühle"
    let egal: Vec<String> = [&IST_EIN, &BEISPIEL_IST]
        .iter()
        .filter_map(|re| {
            Some((
                re.search(alt)?.g(1).to_string(),
                re.search(neu)?.g(1).to_string(),
            ))
        })
        .filter(|(a, n)| a == n)
        .map(|(a, _)| stamm(&a))
        .collect();
    // "Zu den Vorteilen gehören der einfache Aufbau …" ↔ "ein einfacher Aufbau …"
    // "die Übertragung der Kraft" → "überträgt mechanisch Kraft": Ohne Artikel ist nicht mehr dieselbe Kraft gemeint.
    let ohne = nach(&BLOSSES_NOMEN, neu);
    let zaehlt_auf = ZU_DEN_ANFANG.is_match(alt) && ZU_DEN_ANFANG.is_match(neu);
    py::unique(
        ein_alt
            .iter()
            .filter(|w| der_neu.contains(w) && !ein_neu.contains(w) && !der_alt.contains(w))
            .chain(der_alt.iter().filter(|w| {
                ein_neu.contains(w) && !der_neu.contains(w) && !ein_alt.contains(w) && !zaehlt_auf
                    || ohne.contains(w) && !der_neu.contains(w)
            }))
            .filter(|w| !egal.contains(w))
            .cloned()
            .collect::<Vec<String>>(),
    )
}

crate::re!(
    RAHMEN,
    r#"^(?:Zusammenfassend|Abschließend|Insgesamt|Es) (?:lässt|kann) (?:sich |man )?(?:sagen|festhalten|feststellen|gesagt werden|festgehalten werden|festgestellt werden), dass (?=\w)"#
);
crate::re!(
    VORLIEGENDE_ARBEIT,
    r#"\b([Dd])(ie|er) vorliegenden? Arbeit\b"#
);
crate::re!(DIESE_ARBEIT, r#"\b[Dd]iese[rs]? Arbeit\b"#);

/// Nimmt aus der Vorlage, was ohne Verlust wegfallen darf, falls es in der Fassung fehlt: den leeren Vorspann
/// "Zusammenfassend lässt sich sagen, dass" und das "vorliegend" in "die vorliegende Arbeit".
fn ohne_leeres(alt: &str, neu: &str) -> String {
    let mut alt = alt.to_string();
    if RAHMEN.is_match(&alt) && !RAHMEN.is_match(neu) {
        let rest = RAHMEN.sub(&alt, "");
        // "Zusammenfassend ersetzten …" behält das Wort, dann muss es auch in der Vorlage stehen.
        alt = match alt.split_once(' ') {
            Some((wort, _)) if wort != "Es" && kommt_vor(wort, &woerter(neu)) => {
                format!("{wort} {rest}")
            }
            _ => rest,
        };
    }
    if !neu.contains("vorliegend") && DIESE_ARBEIT.is_match(neu) {
        alt = VORLIEGENDE_ARBEIT.sub_fn(&alt, |m| {
            let (d, endung) = (m.g(1), if m.g(2) == "ie" { "e" } else { "er" });
            format!("{d}ies{endung} Arbeit")
        });
    }
    alt
}

/// Was sich zwischen einem Satz der Vorlage und seiner neuen Fassung am Inhalt geändert hat, als Hinweise für den
/// nächsten Versuch. Leer heißt: Es fehlt nichts und es kam nichts dazu. `absatz` ist die ganze Vorlage, denn ein Wort
/// aus dem Nachbarsatz ("Dieses System" → "Der Antrieb") ist nicht erfunden.
pub fn abweichungen(absatz: &str, alt: &str, neu: &str) -> Vec<String> {
    let mut out = Vec::new();
    if py::strip(neu).is_empty() {
        return vec!["Die Antwort ist leer.".into()];
    }
    let alt = ohne_leeres(alt, neu);
    let alt = alt.as_str();
    let (n_alt, n_neu) = (wc(alt) as f64, wc(neu) as f64);
    let mindestens = if GESTRECKT.is_match(alt) { 0.4 } else { 0.65 };
    if n_neu < mindestens * n_alt {
        out.push("Der Satz ist zu kurz, es fehlt etwas aus der Vorlage.".into());
    }
    // "dreht sich, bremst ab und schwingt nach" → "dreht sich und bremst ab"
    if n_neu < 0.85 * n_alt && verben(neu) < verben(alt) && verben(alt) >= 3 {
        out.push("Es fehlt etwas, das in der Vorlage passiert. Nimm jedes Verb mit.".into());
    }
    if n_neu > 1.4 * n_alt + 3.0 {
        out.push("Der Satz ist zu lang, es kam etwas dazu.".into());
    }

    let zeichen: BTreeSet<String> = TOKEN
        .findall(alt)
        .into_iter()
        .chain(TOKEN.findall(neu))
        .collect();
    for z in zeichen {
        if alt.matches(z.as_str()).count() != neu.matches(z.as_str()).count() {
            out.push(format!(
                "Das Zeichen {z} muss genau so oft vorkommen wie in der Vorlage."
            ));
        }
    }
    if neu.contains(['⟦', '⟧']) && TOKEN.sub(neu, "").contains(['⟦', '⟧']) {
        out.push("Ein Zeichen ⟦…⟧ ist beschädigt.".into());
    }

    let zurueck = KANN_ZURUECK.is_match(alt) && FUEHRT_ZURUECK.is_match(neu);
    let mut fehlt = missing_facts(alt, neu);
    // "ermöglicht eine Steuerung" → "steuert" ist kein Verlust, "kann auftreten" → "tritt auf" schon.
    fehlt.extend(
        missing_hedges(&extract_hedges(alt), neu)
            .into_iter()
            .filter(|h| !py::lower(h).starts_with("ermöglich"))
            .filter(|h| py::lower(h) != "kann" || !(MOEGLICH.is_match(neu) || zurueck))
            .filter(|h| {
                py::lower(h) != "muss"
                    || !(IST_ZU.is_match(neu)
                        || IST_EINZUPLANEN.is_match(neu)
                        || BRAUCHT.is_match(neu) && !BRAUCHT.is_match(alt))
            })
            // "reicht bis zu den Hallen" ist keine Obergrenze wie "bis zu 5 Meter".
            .filter(|h| h != "bis zu" || BIS_ZU_ZAHL.is_match(alt))
            .filter(|h| h != "überwiegend" || !VOR_ALLEM.is_match(neu))
            .filter(|h| py::lower(h) != "zunehmend" || !IMMER_MEHR.is_match(neu)),
    );
    let mut dazu = added_facts(alt, neu);
    dazu.extend(
        missing_hedges(&extract_hedges(neu), alt)
            .into_iter()
            .filter(|h| h != "bis zu" || BIS_ZU_ZAHL.is_match(neu))
            .filter(|h| h != "überwiegend" || !VOR_ALLEM.is_match(alt))
            .filter(|h| py::lower(h) != "kann" || !MOEGLICH.is_match(alt))
            // "diente der Ermittlung" → "sollte ermitteln"
            .filter(|h| py::lower(h) != "soll" || !DIENT.is_match(alt))
            // "erfordert eine enge Zusammenarbeit" → "müssen eng zusammenarbeiten"
            .filter(|h| py::lower(h) != "muss" || !VERLANGT.is_match(alt))
            // "ermöglicht" → "erlaubt"
            .filter(|h| {
                py::lower(h) != "darf" || !(ERMOEGLICHT.is_match(alt) && ERLAUBT.is_match(neu))
            }),
    );
    dazu.extend(invented_citations(absatz, neu));
    let einfluss = einfluss_bleibt(alt, neu);
    if einfluss == Some(false) {
        out.push("Ursache und Wirkung sind vertauscht.".into());
    }
    dazu.extend(meta_talk(absatz, neu));

    let (w_alt, w_neu, w_absatz) = (woerter(alt), woerter(neu), woerter(absatz));
    fehlt.extend(
        nomen(alt)
            .into_iter()
            .filter(|n| !allgemein(n) && !kommt_vor(n, &w_neu) && !zerlegt(n, &w_neu))
            // "nimmt Zeit in Anspruch" → "dauert", "leistet einen Beitrag" → "hilft"
            .filter(|n| n != "Anspruch" || !alt.contains("in Anspruch"))
            .filter(|n| n != "Beitrag" || !(LEISTET.is_match(alt) && HILFT.is_match(neu)))
            // "geht der Frage nach, wie" → "untersucht, wie"
            .filter(|n| n != "Frage" || !(FRAGE_NACH.is_match(alt) && UNTERSUCHT.is_match(neu)))
            .filter(|n| {
                n != "Abständen"
                    || !(REGELMAESSIG_ABSTAND.is_match(alt) && kommt_vor("regelmäßig", &w_neu))
            }),
    );
    dazu.extend(
        nomen(neu).into_iter().filter(|n| {
            !allgemein(n) && !kommt_vor(n, &w_absatz) && !zusammengesetzt(n, &w_absatz)
        }),
    );

    let (mut e_alt, mut e_neu) = (eigenschaften(alt), eigenschaften(neu));
    if ZU_WENIG.is_match(alt) && ZU_GERING.is_match(neu) {
        e_alt.retain(|e| !SCHLICHT.contains(&e.as_str())); // "nicht ausreichend hoch" → "zu gering"
        e_neu.retain(|e| !ist_gering(e));
    }
    if KANN.is_match(alt) && !KANN.is_match(neu) {
        e_neu.retain(|e| e != "möglich"); // "kann" → "es ist möglich"
    }
    if VERLANGT.is_match(alt) && MUSS.is_match(neu) {
        e_alt.retain(|e| {
            ![
                "notwendig",
                "nötig",
                "erforderlich",
                "unerlässlich",
                "unverzichtbar",
            ]
            .contains(&e.as_str())
        });
    }
    if VERLANGT.is_match(alt) {
        e_neu.retain(|e| {
            ![
                "notwendig",
                "nötig",
                "erforderlich",
                "unerlässlich",
                "unverzichtbar",
            ]
            .contains(&e.as_str())
        });
    }
    if KANN.is_match(neu) || MOEGLICH.is_match(neu) {
        e_alt.retain(|e| e != "möglich"); // "ist nicht möglich" → "kann nicht"
    }
    if VON_BEDEUTUNG.is_match(alt) && WICHTIG.is_match(neu) {
        e_alt.retain(|e| !VON_GROSSER.is_match(e)); // "von großer Bedeutung" → "sehr wichtig"
    }
    if ABHAENGIG.is_match(alt) && JE_NACH.is_match(neu) {
        e_alt.retain(|e| !e.starts_with("abhängig") && !e.starts_with("jeweilig"));
    }
    if JE_NACH.is_match(alt) && ABHAENGIG.is_match(neu) {
        e_neu.retain(|e| !e.starts_with("abhängig"));
    }
    if VORLIEGEND.is_match(alt) && DIESE.is_match(neu) {
        e_alt.retain(|e| !VORLIEGEND.is_match(e));
    }
    let weg: Vec<String> = e_alt
        .into_iter()
        .filter(|e| !kommt_vor(e, &w_neu))
        .collect();
    let frisch: Vec<String> = e_neu
        .into_iter()
        .filter(|e| !kommt_vor(e, &w_alt))
        // "verwendet werden können" → "verwendbar" ist dasselbe Wort und ersetzt kein verlorenes "wesentlich".
        .filter(|e| {
            // Ebenso "das Fehlen" → "eine fehlende".
            let vorn = e
                .split_once("bar")
                .or_else(|| e.rsplit_once("end"))
                .map(|(v, _)| falten(v));
            !vorn.is_some_and(|v| {
                v.len() >= 4 && w_alt.iter().any(|(w, _)| falten(w).starts_with(&v))
            })
        })
        .collect();
    // Fachwörter wie "hydrostatisch" bleiben, andere Eigenschaftswörter dürfen durch ein gleichwertiges ersetzt werden.
    fehlt.extend(weg.iter().filter(|e| FACHLICH.is_match(e)).cloned());
    dazu.extend(
        frisch
            .iter()
            .filter(|e| FACHLICH.is_match(e) && !kommt_vor(e, &w_absatz))
            .cloned(),
    );
    if weg.len() > frisch.len() {
        fehlt.extend(weg);
    } else if frisch.len() > weg.len() {
        dazu.extend(frisch);
    }

    let hat = |liste: &[(String, bool)], gruppe: &[&str]| {
        liste
            .iter()
            .any(|(w, _)| gruppe.contains(&py::lower(w).as_str()))
    };
    if einfluss == Some(true) {
        fehlt.retain(|f| f != "Einfluss");
    }
    for (name, gruppe) in GEWICHTIG {
        match (hat(&w_alt, gruppe), hat(&w_neu, gruppe)) {
            (false, true) if ZUNEHMEND.is_match(alt) && IMMER_MEHR.is_match(neu) => {}
            // Als Gegensatz geht "während" auch mit "dagegen": "A ist hoch, B dagegen niedrig."
            (true, false) if *name == "während" && hat(&w_neu, &["dagegen", "hingegen"]) => {}
            (true, false)
                if *name == "während"
                    && AM_ANFANG.is_match(alt)
                    && AM_ANFANG.is_match(neu)
                    && SPAETER.is_match(neu) => {}
            // "Eine Seite ist straff, die gegenüberliegende locker": Der Gegensatz steht auch ohne "während" da.
            (true, false) if *name == "während" && GEGENUEBERGESTELLT.is_match(neu) => {}
            // "überwiegend" → "vor allem"
            _ if ["in der Regel", "insbesondere"].contains(name)
                && VOR_ALLEM.is_match(alt)
                && VOR_ALLEM.is_match(neu) => {}
            // "besondere Faszination" → "besonders faszinierend"
            (false, true) if *name == "insbesondere" && BESONDERE.is_match(alt) => {}
            (true, false) => fehlt.push(name.to_string()),
            (false, true) => dazu.push(name.to_string()),
            _ => {}
        }
    }
    // "hingegen" darf "jedoch" werden, aber nicht verschwinden.
    if hat(&w_alt, GEGENUEBER) && !hat(&w_neu, GEGENUEBER) && !hat(&w_neu, GEGENSATZ_WORT) {
        fehlt.push("hingegen".into());
    }
    // Im ersten Satz eines Absatzes gibt es nichts, worauf "dabei" zeigen könnte.
    // Hinter einem Komma zeigt es auf den Anfang desselben Satzes: "…, ohne dass dabei Kabel reißen".
    if absatz.starts_with(alt)
        && VERWEIS_WORT.is_match(neu.split([',', ':']).next().unwrap_or(neu))
        && !VERWEIS_WORT.is_match(alt)
    {
        out.push("Vor diesem Satz steht nichts, worauf \"dabei\" oder \"hierbei\" zeigt.".into());
    }
    if BEISPIEL_NOMEN.is_match(neu) && !BEISPIELE.is_match(alt) && !BEISPIEL.is_match(alt) {
        dazu.push("Beispiel".into());
    }
    // Ohne "Außerdem" steht der Satz lose zwischen seinen Nachbarn, mit einem neuen "Außerdem" knüpft er falsch an.
    let auch = |w: &[(String, bool)]| hat(w, DAZU_KOMMT) || hat(w, &["auch", "sowie"]);
    let nur_hinaus = |t: &str, w: &[(String, bool)]| {
        UEBER_HINAUS.is_match(t)
            && !w
                .iter()
                .any(|(w, _)| w != "hinaus" && DAZU_KOMMT.contains(&py::lower(w).as_str()))
    };
    if hat(&w_alt, DAZU_KOMMT)
        && !nur_hinaus(alt, &w_alt)
        && !auch(&w_neu)
        && !EBENSO_WIE.is_match(alt)
        // "kommen zusätzliche Räder hinzu" → "werden zusätzliche Räder eingesetzt"
        && !(hat(&w_alt, &["hinzu"]) && ZUSAETZLICH.is_match(neu))
    {
        fehlt.push("außerdem".into());
    }
    if hat(&w_neu, DAZU_KOMMT) && !nur_hinaus(neu, &w_neu) && !auch(&w_alt) {
        dazu.push("außerdem".into());
    }
    if AUCH_VORN.is_match(alt) && !AUCH_ERSATZ.is_match(neu) && !hat(&w_neu, DAZU_KOMMT) {
        fehlt.push("auch".into());
    }
    // "mit Gummi oder einer anderen griffigen Schicht": Ohne "anderen" wäre Gummi nicht griffig.
    if ODER_ANDERE.is_match(alt) && !ANDERE.is_match(neu) {
        fehlt.push("andere".into());
    }
    if ZUNAECHST.is_match(alt) && !AM_ANFANG.is_match(neu) {
        fehlt.push("zunächst".into());
    }
    if WEIT_VERBREITET.is_match(alt) && !OFT_ZU_FINDEN.is_match(neu) {
        fehlt.push("weit verbreitet".into());
    }
    if BEISPIELE.is_match(alt)
        && !BEISPIEL.is_match(neu)
        && !(EBENSO_WIE.is_match(alt) && UND_AUCH.is_match(neu))
        // "geht der Frage nach, wie sich X entwickelt hat" → "untersucht die Entwicklung von X"
        && !(FRAGE_NACH.is_match(alt) && UNTERSUCHT.is_match(neu))
    {
        fehlt.push("wie".into());
    }
    for gruppe in BEZUG {
        if gruppe.contains(&"auch") && hat(&w_alt, DAZU_KOMMT) {
            continue;
        }
        // "Bei diesem System" → "Hier"
        if gruppe.contains(&"hier")
            && !hat(&w_neu, &["dort"])
            && BEI_DIESEM_HIER.is_match(alt)
            && !BEI_DIESEM_HIER.is_match(neu)
        {
            continue;
        }
        // "…, wo die Mühle stand" → "Dort stand die Mühle"
        if gruppe.contains(&"dort") && WO.is_match(alt) && !hat(&w_neu, &["hier"]) {
            continue;
        }
        if gruppe.contains(&"dazu") && DAZU_FEST.is_match(neu) && !PARALLEL_DAZU.is_match(neu) {
            continue;
        }
        if hat(&w_neu, gruppe) && !gruppe.iter().any(|g| kommt_vor(g, &w_alt)) {
            dazu.push(gruppe[0].to_string());
        }
    }

    if BEISPIEL_WORT.is_match(alt) && !BEISPIEL.is_match(neu) {
        fehlt.push("Beispiel".into());
    }
    if KANN.count(neu) > KANN.count(alt) && !MOEGLICH.is_match(alt) {
        dazu.push("kann".into());
    }
    dazu.extend(
        GESTELZT
            .find_iter(neu)
            .into_iter()
            .map(|m| m.as_str().to_string())
            .filter(|w| !kommt_vor(w, &w_absatz)),
    );

    let names = active_names();
    fehlt.extend(
        _names_in(alt, &names)
            .difference(&_names_in(neu, &names))
            .cloned(),
    );

    let fehlt = py::unique(fehlt);
    let dazu = py::unique(dazu);
    if !fehlt.is_empty() {
        out.push(format!(
            "Das fehlt und muss wieder hinein: {}.",
            liste(&fehlt)
        ));
    }
    if !dazu.is_empty() {
        out.push(format!(
            "Das steht nicht in der Vorlage, lass es weg: {}.",
            liste(&dazu)
        ));
    }
    let verneint = |t: &str| {
        _negations(t) + OHNE.count(t) + usize::from(ZU_GERING.is_match(t) && !ZU_WENIG.is_match(t))
    };
    if verneint(alt) != verneint(neu) {
        out.push("Die Verneinung muss genau so bleiben wie in der Vorlage.".into());
    }
    for ((name, a), (_, b)) in gruppen(alt).into_iter().zip(gruppen(neu)) {
        let ersatz = match name.as_str() {
            "Folge" => WAS_FOLGT.is_match(neu) || hat(&w_neu, FOLGE) || hat(&w_alt, &["dadurch"]),
            "Grund" => hat(&w_neu, GRUND),
            // "hingegen" → "jedoch"
            "Gegensatz" => hat(&w_alt, GEGENUEBER) || hat(&w_neu, GEGENUEBER),
            _ => false,
        };
        // "aufgrund der Nachfrage" → "weil die Nachfrage stieg"
        let schon_grund = name == "Grund"
            && (GRUND_WORT.is_match(alt) || LIEGT_IN.is_match(alt) || folge_wird_grund(alt, neu));
        if ((a == 0 && b > 0) && !(name == "Gegensatz" && ersatz) && !schon_grund)
            || (a > 0 && b == 0 && !ersatz)
        {
            out.push(format!(
                "Beim Zusammenhang ({name}) stimmt etwas nicht: Er bleibt genau so wie in der Vorlage."
            ));
        }
    }
    for wort in artikel_gekippt(alt, neu) {
        out.push(format!(
            "Bei \"{wort}…\" muss es bei \"ein\" oder \"der/die/das\" bleiben wie in der Vorlage."
        ));
    }
    out.extend(genau_gleich(alt, neu));
    out.extend(verdreht(alt, neu));
    if let Some(was) = wessen_vertauscht(alt, neu).or_else(|| rollen_vertauscht(alt, neu)) {
        out.push(format!(
            "Vertauscht: \"{was}\" steht so nicht in der Vorlage."
        ));
    }
    out.extend(sinn_verschoben(alt, neu));
    out.extend(schnitzer(alt, neu));
    if !fragments(neu).is_empty() {
        out.push("Das ist kein vollständiger Satz.".into());
    }
    out
}

/// Die Anfrage in der Form, die auch das Training nutzt: ein "Absatz" aus nur diesem Satz, mit Bauplan.
pub(crate) fn anfrage_bauplan(
    satz: &str,
    mapping: &Mapping,
    style: &str,
    vorbild: &[String],
    avoid: &[String],
) -> Vec<Msg> {
    let n = wc(satz) as i64;
    // Lange Sätze dürfen zwei werden, einer davon kurz. Das bringt den Wechsel, den gleich lange Sätze nicht haben.
    let plan = if n >= 26 { vec![n - 9, 9] } else { vec![n] };
    first_request(
        satz,
        &legend_for(mapping),
        style,
        &plan,
        vorbild,
        avoid,
        &extract_qualifiers(satz),
    )
}

/// Die kurze Anfrage für einen einzelnen Satz, mit dem, was am letzten Versuch nicht gepasst hat.
pub(crate) fn anfrage_kurz(
    satz: &str,
    mapping: &Mapping,
    style: &str,
    hinweise: &[String],
) -> Vec<Msg> {
    let mut auftrag = format!(
        "{}Formuliere diesen Satz so um, wie ihn ein Mensch in seiner Arbeit selbst geschrieben hätte. Bau ihn anders: Fang \
         mit einem anderen Satzteil an, nimm ein anderes Verb, schreib lieber Verben als Nomen auf -ung und lieber aktiv \
         als passiv. Fachwörter und Aufzählungen bleiben genau gleich. Alles, was im Satz steht, steht auch im neuen Satz.\n",
        legend_for(mapping)
    );
    if !hinweise.is_empty() {
        auftrag.push_str(&format!(
            "Beim letzten Versuch ging das schief, mach es jetzt richtig:\n- {}\n",
            hinweise.join("\n- ")
        ));
    }
    auftrag.push_str(&format!("\nSatz: {satz}"));
    vec![
        Msg::new(
            "system",
            format!(
                "Du formulierst einzelne deutsche Sätze um, in fehlerfreiem Deutsch. Du gibst nur den neuen Satz aus, ohne \
                 Kommentar. Du fügst nichts hinzu, auch keine Quellen, und lässt nichts weg.\nStil: {}",
                style_text(style)
            ),
        ),
        Msg::new("user", auftrag),
    ]
}

/// Räumt eine Antwort auf: Platzhalter und Quellen, die der Satz gar nicht hat, hängen Modelle gern hinten an.
fn aufraeumen(antwort: &str, satz: &str, absatz: &str, mapping: &Mapping) -> String {
    // Eine Liste mit Strichpunkten hinter dem Satz gilt sonst als angehängtes Echo und fällt weg.
    let antwort = if satz.contains(';') {
        clean_reply(&antwort.replace(';', "\u{e000}")).replace('\u{e000}', ";")
    } else {
        clean_reply(antwort)
    };
    let mut text = normalize_tokens(&antwort, Some(mapping));
    if satz.contains("beziehungsweise") && !satz.contains("bzw.") {
        text = text.replace("bzw.", "beziehungsweise");
    }
    text = TOKEN.sub_fn(&text, |m| {
        if satz.contains(m.as_str()) {
            m.as_str().to_string()
        } else {
            String::new()
        }
    });
    for c in invented_citations(absatz, &text) {
        text = text.replace(&c, "");
    }
    text = LUECKE.sub(&DOPPELT.sub(&text, " "), "\\1");
    let mut text = py::strip(&text).to_string();
    if satz.ends_with('.') && !text.ends_with(['.', '!', '?', ':', '…']) {
        text.push('.');
    }
    if satz.ends_with('⟧') && text.ends_with("⟧.") {
        text.pop(); // Der Punkt steckt schon im Zitat
    }
    // "eine starre mechanische Verbindung" → "eine starre, mechanische Verbindung": Das Komma macht zwei Eigenschaften
    // daraus, gemeint ist eine mechanische Verbindung, die starr ist.
    text = BEIWORT_KOMMA.sub_fn(&text, |m| {
        let zweites = stamm(m.g(2));
        let ohne_komma = woerter(satz).windows(2).any(|w| {
            stamm(&w[1].0) == zweites
                && !ist_gross(&w[0].0)
                && GEBEUGT.is_match(&w[0].0)
                && satz.contains(&format!("{} {}", w[0].0, w[1].0))
        });
        let komma = if ohne_komma { "" } else { "," };
        format!("{}{komma} {} ", m.g(1), m.g(2))
    });
    // Aus "zeichnet sich durch einen einfachen Aufbau aus" wird leicht "der Aufbau ist sehr einfach".
    if !VERSTAERKT.is_match(satz) {
        text = SEHR.sub_fn(&text, |m| {
            let schon_da = woerter(satz).iter().any(|(w, _)| stamm(w) == stamm(m.g(1)));
            format!("{}{}", if schon_da { "" } else { "sehr " }, m.g(1))
        });
    }
    if !FEHLEND_KOMMA.is_match(satz) {
        text = FEHLEND_KOMMA.sub_fn(&text, |m| format!("{} ", m.g(1)));
    }
    // "eine technisch einfache Lösung" und "eine einfache technische Lösung" sind beide technisch einfach, nicht
    // "technisch, einfach".
    text = NEUES_KOMMA.sub_fn(&text, |m| {
        let ohne_komma = woerter(satz)
            .windows(2)
            .any(|w| w[0].0 == m.g(1) && w[1].0 == m.g(2))
            && satz.contains(&format!("{} {}", m.g(1), m.g(2)))
            || FACHWORT
                .find_iter(satz)
                .into_iter()
                .any(|f| f.g(1) == m.g(1));
        let komma = if ohne_komma { "" } else { "," };
        format!("{}{komma} {}", m.g(1), m.g(2))
    });
    text = ETWAS_ROTIEREN.sub_fn(&text, |m| format!("um {}zu drehen", m.g(1)));
    if KANN_ZURUECK.is_match(satz) {
        text = IST_ZURUECKZUFUEHREN.sub_fn(&text, |m| {
            let verb = if m.g(1) == "ist" { "lässt" } else { "lassen" };
            format!("{verb} sich{}zurückführen", m.g(2))
        });
    }
    text
}

crate::re!(DOPPELT, r#"\s{2,}"#);
crate::re!(LUECKE, r#"\s+([.,;:!?])"#);

/// Ein Satz der Vorlage und die Fassungen, die inhaltlich dasselbe sagen, die beste zuerst.
struct Satz {
    alt: String,
    /// Bleibt, wie er ist: wörtliches Zitat, zu kurz.
    fest: bool,
    fassungen: Vec<Fassung>,
}

/// Punkte für Floskeln und fast wörtliche Übernahme (0 ist gut) und der Text.
type Fassung = (usize, String);

struct Absatz {
    masked: String,
    mapping: Mapping,
    namen: BTreeSet<String>,
    saetze: Vec<Satz>,
}

pub(crate) fn eigene_zeichen(satz: &str, mapping: &Mapping) -> Mapping {
    mapping
        .iter()
        .filter(|(t, _)| satz.contains(t.as_str()))
        .cloned()
        .collect()
}

fn punkte(satz: &str, antwort: &str) -> usize {
    let issues = sentence_issues(satz, antwort);
    issues.floskel.len() + 2 * issues.woertlich.len()
}

// An 3.604 Satzpaaren gemessen: Je Satz stehen bei Menschen 0,37 Passivformen, in der KI-Fassung daneben 0,68, und
// Nomen auf -ung, -ion oder -keit 0,84 gegen 1,03.
crate::re!(PASSIV_WIRD, r#"\b(?:wird|werden|wurden?|worden)\b"#);
crate::re!(
    PARTIZIP,
    r#"\b(?:ge[a-zäöüß]{2,}(?:t|en)|(?:be|ver|er|ent|zer|über|unter|[a-zäöüß]{2,5}ge)[a-zäöüß]{2,}(?:t|en)|[a-zäöüß]+iert)\b"#
);
crate::re!(
    NOMINAL,
    r#"\b[A-ZÄÖÜ][a-zäöüß]+(?:ung|ungen|ion|ionen|keit|keiten|heit|heiten)\b"#
);

// "Während sich das Rad dreht" → "Während des Drehens des Rads": klingt nach Amt, das Verb war besser.
crate::re!(
    WAEHREND_DES_TUNS,
    r#"\b(?:[Ww]ährend|[Ww]egen|[Aa]ufgrund|[Tt]rotz|[Nn]ach|[Bb]ei) de[sm] [A-ZÄÖÜ][a-zäöüß]+ens? (?:de[sr]|von|eine[sr])\b"#
);

crate::re!(ZU_VERB, r#"\bzu [a-zäöüß]+n\b"#);

fn passiv(text: &str) -> usize {
    // "Es wird wichtiger, die Kosten zu berücksichtigen": Hinter "zu" steht kein Partizip.
    if PARTIZIP.is_match(&ZU_VERB.sub(text, "")) {
        PASSIV_WIRD.count(text)
    } else {
        0
    }
}

/// Wie weit eine Fassung nach Mensch klingt, kleiner ist besser: wenig Passiv, wenig Nominalstil, eigene Wörter statt
/// bloß umgestellter. Entscheidet nur zwischen Fassungen, die inhaltlich schon bestanden haben.
fn stil(alt: &str, neu: &str) -> usize {
    let klein =
        |t: &str| -> Vec<String> { woerter(t).into_iter().map(|(w, _)| py::lower(&w)).collect() };
    let (w_alt, w_neu) = (klein(alt), klein(neu));
    let gleich = w_neu.iter().filter(|w| w_alt.contains(w)).count();
    // Menschliche Sätze ähneln der KI-Fassung daneben im Schnitt zu 62 %, nur jeder fünfzigste zu mehr als 80 %.
    let nah = (10.0 * crate::difflib::str_ratio(alt, neu)) as usize;
    4 * passiv(neu) + 2 * NOMINAL.count(neu) + 6 * gleich / w_neu.len().max(1) + nah
}

/// Dieselben Wörter in anderer Reihenfolge. Das klingt nicht anders als vorher.
fn nur_umgestellt(alt: &str, neu: &str) -> bool {
    let sortiert = |t: &str| {
        let mut w: Vec<String> = woerter(t).into_iter().map(|(w, _)| py::lower(&w)).collect();
        w.sort();
        w
    };
    sortiert(alt) == sortiert(neu)
}

/// Was an einer Antwort nicht passt, und falls sie trotzdem brauchbar ist: ihre Punkte und ob sie als fertig zählt.
/// Bloß umgestellte Sätze und solche mit mehr Passiv zählen nicht als fertig.
fn bewerte(absatz: &str, satz: &str, antwort: &str) -> (Vec<String>, Option<(usize, bool)>) {
    let mut hinweise = abweichungen(absatz, satz, antwort);
    hinweise.extend(treu::verfaelscht(satz, antwort));
    if !hinweise.is_empty() {
        return (hinweise, None);
    }
    let mut fertig = true;
    // "Die Wartung erfolgt" → "Die Maschinen werden gewartet" ist trotz Passiv der bessere Satz.
    if passiv(antwort) > passiv(satz) && !NUR_ERFOLGT.is_match(satz) {
        hinweise.push("Schreib den Satz aktiv, nicht im Passiv.".into());
        // "Je größer …, desto mehr kann übertragen werden" ist trotzdem lebendiger als "ermöglicht die Übertragung".
        // "bei der Einbindung" → "wenn sie eingebunden werden": Aus einem Nomen auf -ung wurde ein Verb.
        // "lässt sich senken" → "kann gesenkt werden" ist dasselbe Passiv in anderer Form.
        if !antwort.starts_with("Je ")
            && !LAESST_SICH.is_match(satz)
            && NOMINAL.count(antwort) >= NOMINAL.count(satz)
        {
            return (hinweise, None);
        }
        fertig = false;
    }
    // "musste erweitert werden" → "verlangte eine Erweiterung": richtig, klingt aber mehr nach KI als vorher.
    if NOMINAL.count(antwort) > NOMINAL.count(satz) {
        hinweise.push("Schreib Verben statt Nomen auf -ung.".into());
        fertig = false;
    } else if WAEHREND_DES_TUNS.is_match(antwort) && !WAEHREND_DES_TUNS.is_match(satz) {
        hinweise.push("Mach aus dem Verb kein Nomen.".into());
        fertig = false;
    }
    if nur_umgestellt(satz, antwort) {
        hinweise.push(
            "Nur die Reihenfolge war neu. Nimm auch ein anderes Verb und andere kleine Wörter."
                .into(),
        );
        fertig = false;
    }
    let issues = sentence_issues(satz, antwort);
    if !issues.woertlich.is_empty() {
        hinweise.push("Der Satz war fast wie zuvor.".into());
    }
    if !issues.floskel.is_empty() {
        hinweise.push(format!("Vermeide: {}.", issues.floskel.join(", ")));
        // Mit einer Floskel, die vorher nicht da war, wäre der Satz schlechter als der alte.
        let vorher = sentence_issues(satz, satz).floskel;
        if issues.floskel.iter().any(|f| !vorher.contains(f)) {
            return (hinweise, None);
        }
    }
    let p = punkte(satz, antwort);
    (hinweise, Some((p, fertig && p == 0)))
}

/// Bis zu [`VERSUCHE`] Anläufe für einen Satz.
fn schreibe_satz(
    run: &mut Run,
    absatz: &str,
    satz: &str,
    mapping: &Mapping,
    style: &str,
    vorbild: &[String],
    avoid: &[String],
) -> Result<(Vec<Fassung>, usize), ModelError> {
    let eigene = eigene_zeichen(satz, mapping);
    let mut hinweise: Vec<String> = Vec::new();
    let mut gut: Vec<Fassung> = Vec::new();
    let mut versuche = 0;
    let mut fertige = 0;
    let mut gesehen: Vec<String> = Vec::new();
    let mut wiederholt = 0;
    // Fällt dem Modell nur noch dasselbe ein, bringen weitere Versuche nichts. Dann hilft das Prüfmodell mehr.
    while versuche < VERSUCHE && fertige < FASSUNGEN && wiederholt < WIEDERHOLUNGEN {
        let msgs = if versuche % 2 == 0 {
            anfrage_bauplan(satz, &eigene, style, vorbild, avoid)
        } else {
            anfrage_kurz(satz, &eigene, style, &hinweise)
        };
        versuche += 1;
        let antwort = aufraeumen(&run.chat(&msgs)?, satz, absatz, mapping);
        wiederholt += usize::from(gesehen.contains(&antwort));
        gesehen.push(antwort.clone());
        let (h, urteil) = bewerte(absatz, satz, &antwort);
        hinweise = h;
        if let Some((p, fertig)) = urteil {
            if gut.iter().all(|(_, g)| *g != antwort) {
                // Eine eigenständige Fassung reicht, mehr Versuche kosten nur Zeit.
                let eigen = fertig && !zu_nah(satz, &antwort);
                fertige += usize::from(fertig);
                gut.push((p, antwort));
                if eigen {
                    break;
                }
            }
        }
    }
    gut.sort_by_key(|(p, g)| (*p, zu_nah(satz, g), stil(satz, g)));
    Ok((gut, versuche - 1))
}

// Vier Fassungen auf einmal: Einzeln gefragt, gibt gemma3 ohne Zufall immer wieder fast denselben Satz.
const VIER_FASSUNGEN: &str = "Du formulierst einzelne deutsche Sätze um, so wie ein Student sie in seiner Arbeit selbst \
schreiben würde: einfache Verben (\"hat\" statt \"weist auf\"), aktiv statt passiv, keine Floskeln, ohne \"man\" und ohne \"wir\". Inhalt, Zahlen, \
Fachwörter, Aufzählungen, Einschränkungen (kann, oft, insbesondere) und Zeichen wie ⟦Qa⟧ bleiben genau erhalten. Du fügst \
nichts hinzu und lässt nichts weg. Du schreibst immer vier verschiedene Fassungen, jede in eine eigene Zeile, nummeriert, \
ohne Kommentar.

Beispiel:
Satz: Die Übertragung der Bewegung auf den Mahlstein erfolgt über einen Hanfgurt ⟦Qa⟧.
1. Ein Hanfgurt überträgt die Bewegung auf den Mahlstein ⟦Qa⟧.
2. Auf den Mahlstein kommt die Bewegung über einen Hanfgurt ⟦Qa⟧.
3. Der Mahlstein bewegt sich, weil ihn ein Hanfgurt antreibt ⟦Qa⟧.
4. Für die Bewegung des Mahlsteins sorgt ein Hanfgurt ⟦Qa⟧.";

/// So oft fragt [`zweiter_anlauf`] nach vier Fassungen.
const RUNDEN: usize = 2;
/// Bei Sätzen, die schon in der Vorlage nach KI klingen. Sie stehen zu lassen, fällt am meisten auf.
const RUNDEN_KI: usize = 3;
/// Ab so vielen Wörtern kostet jede weitere Runde viel Zeit und bringt fast nie etwas, etwa bei langen Aufzählungen.
const LANGER_SATZ: usize = 35;

/// Passiv mit Hauptwörtern statt Verben ("Durch die Nutzung von … wird … ermöglicht") oder eine bekannte Floskel.
fn klingt_nach_ki(satz: &str) -> bool {
    passiv(satz) > 0 && NOMINAL.is_match(satz) || !sentence_issues(satz, satz).floskel.is_empty()
}

/// Ab dieser Ähnlichkeit zum alten Satz sucht [`zweiter_anlauf`] noch eine eigenständigere Fassung. Menschliche Sätze
/// ähneln der KI-Fassung daneben im Schnitt zu 62 %.
const ZU_NAH: f64 = 0.72;
/// So viel weiter weg muss sie dann mindestens sein, sonst bleibt die erste.
const LOHNT_SICH: f64 = 0.05;
/// Ist eine Fassung so eigenständig wie ein menschlicher Satz, braucht es die übrigen der vier nicht mehr.
const EIGENSTAENDIG: f64 = 0.65;

/// Steht im neuen Satz fast dasselbe wie im alten?
fn kaum_veraendert(alt: &str, neu: &str) -> bool {
    punkte(alt, neu) > 0 || nur_umgestellt(alt, neu)
}

/// Klingt der neue Satz noch zu sehr nach dem alten?
fn zu_nah(alt: &str, neu: &str) -> bool {
    kaum_veraendert(alt, neu) || crate::difflib::str_ratio(alt, neu) >= ZU_NAH
}

crate::re!(NUMMER, r#"^\s*[1-9][.)]\s+"#);
crate::re!(MAN, r#"\b(?:[Mm]an|[Ww]ir)\b"#);

/// Kleine Wörter und Eigenschaftswörter, die gemma3 beim Umschreiben gern verliert ("kann", "außerdem", "wesentlich").
/// Fachwörter behält es von selbst.
fn darf_nicht_fehlen(alt: &str) -> Vec<String> {
    let eigen = eigenschaften(alt);
    let mut out = Vec::new();
    for (wort, _) in woerter(alt) {
        let low = py::lower(&wort);
        let w = low.as_str();
        if w == "hinaus" {
            if !UEBER_HINAUS.is_match(alt) || alt.to_lowercase().contains("darüber hinaus") {
                out.push("außerdem".to_string());
            }
        } else if eigen.contains(&low)
            || DAZU_KOMMT.contains(&w)
            || GEWICHTIG.iter().any(|(_, g)| g.contains(&w))
            || HEDGE_GROUPS.iter().any(|(_, g)| g.contains(&w))
            || MENGE.iter().any(|g| g.contains(&w))
            || low.starts_with("andere")
            || low.starts_with("beispiel")
        {
            out.push(match w {
                "allgemeinen" => "im Allgemeinen".to_string(),
                "regel" => "in der Regel".to_string(),
                "allem" => "vor allem".to_string(),
                "beispiel" => "Beispiel".to_string(),
                _ => low,
            });
        }
    }
    py::unique(out)
}

/// Dem schreibenden Modell ist nichts Brauchbares eingefallen: Dann versucht es das Prüfmodell, das ohnehin geladen ist.
/// Für seine Sätze gelten dieselben Regeln und Noten. `jetzt` ist der Satz, der sonst im Text stünde.
fn zweiter_anlauf(
    run: &mut Run,
    absatz: &Absatz,
    alt: &str,
    jetzt: &str,
    davor: &[String],
) -> Result<(Option<String>, usize), ModelError> {
    let pflicht = darf_nicht_fehlen(alt);
    let auftrag = if pflicht.is_empty() {
        format!("Satz: {alt}")
    } else {
        format!(
            "Satz: {alt}\nIn jeder Fassung muss vorkommen, wörtlich oder gleichwertig: {}",
            pflicht.join(", ")
        )
    };
    let mut msgs = vec![
        Msg::new("system", VIER_FASSUNGEN),
        Msg::new("user", auftrag),
    ];
    let mut reserve: Vec<Fassung> = Vec::new();
    // Ist der Satz schon brauchbar, lohnt sich nur eine Fassung, die deutlich eigenständiger ist.
    let brauchbar = !kaum_veraendert(alt, jetzt);
    let grenze = if brauchbar {
        crate::difflib::str_ratio(alt, jetzt) - LOHNT_SICH
    } else {
        f64::INFINITY
    };
    let runden = if brauchbar || wc(alt) > LANGER_SATZ {
        1
    } else if klingt_nach_ki(alt) {
        RUNDEN_KI
    } else {
        RUNDEN
    };
    for runde in 0..runden {
        // Das Schreiben dauert am längsten. Nach einer eigenständigen oder zwei guten Fassungen ist deshalb Schluss.
        let mut gute = 0;
        let mut zuletzt = String::new();
        let antwort = run.pruefen_bis(&msgs, &mut |bisher| {
            let zeile = bisher.lines().last().unwrap_or("");
            // Nach einer Leerzeile ist die letzte Zeile noch dieselbe.
            if !NUMMER.is_match(zeile) || zeile == zuletzt {
                return false;
            }
            zuletzt = zeile.to_string();
            let fassung = aufraeumen(&NUMMER.sub(zeile, ""), alt, &absatz.masked, &absatz.mapping);
            let naehe = crate::difflib::str_ratio(alt, &fassung);
            if MAN.is_match(&fassung) && !MAN.is_match(alt)
                || naehe > grenze
                || !matches!(bewerte(&absatz.masked, alt, &fassung).1, Some((_, true)))
            {
                return false;
            }
            gute += 1;
            gute == 2 || naehe <= EIGENSTAENDIG
        })?;
        let mut gut: Vec<Fassung> = Vec::new();
        let mut maengel: Vec<String> = Vec::new();
        for zeile in antwort.lines().filter(|z| NUMMER.is_match(z)) {
            let fassung = aufraeumen(&NUMMER.sub(zeile, ""), alt, &absatz.masked, &absatz.mapping);
            let (hinweise, urteil) = bewerte(&absatz.masked, alt, &fassung);
            maengel.extend(hinweise);
            if MAN.is_match(&fassung) && !MAN.is_match(alt)
                || crate::difflib::str_ratio(alt, &fassung) > grenze
            {
                continue;
            }
            match urteil {
                Some((_, true)) => gut.push((stil(alt, &fassung), fassung)),
                // Ein anderes Verb in einem kurzen Satz ist immer noch besser als gar nichts Neues.
                Some(_) if fassung != alt && !nur_umgestellt(alt, &fassung) => {
                    reserve.push((stil(alt, &fassung), fassung));
                }
                _ => {}
            }
        }
        gut.sort_by_key(|(p, _)| *p);
        let auswahl = Satz {
            alt: alt.to_string(),
            fest: false,
            fassungen: gut.into_iter().map(|(_, f)| (0, f)).collect(),
        };
        let (text, _) = pruefe_satz(run, absatz, &auswahl, davor, false)?;
        if text != alt {
            return Ok((Some(text), runde));
        }
        msgs.push(Msg::new("assistant", antwort));
        msgs.push(Msg::new(
            "user",
            format!(
                "Davon passt noch keine. Daran lag es:\n- {}\nSchreib vier andere Fassungen desselben Satzes.",
                py::unique(maengel).join("\n- ")
            ),
        ));
    }
    if jetzt == alt || nur_umgestellt(alt, jetzt) {
        reserve.sort_by_key(|(p, _)| *p);
        for (_, fassung) in reserve.iter().take(3) {
            if let Some((1, text)) = pruefe_fassung(run, absatz, alt, fassung, false)? {
                return Ok((Some(text), runden));
            }
        }
    }
    Ok((None, runden))
}

const KORREKTOR: &str = "Du bist Korrektor. Du verbesserst in einem deutschen Satz nur Fehler in Rechtschreibung, Grammatik \
und Zeichensetzung: fehlende Artikel, falsche Endungen, Einzahl statt Mehrzahl, fehlende Kommas, falsche Verben. Wörter, Reihenfolge und Stil \
bleiben sonst gleich, Zeichen wie ⟦Qa⟧ auch. Ist der Satz richtig, gibst du ihn unverändert zurück. Du gibst nur den \
Satz aus.";

// Ein einfaches "Sagt B dasselbe wie A?" bejaht gemma3 fast immer. Eine Note unterscheidet viel besser. Ohne die
// Beispiele fielen von 46 guten Fassungen 8 durch, mit ihnen 1 (von 22 schlechten erkennt sie 13 statt 14).
const NOTE: &str = "Du bist ein strenger Lektor. Satz B soll Satz A ersetzen. Gib B eine Note von 1 bis 5: 1 = sagt genau \
dasselbe und ist einwandfreies Deutsch, 3 = kleine Verschiebung oder holprig, 5 = sagt etwas anderes oder ist falsches \
Deutsch. Synonyme und andere Reihenfolge sind kein Fehler. Antworte nur mit der Zahl.

Beispiele:
Satz A: Die Pumpe wird durch einen Motor angetrieben.
Satz B: Ein Motor treibt die Pumpe an.
Antwort: 1
Satz A: Die Pumpe wird durch einen Motor angetrieben.
Satz B: Die Pumpe treibt einen Motor an.
Antwort: 5
Satz A: Ein stabiler Druck muss sichergestellt werden.
Satz B: Es muss ein stabiler Druck sichergestellt sein.
Antwort: 1
Satz A: Ein stabiler Druck muss sichergestellt werden.
Satz B: Ein stabiler Druck muss auf sichergestellt werden.
Antwort: 5";

/// Schlechtere Fassungen fallen durch.
const SCHLECHTESTE_NOTE: u32 = 2;

crate::re!(
    NUR_URTEIL,
    r#"^\W*(?:Dieser|Der) Satz ist (?:\w+ )?(?:richtig|korrekt|fehlerfrei|in Ordnung)\W*$"#
);
crate::re!(NOTE_VORN, r#"^\W*(?:Note\W*)?([1-5])(?!\d)"#, i);

/// Liest die Note. Antwortet das Modell mit etwas anderem als einer Zahl, zählt das als schlechteste Note.
fn note_aus(urteil: &str) -> u32 {
    NOTE_VORN
        .search(urteil)
        .and_then(|m| m.g(1).parse().ok())
        .unwrap_or(5)
}

/// Korrigiert eine Fassung und benotet sie. `None`: Nach der Korrektur stimmt der Inhalt nicht mehr, oder die Note ist
/// zu schlecht. Seine eigenen Sätze muss das Prüfmodell nicht noch einmal korrigieren (`korrigieren` = false).
fn pruefe_fassung(
    run: &mut Run,
    absatz: &Absatz,
    alt: &str,
    fassung: &str,
    korrigieren: bool,
) -> Result<Option<(u32, String)>, ModelError> {
    let mut sauber = fassung.to_string();
    if korrigieren {
        let antwort = run.pruefen(&[
            Msg::new("system", KORREKTOR),
            Msg::new("user", format!("Satz: {fassung}")),
        ])?;
        // Statt den richtigen Satz zu wiederholen, sagt gemma3 manchmal nur, dass er stimmt.
        if !NUR_URTEIL.is_match(&antwort) {
            sauber = aufraeumen(&antwort, alt, &absatz.masked, &absatz.mapping);
        }
    }
    let mut ab = abweichungen(&absatz.masked, alt, &sauber);
    ab.extend(treu::verfaelscht(alt, &sauber));
    if !ab.is_empty() {
        return Ok(None);
    }
    let urteil = run.pruefen(&[
        Msg::new("system", NOTE),
        Msg::new("user", format!("Satz A: {alt}\nSatz B: {sauber}")),
    ])?;
    let note = note_aus(&urteil);
    Ok((1..=SCHLECHTESTE_NOTE)
        .contains(&note)
        .then_some((note, sauber)))
}

/// Die ersten zwei Wörter, klein geschrieben.
fn anfang(satz: &str) -> String {
    let w: Vec<String> = woerter(satz)
        .into_iter()
        .take(2)
        .map(|(w, _)| py::lower(&w))
        .collect();
    w.join(" ")
}

/// Nimmt die Fassung mit der besten Note. Fassungen, die sich kaum vom alten Satz unterscheiden, kommen erst dran, wenn
/// sonst keine besteht, und zuletzt bleibt der alte Satz.
/// `davor` sind die Sätze, die im neuen Absatz schon stehen: Fassungen, die wie einer davon anfangen, kommen nach hinten.
fn pruefe_satz(
    run: &mut Run,
    absatz: &Absatz,
    satz: &Satz,
    davor: &[String],
    korrigieren: bool,
) -> Result<(String, usize), ModelError> {
    let anfaenge: Vec<String> = davor.iter().rev().take(3).map(|s| anfang(s)).collect();
    let frische = |(p, f): &Fassung| *p == 0 && !anfaenge.contains(&anfang(f));
    let mut mehr = 0;
    for frisch in [true, false] {
        let mut beste: Option<(u32, String)> = None;
        for (_, fassung) in satz.fassungen.iter().filter(|f| frische(f) == frisch) {
            if let Some((note, text)) =
                pruefe_fassung(run, absatz, &satz.alt, fassung, korrigieren)?
            {
                if beste.as_ref().is_none_or(|(b, _)| note < *b) {
                    beste = Some((note, text));
                }
                if note == 1 {
                    break;
                }
            }
            mehr += 1;
        }
        if let Some((_, text)) = beste {
            return Ok((text, mehr));
        }
    }
    Ok((satz.alt.clone(), mehr))
}

/// Ergebnis für einen Absatz: neuer Text, Nachbesserungen, Einschränkungen, die bleiben sollten.
pub type Fertig = (String, usize, Vec<String>);

/// Setzt Zitate und Quellen wieder ein, die zuletzt versiegelten zuerst: Eine Quelle kann ein Zitat enthalten
/// ("(Koch, "Bühnentechnik", 1993)"), nie umgekehrt.
fn einsetzen(text: &str, mapping: &Mapping) -> String {
    mapping
        .iter()
        .rev()
        .fold(text.to_string(), |t, (zeichen, original)| {
            t.replace(zeichen.as_str(), original)
        })
}

/// So viele Sätze hintereinander dürfen am Modell scheitern, bevor der Lauf abbricht.
const FEHLER_AM_STUECK: usize = 3;

/// Ein einzelner Fehler (Zeitüberschreitung, Aussetzer) soll nicht den ganzen Text kosten: Der Satz bleibt dann alt.
#[derive(Default)]
struct Pannen {
    am_stueck: usize,
    gelungen: usize,
    letzter: Option<String>,
}

impl Pannen {
    fn auffangen<T>(&mut self, ergebnis: Result<T, ModelError>) -> Result<Option<T>, ModelError> {
        match ergebnis {
            Ok(wert) => {
                self.am_stueck = 0;
                self.gelungen += 1;
                Ok(Some(wert))
            }
            Err(ModelError::Failed(m)) => {
                self.am_stueck += 1;
                if self.am_stueck >= FEHLER_AM_STUECK {
                    return Err(ModelError::Failed(m));
                }
                self.letzter = Some(m);
                Ok(None)
            }
            Err(ModelError::Cancelled) => Err(ModelError::Cancelled),
        }
    }

    /// Hat kein einziger Satz geklappt, ist das ein Fehler und kein fertiger Text.
    fn abschluss(&mut self) -> Result<(), ModelError> {
        match self.letzter.take() {
            Some(m) if self.gelungen == 0 => Err(ModelError::Failed(m)),
            _ => {
                *self = Pannen::default();
                Ok(())
            }
        }
    }
}

/// Je Absatz, welche Sätze umgebaut sind und was jetzt dort steht.
type Umbauten = Vec<Vec<(std::ops::Range<usize>, String)>>;

/// Baut um, was sich umbauen lässt. Der Rest geht danach Satz für Satz durch beide Modelle.
fn umbau_aller(
    run: &mut Run,
    paras: &[&str],
    pannen: &mut Pannen,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Umbauten, ModelError> {
    let mut out = Vec::new();
    for (nr, para) in paras.iter().enumerate() {
        progress(nr + 1, paras.len());
        let (masked, mapping) = protect(para);
        set_context(mapping.clone(), author_names(para));
        let _guard = ContextGuard;
        let alte = saetze(&masked);
        let bleibt = unversiegelt(&alte);
        let alle: Vec<(String, bool)> = alte
            .into_iter()
            .zip(bleibt)
            .map(|(s, b)| {
                let fest = b || wc(&TOKEN.sub(&s, "")) < 5;
                (s, fest)
            })
            .collect();
        let mut fertig: Vec<(std::ops::Range<usize>, String)> = Vec::new();
        let mut davor: Vec<String> = Vec::new();
        for bereich in umbau::einheiten(&alle) {
            let teil: Vec<&str> = alle[bereich.clone()]
                .iter()
                .map(|(s, _)| s.as_str())
                .collect();
            protokoll(|| format!("\nALT {}", teil.join(" ")));
            let versuch = umbau::umbauen(run, &masked, &mapping, &teil, &davor);
            if let Some(Some(neu)) = pannen.auffangen(versuch)? {
                davor.extend(saetze(&neu));
                fertig.push((bereich, neu));
            }
        }
        out.push(fertig);
    }
    Ok(out)
}

/// Schreibt Absätze Satz für Satz um: erst alle Sätze mit dem gewählten Modell, dann alle Prüfungen mit dem Prüfmodell.
/// Davor baut das Prüfmodell um, was sich umbauen lässt. So muss Ollama die Modelle nur zweimal wechseln. `progress` zählt
/// alle drei Durchgänge weiter: Der zweite beginnt bei `total + 1`, der dritte bei `2 * total + 1`.
pub fn rewrite_all(
    run: &mut Run,
    paras: &[&str],
    style: &str,
    pool: &[PoolEntry],
    avoid: &[String],
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Vec<Fertig>, ModelError> {
    let strict = style == "Akademisch";
    let mut avoid = avoid.to_vec();
    let mut extra = vec![0; paras.len()];
    let mut entwuerfe = Vec::new();
    let mut pannen = Pannen::default();
    // Quellen oder wörtliche Zitate heißen: eine Arbeit, in der jede Aussage zählt.
    treu::setze_streng(paras.iter().any(|p| {
        let (m, _) = protect(p);
        m.contains("⟦Q") || m.contains("⟦Z")
    }));
    let umbauten = umbau_aller(run, paras, &mut pannen, progress)?;
    for (nr, para) in paras.iter().enumerate() {
        progress(paras.len() + nr + 1, paras.len());
        let (masked, mapping) = protect(para);
        let namen = author_names(para);
        set_context(mapping.clone(), namen.clone());
        let _guard = ContextGuard;
        // Ein menschlicher Absatz als Hörprobe, für alle Sätze derselbe. Ohne Stilvorlagen keiner.
        let (_, vorbild) = match run.index.clone() {
            Some(index) => {
                crate::korpus::sentence_plan_similar(&masked, pool, &index, &mut run.rng, strict)
            }
            None => sentence_plan(&masked, pool, &mut run.rng, strict),
        };
        let vorbild: Vec<String> = Some(vorbild)
            .filter(|v| !v.is_empty())
            .into_iter()
            .collect();
        let mut fertige = Vec::new();
        let alte = saetze(&masked);
        let bleibt = unversiegelt(&alte);
        for (i, (alt, bleibt)) in alte.into_iter().zip(bleibt).enumerate() {
            let mut fassungen = Vec::new();
            let fest = bleibt || wc(&TOKEN.sub(&alt, "")) < 5;
            if !fest && !umbauten[nr].iter().any(|(r, _)| r.contains(&i)) {
                let versuch = schreibe_satz(run, &masked, &alt, &mapping, style, &vorbild, &avoid);
                let (f, mehr) = pannen.auffangen(versuch)?.unwrap_or_default();
                extra[nr] += mehr;
                for h in f.first().map(|(_, s)| habits(s)).unwrap_or_default() {
                    if !avoid.contains(&h) {
                        avoid.push(h);
                    }
                }
                fassungen = f;
            }
            fertige.push(Satz {
                alt,
                fest,
                fassungen,
            });
        }
        entwuerfe.push(Absatz {
            masked,
            mapping,
            namen,
            saetze: fertige,
        });
    }
    pannen.abschluss()?;

    let mut out = Vec::new();
    for (nr, absatz) in entwuerfe.iter().enumerate() {
        progress(2 * paras.len() + nr + 1, paras.len());
        set_context(absatz.mapping.clone(), absatz.namen.clone());
        let _guard = ContextGuard;
        let mut teile: Vec<String> = Vec::new();
        for (i, satz) in absatz.saetze.iter().enumerate() {
            if let Some((bereich, neu)) = umbauten[nr].iter().find(|(r, _)| r.contains(&i)) {
                if i == bereich.start {
                    teile.push(neu.clone());
                }
                continue;
            }
            // Um ein wörtliches Zitat herum rät das Prüfmodell zu oft falsch.
            let darf = !satz.fest && !satz.alt.contains("⟦Z");
            let mut s = satz.alt.clone();
            // Ist schon der Entwurf zu nah am alten Satz, kommt gleich der zweite Anlauf. Den Entwurf zu prüfen, lohnt
            // sich erst, wenn der nichts bringt.
            let entwurf = satz.fassungen.first().map(|(_, f)| f);
            if let Some(entwurf) = entwurf.filter(|f| darf && zu_nah(&satz.alt, f)) {
                let versuch = zweiter_anlauf(run, absatz, &satz.alt, entwurf, &teile);
                if let Some((Some(neu), mehr)) = pannen.auffangen(versuch)? {
                    extra[nr] += mehr;
                    teile.push(neu);
                    continue;
                }
            }
            if entwurf.is_some() {
                let versuch = pruefe_satz(run, absatz, satz, &teile, true);
                if let Some((neu, mehr)) = pannen.auffangen(versuch)? {
                    extra[nr] += mehr;
                    s = neu;
                }
            }
            // Der erste Aufruf oben hat bei einem brauchbaren Entwurf nur nach noch eigenständigeren Fassungen gesucht.
            let offen = match entwurf {
                Some(e) if zu_nah(&satz.alt, e) => s == satz.alt && !kaum_veraendert(&satz.alt, e),
                _ => zu_nah(&satz.alt, &s),
            };
            if darf && offen {
                let versuch = zweiter_anlauf(run, absatz, &satz.alt, &s, &teile);
                if let Some((neu, mehr)) = pannen.auffangen(versuch)? {
                    extra[nr] += mehr;
                    s = neu.unwrap_or(s);
                }
            }
            teile.push(s);
        }
        let qualifiers = extract_qualifiers(&absatz.masked);
        let mut text = fix_nested_citations(&einsetzen(&teile.join(" "), &absatz.mapping));
        if text.contains('⟦') && !paras[nr].contains('⟦') {
            text = paras[nr].to_string(); // Ein Platzhalter ist übrig: lieber den alten Absatz als ein Loch im Text.
        }
        out.push((
            text,
            extra[nr],
            qualifiers
                .iter()
                .map(|q| einsetzen(q, &absatz.mapping))
                .collect(),
        ));
    }
    pannen.abschluss()?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mt::PyRandom;
    use crate::pipeline::Model;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    const RIEMEN: &str =
        "Die Bewegung wird über einen Hanfgurt oder eine Schnur auf den Mahlstein übertragen.";

    fn ok(alt: &str, neu: &str) {
        let a = abweichungen(alt, alt, neu);
        assert!(a.is_empty(), "{neu}\n{a:?}");
    }

    fn schlecht(alt: &str, neu: &str, grund: &str) {
        let a = abweichungen(alt, alt, neu).join(" | ");
        assert!(a.contains(grund), "{neu}\n{a}");
    }

    #[test]
    fn gleicher_inhalt_geht_durch() {
        ok(
            RIEMEN,
            "Ein Hanfgurt oder eine Schnur überträgt die Bewegung auf den Mahlstein.",
        );
        ok(
            "Durch die Drehung der Welle bewegt sich die ganze Mühle.",
            "Die ganze Mühle bewegt sich, indem sich die Welle dreht.",
        );
        ok(
            "Der Ring dichtet hohe Drücke zwischen den stehenden und drehenden Bauteilen ab.",
            "Zwischen den stehenden und drehenden Teilen dichtet der Ring hohe Drücke ab.",
        );
    }

    #[test]
    fn leerer_vorspann_darf_weg() {
        let alt = "Zusammenfassend lässt sich sagen, dass elektrische Antriebe die alte Mühle ersetzt haben.";
        ok(alt, "Elektrische Antriebe haben die alte Mühle ersetzt.");
        ok(
            alt,
            "Zusammenfassend haben elektrische Antriebe die alte Mühle ersetzt.",
        );
        schlecht(
            alt,
            "Zusammenfassend lässt sich die alte Mühle sagen.",
            "fehlt",
        );
        ok(
            "Die vorliegende Arbeit beschäftigt sich mit der Entwicklung der Mühle.",
            "Diese Arbeit untersucht die Entwicklung der Mühle.",
        );
    }

    #[test]
    fn hier_und_erlaubt_sind_erlaubt() {
        ok(
            "Der Stein ist bei diesem System über eine Rolle mit dem Rad verbunden.",
            "Der Stein ist hier über eine Rolle mit dem Rad verbunden.",
        );
        ok(
            "Dieses System ermöglicht eine einfache Übertragung der Bewegung.",
            "Dieses System erlaubt eine einfache Übertragung der Bewegung.",
        );
    }

    #[test]
    fn das_pruefmodell_springt_ein() {
        /// Findet jede Fassung gut und kann selbst schreiben.
        struct Zweiter;
        impl Model for Zweiter {
            fn chat(&mut self, _: &[Msg]) -> Result<String, ModelError> {
                unreachable!()
            }
            fn pruefen(&mut self, msgs: &[Msg]) -> Result<String, ModelError> {
                let frage = &msgs[1].content;
                Ok(match frage.strip_prefix("Satz: ") {
                    Some(satz) if msgs[0].content == KORREKTOR => satz.to_string(),
                    _ if frage.starts_with("Satz A") => "1".into(),
                    _ => {
                        "1. Der Mahlstein ist rund.\n2. Ein Hanfgurt oder eine Schnur überträgt die Bewegung auf den Mahlstein."
                            .into()
                    }
                })
            }
        }
        // Dem ersten Modell fällt nichts ein, was die Regeln übersteht.
        let mut m = Antworten(vec!["Der Mahlstein ist rund."], 0, "1");
        let mut zweiter = Zweiter;
        let mut run = Run {
            model: &mut m,
            rng: PyRandom::new(1),
            cancel: Arc::new(AtomicBool::new(false)),
            index: None,
            satzweise: true,
            pruefer: Some(&mut zweiter),
        };
        let out = rewrite_all(&mut run, &[RIEMEN], "Akademisch", &[], &[], &mut |_, _| {}).unwrap();
        assert!(out[0].0.starts_with("Ein Hanfgurt"), "{}", out[0].0);
    }

    #[test]
    fn gleichwertige_woerter_gehen_durch() {
        ok(
            "Vergleichbare Pumpen werden häufig in Brunnen und alten Wassermühlen eingesetzt.",
            "Ähnliche Pumpen findet man oft in Brunnen und alten Wassermühlen.",
        );
        ok(
            "Die Auswahl eines geeigneten Mehls ist hier erforderlich.",
            "Notwendig ist hier die Wahl eines passenden Mehls.",
        );
        ok(
            "Die Geschwindigkeit kann stufenlos geregelt werden.",
            "Die Geschwindigkeit lässt sich stufenlos regeln.",
        );
        schlecht(
            "Das Rad dreht sich um die zentrale Achse.",
            "Das Rad dreht sich um die vertikale Achse.",
            "zentrale",
        );
        schlecht(
            "Der Motor ist mit dem Antriebsmechanismus verbunden.",
            "Der Motor ist mit dem Antrieb verbunden.",
            "Antriebsmechanismus",
        );
        schlecht(
            "Die Bühne wird von Hand bewegt.",
            "Die Bühne wird elektrisch bewegt.",
            "Hand",
        );
    }

    #[test]
    fn kleine_woerter_mit_grosser_wirkung() {
        schlecht(
            "Für kleine Lasten ist nicht zwingend ein Motor erforderlich.",
            "Für kleine Lasten ist kein Motor nötig.",
            "zwingend",
        );
        schlecht(
            "Ein wesentlicher Vorteil ist die einfache Wartung.",
            "Ein weiterer Vorteil ist die einfache Wartung.",
            "weitere",
        );
        schlecht(
            "Die Kraft hängt vom Gewicht des Wagens ab.",
            "Die maximale Kraft hängt vom Gewicht des Wagens ab.",
            "maximal",
        );
        schlecht(
            "Zudem ist der Aufbau leise und braucht wenig Platz.",
            "Zudem ist der Aufbau leise und braucht zudem wenig Platz.",
            "doppelt",
        );
        schlecht(
            "Bei einer Bremsung entsteht im Lager Wärme.",
            "Bei Bremsung entsteht im Lager Wärme.",
            "Artikel",
        );
    }

    #[test]
    fn sinn_darf_sich_nicht_drehen() {
        for (alt, neu, grund) in [
            (
                "Mit der Last steigt der Verschleiß des Lagers.",
                "Der Verschleiß des Lagers sinkt mit der Last.",
                "umgedreht",
            ),
            (
                "Das Gitter verhindert Unfälle auf der Bühne.",
                "Unfälle auf der Bühne fördert das Gitter.",
                "umgedreht",
            ),
            (
                "Vor 1900 war die Technik selten.",
                "Die Technik war nach 1900 selten.",
                "umgedreht",
            ),
            (
                "Das Podest trägt 500 kg Last.",
                "500 t Last trägt das Podest.",
                "Zahl 500",
            ),
            (
                "Der Spalt ist 5 mm breit.",
                "Eine Breite von 5 cm hat der Spalt.",
                "Zahl 5",
            ),
            (
                "Die Bühne ist 5 m breit und trägt 7 t.",
                "7 m breit ist die Bühne und trägt 5 t.",
                "Zahl",
            ),
            (
                "Dieses Lager ist für hohe Lasten geeignet.",
                "Für hohe Lasten ist dieses Lager ungeeignet.",
                "un-",
            ),
            (
                "Nicht der Motor, sondern die Kette überträgt die Kraft.",
                "Die Kraft überträgt nicht die Kette, sondern der Motor.",
                "sondern",
            ),
            (
                "Viele Theater nutzen eine Drehbühne.",
                "Eine Drehbühne nutzen alle Theater.",
                "alle",
            ),
            (
                "Viele Theater nutzen eine Drehbühne.",
                "Eine Drehbühne nutzen einige Theater.",
                "Menge",
            ),
            (
                "Warum dreht sich die Bühne so langsam?",
                "Die Bühne dreht sich so langsam.",
                "Frage",
            ),
            (
                "Das Lager biete genug Platz für die Kabel.",
                "Genug Platz für die Kabel bietet das Lager.",
                "Konjunktiv",
            ),
            (
                "Die Bühne dreht sich um die Achse.¹",
                "Um die Achse dreht sich die Bühne.",
                "hochgestellt",
            ),
            (
                "Die Kette ist stabil ⟦Qa⟧, der Riemen ist leise ⟦Qb⟧.",
                "Die Kette ist stabil ⟦Qb⟧, der Riemen ist leise ⟦Qa⟧.",
                "Reihenfolge",
            ),
        ] {
            schlecht(alt, neu, grund);
        }
        ok(
            "Das Podest trägt 500 kg Last.",
            "500 kg Last trägt das Podest.",
        );
        schlecht(
            "Das Wasser fließt durch Rohre, während sich die Räder drehen.",
            "Das Wasser fließt durch Rohre, in denen sich die Räder drehen.",
            "während",
        );
        schlecht(
            "Die Entwicklung der Bühne zeigt den Wandel der Technik.",
            "Diese Entwicklung der Bühne zeigt den Wandel der Technik.",
            "dieser",
        );
        schlecht(
            "Bei diesem Rad wird die Bewegung über eine Welle übertragen.",
            "Diese Bewegung wird bei diesem Rad über eine Welle übertragen.",
            "dieser",
        );
        ok(
            "Im Jahr 1896 bekam München eine Drehbühne.",
            "München bekam 1896 eine Drehbühne.",
        );
        ok(
            "Alle Lampen hängen an der Traverse.",
            "An der Traverse hängen sämtliche Lampen.",
        );
    }

    #[test]
    fn abkuerzungen_trennen_keinen_satz() {
        for satz in [
            "Im 19. Jh. wurde die Drehbühne in Japan entwickelt.",
            "Der 2. Weltkrieg unterbrach den Bau.",
            "Die Anlage trägt max. 500 kg.",
            "Um 50 v. Chr. gab es schon Kräne.",
            "Das gilt i. d. R. auch für Hr. Müller.",
            "Der Raum im 3. Obergeschoss bleibt frei.",
        ] {
            assert_eq!(saetze(satz), [satz]);
        }
        assert_eq!(
            saetze("Die Bühne dreht sich. Der Motor steht unten.").len(),
            2
        );
        assert_eq!(
            saetze("Das Theater eröffnete 1896. Danach kam der Umbau.").len(),
            2
        );
    }

    #[test]
    fn unversiegelte_zitate_bleiben_stehen() {
        let bleibt = |t: &str| unversiegelt(&saetze(&protect(t).0));
        assert_eq!(
            bleibt("Der Motor steht unten. Koch nennt das “schnell” und gut. Danach kam mehr."),
            [false, true, false]
        );
        assert_eq!(
            bleibt("Er sagt: «Die Bühne dreht sich. Sie ist laut. Das stört.» Danach war Ruhe."),
            [true, true, true]
        );
        assert_eq!(
            bleibt("Er sagt: „Die Bühne dreht sich. Danach war Ruhe."),
            [true, true]
        );
        assert_eq!(
            bleibt("Das Gerät passt ins 19\"-Rack. Koch sagt „gut“ dazu."),
            [false, false]
        );
    }

    #[test]
    fn zitat_in_der_quelle_bleibt() {
        let text = "Die Bühne dreht sich (Koch, \"Bühnentechnik\", 1993, S. 4).";
        let (masked, mapping) = protect(text);
        assert_eq!(einsetzen(&masked, &mapping), text);
    }

    #[test]
    fn noten_und_satzzeichen() {
        assert_eq!(note_aus("2"), 2);
        assert_eq!(note_aus("Note: 1"), 1);
        assert_eq!(note_aus("**1**"), 1);
        assert_eq!(note_aus("Auf einer Skala von 1 bis 5: 4"), 5);
        assert_eq!(note_aus("10"), 5);
        let (alt, m) = protect("Die Kraft kommt über die Kette (vgl. Unruh 1969, S. 12).");
        assert_eq!(
            aufraeumen("Über die Kette kommt die Kraft ⟦Qa⟧", &alt, &alt, &m),
            "Über die Kette kommt die Kraft ⟦Qa⟧."
        );
        let alt = "Es gibt sie in den Farben rot; gelb; blau.";
        assert_eq!(
            aufraeumen(
                "In den Farben rot; gelb; blau gibt es sie.",
                alt,
                alt,
                &vec![]
            ),
            "In den Farben rot; gelb; blau gibt es sie."
        );
        assert_eq!(
            aufraeumen("Es gibt sie in rot; gelb; blau.", alt, alt, &vec![]),
            "Es gibt sie in rot; gelb; blau."
        );
    }

    #[test]
    fn ein_aussetzer_kostet_nicht_den_ganzen_text() {
        let panne = || Err::<(), _>(ModelError::Failed("Zeit".into()));
        let mut p = Pannen::default();
        assert!(p.auffangen(panne()).unwrap().is_none());
        assert!(p.auffangen(Ok(())).unwrap().is_some());
        assert!(p.auffangen(panne()).unwrap().is_none());
        assert!(p.auffangen(panne()).unwrap().is_none());
        assert!(p.auffangen(panne()).is_err());
        assert!(p.auffangen(Err::<(), _>(ModelError::Cancelled)).is_err());
        let mut p = Pannen::default();
        assert!(p.auffangen(panne()).unwrap().is_none());
        assert!(p.abschluss().is_err());
    }

    #[test]
    fn keine_zahl_und_keine_quelle_geht_verloren() {
        for (alt, neu) in [
            (
                "Der Motor arbeitet mit 230V Wechselspannung und treibt die Mühle an.",
                "Mit Wechselspannung treibt der Motor die Mühle an und arbeitet.",
            ),
            (
                "Die Mühle hat fünf Mahlgänge und läuft seit Jahren ohne Ausfall.",
                "Seit Jahren läuft die Mühle mit sechs Mahlgängen ohne Ausfall.",
            ),
            (
                "Die Mühle hat zehn Mahlgänge und läuft seit Jahren ohne Ausfall.",
                "Seit Jahren läuft die Mühle mit Mahlgängen ohne Ausfall.",
            ),
            (
                "Die Anlage arbeitet bei Kälte bis -20 °C ohne Störung.",
                "Bei Kälte arbeitet die Anlage bis 20 °C ohne Störung.",
            ),
            (
                "Die Mühle hat 3 Mahlgänge und läuft seit Jahren ohne Ausfall [3].",
                "Seit Jahren läuft die Mühle mit 3 Mahlgängen ohne Ausfall.",
            ),
            (
                "Im Getriebe kühlt das Öl die Zahnräder und schmiert die Lager.",
                "Das Getriebe kühlt die Zahnräder und schmiert die Lager.",
            ),
            (
                "Die Lampe leuchtet mit 500 lm auf die ganze Werkbank.",
                "Auf die ganze Werkbank leuchtet die Lampe mit 500 lx.",
            ),
            (
                "Das Rad dreht sich langsam um die Achse, bremst ab und schwingt nach.",
                "Langsam dreht sich das Rad um die Achse und bremst ab.",
            ),
            (
                "Zum Antrieb gehören folgende drei Teile der alten Mühle:",
                "Folgende drei Teile der alten Mühle gehören zum Antrieb.",
            ),
            (
                "Hinter dem Haus steht das alte Tor neben einem Motor.",
                "Neben einem Motor steht hinter dem Haus etwas Altes.",
            ),
        ] {
            assert!(!abweichungen(alt, alt, neu).is_empty(), "{neu}");
        }
        for (alt, neu) in [
            (
                "Die Mühle hat 3 Mahlgänge und läuft mit 230V.",
                "Mit 230V läuft die Mühle, und sie hat drei Mahlgänge.",
            ),
            (
                "Zwei Müller betreiben die Mühle seit 1990.",
                "Seit 1990 betreiben die beiden Müller die Mühle.",
            ),
            (
                "Zwischen 1990 und 2000 lief die Mühle mit Öl [3].",
                "Die Mühle lief zwischen 1990 und 2000 mit Öl [3].",
            ),
        ] {
            assert!(
                genau_gleich(alt, neu).is_empty(),
                "{neu}: {:?}",
                genau_gleich(alt, neu)
            );
        }
    }

    #[test]
    fn verschobener_sinn() {
        for (alt, neu) in [
            (
                "Sobald der Wind weht, werden auch die Flügel in Drehung versetzt.",
                "Auch die Flügel sind in Drehung, wenn der Wind weht.",
            ),
            (
                "Größere Mühlen brauchen mehr Wind.",
                "Mehr Wind brauchen in der Regel größere Mühlen.",
            ),
            (
                "Ihr Buch geht der Frage nach, warum Mühlen verschwanden.",
                "Ihr Buch stellt die Frage, warum Mühlen verschwanden.",
            ),
            (
                "Zum Mahlen von Korn dreht sich ein Stein.",
                "Ein Stein dreht sich und dient zum Mahlen von Korn.",
            ),
        ] {
            assert_eq!(sinn_verschoben(alt, neu).len(), 1, "{neu}");
            assert!(sinn_verschoben(alt, alt).is_empty());
        }
        assert!(nur_umgestellt(
            "Die Mühle steht am Bach.",
            "Am Bach steht die Mühle."
        ));
        assert!(!nur_umgestellt(
            "Die Mühle steht am Bach.",
            "Am Bach findet man die Mühle."
        ));
    }

    /// Typische KI-Sätze (`A`) mit guten (`+`) und falschen (`-`) Fassungen, alle erfunden. Die Grenzen halten fest,
    /// was die Regeln heute schaffen: Wer sie ändert, darf hier nicht schlechter werden.
    #[test]
    fn ki_saetze_gute_fassungen_durch_falsche_nicht() {
        let (mut alt, mut abgelehnt, mut durch) = ("", Vec::new(), Vec::new());
        for zeile in include_str!("../tests/fixtures/ki_saetze.txt").lines() {
            let Some((art, satz)) = zeile.split_once(' ') else {
                continue;
            };
            let gilt = |alt: &str| {
                bewerte(&format!("Vorher war es anders. {alt}"), alt, satz)
                    .1
                    .is_some()
            };
            match art {
                "A" => alt = satz,
                "+" if !gilt(alt) => abgelehnt.push(satz),
                "-" if gilt(alt) => durch.push(satz),
                _ => {}
            }
        }
        assert!(abgelehnt.len() <= 27, "{}: {abgelehnt:#?}", abgelehnt.len());
        assert!(durch.len() <= 1, "{}: {durch:#?}", durch.len());
    }

    #[test]
    fn kleine_verschiebungen_fallen_auf() {
        let zitat = "Nach Berger war die Mühle ⟦Za⟧ und somit wichtig für das Leben im Dorf.";
        let bau =
            "Aufgrund der hohen Nachfrage musste die Mühle 1850 um zwei Räder erweitert werden.";
        let vorteil = "Ein wesentlicher Vorteil der Mühle besteht darin, dass alte Räder verwendet werden können.";
        let wege = "Durch die Mühle am Ort können lange Wege vermieden werden.";
        let hand = "Während die Mühlen zunächst mit Wind liefen, kam später Strom zum Einsatz.";
        let auch = "Auch der Antrieb hat sich im Laufe der Zeit verändert.";
        let seine =
            "Seine Hauptaufgabe besteht darin, das Korn zu mahlen und den Hof zu versorgen.";
        let betrieb = "Im Jahr 1850 wurden in der Region noch 48 Mühlen betrieben.";
        let bauern = "In der Region wurden 48 Mühlen von Bauern betrieben.";
        let frage = "Dabei wird insbesondere untersucht, wie sich das Mahlwerk im Laufe der Zeit verändert hat.";
        let ihre = "Ihre Ursprünge liegen in der Antike.";
        let weit = "Ein weit verbreitetes Mahlwerk für Getreide ist der sogenannte Kollergang.";
        let mehrzahl =
            "Es muss sichergestellt werden, dass Korn, Mehl und Kleie getrennt gelagert werden können.";
        for (alt, neu, gut) in [
            (vorteil, "Die Mühle bietet den Vorteil, dass alte Räder verwendbar sind.", false),
            (vorteil, "Ein wesentlicher Vorteil der Mühle ist, dass alte Räder verwendbar sind.", true),
            (bau, "Die hohe Nachfrage ließ die Mühle 1850 um zwei Räder erweitern.", false),
            (bau, "Weil die Nachfrage hoch war, musste die Mühle 1850 um zwei Räder erweitert werden.", true),
            (
                zitat,
                "Die Mühle war nach Berger, ⟦Za⟧, und somit wichtig für das Leben im Dorf.",
                false,
            ),
            (
                zitat,
                "Die Mühle war nach Berger ⟦Za⟧ und somit wichtig für das Leben im Dorf.",
                true,
            ),
            (
                wege,
                "Durch die Mühle am Ort lassen sich so lange Wege vermeiden.",
                false,
            ),
            (
                wege,
                "Durch die Mühle am Ort können lange Wege ausgeschlossen werden.",
                false,
            ),
            (
                wege,
                "Mit der Mühle am Ort lassen sich lange Wege vermeiden.",
                true,
            ),
            (hand, "Während die Mühlen mit Wind liefen, kam später Strom zum Einsatz.", false),
            (hand, "Während die Mühlen anfangs mit Wind liefen, kam später Strom zum Einsatz.", true),
            (seine, "Ihre Hauptaufgabe ist es, das Korn zu mahlen und den Hof zu versorgen.", false),
            (seine, "Seine Hauptaufgabe ist es, das Korn zu mahlen und den Hof zu versorgen.", true),
            (betrieb, "Im Jahr 1850 betrieben noch 48 Mühlen in der Region.", false),
            (betrieb, "In der Region wurden 1850 noch 48 Mühlen betrieben.", true),
            (bauern, "Bauern betrieben in der Region 48 Mühlen.", true),
            (frage, "Im Laufe der Zeit hat sich insbesondere das Mahlwerk verändert.", false),
            (frage, "Vor allem geht es darum, wie sich das Mahlwerk im Laufe der Zeit verändert hat.", true),
            (ihre, "Seine Ursprünge finden sich in der Antike.", false),
            (ihre, "Ihre Ursprünge finden sich in der Antike.", true),
            (auch, "Der Antrieb veränderte sich im Laufe der Zeit.", false),
            (auch, "Im Laufe der Zeit veränderte sich auch der Antrieb.", true),
            (weit, "Ein verbreitetes Mahlwerk für Getreide ist der Kollergang.", false),
            (weit, "Der sogenannte Kollergang ist ein weit verbreitetes Mahlwerk für Getreide.", true),
            (
                mehrzahl,
                "Zudem muss sichergestellt sein, dass Korn, Mehl und Kleie getrennt gelagert werden kann.",
                false,
            ),
            (
                mehrzahl,
                "Man muss sicherstellen, dass Korn, Mehl und Kleie getrennt gelagert werden können.",
                true,
            ),
        ] {
            let ab = abweichungen(alt, alt, neu);
            assert_eq!(ab.is_empty(), gut, "{neu}: {ab:?}");
        }
    }

    /// Dasselbe mit anderen Wörtern: Das haben die Regeln früher zu Unrecht abgelehnt. Die falschen Fassungen daneben
    /// zeigen, wo die Lockerung aufhört.
    #[test]
    fn andere_worte_gleicher_inhalt() {
        let mut falsch = Vec::new();
        for (alt, neu, gut) in [
            (
                "Die Arbeit geht der Frage nach, wie sich Antrieb und Mahlwerk der alten Mühlen im Land seit 1850 entwickelt haben.",
                "Die Arbeit untersucht die Entwicklung von Antrieb und Mahlwerk der alten Mühlen im Land seit 1850.",
                true,
            ),
            (
                "Während die Mühlen zunächst von Hand bedient wurden, kamen später Hebel zum Einsatz.",
                "Anfangs bediente man die Mühlen von Hand, später kamen Hebel zum Einsatz.",
                true,
            ),
            (
                "Während die Mühlen zunächst von Hand bedient wurden, kamen später Hebel zum Einsatz.",
                "Anfangs bediente man die Mühlen von Hand, später kam es zu Hebeln.",
                false,
            ),
            (
                "Zum Antrieb der Mühle greift ein kleines Zahnrad in den großen Ring ein.",
                "Ein kleines Zahnrad greift in den großen Ring ein, um die Mühle anzutreiben.",
                true,
            ),
            (
                "Gleichzeitig erfordert der Bau eines runden Turms besondere Steine.",
                "Der Bau eines runden Turms erfordert zugleich besondere Steine.",
                true,
            ),
            (
                "Verschiedene Mahlwerke kamen abhängig von den Anforderungen und den jeweiligen Kornarten zum Einsatz.",
                "Je nach Anforderungen und Kornarten kamen verschiedene Mahlwerke zum Einsatz.",
                true,
            ),
            (
                "Die besondere Faszination der Mühle liegt in ihrer Fähigkeit, das Korn schnell zu mahlen.",
                "Die Mühle ist besonders faszinierend, weil sie das Korn schnell mahlen kann.",
                true,
            ),
            (
                "Die Zunahme der Ernte hat eine längere Mahlzeit zur Folge.",
                "Weil die Ernte zunimmt, dauert die Mahlzeit länger.",
                true,
            ),
            (
                "Die Zunahme der Ernte hat eine längere Mahlzeit zur Folge.",
                "Weil die Mahlzeit länger dauert, nimmt die Ernte zu.",
                false,
            ),
            (
                "Eine Seite des Riemens ist straff, während die gegenüberliegende Seite locker hängt.",
                "Eine Seite des Riemens ist straff, die gegenüberliegende hängt locker.",
                true,
            ),
            (
                "In der Mühle wird die Kraft über einen Riemen übertragen, der mit dem Rad und der Achse verbunden ist.",
                "In der Mühle ist die Kraft über einen Riemen mit dem Rad und der Achse verbunden.",
                false,
            ),
            (
                "In der Mühle wird die Kraft über einen Riemen übertragen, der mit dem Rad und der Achse verbunden ist.",
                "In der Mühle überträgt ein Riemen die Kraft, der mit dem Rad und der Achse verbunden ist.",
                true,
            ),
            (
                "Dies erfolgt mit einem Rad, das auch als Kammrad oder Winkelrad bezeichnet wird.",
                "Dies geschieht durch ein Rad, das entweder als Kammrad oder als Winkelrad fungiert.",
                false,
            ),
            (
                "Dies erfolgt mit einem Rad, das auch als Kammrad oder Winkelrad bezeichnet wird.",
                "Dies geschieht mit einem Rad, das als Kammrad oder Winkelrad dient.",
                false,
            ),
            (
                "Dies erfolgt mit einem Rad, das auch als Kammrad oder Winkelrad bezeichnet wird.",
                "Dies geschieht mit einem Rad, das man auch Kammrad oder Winkelrad nennt.",
                true,
            ),
            (
                "Daher müssen die Kräfte ebenso berücksichtigt werden wie die Möglichkeit, zusätzliche Räder zu installieren.",
                "Daher müssen die Kräfte ebenso wie die Installation zusätzlicher Räder berücksichtigt werden.",
                false,
            ),
            (
                "Nachteilig sind insbesondere das hohe Gewicht und die hohen Kosten dieser Mühle.",
                "Das hohe Gewicht und die hohen Kosten beeinträchtigen diese Mühle insbesondere nachteilig.",
                false,
            ),
            (
                "Die Kraft hängt vom Wind sowie von der durch das Rad ausgeübten Last ab.",
                "Der Wind und die ausgeübte Last durch das Rad bestimmen die Kraft.",
                false,
            ),
            (
                "Die Kraft hängt vom Wind sowie von der durch das Rad ausgeübten Last ab.",
                "Der Wind und die durch das Rad ausgeübte Last bestimmen die Kraft.",
                true,
            ),
            (
                "Sobald sich das Rad dreht, wird auch die Mühle in Bewegung versetzt.",
                "Auch die Mühle wird sofort in Bewegung versetzt, sobald sich das Rad dreht.",
                false,
            ),
            (
                "Dazu gehören die hohe Festigkeit, die Eignung zur Aufnahme schwerer Säcke sowie die Tatsache, dass die Mühle leise läuft.",
                "Dazu zählen die hohe Festigkeit, die sich zur Aufnahme schwerer Säcke eignet, und die Tatsache, dass die Mühle leise läuft.",
                false,
            ),
            (
                "Dazu gehören die hohe Festigkeit, die Eignung zur Aufnahme schwerer Säcke sowie die Tatsache, dass die Mühle leise läuft.",
                "Dazu zählen die hohe Festigkeit, die Eignung zur Aufnahme schwerer Säcke und die Tatsache, dass die Mühle leise läuft.",
                true,
            ),
            (
                "Das Rad eignet sich für kleine Mühlen.",
                "Für kleine Mühlen ist das Rad gut geeignet.",
                false,
            ),
            (
                "Die Mühle zeichnet sich durch niedrige Gesamtkosten aus.",
                "Die Mühle verfügt über niedrige Gesamtkosten.",
                false,
            ),
            (
                "In der Mühle wird das Korn über eine lange Rutsche bewegt, die neben der Tür angeordnet ist.",
                "In der Mühle bewegt eine lange Rutsche das Korn neben der Tür.",
                false,
            ),
            (
                "In der Mühle wird das Korn über eine lange Rutsche bewegt, die neben der Tür angeordnet ist.",
                "In der Mühle bewegt eine lange Rutsche neben der Tür das Korn.",
                true,
            ),
            (
                "Dieses Rad ermöglicht eine mechanische Übertragung der Kraft zwischen Bach und Mühle.",
                "Dieses Rad überträgt mechanisch Kraft zwischen Bach und Mühle.",
                false,
            ),
            (
                "Dieses Rad ermöglicht eine mechanische Übertragung der Kraft zwischen Bach und Mühle.",
                "Dieses Rad überträgt die Kraft mechanisch zwischen Bach und Mühle.",
                true,
            ),
            (
                "Das Fehlen einer starren metallischen Achse kann die Mühle bremsen.",
                "Eine fehlende metallische Achse kann die Mühle bremsen.",
                false,
            ),
            (
                "Das Fehlen einer starren metallischen Achse kann die Mühle bremsen.",
                "Eine fehlende starre metallische Achse kann die Mühle bremsen.",
                true,
            ),
            (
                "Beim Bau müssen die Höhe, der Wind und das Gewicht der Flügel eingeplant werden.",
                "Beim Bau sind die Höhe, der Wind und das Gewicht der Flügel einzuplanen.",
                true,
            ),
            (
                "Beim Bau müssen die Höhe, der Wind und das Gewicht der Flügel eingeplant werden.",
                "Beim Bau ist es das Ziel, die Höhe, den Wind und das Gewicht der Flügel einzuplanen.",
                false,
            ),
            (
                "Das Rad hat einen Belag aus Leder oder einem anderen griffigen Stoff.",
                "Das Rad hat einen Belag aus Leder oder einem griffigen Stoff.",
                false,
            ),
            (
                "Die Wartung der Mühlen erfolgt in festen Abständen.",
                "Die Mühlen warten in festen Abständen.",
                false,
            ),
            (
                "Die Wartung der Mühlen erfolgt in festen Abständen.",
                "Die Mühlen werden in festen Abständen gewartet.",
                true,
            ),
            (
                "Später setzten sich eiserne Räder durch, und in den Mühlen kamen neue Siebe hinzu.",
                "In den Mühlen kamen neue Siebe hinzu, später setzten sich eiserne Räder durch.",
                false,
            ),
        ] {
            let ab = abweichungen(alt, alt, neu);
            if ab.is_empty() != gut {
                falsch.push(format!("{neu}: {ab:?}"));
            }
        }
        assert!(falsch.is_empty(), "{falsch:#?}");
    }

    #[test]
    fn kleine_woerter_stehen_im_auftrag() {
        assert_eq!(
            darf_nicht_fehlen(
                "Darüber hinaus kann ein nasser Mühlstein im Allgemeinen nur langsam mahlen."
            ),
            [
                "außerdem",
                "kann",
                "nasser",
                "im Allgemeinen",
                "nur",
                "langsam"
            ]
        );
        assert!(darf_nicht_fehlen("Die Mühle steht am Bach.").is_empty());
    }

    #[test]
    fn zurueckfuehren_bleibt_moeglich() {
        let alt = "Der Verfall kann auf den Mangel an Müllern zurückgeführt werden.";
        assert_eq!(
            aufraeumen(
                "Der Verfall ist auf den Mangel an Müllern zurückzuführen.",
                alt,
                alt,
                &Mapping::default()
            ),
            "Der Verfall lässt sich auf den Mangel an Müllern zurückführen."
        );
    }

    #[test]
    fn ki_saetze_duerfen_einfacher_werden() {
        for (alt, neu, gut) in [
            (
                "Die Wahl des Holzes hat einen maßgeblichen Einfluss auf die Haltbarkeit der Mühle.",
                "Die Haltbarkeit der Mühle hängt wesentlich von der Wahl des Holzes ab.",
                true,
            ),
            (
                "Die Wahl des Holzes hat einen maßgeblichen Einfluss auf die Haltbarkeit der Mühle.",
                "Die Wahl des Holzes hängt wesentlich von der Haltbarkeit der Mühle ab.",
                false,
            ),
            (
                "Die Wahl des Holzes hat einen maßgeblichen Einfluss auf die Haltbarkeit der Mühle.",
                "Die Haltbarkeit der Mühle beeinflusst wesentlich die Wahl des Holzes.",
                false,
            ),
            (
                "Der Verfall kann insbesondere auf den Mangel an Müllern zurückgeführt werden.",
                "Der Verfall ist insbesondere auf den Mangel an Müllern zurückzuführen.",
                true,
            ),
            (
                "Der Verfall kann insbesondere auf den Mangel an Müllern zurückgeführt werden.",
                "Der Verfall geht insbesondere auf den Mangel an Müllern zurück.",
                true,
            ),
            (
                "Die Einführung neuer Räder ist mit einem hohen Aufwand verbunden.",
                "Es ist ein hoher Aufwand, wenn neue Räder eingeführt werden.",
                true,
            ),
        ] {
            let ab = abweichungen(alt, alt, neu);
            assert_eq!(ab.is_empty(), gut, "{neu}: {ab:?}");
        }
    }

    #[test]
    fn bezug_und_vorgang_bleiben() {
        for (alt, neu) in [
            (
                "Dafür gibt es ein Rad, das auch als Mühlrad bezeichnet wird.",
                "Dafür gibt es ein Rad oder ein Mühlrad.",
            ),
            (
                "Das Rad trägt die Last und treibt gleichzeitig den Stein an.",
                "Das Rad trägt die Last und treibt den Stein an.",
            ),
            (
                "Das Korn wird ohne Verlust gemahlen.",
                "Sie mahlt das Korn ohne Verlust.",
            ),
            (
                "Große Mühlen brauchen ein starkes Rad, dessen Bau teuer ist.",
                "Große Mühlen brauchen ein starkes Rad und deren Bau ist teuer.",
            ),
            (
                "Für die Mühle ist kein Bach nötig.",
                "Dies bedeutet, dass für die Mühle kein Bach nötig ist.",
            ),
            (
                "Der Bach treibt das Rad der Mühle an.",
                "Der Bach versetzt das Rad der Mühle an.",
            ),
            (
                "Dazu gehören der Bau und die Tatsache, dass die Mühle steht.",
                "Dazu gehören der Bau, die Tatsache, dass die Mühle steht, und mehr.",
            ),
            (
                "Im Dorf waren früher noch viele Mühlen vorhanden.",
                "Im Dorf gibt es früher noch viele Mühlen.",
            ),
            (
                "Die Geschichte der Mühle reicht bis in die Antike zurück.",
                "Die Mühle zog sich bis in die Antike.",
            ),
            (
                "Es geht darum, wie sich die Mühle verändert hat.",
                "Es geht um die Mühle.",
            ),
            (
                "Er ist für den Müller wichtig.",
                "Es ist für den Müller wichtig.",
            ),
            (
                "Diese Mühle mahlt das Korn, während der Wind weht.",
                "Während der Wind weht, mahlt die Mühle das Korn.",
            ),
            (
                "Bei alten Mühlen werden Pausen im Voraus festgelegt.",
                "Pausen sind bei alten Mühlen im Voraus festgelegt.",
            ),
            (
                "Nachteile sind das Gewicht und die Kosten der Mühle.",
                "Ein Nachteil der Mühle ist das Gewicht, sowie die Kosten.",
            ),
            (
                "Räder drehen sich, Flügel knarren und Steine mahlen.",
                "Es drehen sich Räder, Flügel knarren, Steine mahlen.",
            ),
        ] {
            assert_eq!(sinn_verschoben(alt, neu).len(), 1, "{neu}");
            assert!(sinn_verschoben(alt, alt).is_empty());
        }
    }

    #[test]
    fn einfaches_zitat_bleibt_stehen() {
        let s = |t: &str| t.to_string();
        assert_eq!(
            unversiegelt(&[
                s("Er nennt die Mühle 'das Herz des Dorfes' und lobt sie."),
                s("Sie steht noch.")
            ]),
            [true, false]
        );
        assert_eq!(
            unversiegelt(&[s("Newton's Gesetz gilt, und so geht's auch hier.")]),
            [false]
        );
    }

    #[test]
    fn schnitzer_fallen_auf() {
        schlecht(
            "Sobald der Motor läuft, wird auch die Anlage in Bewegung versetzt.",
            "Sobald der Motor läuft, bewegt sich auch die Anlage in Bewegung.",
            "doppelt",
        );
        schlecht(
            "Die Kraft wird durch Reibung übertragen.",
            "Kraft wird durch Reibung übertragen.",
            "Artikel",
        );
        schlecht(
            "Das Kabel überträgt Strom und Signale.",
            "Durch das Kabel wird Strom und Signale übertragen.",
            "Verb",
        );
        schlecht(
            "Ein wesentlicher Vorteil ist das geringe Gewicht.",
            "Der wesentliche Vorteil ist das geringe Gewicht.",
            "bleiben wie in der Vorlage",
        );
        schlecht(
            "Ein wichtiger Aspekt ist die Tragfähigkeit.",
            "Wichtiger Aspekt ist die Tragfähigkeit.",
            "Artikel",
        );
        schlecht(
            "Dies geschieht mit einem Verteiler.",
            "Dieser wird mit einem Verteiler durchgeführt.",
            "dieser",
        );
        schlecht(
            "Ein Beispiel dafür ist die Seilbahn.",
            "Die Seilbahn funktioniert so.",
            "Beispiel",
        );
        schlecht(
            "Die Vögel können hier völlig ungestört brüten.",
            "Die Vögel brüten hier völlig ungestört.",
            "kann",
        );
        schlecht(
            "Später kamen feste Stopps zum Einsatz.",
            "Später implementierte man feste Stopps.",
            "implementierte",
        );
        schlecht(
            "Die Anlage wird auch als Verteiler bezeichnet.",
            "Die Anlage wird manchmal auch als Verteiler bezeichnet.",
            "manchmal",
        );
    }

    #[test]
    fn bezug_und_zahl_kippen_nicht() {
        schlecht(
            "Ihre Anfänge liegen im Theater, wo man sie von Hand bewegte.",
            "Sie haben ihre Anfänge im Theater, wo man sie von Hand bewegte.",
            "wen \"Sie\" meint",
        );
        ok(
            "Ihre Anfänge liegen im Theater, wo man sie von Hand bewegte.",
            "Im Theater liegen ihre Anfänge, wo man sie von Hand bewegte.",
        );
        for (alt, neu) in [
            (
                "Nachbarn reparierten die Heizung von Hand.",
                "Von Hand reparierten Nachbarn die Heizungen.",
            ),
            (
                "Die Rolle ist mit Gummi beschichtet.",
                "Mit Gummi sind die Rollen beschichtet.",
            ),
            (
                "Eine kleine Rolle treibt den Kranz an.",
                "Kleine Rollen treiben den Kranz an.",
            ),
            (
                "Die Rollen sind mit Gummi beschichtet.",
                "Mit Gummi ist die Rolle beschichtet.",
            ),
        ] {
            schlecht(alt, neu, "Einzahl und Mehrzahl");
        }
        // Nur der Dativ, keine andere Zahl
        ok(
            "Die Systeme übertragen die Kraft über Ringe.",
            "Über Ringe wird die Kraft von den Systemen übertragen.",
        );
        schlecht(
            "Im zentralen Bereich muss genug Platz für den Motor sein.",
            "Es muss dort im zentralen Bereich genug Platz für den Motor sein.",
            "dort",
        );
    }

    #[test]
    fn gute_fassungen_gehen_durch() {
        for (alt, neu) in [
            (
                "Schlecht ist hingegen, dass Rost entstehen kann, wenn der Schutz nicht ausreichend hoch ist.",
                "Schlecht ist jedoch, dass bei zu geringem Schutz Rost entstehen kann.",
            ),
            (
                "Daher müssen die Kosten ebenso geprüft werden wie der Wunsch, Fenster zu ergänzen.",
                "Zu prüfen sind daher die Kosten sowie der Wunsch, Fenster zu ergänzen.",
            ),
            (
                "Darüber hinaus kann die Heizung im Keller stehen, wodurch sich der Lärm verringert.",
                "Die Heizung kann auch im Keller stehen, was den Lärm verringert.",
            ),
        ] {
            ok(alt, neu);
        }
        schlecht(
            "Der Motor ist mit dem Rand verbunden.",
            "Mit dem Rand ist das Motor verbunden.",
            "Artikel",
        );
        // Eine echte Umkehrung bleibt eine
        schlecht(
            "Bei hoher Last ist die Drehzahl nicht ausreichend hoch.",
            "Bei geringer Last ist die Drehzahl zu niedrig.",
            "umgedreht",
        );
    }

    #[test]
    fn komma_und_rotieren_werden_berichtigt() {
        for (alt, neu, soll) in [
            (
                "Das Fehlen einer starren mechanischen Verbindung bremst die Mühle.",
                "Dass eine starre, mechanische Verbindung fehlt, bremst die Mühle.",
                "Dass eine starre mechanische Verbindung fehlt, bremst die Mühle.",
            ),
            (
                "Die Mühle hat einen kleinen und einfachen Aufbau.",
                "Der Aufbau der Mühle ist klein, einfach.",
                "Der Aufbau der Mühle ist klein, einfach.",
            ),
            (
                "Die Mühle hat einen kleinen und einfachen Aufbau.",
                "Die Mühle besitzt einen kleinen, einfachen Aufbau.",
                "Die Mühle besitzt einen kleinen, einfachen Aufbau.",
            ),
            (
                "Dies ist eine technisch vergleichsweise einfache Mühle.",
                "Die Mühle ist technisch, vergleichsweise einfach.",
                "Die Mühle ist technisch vergleichsweise einfach.",
            ),
            (
                "Es handelt sich um eine recht einfache und günstige technische Lösung.",
                "Die Lösung ist technisch, recht einfach und günstig.",
                "Die Lösung ist technisch recht einfach und günstig.",
            ),
            (
                "Diese Mühle zeichnet sich durch einen einfachen Aufbau aus.",
                "Der Aufbau dieser Mühle ist sehr einfach.",
                "Der Aufbau dieser Mühle ist einfach.",
            ),
            (
                "Der Wind ist für die Mühle von großer Bedeutung.",
                "Der Wind ist für die Mühle sehr wichtig.",
                "Der Wind ist für die Mühle sehr wichtig.",
            ),
            (
                "Das Fehlen einer festen hölzernen Achse kann stören.",
                "Eine fehlende, feste hölzerne Achse kann stören.",
                "Eine fehlende feste hölzerne Achse kann stören.",
            ),
            (
                "Es handelt sich um eine technische Lösung, die einfach ist.",
                "Die Lösung ist technisch, einfach und günstig.",
                "Die Lösung ist technisch, einfach und günstig.",
            ),
            (
                "Der Wind erzeugt die nötige Kraft zur Rotation der Flügel.",
                "Der Wind erzeugt die nötige Kraft, um die Flügel zu rotieren.",
                "Der Wind erzeugt die nötige Kraft, um die Flügel zu drehen.",
            ),
        ] {
            let da = aufraeumen(neu, alt, alt, &Mapping::default());
            assert_eq!(da, soll);
            if soll.contains("drehen") {
                assert_eq!(abweichungen(alt, alt, &da), Vec::<String>::new());
            }
        }
    }

    #[test]
    fn verb_statt_nomen() {
        let alt = "Während sich das Rad dreht, treibt es die Mühle an.";
        let steif = "Während des Drehens des Rads wird die Mühle durch dieses angetrieben.";
        assert!(WAEHREND_DES_TUNS.is_match(steif) && !WAEHREND_DES_TUNS.is_match(alt));
        for gut in [
            "Dreht sich das Rad, treibt es die Mühle an.",
            "Während des Tages dreht sich das Rad.",
            "Nach dem Regen steht das Rad still.",
        ] {
            assert!(!WAEHREND_DES_TUNS.is_match(gut), "{gut}");
        }
        let (hinweise, urteil) = bewerte(
            alt,
            alt,
            "Während des Drehens des Rads treibt es die Mühle an.",
        );
        assert!(urteil.is_none_or(|(_, fertig)| !fertig), "{hinweise:?}");
    }

    #[test]
    fn aktiv_und_eigene_woerter_gewinnen() {
        let alt = "Der Müller mahlt das Korn mit einer alten Mühle.";
        let umgestellt = "Mit einer alten Mühle mahlt der Müller das Korn.";
        let passiv_satz = "Das Korn wird vom Müller mit einer alten Mühle gemahlen.";
        let neu = "Für das Korn nimmt der Müller eine alte Mühle.";
        assert!(stil(alt, neu) < stil(alt, umgestellt));
        assert!(stil(alt, umgestellt) < stil(alt, passiv_satz));
        assert_eq!((passiv(alt), passiv(passiv_satz)), (0, 1));
    }

    #[test]
    fn gleicher_satzanfang_kommt_zuletzt() {
        let absatz = Absatz {
            masked: "Die Mühle steht auch heute noch am alten Bach.".into(),
            mapping: Mapping::new(),
            namen: BTreeSet::new(),
            saetze: Vec::new(),
        };
        let satz = Satz {
            alt: "Die Mühle steht auch heute noch am alten Bach.".into(),
            fest: false,
            fassungen: vec![
                (0, "Auch heute steht die Mühle noch am alten Bach.".into()),
                (0, "Am alten Bach steht die Mühle auch heute noch.".into()),
            ],
        };
        let mut m = Antworten(vec![], 0, "1");
        let mut run = Run {
            model: &mut m,
            rng: PyRandom::new(1),
            cancel: Arc::new(AtomicBool::new(false)),
            index: None,
            satzweise: true,
            pruefer: None,
        };
        let davor = ["Auch heute mahlt dort jemand Korn.".to_string()];
        let (text, _) = pruefe_satz(&mut run, &absatz, &satz, &davor, true).unwrap();
        assert!(text.starts_with("Am alten Bach"), "{text}");
        let (text, _) = pruefe_satz(&mut run, &absatz, &satz, &[], true).unwrap();
        assert!(text.starts_with("Auch heute"), "{text}");
    }

    #[test]
    fn typische_ki_wendungen() {
        for (alt, neu, wendung) in [
            (
                "Zu den Kosten zählen der Stein und das Rad.",
                "Die Kosten umfassen den Stein und das Rad.",
                "umfasst",
            ),
            (
                "Der Riemen läuft über zwei Scheiben, die der Motor dreht.",
                "Der Riemen läuft über zwei Scheiben, wobei der Motor diese dreht.",
                "wobei",
            ),
            (
                "Ein langer Riemen lässt den Betrieb mit zwei Motoren zu.",
                "Der Betrieb mit zwei Motoren wird durch einen langen Riemen ermöglicht.",
                "wird … ermöglicht",
            ),
            (
                "Dafür braucht es einen langen Riemen.",
                "Dafür ist ein langer Riemen erforderlich.",
                "erforderlich",
            ),
        ] {
            assert_eq!(ki_wendungen(alt, neu), [wendung]);
            assert!(ki_wendungen(neu, neu).is_empty());
        }
        assert!(ki_wendungen(
            "Das soll einen ruhigen Lauf gewährleisten.",
            "So bleibt ein ruhiger Lauf gewährleistet."
        )
        .is_empty());
    }

    #[test]
    fn holpriges_faellt_auf() {
        for (alt, neu, grund) in [
            (
                "Eine Seite steht oben, während die andere unten steht.",
                "Die eine Seite steht oben, die andere steht unten, während.",
                "bricht",
            ),
            (
                "Die Kraft hängt vom Gewicht des Wagens ab.",
                "Die Kraft hängt ab von dem Gewicht des Wagens.",
                "hängt von",
            ),
            (
                "Zu den wichtigsten Kriterien gehören der Druck und die Drehzahl.",
                "Der Druck und die Drehzahl sind die wichtigsten Kriterien.",
                "vollständig",
            ),
            (
                "Zu den Vorteilen zählen der einfache Aufbau und der geringe Preis.",
                "Die Vorteile liegen im einfachen Aufbau und im geringen Preis.",
                "vollständig",
            ),
            (
                "Dabei müssen zwei Werte berücksichtigt werden: der Druck und die Drehzahl.",
                "Zwei Werte müssen dabei berücksichtigt werden: den Druck und die Drehzahl.",
                "Doppelpunkt",
            ),
            (
                "Mehr Druck ermöglicht die Übertragung einer höheren Kraft.",
                "Mehr Druck ermöglicht, eine höhere Kraft zu übertragen.",
                "fehlt \"es\"",
            ),
            (
                "Die Bewegung wird über eine Welle übertragen.",
                "Die Bewegung erfolgt über eine Welle, sie wird übertragen.",
                "erfolgt",
            ),
            (
                "Das Brot wird ohne Hefe gebacken.",
                "Ohne Hefe wird das Brot gebacken.",
                "Bedingung",
            ),
            (
                "Beide Dörfer wuchsen parallel.",
                "Parallel dazu wuchsen beide Dörfer.",
                "dazu",
            ),
            (
                "Das Fahrrad hat zwei Bremsen: eine Felgenbremse und eine Rücktrittbremse.",
                "Die Bremsen am Fahrrad sind eine Felgenbremse und eine Rücktrittbremse.",
                "Jede Zahl",
            ),
            (
                "Der Boden ist unter hohem Druck (Sohle), während der Deckel wenig Druck hat (Haube).",
                "Der Boden ist unter Sohle (hohem Druck), während der Deckel wenig Druck (Haube) hat.",
                "Klammern",
            ),
            (
                "Im Keller muss genug Platz für die Heizung vorhanden sein.",
                "Im Keller muss genug Platz für die Heizung sein.",
                "vorhanden",
            ),
            (
                "Die Heizung steht im Keller, wodurch sich der Lärm senken lässt.",
                "Die Heizung steht im Keller, wodurch der Lärm gesenkt wird.",
                "Tatsache",
            ),
            (
                "Dabei handelt es sich um eine alte Mühle.",
                "Es handelt sich um eine alte Mühle.",
                "knüpft",
            ),
            (
                "Drei Dinge zählen: die Höhe und Breite, das Gewicht und der Preis.",
                "Drei Dinge zählen: Höhe und Breite, das Gewicht und der Preis.",
                "Artikel",
            ),
            (
                "Dazu gehören die Farbe, das Holz und der Preis.",
                "Die Farbe, das Holz und der Preis gehören dazu.",
                "Satzanfang",
            ),
            (
                "Gemüse, Obst und, sofern vorhanden, frisches Brot liegen bereit.",
                "Bereit liegen Gemüse, Obst und sofern vorhanden, frisches Brot.",
                "Komma",
            ),
            (
                "Das macht ein Müller, der auch als Mahlmeister bezeichnet wird.",
                "Das macht ein Müller, auch als Mahlmeister genannt.",
                "bezeichnet",
            ),
            (
                "Das Haus hat zwei Teile: Keller und Dach.",
                "Das Haus hat im Wesentlichen zwei Teile: Keller und Dach.",
                "Wesentlichen",
            ),
            (
                "Dort wachsen Birnen, Äpfel und Kirschen.",
                "Dort wachsen Birnen, Äpfel, Kirschen.",
                "und",
            ),
            (
                "Preise, Wege sowie Lade- und Fahrzeiten stehen vorher fest.",
                "Vorher stehen Preise, Wege, Lade- und Fahrzeiten fest.",
                "sowie",
            ),
            (
                "Bei dieser Mühle wird das Korn von Hand gemahlen.",
                "Das Korn wird von Hand gemahlen.",
                "Bezug",
            ),
            (
                "Teuer ist hingegen der Einbau der Heizung.",
                "Teuer ist der Einbau der Heizung.",
                "hingegen",
            ),
            (
                "Der Bau der Mühle zeigt den Wandel im Dorf.",
                "Die Mühle ist dabei ein Beispiel für den Wandel im Dorf.",
                "dabei",
            ),
            (
                "Außerdem ist die Brücke im Winter gesperrt.",
                "Im Winter ist die Brücke gesperrt.",
                "außerdem",
            ),
            (
                "Es wird ebenfalls gezeigt, dass Strom fließt.",
                "Ebenfalls wird gezeigt, dass Strom fließt.",
                "Ebenfalls",
            ),
            (
                "Der Sattel lässt sich an Räder mit kleinem Rahmen anpassen.",
                "Der Sattel kann auf Räder mit kleinem Rahmen angepasst werden.",
                "an etwas",
            ),
        ] {
            schlecht(alt, neu, grund);
        }
        ok(
            "Darüber hinaus ist die Brücke im Winter gesperrt.",
            "Im Winter ist die Brücke zudem gesperrt.",
        );
        ok(
            "Es gibt zwei Wege: den kurzen und den langen Pfad.",
            "Zwei Wege gibt es: den kurzen und den langen Pfad.",
        );
        ok(
            "Eine Seite steht unter hoher Spannung, während die andere eine geringe Spannung aufweist.",
            "Eine Seite steht unter hoher Spannung, die andere weist dagegen eine geringe Spannung auf.",
        );
    }

    #[test]
    fn vertauschte_fachwoerter_fallen_auf() {
        schlecht(
            RIEMEN,
            "Die Bewegung wird über Zahnräder oder eine Schnur auf den Mahlstein übertragen.",
            "Hanfgurt",
        );
        schlecht(
            "Danach kamen elektrische und hydrostatische Pumpen auf.",
            "Danach lösten elektrische und hydrostatische die hydraulischen Pumpen ab.",
            "hydraulischen",
        );
    }

    #[test]
    fn weggelassenes_und_erfundenes_faellt_auf() {
        schlecht(
            "Das Lager hält schweren Lasten und erheblichen mechanischen Belastungen stand.",
            "Das Lager hält schweren Lasten stand, und zwar allen Belastungen.",
            "mechanischen",
        );
        schlecht(
            RIEMEN,
            "Die Bewegung wird über einen Hanfgurt und eine Schnur auf den Mahlstein übertragen.",
            "oder",
        );
        schlecht(
            "Riemen oder Kette sind mit dem Antrieb und der Plattform verbunden.",
            "Riemen oder Kette sind mit dem Antrieb bzw. der Plattform verbunden.",
            "bzw",
        );
        schlecht(
            "Wichtig ist er insbesondere für Bühnen mit Systemen wie DMX und Ethernet.",
            "Wichtig ist er für Bühnen mit Systemen (DMX und Ethernet).",
            "\"insbesondere\", \"wie\"",
        );
        schlecht(
            "Der Strom fließt zwischen der festen und der drehenden Seite.",
            "Der Strom fließt von der festen auf die drehende Seite.",
            "zwischen",
        );
        schlecht(
            "Die Bühne eignet sich für kleine Häuser.",
            "Die Bühne eignet sich nicht für kleine Häuser.",
            "Verneinung",
        );
        schlecht(
            "Die Bühne wurde 1896 gebaut ⟦Qa⟧.",
            "Gebaut wurde die Bühne 1896.",
            "⟦Qa⟧",
        );
        schlecht(
            "Bei zu wenig Druck kann Schlupf auftreten.",
            "Bei zu wenig Druck tritt Schlupf auf.",
            "kann",
        );
    }

    /// Schreibt der Reihe nach die Antworten. Als Prüfer: gibt den Satz unverändert zurück und fällt das Urteil.
    struct Antworten(Vec<&'static str>, usize, &'static str);
    impl Model for Antworten {
        fn chat(&mut self, _: &[Msg]) -> Result<String, ModelError> {
            let a = self.0[self.1 % self.0.len()];
            self.1 += 1;
            Ok(a.to_string())
        }
        fn pruefen(&mut self, msgs: &[Msg]) -> Result<String, ModelError> {
            Ok(match msgs[1].content.strip_prefix("Satz: ") {
                Some(satz) => satz.to_string(),
                None => self.2.to_string(),
            })
        }
    }

    fn lauf(antworten: Vec<&'static str>, text: &str) -> String {
        lauf_mit("1", antworten, text)
    }

    fn lauf_mit(urteil: &'static str, antworten: Vec<&'static str>, text: &str) -> String {
        let mut m = Antworten(antworten, 0, urteil);
        let mut run = Run {
            model: &mut m,
            rng: PyRandom::new(1),
            cancel: Arc::new(AtomicBool::new(false)),
            index: None,
            satzweise: true,
            pruefer: None,
        };
        let mut out =
            rewrite_all(&mut run, &[text], "Akademisch", &[], &[], &mut |_, _| {}).unwrap();
        out.remove(0).0
    }

    #[test]
    fn ohne_brauchbare_antwort_bleibt_die_vorlage() {
        let text = "Die Bewegung wird über einen Hanfgurt oder eine Schnur übertragen (vgl. Koch, 1993, S. 4). Der Motor \
                    steht weit weg von der Bühne.";
        assert_eq!(
            lauf(
                vec!["Zahnräder bewegen alles auf einmal sehr schnell."],
                text
            ),
            text
        );
    }

    #[test]
    fn pruefmodell_kann_eine_fassung_ablehnen() {
        let neu = "Ein Hanfgurt oder eine Schnur überträgt die Bewegung auf den Mahlstein.";
        assert_eq!(lauf(vec![neu], RIEMEN), neu);
        assert_eq!(lauf_mit("3", vec![neu], RIEMEN), RIEMEN);
    }

    #[test]
    fn angehaengte_platzhalter_und_quellen_fallen_weg() {
        let neu = lauf(
            vec!["Ein Hanfgurt oder eine Schnur überträgt die Bewegung auf den Mahlstein (vgl. Berger 2021, S. 45). ⟦Za⟧"],
            RIEMEN,
        );
        assert_eq!(
            neu,
            "Ein Hanfgurt oder eine Schnur überträgt die Bewegung auf den Mahlstein."
        );
    }

    #[test]
    fn zweiter_versuch_zaehlt() {
        let neu = lauf(
            vec![
                "Zahnräder übertragen die Bewegung.",
                "Übertragen wird die Bewegung mit einem Hanfgurt oder einer Schnur ⟦Qa⟧.",
            ],
            "Die Bewegung wird über einen Hanfgurt oder eine Schnur übertragen (vgl. Koch, 1993, S. 4).",
        );
        assert_eq!(
            neu,
            "Übertragen wird die Bewegung mit einem Hanfgurt oder einer Schnur (vgl. Koch, 1993, S. 4)."
        );
    }
}
