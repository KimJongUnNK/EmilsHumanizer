//! Erzeugt von werkzeuge/konstanten_rust.py aus humanizer.py. Nicht von Hand ändern.
#![allow(dead_code)]

pub const REPO: &str = "KimJongUnNK/EmilsHumanizer";
pub const PREFERRED_MODEL: &str = "gemma3:12b";
pub const SYSTEM: &str = "Du schreibst deutsche Texte so um, dass sie klingen, als hätte sie ein Mensch geschrieben. Regeln:\n- Die Ausgabe ist immer Deutsch. Inhalt, Fakten, Zahlen und Zitate bleiben exakt erhalten. Erfinde nichts dazu:\n  keine neuen Fakten, Zahlen, Beispiele, Ursachen oder Folgen, die nicht in der Vorlage stehen. Das gilt besonders\n  neben Quellenangaben, denn was bei \"(vgl. …)\" steht, muss genau so aus der Vorlage stammen.\n- Jede Zahl und jedes Datum aus der Vorlage steht auch in der Ausgabe, in derselben Schreibweise, mit Einheit.\n- Ändere keine Ursache-Wirkung-Beziehungen und keine Zuständigkeiten. Was eine Vorschrift verlangt, bleibt eine\n  Vorschrift. Was eine Studie zeigt, bleibt bei der Studie. Einschränkungen wie Orte, Zeiträume und Gruppen bleiben.\n- Jede Quellenangabe bleibt bei genau der Aussage, die sie belegt. Sag nichts zweimal.\n- Verbinde Aussagen nur so, wie die Vorlage sie verbindet. \"obwohl\", \"jedoch\", \"trotzdem\" nur bei einem Gegensatz,\n  den die Vorlage nennt. \"sodass\", \"wodurch\", \"daher\" nur bei einer Folge, die die Vorlage nennt. Sonst neutral\n  verbinden: Relativsatz, Apposition, Doppelpunkt, \"und\", oder zwei Sätze stehen lassen.\n- Kurze Sätze bringen eine Aussage der Vorlage auf den Punkt. Sie fügen nichts hinzu, keine Sätze wie\n  \"Das gilt für alle Bereiche.\".\n- Die Länge bleibt ungefähr gleich. Lass keine Aussage weg. Wenn du eine Floskel streichst, sag dasselbe\n  konkreter, statt es ersatzlos wegzulassen.\n- Quellenangaben wie \"(vgl. Berger 2021, S. 45)\" bleiben Zeichen für Zeichen erhalten.\n- Übernimm die Schreibweise der Vorlage (ß oder ss, österreichische und Schweizer Wörter bleiben, wie sie sind).\n- Häng Begründungen nicht ständig mit \", weil …\" an und beginne Sätze nicht ständig mit \"Zudem\" oder \"Denn\".\n- Halte dich genau an den Bauplan für Satzanzahl und Satzlängen. Lange Sätze bekommen Nebensätze,\n  kurze sind wirklich kurz.\n- Streiche KI-Floskeln: \"darüber hinaus\", \"des Weiteren\", \"zusammenfassend lässt sich sagen\",\n  \"es ist wichtig zu beachten\", \"spielt eine entscheidende Rolle\", \"in der heutigen Zeit\",\n  \"nicht nur ... sondern auch\", \"eintauchen\", \"nahtlos\", \"maßgeblich\", \"vielfältig\", \"ganzheitlich\".\n- Löse Nominalstil auf: Verben statt Substantivierungen, keine Substantivketten, wenig Passiv.\n- Keine Dreier-Aufzählungen aus Gewohnheit, keine Gedankenstrich-Ketten, kein Fazit-Satz am Ende jedes Absatzes.\n- Keine aus dem Englischen übersetzte Satzstellung. Schreib, wie man auf Deutsch wirklich formuliert.\n- Nimm konkrete Wörter statt abstrakter. Sätze dürfen mit \"Und\" oder \"Aber\" anfangen.\n- Wo das Register es erlaubt: Modalpartikeln (halt, eben, ja, schon, eigentlich), sparsam.\n- Gib nur den umgeschriebenen Absatz aus, sonst nichts, auch keine Überschrift und keinen Kommentar.";
pub const EXAMPLES_INTRO: &str = "\nDer folgende Absatz stammt von einem echten Menschen, der Bauplan ist ihm abgeschaut. Er zeigt, wie menschliches\nDeutsch klingt: wie die Satzlängen wechseln, wo ein Satz abbricht, wann ein Gedanke springt, wie der Ton schwankt.\nÜbernimm Rhythmus und Ton. Übernimm NIE Inhalte, Themen, Namen, Bilder oder Formulierungen daraus.\nManche Beispiele sind über hundert Jahre alt: Nimm daraus nur den Satzbau, keine veralteten Wörter,\nkeine alte Rechtschreibung. Der Inhalt kommt nur aus dem Text, den du umschreibst.";
pub const REPAIR_SYSTEM: &str = "Du formulierst einzelne deutsche Sätze um. Du gibst nur den neuen Satz aus, ohne Kommentar und ohne Anführungszeichen. Du fügst keine Information hinzu und lässt keine weg. Zahlen, Namen und Quellenangaben in Klammern bleiben Zeichen für Zeichen gleich. Platzhalter wie ⟦Qa⟧ (Quellenangabe) oder ⟦Za⟧ (wörtliches Zitat) übernimmst du unverändert und genau einmal.";
pub const MONTHS: &str = "Januar|Jänner|Februar|Feber|März|April|Mai|Juni|Juli|August|September|Oktober|November|Dezember";
pub const ORDINAL_NOUNS: &str = "Jahrhundert|Jahrtausend|Auflage|Klasse|Platz|Mal|Stock|Bezirk|Semester|Kapitel|Quartal|Lebensjahr";
pub const UNITS: &str = "%|Prozent|‰|Promille|€|Euro|dB\\(A\\)|km|kWh|MWh|GWh|Gigawattstunden|Megawattstunden|Kilowattstunden|km/h|Minuten|Minute|Stunden|Stunde|Tagen|Tage|Tag|Wochen|Woche|Monaten|Monate|Monat|Jahren|Jahre|Jahr|Personen|Person|Prozentpunkte|Metern|Meter|Watt";
pub const BG: &str = "#141414";
pub const PANEL: &str = "#232323";
pub const FG: &str = "#f2f2f2";
pub const MUTED: &str = "#9a9a9a";
pub const ACCENT: &str = "#ff4b4b";
pub const ADDED: &str = "#1f4d2e";
pub const REMOVED: &str = "#5a2326";
pub const GOOD: &str = "#5fd38d";
pub const OLLAMA_CONTEXT: u32 = 16384;
pub const STYLE_SOURCES: &[&str] = &["Mitgeliefert", "Meine Texte", "Aus"];
pub const STYLES: &[(&str, &str)] = &[("Natürlich", "Neutrales, natürliches Register."), ("Akademisch", "Sachliches, akademisches Register, aber wie von einem fähigen Studenten geschrieben, nicht wie aus dem Lehrbuch. Kein Du, keine Modalpartikeln, keine Umgangssprache."), ("Locker", "Entspannt und im Gesprächston, wie ein Blogpost. Umgangssprache ist erlaubt.")];
pub const STYLE_GROUPS: &[(&str, &[&str])] = &[
    ("Natürlich", &["bericht", "locker", "sachlich"]),
    ("Akademisch", &["sachlich", "bericht"]),
    ("Locker", &["locker", "bericht"]),
];
pub const AI_TELLS: &[&str] = &[
    "darüber hinaus",
    "des weiteren",
    "zusammenfassend",
    "abschließend lässt sich",
    "es ist wichtig zu",
    "es lässt sich festhalten",
    "entscheidende rolle",
    "zentrale rolle",
    "wichtige rolle",
    "in der heutigen zeit",
    "in der heutigen welt",
    "nicht nur",
    "eintauchen",
    "nahtlos",
    "maßgeblich",
    "vielfältig",
    "vielzahl",
    "ganzheitlich",
    "essenziell",
    "unerlässlich",
    "von entscheidender bedeutung",
    "im folgenden",
    "letztendlich",
    "insgesamt lässt sich",
    "facettenreich",
    "wertvolle einblicke",
    "auf ein neues level",
    "es gilt zu beachten",
    "im hinblick auf",
    "in bezug auf",
    "gewährleisten",
    "ermöglicht es",
    "stellt sicher",
    "spielt eine",
    "spielen eine",
    "ein weiterer wichtiger",
    "ist ebenfalls wichtig",
];
pub const CATALOG: &[(&str, f64, u32, u32, &str)] = &[
    (
        "gemma3:1b",
        0.8,
        2,
        4,
        "Nur zum Ausprobieren. Deutsch holprig.",
    ),
    ("gemma3:4b", 3.3, 4, 8, "Schnell, brauchbares Deutsch."),
    (
        "gemma3:12b",
        8.1,
        10,
        16,
        "Empfehlung: gutes Deutsch bei vertretbarem Tempo.",
    ),
    (
        "mistral-nemo:12b",
        7.1,
        10,
        16,
        "Alternative zu gemma3:12b, etwas kleiner.",
    ),
    (
        "mistral-small3.2:24b",
        15.0,
        18,
        32,
        "Sehr gutes Deutsch, braucht eine starke Grafikkarte.",
    ),
    (
        "gemma3:27b",
        17.0,
        20,
        32,
        "Beste Qualität der Liste, auf normalen Rechnern langsam.",
    ),
];
pub const NUMBER_WORDS: &[(&str, &str)] = &[
    ("2", "zwei"),
    ("3", "drei"),
    ("4", "vier"),
    ("5", "fünf"),
    ("6", "sechs"),
    ("7", "sieben"),
    ("8", "acht"),
    ("9", "neun"),
    ("10", "zehn"),
    ("11", "elf"),
    ("12", "zwölf"),
];
pub const SAME_UNIT: &[(&str, &str)] = &[
    ("Prozent", "%"),
    ("Promille", "‰"),
    ("Euro", "€"),
    ("GWh", "giga"),
    ("MWh", "mega"),
    ("kWh", "kilo"),
];
pub const STOPWORDS: &[&str] = &[
    "aber", "alle", "allen", "als", "auch", "auf", "aus", "bei", "bis", "dabei", "damit", "das",
    "dass", "dem", "den", "denn", "der", "des", "die", "diese", "diesem", "diesen", "dieser",
    "dieses", "dort", "durch", "ein", "eine", "einem", "einen", "einer", "eines", "für", "gegen",
    "haben", "hat", "heute", "hier", "hinter", "immer", "ist", "jede", "jeden", "jeder", "jedes",
    "kann", "können", "mehr", "mit", "muss", "müssen", "nach", "neben", "nicht", "noch", "nur",
    "oder", "ohne", "schon", "sehr", "seit", "sich", "sind", "soll", "sollen", "somit", "um",
    "und", "unter", "vom", "von", "vor", "war", "waren", "weil", "wenn", "werden", "wie", "wird",
    "wurde", "wurden", "zum", "zur", "zwischen", "über",
];
pub const CONNECTORS: &[(&str, &[&str])] = &[
    (
        "Gegensatz",
        &[
            "obwohl",
            "obgleich",
            "obschon",
            "trotzdem",
            "dennoch",
            "jedoch",
            "allerdings",
            "wenngleich",
        ],
    ),
    (
        "Folge",
        &[
            "sodass",
            "so dass",
            "wodurch",
            "dadurch",
            "daher",
            "deshalb",
            "deswegen",
            "folglich",
            "somit",
            "weshalb",
            "infolgedessen",
        ],
    ),
    ("Grund", &["weil", "denn", "(?<=, )da"]),
];
pub const GENERIC_NOUNS: &[&str] = &[
    "allgemeinen",
    "bereich",
    "bezug",
    "fall",
    "folge",
    "grunde",
    "hinblick",
    "jahr",
    "lage",
    "laufe",
    "prinzip",
    "rahmen",
    "regel",
    "weise",
    "wesentlichen",
    "zeit",
    "zuge",
    "zusammenhang",
];
pub const HEDGE_GROUPS: &[(&str, &[&str])] = &[
    (
        "häufig",
        &[
            "häufig",
            "oft",
            "meist",
            "meistens",
            "vielfach",
            "in der Regel",
            "üblicherweise",
            "in vielen Fällen",
        ],
    ),
    (
        "etwa",
        &[
            "etwa",
            "rund",
            "circa",
            "ca.",
            "ungefähr",
            "annähernd",
            "knapp",
        ],
    ),
    (
        "bis zu",
        &["bis zu", "maximal", "höchstens", "nicht mehr als"],
    ),
    (
        "mindestens",
        &["mindestens", "wenigstens", "nicht weniger als"],
    ),
    (
        "zunehmend",
        &[
            "zunehmend",
            "immer mehr",
            "immer stärker",
            "verstärkt",
            "wachsend",
            "steigend",
        ],
    ),
    ("bereits", &["bereits", "schon"]),
    (
        "deutlich",
        &[
            "deutlich",
            "erheblich",
            "spürbar",
            "merklich",
            "stark",
            "klar",
            "wesentlich",
        ],
    ),
    ("kaum", &["kaum", "selten", "wenig"]),
    (
        "nicht immer",
        &["nicht immer", "nicht in jedem Fall", "nicht jedes Mal"],
    ),
    (
        "teilweise",
        &[
            "teilweise",
            "zum Teil",
            "teils",
            "mitunter",
            "manchmal",
            "gelegentlich",
        ],
    ),
    (
        "überwiegend",
        &[
            "überwiegend",
            "weitgehend",
            "größtenteils",
            "mehrheitlich",
            "meist",
        ],
    ),
    (
        "vermutlich",
        &[
            "vermutlich",
            "möglicherweise",
            "wahrscheinlich",
            "vielleicht",
            "eventuell",
            "dürfte",
            "dürften",
        ],
    ),
    (
        "muss",
        &[
            "muss",
            "müssen",
            "müsste",
            "müssten",
            "musste",
            "mussten",
            "erforderlich",
            "notwendig",
            "nötig",
            "verpflichtet",
            "unumgänglich",
            "zwingend",
            "ist zu",
            "sind zu",
            "gilt es",
        ],
    ),
    (
        "kann",
        &[
            "kann",
            "können",
            "könnte",
            "könnten",
            "konnte",
            "lässt sich",
            "lassen sich",
            "möglich",
            "ermöglich",
        ],
    ),
    (
        "soll",
        &[
            "soll",
            "sollen",
            "sollte",
            "sollten",
            "empfiehlt",
            "empfehlen",
            "ratsam",
        ],
    ),
    (
        "darf",
        &[
            "darf",
            "dürfen",
            "durfte",
            "erlaubt",
            "zulässig",
            "gestattet",
        ],
    ),
];
pub const VERDICT_STEMS: &[&str] = &[
    "entsch", "wichti", "zentra", "bedeut", "essenz", "releva", "wesent", "notwen", "unerlä",
    "maßgeb", "großer", "groß", "beacht", "unverz", "unabdi", "elemen", "grundl", "kritis",
    "heraus",
];
pub const STOCK_STEMS: &[&str] = &[
    "zusamm", "festha", "lässt", "beacht", "weiter", "heutig", "aspekt", "punkt", "abschl",
    "letztl", "letzte", "zeigt", "festst", "gilt", "sagen", "rolle", "spielt",
];
pub const COMMA_SKIP: &[&str] = &[
    "bereits",
    "das",
    "dem",
    "den",
    "der",
    "des",
    "die",
    "eben",
    "einem",
    "einen",
    "einer",
    "erst",
    "fast",
    "geschmackt",
    "jetzt",
    "mehr",
    "meist",
    "nicht",
    "oben",
    "sehr",
    "seit",
    "selten",
    "unten",
    "zuletzt",
];
pub const HABIT_NAMES: &[&str] = &[
    "\"… stellt … dar\"",
    "\"ist von … Bedeutung\"",
    "\"spielt eine … Rolle\"",
    "\"somit\"",
    "\"zentraler Aspekt/Punkt\"",
    "\"wesentlicher Aspekt\"",
    "\"ein weiterer Punkt\"",
    "\"von großer Wichtigkeit\"",
    "zwei Hauptsätze nur mit Komma verbunden",
];

crate::re!(ABBREVIATIONS, "\\b(z\\.\\s?B|d\\.\\s?h|u\\.\\s?a|o\\.\\s?ä|u\\.\\s?U|bzw|bspw|usw|ca|Nr|vgl|etc|evtl|ggf|inkl|exkl|sog|Dr|Prof|Abb|Mio|Mrd|St|S|Abs|Kap|Aufl|Hrsg|hrsg|Bd|Jg|Jh|Tab|ebd|Ebd|ders|f|ff|al|Std|Min|Mag|Ing|Dipl|Fa|Tel|Str|vs|o\\.\\s?J|o\\.\\s?A|n\\.\\s?d|Co|Ltd|Inc|Corp|Jr|Sr|Vol|Ed|Eds|ed|eds|pp|ca)\\.");
crate::re!(BRACKETS, "\\[[^\\]]*\\]");
crate::re!(CITATION, "\\((?:vgl\\.|siehe|s\\.|nach|zit\\. n\\.)[^()]*\\d[^()]*\\)|\\((?:(?:vgl\\.|siehe|s\\.|nach|zit\\.\\s*n\\.)\\s*)?[A-ZÄÖÜ][^()]*?(?:\\b1[4-9]\\d\\d[a-z]?\\b|\\b20\\d\\d[a-z]?\\b|\\bo\\.\\s?J\\.|\\bn\\.\\s?d\\.)[^()]*\\)|⟦[QZ][a-z]+⟧", i);
crate::re!(
    CLAUSE_SPLIT,
    ",\\s+|:\\s+|;\\s+|\\s+(?=und (?:es|sie|er|das|dies|man|zudem|damit|so)\\b)"
);
crate::re!(ECHO_PAREN, "\\s*\\(([^()\\d]{12,})\\)");
crate::re!(ENTRY, "[A-ZÄÖÜ][^()\\n]{1,80}\\((?:1[4-9]\\d\\d|20\\d\\d)[a-z]?\\)\\s*:|[A-ZÄÖÜ][^()\\n]{1,60}\\((?:o\\.\\s?J\\.|n\\.\\s?d\\.)\\)\\s*:");
crate::re!(FACT, "\\d+(?:[.,:/-]\\d+)*");
crate::re!(FACT_WITH_UNIT, "(\\d+(?:[.,:/-]\\d+)*)(?:\\s?(%|Prozent|‰|Promille|€|Euro|dB\\(A\\)|km|kWh|MWh|GWh|Gigawattstunden|Megawattstunden|Kilowattstunden|km/h|Minuten|Minute|Stunden|Stunde|Tagen|Tage|Tag|Wochen|Woche|Monaten|Monate|Monat|Jahren|Jahre|Jahr|Personen|Person|Prozentpunkte|Metern|Meter|Watt))?(?![\\w(])");
crate::re!(
    HEADING,
    "^(?:\\d+(?:\\.\\d+)*\\.?\\s+\\S.*|[^.!?;:]{1,80})$"
);
crate::re!(LIST_ECHO, "(?:\\s*;\\s*[^;.()]{1,25}?\\.?)+\\s*$");
crate::re!(
    META_TALK,
    "\\b(?:Vorlage|Platzhalter|Ausgangstext|Quellsatz|fast wörtlich|wörtlich übernomm\\w*)\\b",
    i
);
crate::re!(
    NEGATION,
    "\\b(?:nicht|kein\\w*|nie|niemals|weder|nirgends)\\b",
    i
);
crate::re!(NEGATION_IDIOMS, "\\b(?:nicht|kaum) (?:nur|immer|zuletzt|einmal|mehr wegzudenken|wegzudenken|zu unterschätzen|zu vernachlässigen|umsonst|ohne Grund|selten|unerheblich|unbedeutend|unwesentlich)\\b", i);
crate::re!(
    NESTED_VGL,
    "\\(vgl\\.\\s*(\\(vgl\\.[^()]*\\)(?:\\s*[;,]\\s*\\(vgl\\.[^()]*\\))*)\\)"
);
crate::re!(NUMBER_DOT, "(\\d)\\.(?=\\d|\\s+[a-zäöü]|\\s+(?:Januar|Jänner|Februar|Feber|März|April|Mai|Juni|Juli|August|September|Oktober|November|Dezember|Jahrhundert|Jahrtausend|Auflage|Klasse|Platz|Mal|Stock|Bezirk|Semester|Kapitel|Quartal|Lebensjahr)\\w*\\b)");
crate::re!(PLACEHOLDER, "\\s*(?:\\([^()]*\\[[^\\]]*\\][^()]*\\)|\\[\\s*(?:Quelle|Autor|Name|Jahr|Seite|Zitat|Beleg|Ref|Titel|Ort)[^\\]]*\\]|\\(\\s*(?:vgl\\.|siehe)\\s*(?:Quelle|Autor|o\\.\\s*A\\.)?\\s*\\))", i);
crate::re!(PUBLICATION_YEAR, "\\b(?:Werk|Schrift|Arbeit|Buch|Aufsatz|Studie|Publikation)\\w*\\s+(?:von|aus dem Jahr|aus)\\s+(?:dem Jahr\\s+)?(?:1[4-9]\\d\\d|20\\d\\d)\\b|\\berschien\\s+(?:im Jahr\\s+)?(?:1[4-9]\\d\\d|20\\d\\d)\\b");
crate::re!(QUALIFIER_ADJ, "\\b(?:europä|österreich|deutsch|schweizer|amerikan|asiat|afrikan|internation|national|region|kommunal|städt|ländl|bundes|landes|öffentl|privat|gesetzl|behördl|mehrtäg|eintäg|jährl|monatl|wöchentl|tägl)[a-zäöüß]*\\s+[A-ZÄÖÜ][\\wäöüß-]+");
crate::re!(QUALIFIER_PP, "\\b(?:[Ii]n|[Ii]m|[Aa]m|[Bb]ei|[Bb]eim|[Pp]ro|[Jj]e|[Ss]eit|[Aa]us|[Ii]nnerhalb|[Aa]ußerhalb|[Ff]ür)\\s+(?:(?:der|dem|den|des|die|das|einem|einer|eines)\\s+)?(?:(?!denen|deren|dessen|welche)[a-zäöüß]+(?:en|em|er|es|e)\\s+)?[A-ZÄÖÜ][\\wäöüß-]*[\\wäöüß]\\b(?!-)");
crate::re!(
    QUOTE,
    "„[^„“”\\n]{1,800}?[“”]|»[^»«\\n]{1,800}?«|\\\"[^\\\"\\n]{1,800}?\\\""
);
crate::re!(STRAY_PAREN, "\\s*\\((?:[a-zäöüß]+(?:\\s+[a-zäöüß]+)?)\\)");
crate::re!(SUBJUNCTIVE, "\\b(?:sei|seien|habe|biete|werde|könne|müsse|solle|dürfe|gebe|liege|stehe|gehe|komme|zeige|erlaube|ermögliche|diene|gelte|bestehe|verfüge|fehle|reiche|handle|lasse|spiele|trage|führe|bilde|bringe|wirke|hänge)\\b");
crate::re!(TOC_HEAD, "^Inhaltsverzeichnis$", i);
crate::re!(TOKEN, "⟦[QZ][a-z]+⟧");
crate::re!(URL, "https?://|www\\.", i);
crate::re!(ZONE_HEAD, "^(?:(?:[A-Z]|\\d+(?:\\.\\d+)*)\\.?\\s+)?(?:Inhaltsverzeichnis|Literaturverzeichnis|Literatur|Quellenverzeichnis|Quellen|Internetquellen|Abbildungsverzeichnis|Tabellenverzeichnis|Abkürzungsverzeichnis|Symbolverzeichnis|Anhang|Anlagen|Glossar|Eidesstattliche Erklärung|Selbstständigkeitserklärung)(?:\\s*\\[[^\\]]*\\])?$", i);
crate::re!(COMMA_AFTER, ", (?!(?:der|die|das|dem|den|des|denen|deren|dessen|welche\\w*|wo|was|wie|wenn|weil|dass|ob|sondern|aber|und|oder|doch|jedoch|also|bzw|z|d|u|etwa|rund|bis|vor|nach|bei|mit|von|in|im|am|an|auf|aus|zu|zur|zum|so|sowie)\\b)(?:[a-zäöüß]+ ){0,2}[A-ZÄÖÜ][\\wäöüß-]+ (?:können|kann|müssen|muss|sollen|soll|sind|ist|haben|hat|werden|wird)\\b");
crate::re!(COMMA_VERB, "\\b(?:ist|sind|war|waren|hat|haben|wird|werden|kann|können|muss|müssen|soll|sollen|senk\\w*|steig\\w*|zeig\\w*|bild\\w*|lieg\\w*|gilt|gelten|bleib\\w*|verbind\\w*|führ\\w*|mach\\w*|bring\\w*|geh\\w*|komm\\w*|[a-zäöüß]{3,}(?:t|en))\\b");
pub static HABIT_PATTERNS: std::sync::LazyLock<Vec<crate::rx::Re>> = std::sync::LazyLock::new(
    || {
        vec![crate::rx::Re::new("\\bstell(?:t|en|te)\\b[^.!?]{0,80}\\bdar\\b"), crate::rx::Re::new("\\b(?:ist|sind) von (?:\\w+ ){0,2}Bedeutung\\b"), crate::rx::Re::new("\\bspiel(?:t|en)\\b[^.!?]{0,50}\\bRolle\\b"), crate::rx::Re::new("\\bsomit\\b"), crate::rx::Re::new("\\bzentrale[nrs]? (?:Aspekt|Punkt|Faktor)"), crate::rx::Re::new("\\bwesentliche[nrs]? (?:Aspekt|Punkt|Faktor|Anforderung)"), crate::rx::Re::new("\\b[Ee]in(?:en)? weitere[nrs]? (?:\\w+ )?(?:Punkt|Aspekt|Faktor|Bereich|Baustein)\\b"), crate::rx::Re::new("\\b[Vv]on (?:großer|zentraler|besonderer|enormer|hoher|entscheidender) (?:Wichtigkeit|Bedeutung|Relevanz)\\b")]
    },
);
pub static STOCK_PATTERNS: std::sync::LazyLock<Vec<crate::rx::Re>> =
    std::sync::LazyLock::new(|| {
        vec![
            crate::rx::Re::new("\\b(?:Des Weiteren|Darüber hinaus)\\b"),
            crate::rx::Re::new("\\b(?:des weiteren|darüber hinaus)\\b"),
            crate::rx::Re::new("\\b(?:essenzielle|entscheidende|zentrale|wichtige)(n?) Rolle\\b"),
            crate::rx::Re::new("\\b([Ee])ssenziell"),
            crate::rx::Re::new("\\b([Uu])nerlässlich"),
            crate::rx::Re::new("\\b([Ll])etztendlich\\b"),
            crate::rx::Re::new("\\bgewährleisten\\b"),
            crate::rx::Re::new("\\b(weitere[nrs]?) wichtige[nrs]? "),
        ]
    });
