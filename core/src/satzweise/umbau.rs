//! Umbau: Sätze teilen, verbinden und anders anfangen, statt nur Wörter zu tauschen. Dafür bekommt das Prüfmodell kleine
//! Einheiten aus einem oder zwei Sätzen und schreibt vier Fassungen. Geprüft wird danach wieder Satz für Satz: Jeder neue
//! Satz muss sich einem alten zuordnen lassen, und zusammen müssen sie alles sagen, was der alte gesagt hat.
//!
//! Ein Satz mit Quelle bleibt immer genau ein Satz und wird mit keinem anderen verbunden. So belegt die Quelle hinterher
//! dieselbe Aussage wie vorher.

use std::ops::Range;

use super::*;

/// So viele Wörter dürfen zwei Sätze zusammen haben, um gemeinsam umgebaut zu werden. Verbinden lohnt sich nur bei kurzen.
const PAAR_WOERTER: usize = 30;
/// Ab so vielen Wörtern darf ein Satz ohne Quelle zwei werden.
const TEILBAR: usize = 15;
/// Darüber wird ein Satz mit Quelle kaum je fehlerfrei umgebaut.
const EINZELN_WOERTER: usize = 29;
/// Sätze mit "stellt einen wesentlichen Aspekt dar" gelingen auch etwas länger.
const FLOSKEL_WOERTER: usize = 35;
/// So viele Fassungen mit kleinen Mängeln darf das Modell nachbessern.
const NACHBESSERN: usize = 1;
/// Mit mehr Mängeln lohnt sich das Nachbessern nicht.
const MAENGEL_HOECHSTENS: usize = 3;
/// Ein geteilter Satz darf dem alten ähnlicher bleiben, weil sich schon der Bau geändert hat.
const GETEILT_NAH: f64 = 0.9;

// Vier feste Bauaufträge statt "bau um": Ohne sie tauscht gemma3 nur Wörter und lässt den Satz, wie er ist.
const BAUEN: &str = "Du baust Sätze aus einer deutschen Arbeit um, so wie ein Student sie selbst schreiben würde. Zu jedem Text \
bekommst du Aufträge. Du schreibst zu jedem Auftrag eine Fassung, jede in eine eigene Zeile, nummeriert, ohne Kommentar.
Alles aus dem Text steht auch in jeder Fassung: jede Aussage, jede Zahl, jedes Fachwort, jedes Eigenschaftswort und jedes kleine \
Wort wie kann, sollte, oft, bereits, insbesondere, nicht. Nichts kommt dazu, auch keine Wertung. Zeichen wie ⟦Qa⟧ sind \
Quellenangaben und stehen am Ende des Satzes. Hat der Text keine, hat die Fassung auch keine.
Nimm einfache Verben, schreib aktiv, ohne \"man\" und ohne \"wir\". Das Deutsch ist fehlerfrei. Den Satzteil aus dem Auftrag \
setzt du in den richtigen Fall und mit Artikel, wo einer hingehört.

Beispiel:
Text: Die Untersuchung zeigt, dass die Leistung einer Mühle nicht allein von der Größe der Flügel abhängt, sondern auch von der \
Lage des Hügels ⟦Qa⟧.
Aufträge:
1. Fang an mit \"Lage des Hügels\".
2. Fang an mit \"Größe der Flügel\".
3. Fang an mit \"Wie\".
4. Setz einen Doppelpunkt.
1. Die Lage des Hügels bestimmt laut der Untersuchung die Leistung einer Mühle mit, nicht nur die Größe der Flügel ⟦Qa⟧.
2. Die Größe der Flügel allein entscheidet der Untersuchung zufolge nicht über die Leistung einer Mühle, auch die Lage des \
Hügels zählt ⟦Qa⟧.
3. Wie viel eine Mühle leistet, hängt der Untersuchung zufolge nicht nur von der Größe der Flügel ab, sondern auch von der Lage \
des Hügels ⟦Qa⟧.
4. Die Untersuchung zeigt: Neben der Größe der Flügel beeinflusst auch die Lage des Hügels die Leistung einer Mühle ⟦Qa⟧.";

// Die Note für einzelne Sätze ließ von 13 guten Umbauten nur 5 durch, diese 12. Was sie übersieht, fangen die Regeln in
// [`bezug_verrutscht`] ab.
const NOTE_UMBAU: &str = "Du bist ein strenger Lektor. Text B soll Text A ersetzen und ist absichtlich anders gebaut. Prüf nur \
zwei Dinge: Sagt B alles, was A sagt, und nichts anderes? Ist B einwandfreies Deutsch? Gib B eine Note von 1 bis 5: 1 = beides \
stimmt, 3 = eine Aussage ist verschoben oder der Satz ist holprig, 5 = B sagt etwas anderes, etwas fehlt oder das Deutsch ist \
falsch. Andere Reihenfolge, geteilte Sätze, \"laut\" statt \"zeigt, dass\", \"auch\" statt \"sondern auch\" und Verben statt \
Nomen sind kein Fehler. Antworte nur mit der Zahl.

Beispiele:
Text A: Die Untersuchung zeigt, dass der Ertrag nicht nur vom Wetter abhängt, sondern auch vom Boden.
Text B: Auch der Boden beeinflusst laut der Untersuchung den Ertrag, nicht nur das Wetter.
Antwort: 1
Text A: Die Untersuchung zeigt, dass der Ertrag nicht nur vom Wetter abhängt, sondern auch vom Boden.
Text B: Der Ertrag beeinflusst laut der Untersuchung auch den Boden, nicht nur das Wetter.
Antwort: 5
Text A: Eine regelmäßige Wartung der Pumpe kann dazu beitragen, Ausfälle zu vermeiden.
Text B: Wenn die Pumpe regelmäßig gewartet wird, kann das helfen, Ausfälle zu vermeiden.
Antwort: 1
Text A: Eine regelmäßige Wartung der Pumpe kann dazu beitragen, Ausfälle zu vermeiden.
Text B: Ausfälle zu vermeiden, kann eine regelmäßige Wartung der Pumpe dazu beitragen.
Antwort: 5
Text A: Insgesamt stellt der Druck einen wesentlichen Aspekt der Planung dar.
Text B: Für die Planung ist der Druck insgesamt wesentlich.
Antwort: 1
Text A: Ein stabiler Druck muss sichergestellt werden.
Text B: Einen stabiler Druck muss es geben.
Antwort: 5";

/// Ein Vorbild für jeden häufigen Bau. Ins Gespräch kommen nur die, die zum Satz passen, sonst wird die Anfrage zu lang.
static VORBILDER: &[(&std::sync::LazyLock<crate::rx::Re>, &str)] = &[
    (
        &TUN_KANN,
        "Text: Eine regelmäßige Wartung der Flügel kann dazu beitragen, Risse zu vermeiden und die Kosten langfristig zu senken.
Aufträge:
1. Fang an mit \"Wenn\". Mach aus \"Wartung\" ein Verb.
2. Fang an mit \"Risse\".
1. Wenn die Flügel regelmäßig gewartet werden, kann das helfen, Risse zu vermeiden und die Kosten langfristig zu senken.
2. Risse lassen sich eher vermeiden, wenn die Flügel regelmäßig gewartet werden, und auch die Kosten können so langfristig sinken.",
    ),
    (
        &ERMOEGLICHT_ZU,
        "Text: Ergänzend ermöglicht eine regelmäßige Kontrolle der Flügel, frühzeitig auf Risse zu reagieren.
Aufträge:
1. Fang an mit \"Wer\". Mach aus \"Kontrolle\" ein Verb.
2. Fang an mit \"Risse\".
1. Wer außerdem die Flügel regelmäßig kontrolliert, kann frühzeitig auf Risse reagieren.
2. Auf Risse lässt sich außerdem frühzeitig reagieren, wenn die Flügel regelmäßig kontrolliert werden.",
    ),
    (
        &WAEHREND_UM,
        "Text: Während Müller auf gleichmäßigen Wind angewiesen sind, um feines Mehl zu mahlen, empfinden Nachbarn bereits leise \
Flügel häufig als störend ⟦Qa⟧.
Aufträge:
1. Fang an mit \"bereits leise Flügel\".
2. Fang an mit \"um feines Mehl zu mahlen\".
1. Bereits leise Flügel empfinden Nachbarn häufig als störend, Müller dagegen brauchen gleichmäßigen Wind, um feines Mehl zu \
mahlen ⟦Qa⟧.
2. Um feines Mehl zu mahlen, brauchen Müller gleichmäßigen Wind, während Nachbarn bereits leise Flügel häufig als störend \
empfinden ⟦Qa⟧.",
    ),
    (
        &DURCH_LAESST_SICH,
        "Text: Durch den Einsatz von Kugellagern lässt sich die Reibung der schweren Welle um bis zu 20 % senken ⟦Qa⟧.
Aufträge:
1. Fang an mit \"Kugellager\".
2. Fang an mit \"Reibung der schweren Welle\".
1. Kugellager können die Reibung der schweren Welle um bis zu 20 % senken ⟦Qa⟧.
2. Die Reibung der schweren Welle lässt sich mit Kugellagern um bis zu 20 % verringern ⟦Qa⟧.",
    ),
    (
        &HAENGT_VON,
        "Text: Gleichzeitig ist zu berücksichtigen, dass die Leistung solcher Mühlen stark von der Lage, etwa der Höhe des Hügels \
und den Bäumen ringsum, beeinflusst wird.
Aufträge:
1. Fang an mit \"Lage\".
2. Fang an mit \"Wie\".
3. Mach zwei Sätze daraus, einer davon ist kurz.
1. Die Lage, etwa die Höhe des Hügels und die Bäume ringsum, beeinflusst dabei stark, was solche Mühlen leisten.
2. Wie viel solche Mühlen leisten, hängt dabei stark von der Lage ab, etwa von der Höhe des Hügels und den Bäumen ringsum.
3. Die Leistung solcher Mühlen hängt dabei stark von der Lage ab. Dazu gehören etwa die Höhe des Hügels und die Bäume ringsum.",
    ),
    (
        &ZWISCHEN_UND,
        "Text: Mühlen am Stadtrand bewegen sich in einem Spannungsfeld zwischen dem lauten Betrieb und dem Ruhebedürfnis der Nachbarn.
Aufträge:
1. Fang an mit \"Ruhebedürfnis der Nachbarn\".
2. Mach zwei Sätze daraus, einer davon ist kurz.
1. Das Ruhebedürfnis der Nachbarn und der laute Betrieb stehen bei Mühlen am Stadtrand in einem Spannungsfeld.
2. Mühlen am Stadtrand stehen in einem Spannungsfeld. Auf der einen Seite steht der laute Betrieb, auf der anderen das \
Ruhebedürfnis der Nachbarn.",
    ),
    (
        &NICHT_ALS_SONDERN,
        "Text: Die Befunde verdeutlichen, dass die Wartung nicht als lästige Pflicht, sondern als fester Teil des Betriebs verstanden \
werden sollte.
Aufträge:
1. Fang an mit \"Wartung\".
2. Fang an mit \"Teil des Betriebs\".
1. Die Wartung sollte den Befunden zufolge nicht als lästige Pflicht gelten, sondern als fester Teil des Betriebs.
2. Als fester Teil des Betriebs sollte die Wartung laut den Befunden gelten, nicht als lästige Pflicht.",
    ),
    (
        &IST_WICHTIG,
        "Text: Insgesamt stellt diese Mühle einen wesentlichen Aspekt der Dorfgeschichte dar.
Aufträge:
1. Fang an mit \"Für\".
2. Sag einfach, dass es wichtig ist.
1. Für die Dorfgeschichte ist diese Mühle insgesamt wesentlich.
2. Diese Mühle ist insgesamt wichtig für die Dorfgeschichte.

Beispiel:
Text: Zudem spielt die Lage der Flügel eine zentrale Rolle bei der Planung des Betriebs.
Aufträge:
1. Fang an mit \"Bei\".
2. Sag einfach, dass es wichtig ist.
1. Bei der Planung des Betriebs ist außerdem die Lage der Flügel entscheidend.
2. Wichtig ist bei der Planung des Betriebs außerdem die Lage der Flügel.",
    ),
];
/// Mehr Vorbilder machen die Fassungen nicht besser, nur die Anfrage länger.
const VORBILDER_HOECHSTENS: usize = 2;

crate::re!(
    TUN_KANN,
    r#"\b(?:kann|können|könnte|könnten|hilft|helfen|trägt|tragen)\b[^.]*\b(?:bei(?:tragen)?|zu)\b"#
);
crate::re!(
    ERMOEGLICHT_ZU,
    r#"\b(?:ermöglich|erlaub)(?:t|en)\b[^.]*,[^.]*\bzu\b"#
);
crate::re!(WAEHREND_UM, r#"^Während\b|,\s+(?:um|während)\s"#);
crate::re!(DURCH_LAESST_SICH, r#"^(?:Durch|Mit|Mithilfe)\b"#);
crate::re!(
    HAENGT_VON,
    r#"\b(?:abhäng\w*|hängt|hängen|beeinflusst|bestimmt)\b"#
);
crate::re!(ZWISCHEN_UND, r#"\bzwischen\b[^.]*\bund\b"#);
crate::re!(NICHT_ALS_SONDERN, r#"\bnicht als\b[^.]*\bsondern\b"#);
// "stellt einen wesentlichen Aspekt dar", "ist von großer Bedeutung", "spielt eine zentrale Rolle"
crate::re!(
    ASPEKT_DAR,
    r#"\bstell(?:t|en|te|ten)\s+([^.;]*?)\s*\b(?:einen|eine|ein)\s+(?:wesentlich|wichtig|zentral|bedeutend|entscheidend|maßgeblich)e[nsr]?\s+(?:Aspekt|Punkt|Faktor|Baustein|Element|Teil)\b([^.;]*?)\s+dar\b"#
);
crate::re!(
    VON_BEDEUTUNG,
    r#"\bvon (?:sehr )?(?:großer|zentraler|wesentlicher|besonderer|entscheidender|hoher) Bedeutung\b"#
);
crate::re!(
    SPIELT_ROLLE,
    r#"\bspiel(?:t|en|te|ten)\s+([^.;]*?)\s*\beine\s+(?:wesentliche|wichtige|zentrale|bedeutende|entscheidende|große)\s+Rolle\b"#
);
crate::re!(
    IST_WICHTIG,
    r#"\bstell(?:t|en|te|ten)\b[^.;]*\b(?:Aspekt|Punkt|Faktor|Baustein|Element|Teil)\b[^.;]*\bdar\b|\bvon (?:sehr )?(?:großer|zentraler|wesentlicher|besonderer|entscheidender|hoher) Bedeutung\b|\bspiel(?:t|en|te|ten)\b[^.;]*\beine\s+[a-zäöüß]+e\s+Rolle\b"#
);
crate::re!(
    WICHTIG,
    r#"\b(?:(?:sehr|besonders)\s+)?(?:wesentlich|zentral|entscheidend|bedeutend|bedeutsam|wichtig)\b"#
);
crate::re!(
    WICHTIG_VORN,
    r#"^(?:Wesentlich|Zentral|Entscheidend|Bedeutend|Wichtig)\b"#
);

/// Die drei Arten, aufgeblasen "ist wichtig" zu sagen, auf ein Wort gebracht.
fn schlicht_wichtig(satz: &str) -> String {
    let s = ASPEKT_DAR.sub(satz, "ist \\1 wichtig\\2");
    let s = SPIELT_ROLLE.sub(&s, "ist \\1 wichtig");
    let s = VON_BEDEUTUNG.sub(&s, "wichtig");
    let s = WICHTIG_VORN.sub(&s, "Wichtig");
    WICHTIG.sub(&s, "wichtig").replace("  ", " ")
}
crate::re!(
    NICHT_A_SONDERN,
    r#"\bnicht ((?:als|in|auf|bei|durch|für|mit|von|aus|an) [^,.;⟦]{3,60}), sondern\b"#
);
crate::re!(
    AUSSERDEM_VORN,
    r#"^(?:Ergänzend|Zudem|Außerdem|Darüber hinaus|Zusätzlich|Des Weiteren|Ferner)\b"#
);
crate::re!(
    AUSSERDEM_WORT,
    r#"\b(?:außerdem|zudem|zusätzlich|ergänzend|darüber hinaus|des Weiteren|ferner|auch)\b"#,
    i
);
// Das gebeugte Verb des Hauptsatzes: im ersten Satz das letzte "kann" oder "lässt sich" vor dem Verb am Ende
crate::re!(
    KANN_VORN,
    r#"^(?:Wer\s[^.,]*,\s+)?(?:[A-ZÄÖÜ][^.,]*\s)?(?:kann|können|sollten?|muss|müssen|lässt sich|lassen sich)\b"#
);
crate::re!(ODER, r#"\boder\b"#);
crate::re!(BRAUCHEN, r#"\bbrauch(?:t|en)\b"#);
crate::re!(MONITORING, r#"\bMonitoring\b"#);
crate::re!(UEBERWACHT, r#"\büberwach(?:t|en|ten?)\b"#);
crate::re!(
    LAUT_WEM,
    r#"\b(?:laut|zufolge|nach Ansicht)\b|, so (?:die|der|das)\b"#
);
crate::re!(WIE_WAS, r#"\bWie ([a-zäöüß]+)\b"#);

fn anleitung(alt: &str) -> String {
    let mut out = BAUEN.to_string();
    for (_, vorbild) in VORBILDER
        .iter()
        .filter(|(re, _)| re.is_match(alt))
        .take(VORBILDER_HOECHSTENS)
    {
        out.push_str("\n\nBeispiel:\n");
        out.push_str(vorbild);
    }
    out
}

const NACHBESSERER: &str = "Du verbesserst einen deutschen Text, der einen anderen ersetzen soll. Du behebst nur die genannten \
Mängel und lässt den Bau der Sätze, wie er ist. Du gibst nur den verbesserten Text aus, ohne Kommentar.";

crate::re!(QUELLE_AM_ENDE, r#"⟦Q[a-z]+⟧[.!?]?$"#);
// "Gleichzeitig ist zu berücksichtigen, dass", "Dabei sollte beachtet werden, dass": Der Vorspann sagt nichts, was nicht
// schon im Satz dahinter steht.
crate::re!(
    ZU_BEACHTEN_VORN,
    r#"^(?:(?:Gleichzeitig|Zugleich|Dabei|Hierbei|Es)\s+)?(?:ist|gilt|sollte|muss)(?:\s+(?:dabei|hierbei|jedoch|auch|es))*\s+(?:zu\s+(?:berücksichtigen|beachten|bedenken)|(?:berücksichtigt|beachtet|bedacht)\s+werden),\s+dass\s+"#
);
crate::re!(
    BEACHTEN,
    r#"\b(?:zu\s)?(?:berücksichtig|beacht|bedenk|bedacht)\w*"#
);
crate::re!(
    ERGAENZEND_VORN,
    r#"(?:^|(?<=[.!?]\s))Ergänzend(?:\s+dazu)?\b"#
);
crate::re!(
    ETWA_BEISPIEL,
    r#"\betwa(?=\s+(?!\d|ein\b|eine\b|zwei\b|drei\b|vier\b|fünf\b|zehn\b|hundert\b|tausend\b|die Hälfte\b))"#
);
crate::re!(
    NICHT_ALLEIN,
    r#"\b([Nn])icht (?:allein|bloß|ausschließlich|lediglich)\b"#
);
crate::re!(
    DAZU_BEITRAGEN,
    r#"\b(?:dazu beitragen|trägt dazu bei|tragen dazu bei)\b"#
);
crate::re!(HELFEN, r#"\b(?:hilft|helfen)\b"#);
// "Dazu zählen die Bebauung und der Wind.": zeigt auf den neuen Satz davor, nicht aus dem Text hinaus.
crate::re!(
    DAZU_ZAEHLT,
    r#"(?<=[.!?]\s)Dazu (?:zählen|zählt|gehören|gehört)\b"#
);
crate::re!(
    HAENGT_AB,
    r#"\b(?:häng(?:t|en)|abhäng\w*|beeinfluss\w*|bestimm(?:t|en)|richte[nt]\w*|beruh\w*)\b"#
);
crate::re!(WIE_SEHR, r#"\bWie (?:stark|sehr|viel|hoch|groß)\b"#);
crate::re!(
    SPANNUNGSFELD,
    r#"\b(?:Spannungsfeld|Spannungsverhältnis) zwischen "#
);
crate::re!(
    SPANNUNG,
    r#"\b(?:Spannungsfeld|Spannungsverhältnis|Spannungen|Spannung)\b"#
);
crate::re!(DASS, r#",\s+dass\b"#);
// "nicht nur A, sondern auch B" lässt sich auf mehrere Arten sagen: "nicht nur A, auch B", "A allein … nicht, auch B",
// "neben A auch B", "B, nicht nur A".
crate::re!(
    NICHT_NUR_SONDERN,
    r#"\b[Nn]icht nur\b[^.;]*\bsondern\b(?:[^.;]*\bauch\b)?"#
);
crate::re!(ALLEIN_NICHT, r#"\ballein\b[^,.;:]*\bnicht\b"#);
crate::re!(NEBEN_AUCH, r#"\b[Nn]eben\b[^.;]*\bauch\b"#);
crate::re!(
    ALS_WAS,
    r#"\bals ([a-zäöüß]{4,})\b(?!\s+[a-zäöüß]*\s*[A-ZÄÖÜ])"#
);
crate::re!(
    BEREITS_WAS,
    r#"\b(?:[Bb]ereits|[Ss]chon)\s+([A-Za-zÄÖÜäöüß]+)"#
);
// "ein nachträgliche Auflage", "kein nachträglicher Auflage"
crate::re!(
    EIN_FALSCH,
    r#"\b[Kk]?[Ee]in\s+(?:[a-zäöüß]{3,}e\s+[A-ZÄÖÜ]|(?:[a-zäöüß]{3,}er\s+)?[A-ZÄÖÜ][a-zäöüß]*(?:ung|heit|keit|age|tion|tät|schaft|anz|enz)\b)"#
);
// "die damit verbundenen technischen Unsicherheit": Hinter "die" endet das Eigenschaftswort bei Einzahl auf -e.
crate::re!(
    DIE_FALSCH,
    r#"\b[Dd]ie\s+(?:(?:damit|davon|darin|daraus|dabei|dadurch|sehr|besonders)\s+)?(?:(?!zwischen|neben|gegen|wegen)[a-zäöüß]{3,}en\s+){1,2}[A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]*(?:ung|heit|keit|schaft|tion|tät|anz|enz)\b"#
);
crate::re!(
    NICHT_NUR_DIES,
    r#",\s+nicht (?:nur|allein) (?:diese[rsnm]?|dies|sie|er|es)\b"#
);
// Ein Teil, der für sich allein etwas behauptet
crate::re!(
    EIGENE_AUSSAGE,
    r#"[.;:]\s+|,\s+und\s+|\s+und\s+(?=(?:das|dies)\s)"#
);
crate::re!(
    NEBENSATZ_WORT,
    r#"\b(?:während|weil|obwohl|da|wobei|aber|jedoch|und|sondern)\b[^.]*\b(?:ist|sind|hat|haben|wird|werden|[a-zäöüß]+t)\b"#
);
// "Die Ergebnisse zeigen:" behauptet noch nichts.
crate::re!(
    WER_SAGT_KURZ,
    r#"\b(?:zeig|verdeutlich|beleg|bestätig|ergab|ergib|ergeb|leg)[a-zäöüß]*$"#
);
crate::re!(
    MODAL,
    r#"\b(?:kann|können|könnten?|sollten?|soll|sollen|muss|müssen|darf|dürfen|dürften?)\b"#
);
crate::re!(TEIL_SATZ, r#"[,;:]\s+|\s+und\s+"#);

/// Gleiches gleich schreiben, bevor verglichen wird. Beide Seiten gehen hier durch.
fn angleichen(alt: &str, neu: &str) -> (String, String) {
    let mut a = alt.to_string();
    let mut n = neu.to_string();
    if IST_WICHTIG.is_match(&a) {
        a = schlicht_wichtig(&a);
        n = schlicht_wichtig(&n);
    }
    if ZU_BEACHTEN_VORN.is_match(&a) && !BEACHTEN.is_match(&n) {
        a = ZU_BEACHTEN_VORN.sub(&a, "");
        // "Dabei" und "zugleich" dürfen den Vorspann ersetzen.
        for wort in ["dabei ", "Dabei ", "zugleich ", "gleichzeitig "] {
            if n.contains(wort) {
                a = format!("Dabei {a}");
                n = n.replacen(wort, "dabei ", 1);
                break;
            }
        }
    }
    a = ERGAENZEND_VORN.sub(&a, "Außerdem");
    a = ETWA_BEISPIEL.sub(&a, "beispielsweise");
    n = ETWA_BEISPIEL.sub(&n, "beispielsweise");
    a = NICHT_ALLEIN.sub(&a, "\\1icht nur");
    n = NICHT_ALLEIN.sub(&n, "\\1icht nur");
    if DAZU_BEITRAGEN.is_match(&a) && !DAZU_BEITRAGEN.is_match(&n) && HELFEN.is_match(&n) {
        a = DAZU_BEITRAGEN.sub(&a, "helfen");
    }
    n = DAZU_ZAEHLT.sub(&n, "Hierzu zählen");
    // "in einem Spannungsfeld zwischen A und B" → "A und B stehen in einem Spannungsverhältnis"
    if SPANNUNGSFELD.is_match(&a) && SPANNUNG.is_match(&n) {
        a = SPANNUNGSFELD.sub(&a, "Spannung ");
        n = SPANNUNG.sub(&n, "Spannung").replacen("zwischen ", "", 1);
    }
    // "Die Leistung hängt … ab" → "Wie viel sie leistet, hängt … ab"
    if HAENGT_AB.is_match(&a) {
        n = WIE_SEHR.sub(&n, "Wie");
    }
    // "nicht als Pflicht, sondern als Teil" → "als Teil, nicht als Pflicht": Verneint wird noch dasselbe.
    if let Some(m) = NICHT_A_SONDERN.search(&a) {
        let (ganz, verneint) = (m.as_str().to_string(), m.g(1).to_string());
        if !n.contains("sondern") && n.contains(&format!("nicht {verneint}")) {
            a = a.replacen(&ganz, &format!("nicht {verneint},"), 1);
        }
    }
    // "auf Wind angewiesen sein" heißt "Wind brauchen".
    if a.contains("angewiesen") {
        n = BRAUCHEN.sub(&n, "benötigen");
    }
    if MONITORING.is_match(&a) && UEBERWACHT.is_match(&n) {
        a = MONITORING.sub(&a, "Überwachung");
        n = UEBERWACHT.sub(&n, "Überwachung");
    }
    if NICHT_NUR_SONDERN.is_match(&a) && !NICHT_NUR_SONDERN.is_match(&n) {
        let gleich = if ALLEIN_NICHT.is_match(&n) && n.contains(" auch ") {
            Some(n.replacen("allein ", "", 1).replacen(" nicht", "", 1))
        } else if n.contains("nicht nur ") {
            Some(n.replacen("nicht nur ", "", 1))
        } else if NEBEN_AUCH.is_match(&n) {
            Some(n.clone())
        } else {
            None
        };
        if let Some(gleich) = gleich {
            n = gleich;
            a = a
                .replacen("nicht nur ", "", 1)
                .replacen("Nicht nur ", "", 1)
                .replacen("sondern ", "", 1);
        }
    }
    (a, n)
}

/// Was die übrigen Regeln beim Umbauen nicht sehen, weil sie auf kleinere Änderungen zugeschnitten sind.
fn bezug_verrutscht(alt: &str, neu: &str) -> Vec<String> {
    let mut out = Vec::new();
    let w_neu = woerter(neu);
    // "empfinden … als störend" → "empfinden … häufig"
    for m in ALS_WAS.find_iter(alt) {
        let was = m.g(1);
        if !ist_stoppwort(was) && !kommt_vor(was, &w_neu) {
            out.push(format!("Das fehlt und muss wieder hinein: \"als {was}\"."));
        }
    }
    // "bereits moderate Pegel" → "moderate Pegel bereits häufig": "bereits" gehört jetzt zu etwas anderem.
    if let (Some(a), Some(n)) = (BEREITS_WAS.search(alt), BEREITS_WAS.search(neu)) {
        let (vorher, nachher) = (a.g(1).to_string(), n.g(1).to_string());
        let vor_nomen = eigenschaften(alt).contains(&py::lower(&vorher)) || ist_gross(&vorher);
        if vor_nomen && stamm(&vorher) != stamm(&nachher) {
            out.push(format!("\"bereits\" gehört direkt vor \"{vorher}\"."));
        }
    }
    // "die subjektive Belästigung hängt ab von" → "Wie subjektiv eine Belästigung ist": Das ist eine andere Frage.
    if WIE_WAS.find_iter(neu).iter().any(|m| {
        eigenschaften(alt)
            .iter()
            .any(|e| GEBEUGT.is_match(e) && stamm(e) == stamm(m.g(1)))
    }) {
        out.push("Hinter \"Wie\" gehört das, was sich ändert, nicht das Eigenschaftswort.".into());
    }
    // "aus Holz, Stein oder Eisen" → "aus Holz, Stein, Eisen"
    if ODER.count(neu) < ODER.count(alt) {
        out.push("\"oder\" fehlt.".into());
    }
    // "Insbesondere die Mühle dreht sich" → "Insbesondere dreht sich die Mühle"
    if let (Some(a), Some(n)) = (INSBESONDERE_WAS.search(alt), INSBESONDERE_WAS.search(neu)) {
        let (vorher, nachher) = (a.g(1).to_string(), n.g(1).to_string());
        let am_nomen = ist_gross(&vorher) || eigenschaften(alt).contains(&py::lower(&vorher));
        if am_nomen && stamm(&vorher) != stamm(&nachher) {
            out.push(format!("\"insbesondere\" gehört direkt vor \"{vorher}\"."));
        }
    }
    // "Dies ermöglichte ihm die Untersuchung" → "Er untersuchte": Aus einer Möglichkeit wird eine Tatsache.
    if ERMOEGLICHT.is_match(alt) && !MOEGLICHKEIT.is_match(neu) {
        out.push("\"ermöglicht\" fehlt: Schreib, dass es dadurch möglich ist.".into());
    }
    if BRAUCHT.is_match(neu) && !BRAUCHT_SCHON.is_match(alt) {
        out.push("Dass etwas nötig ist, steht nicht in der Vorlage.".into());
    }
    // "Während vier von ihnen halfen, waren drei der sieben Müller dabei": Wer "ihnen" ist, weiß hier noch niemand.
    let vorn = |t: &str| FUERWORT.is_match(t.split(',').next().unwrap_or(t));
    if vorn(neu) && !vorn(alt) && neu.contains(',') {
        out.push("Vorn steht ein Fürwort, bevor klar ist, wer gemeint ist.".into());
    }
    if saetze(neu).len() > 1 && saetze(neu).iter().any(|s| wc(s) < 5 && verben(s) == 0) {
        out.push("Ein Satz hat kein Verb.".into());
    }
    if DIESE_IRGENDWO.is_match(alt) && !KNUEPFT_AN.is_match(neu) {
        out.push("\"diese\" fehlt, der Satz meint etwas von davor.".into());
    }
    // Der Bezug auf den Satz davor gehört in den ersten Satz, nicht erst in den zweiten.
    if DIESE_VORN.is_match(alt) && !saetze(neu).first().is_some_and(|s| KNUEPFT_AN.is_match(s)) {
        out.push("Der Bezug auf den Satz davor (\"Diese …\") fehlt im ersten Satz.".into());
    }
    if NICHT_NUR_DIES.is_match(neu) && !NICHT_NUR_DIES.is_match(alt) {
        out.push("\"nicht nur dies\" am Ende ist unklar, nenn das Nomen.".into());
    }
    // "Die Lage beeinflusst die Leistung stark" → "Wie stark die Lage die Leistung beeinflusst, hängt von … ab"
    if HAENGT_AB.count(neu) > HAENGT_AB.count(alt).max(1) {
        out.push("Was wovon abhängt, darf nur einmal gesagt werden, wie in der Vorlage.".into());
    }
    // "kann helfen, A zu vermeiden und B zu erhöhen" → "B erhöht sich, und das kann helfen, A zu vermeiden": Für B gilt
    // das "kann" nicht mehr.
    let ein_modal = MODAL.count(alt) == 1 && !NEBENSATZ_WORT.is_match(alt);
    if ein_modal
        && EIGENE_AUSSAGE
            .split(neu)
            .iter()
            .any(|teil| wc(teil) >= 4 && !MODAL.is_match(teil) && !WER_SAGT_KURZ.is_match(teil))
    {
        out.push(
            "\"kann\" oder \"sollte\" muss in jedem Teil stehen, für den es in der Vorlage gilt."
                .into(),
        );
    }
    if EIN_FALSCH.is_match(neu) && !EIN_FALSCH.is_match(alt) {
        out.push("Hinter \"ein\" oder \"kein\" stimmt die Endung nicht.".into());
    }
    if DIE_FALSCH.is_match(neu) && !DIE_FALSCH.is_match(alt) {
        out.push("Hinter \"die\" stimmt die Endung nicht.".into());
    }
    out
}

crate::re!(
    FUERWORT,
    r#"\b(?:ihnen|ihm|ihn|ihre?[mnrs]?|seine[mnrs]?|deren|dessen|er|sie)\b"#
);
crate::re!(
    DIESE_IRGENDWO,
    r#"\b[Dd]iese[mnrs]?\s+(?:[a-zäöüß-]+\s+)?[A-ZÄÖÜ]"#
);
crate::re!(
    PAAR_VOR_NOMEN,
    r#"\b([a-zäöüß-]+e(?:n|r|s|m)?) (?:und|oder|sowie|aber) (?:[a-zäöüß-]+e(?:n|r|s|m)?) [A-ZÄÖÜ]"#
);
crate::re!(ERMOEGLICHT, r#"\b(?:ermöglich|erlaub)\w*"#);
crate::re!(
    MOEGLICHKEIT,
    r#"\b(?:kann|könn\w*|konnt\w*|ermöglich\w*|erlaub\w*|möglich\w*|lässt|lassen|ließ\w*)\b"#,
    i
);
crate::re!(
    BRAUCHT,
    r#"\b(?:benötig\w*|brauch(?:t|en|te|ten)|erforder\w*|notwendig\w*|nötig|voraus)\b"#,
    i
);
crate::re!(
    BRAUCHT_SCHON,
    r#"\b(?:benötig\w*|brauch\w*|erforder\w*|notwendig\w*|nötig\w*|voraus\w*|angewiesen|bedarf|bedürf\w*|müssen|muss)\b"#,
    i
);
crate::re!(
    INSBESONDERE_WAS,
    r#"\b(?:[Ii]nsbesondere|[Vv]or allem)\s+(?:(?:der|die|das|den|dem|des|eine?[mnrs]?|im|in|für|bei|durch|auf|mit|von|zum|zur|am|an)\s+)*([A-Za-zÄÖÜäöüß]+)"#
);
/// Kleine Wörter, die beim Umbauen leicht verschwinden und doch etwas sagen.
const KLEINE: &[&str] = &[
    "hier",
    "dort",
    "heute",
    "damals",
    "bisher",
    "leider",
    "beide",
    "beiden",
    "zuerst",
    "zuletzt",
    "wieder",
    "selbst",
    "sogar",
    "fast",
    "nahezu",
    "kaum",
    "etwa",
    "rund",
    "knapp",
    "scheint",
    "scheinen",
    "erscheint",
    "erscheinen",
];
/// Womit KI-Sätze anfangen. Fällt so ein Wort weg, prüfen das die Regeln für Bindewörter.
const VORSPANN: &[&str] = &[
    "gleichzeitig",
    "ergänzend",
    "zudem",
    "außerdem",
    "darüber",
    "hinaus",
    "zusätzlich",
    "weiteren",
    "ferner",
    "insgesamt",
    "somit",
    "daher",
    "berücksichtigen",
    "beachten",
    "zugleich",
    "beispielsweise",
];

/// "abhängt" steht auch in "hängt … ab" noch da.
fn getrennt(verb: &str, neu: &[(String, bool)]) -> bool {
    [
        "ab", "an", "auf", "aus", "bei", "dar", "durch", "ein", "fest", "her", "hin", "mit",
        "nach", "vor", "weg", "zu", "zurück", "zusammen",
    ]
    .iter()
    .any(|vorn| {
        verb.strip_prefix(vorn).is_some_and(|rest| {
            py::clen(rest) >= 3 && kommt_vor(rest, neu) && neu.iter().any(|(w, _)| w == vorn)
        })
    })
}

/// Was beim Umbauen verloren ging. Strenger als bei kleinen Änderungen: Jedes Wort mit Inhalt steht noch da, und wo ein
/// Verb ging, muss ein anderes gekommen sein.
pub(super) fn verloren(alt: &str, neu: &str) -> Vec<String> {
    let (w_alt, w_neu) = (woerter(alt), woerter(neu));
    let mut eigen = eigenschaften(alt);
    eigen.extend(
        PAAR_VOR_NOMEN
            .find_iter(alt)
            .iter()
            .map(|m| m.g(1).to_string()),
    );
    let mut fehlt = Vec::new();
    let mut weg = Vec::new();
    for (i, (wort, _)) in w_alt.iter().enumerate() {
        let low = py::lower(wort);
        // "die Lage selbst" betont nur, "selbst kleine Mühlen" sagt etwas.
        let klein = KLEINE.contains(&low.as_str())
            && !(low == "selbst" && i > 0 && ist_gross(&w_alt[i - 1].0));
        if kommt_vor(wort, &w_neu)
            || VORSPANN.contains(&low.as_str())
            || low == "selbst" && !klein
            || MOEGLICHKEIT.is_match(wort) && MOEGLICHKEIT.is_match(neu)
            || getrennt(&low, &w_neu)
        {
            continue;
        }
        if klein || eigen.contains(&low) {
            fehlt.push(low);
        } else if !ist_stoppwort(&low) && !ist_gross(wort) && py::clen(&low) >= 4 {
            weg.push(low);
        }
    }
    let neu_dabei = w_neu
        .iter()
        .filter(|(w, _)| !ist_stoppwort(&py::lower(w)) && !ist_gross(w) && !kommt_vor(w, &w_alt))
        .count();
    let mut out = Vec::new();
    if weg.len() > neu_dabei && !LAUT_WEM.is_match(neu) {
        fehlt.extend(weg);
    }
    if !fehlt.is_empty() {
        out.push(format!(
            "Das fehlt und muss wieder hinein: {}.",
            liste(&py::unique(fehlt))
        ));
    }
    out
}

/// Die Wörter, an denen man einen Satz wiedererkennt.
fn kennwoerter(satz: &str) -> Vec<String> {
    let mut w = nomen(satz);
    w.extend(eigenschaften(satz));
    w.retain(|w| !allgemein(w));
    w
}

fn ohne(eigene: &[String], andere: &str) -> Vec<String> {
    let w = woerter(andere);
    eigene
        .iter()
        .filter(|e| !kommt_vor(e, &w))
        .cloned()
        .collect()
}

/// Zu welchem der beiden alten Sätze ein Stück des neuen Textes gehört.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Herkunft {
    Erster,
    Zweiter,
    Beide,
    Unklar,
}

fn herkunft(stueck: &str, eigene: &[Vec<String>; 2]) -> Herkunft {
    let w = woerter(stueck);
    let trifft = |liste: &[String]| liste.iter().any(|e| kommt_vor(e, &w));
    match (trifft(&eigene[0]), trifft(&eigene[1])) {
        (true, true) => Herkunft::Beide,
        (true, false) => Herkunft::Erster,
        (false, true) => Herkunft::Zweiter,
        (false, false) => Herkunft::Unklar,
    }
}

/// Kleine Wörter, Zahlen und Verneinungen, die beim Verbinden zweier Sätze beim falschen landen könnten.
fn heikles(satz: &str) -> Vec<String> {
    let mut out = extract_hedges(satz);
    for (name, gruppe) in GEWICHTIG {
        if woerter(satz)
            .iter()
            .any(|(w, _)| gruppe.contains(&py::lower(w).as_str()))
        {
            out.push(name.to_string());
        }
    }
    if _negations(satz) > 0 || OHNE.is_match(satz) {
        out.push("nicht".into());
    }
    out.extend(zahlen(satz).into_iter().map(|(z, _)| z));
    py::unique(out)
}

/// Was an der neuen Fassung einer Einheit nicht stimmt. Leer heißt: Es fehlt nichts, nichts kam dazu.
pub(super) fn maengel(absatz: &str, alte: &[&str], neu: &str) -> Vec<String> {
    let neue = saetze(neu);
    let alt = alte.join(" ");
    if TOKEN.is_match(&alt) {
        if neue.len() != 1 {
            return vec![
                "Es muss genau ein Satz bleiben, die Quelle gehört zu allem darin.".into(),
            ];
        }
        if !QUELLE_AM_ENDE.is_match(neu) {
            return vec!["Die Quelle gehört ans Ende des Satzes.".into()];
        }
    }
    if neue.is_empty() || neue.len() > alte.len() + 1 {
        return vec!["Das sind zu viele Sätze.".into()];
    }
    let pruefe = |alt: &str, neu: &str| {
        let (a, n) = angleichen(alt, neu);
        // Der Absatz zählt mit, damit Wörter aus Nachbarsätzen nicht als erfunden gelten.
        let umfeld = if absatz.starts_with(alt) {
            absatz.replacen(alt, &a, 1)
        } else {
            format!("{absatz} {a}")
        };
        let mut m = abweichungen(&umfeld, &a, &n);
        // "Die Forschung zeigt, dass" → "laut der Forschung", "Durch den Einsatz von A lässt sich B senken" → "A kann B
        // senken": Hier darf ein Verb wegfallen. Was sonst fehlt, melden die anderen Regeln.
        if WER_SAGT_ES.is_match(alt) && LAUT_WEM.is_match(neu)
            || DURCH_LAESST_SICH.is_match(alt) && KANN_SOLL.is_match(neu)
        {
            m.retain(|h| !h.contains("Nimm jedes Verb mit"));
        }
        // "Wie wirksam sie sind, hängt von … ab": Das "sind" gehört nicht zu "beeinflusst wird".
        if HAENGT_AB.is_match(neu) && WIE_WAS.is_match(neu) {
            m.retain(|h| !h.starts_with("Aus \"wird getan\""));
        }
        m.extend(bezug_verrutscht(alt, neu));
        m.extend(super::treu::verfaelscht(alt, neu));
        if !m.iter().any(|h| h.starts_with("Das fehlt")) {
            m.extend(verloren(&a, &n));
        }
        m
    };
    let [erster, zweiter] = alte else {
        return pruefe(&alt, neu);
    };
    let (k1, k2) = (kennwoerter(erster), kennwoerter(zweiter));
    let eigene = [ohne(&k1, zweiter), ohne(&k2, erster)];
    let woher: Vec<Herkunft> = neue.iter().map(|s| herkunft(s, &eigene)).collect();
    if woher.contains(&Herkunft::Unklar) {
        return vec!["Ein Satz sagt nichts aus der Vorlage.".into()];
    }
    // Sauber getrennt: Jeder alte Satz wird mit seinen eigenen neuen verglichen, so streng wie sonst auch.
    if !woher.contains(&Herkunft::Beide) {
        let grenze = woher.iter().filter(|h| **h == Herkunft::Erster).count();
        if grenze == 0
            || grenze == neue.len()
            || woher[..grenze].iter().any(|h| *h != Herkunft::Erster)
        {
            return vec!["Die Reihenfolge der Aussagen muss bleiben.".into()];
        }
        let mut out = pruefe(erster, &neue[..grenze].join(" "));
        out.extend(pruefe(zweiter, &neue[grenze..].join(" ")));
        return py::unique(out);
    }
    // Verbunden: Alles zusammen vergleichen und nachsehen, ob "kann", "nicht" und die Zahlen noch bei ihrer Aussage stehen.
    let mut out = pruefe(&alt, neu);
    let teile: Vec<String> = neue
        .iter()
        .flat_map(|s| TEIL_SATZ.split(s))
        .filter(|t| !t.trim().is_empty())
        .collect();
    let (h1, h2) = (heikles(erster), heikles(zweiter));
    for (heikel, andere, richtig) in [(&h1, &h2, Herkunft::Erster), (&h2, &h1, Herkunft::Zweiter)] {
        for wort in heikel.iter().filter(|w| !andere.contains(w)) {
            let passt = teile
                .iter()
                .filter(|t| heikles(t).contains(wort))
                .all(|t| herkunft(t, &eigene) == richtig);
            if !passt {
                out.push(format!("\"{wort}\" gehört zu einer anderen Aussage."));
            }
        }
    }
    py::unique(out)
}

/// Welche Sätze zusammen umgebaut werden. Was nicht darin vorkommt, geht den bisherigen Weg.
pub(super) fn einheiten(saetze: &[(String, bool)]) -> Vec<Range<usize>> {
    let frei = |i: usize| {
        saetze
            .get(i)
            .is_some_and(|(s, fest)| !fest && !TOKEN.is_match(s))
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < saetze.len() {
        let (satz, fest) = &saetze[i];
        if frei(i) && frei(i + 1) && wc(satz) + wc(&saetze[i + 1].0) <= PAAR_WOERTER {
            out.push(i..i + 2);
            i += 2;
            continue;
        }
        let hoechstens = if IST_WICHTIG.is_match(satz) {
            FLOSKEL_WOERTER
        } else {
            EINZELN_WOERTER
        };
        let eine_quelle = TOKEN.count(satz) == 1 && QUELLE_AM_ENDE.is_match(satz);
        if !fest && wc(satz) <= hoechstens && (frei(i) || eine_quelle) {
            out.push(i..i + 1);
        }
        i += 1;
    }
    out
}

// Ein Satzteil, der auch vorn stehen kann: "bereits moderate Pegel", "Akzeptanz der Veranstaltung". Verhältniswort und
// Artikel bleiben weg, sonst übernimmt das Modell den falschen Fall.
crate::re!(
    SATZTEIL,
    r#"(?:\b(bereits|schon|insbesondere|besonders)\s+)?((?:\b[a-zäöüß-]+(?:e|en|er|es|em)\s+){0,2})\b([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+(?:\s+(?:der|des|eine[rs])\s+(?:[a-zäöüß-]+(?:en|er)\s+)?[A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+)?)"#
);
crate::re!(
    NEBENSATZ,
    r#",\s+((?:um|wenn|weil|während|obwohl|indem|damit|sobald|sofern|falls)\s+[^,.;:⟦]{12,90})(?=[,.⟦]|\s⟦)"#
);
crate::re!(
    TUN_ALS_NOMEN,
    r#"^(?:Die|Eine|Durch die|Durch eine)\s+(?:[a-zäöüß-]+\s+)?([A-ZÄÖÜ][a-zäöüß]+(?:ung|ion))\s+(?:der|des|von|eine[rs])\b"#
);
// "ermöglicht ein kontinuierliches Monitoring der Pegel, frühzeitig zu reagieren"
crate::re!(
    TUN_ERMOEGLICHT,
    r#"\b(?:ermöglich|erlaub)(?:t|en)\s+(?:eine?|die|der|das)\s+(?:[a-zäöüß-]+\s+)?([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+)\s+(?:der|des|von)\b[^.]*,[^.]*\bzu\b"#
);
crate::re!(
    KANN_SOLL,
    r#"\b(?:kann|können|könnten?|sollten?|soll|sollen|ermöglich\w*|hilft|helfen)\b"#
);

/// Womit der Satz auch anfangen könnte: ein Nebensatz, der letzte Satzteil, einer aus der Mitte.
fn anfaenge(satz: &str) -> Vec<String> {
    let mut out: Vec<String> = NEBENSATZ
        .find_iter(satz)
        .into_iter()
        .map(|m| m.g(1).trim().to_string())
        .collect();
    let erstes = nomen(satz).first().cloned().unwrap_or_default();
    let mut teile: Vec<String> = SATZTEIL
        .find_iter(&TOKEN.sub(satz, ""))
        .into_iter()
        .filter(|m| m.start() > 0)
        .map(|m| match m.g(1) {
            "" => m.g(3).to_string(),
            klein => format!("{klein} {}{}", m.g(2), m.g(3)),
        })
        // "den Verhältnissen" steht am Satzanfang fast immer im falschen Fall.
        .filter(|t| !t.ends_with("nissen") && !allgemein(t.split(' ').next().unwrap_or(t)))
        .filter(|t| !out.iter().any(|n| n.contains(t.as_str())) && !t.starts_with(&erstes))
        .collect();
    if let Some(letzter) = teile.pop() {
        out.insert(0, letzter);
    }
    if !teile.is_empty() {
        out.push(teile.remove(teile.len() / 2));
    }
    out.extend(teile.pop());
    py::unique(out)
}

/// Bis zu vier Bauaufträge. Womit ein Satz anfangen soll, kommt aus ihm selbst.
fn auftraege(alte: &[&str]) -> Vec<String> {
    let mit = |teil: &str| format!("Fang an mit \"{teil}\".");
    let mut out = Vec::new();
    if let [erster, zweiter] = alte {
        out.push("Mach daraus einen einzigen Satz.".to_string());
        let (a, b) = (anfaenge(erster), anfaenge(zweiter));
        for (a, b) in a.iter().zip(&b).take(2) {
            out.push(format!(
                "Zwei Sätze. Der erste fängt mit \"{a}\" an, der zweite mit \"{b}\"."
            ));
        }
        return out;
    }
    let satz = alte[0];
    if IST_WICHTIG.is_match(satz) {
        if satz.contains("Rolle bei ") {
            out.push(mit("Bei"));
        } else if satz.contains(" für ") || ASPEKT_DAR.is_match(satz) {
            out.push(mit("Für"));
        }
        out.push("Sag einfach, dass es wichtig ist.".into());
    }
    if let Some(m) = TUN_ERMOEGLICHT.search(satz) {
        out.push(format!(
            "Fang an mit \"Wer\". Mach aus \"{}\" ein Verb.",
            m.g(1)
        ));
    } else if let Some(m) = TUN_ALS_NOMEN
        .search(satz)
        .filter(|_| KANN_SOLL.is_match(satz))
    {
        out.push(format!(
            "Fang an mit \"Wenn\". Mach aus \"{}\" ein Verb.",
            m.g(1)
        ));
    }
    let mut teile = anfaenge(satz).into_iter();
    out.extend(teile.next().map(|t| mit(&t)));
    if HAENGT_AB.is_match(satz) {
        out.push(mit("Wie"));
    }
    if !TOKEN.is_match(satz) && wc(satz) >= TEILBAR {
        out.push("Mach zwei Sätze daraus, einer davon ist kurz.".into());
    }
    out.extend(teile.next().map(|t| mit(&t)));
    if DASS.is_match(satz) {
        out.push("Setz einen Doppelpunkt.".into());
    }
    out.extend(teile.map(|t| mit(&t)));
    out.truncate(4);
    out
}

// "Die Ergebnisse verdeutlichen, dass": Wer das sagt, muss auch in der Fassung stehen, sonst wird es zur Tatsache.
crate::re!(
    WER_SAGT_ES,
    r#"^(?:[A-ZÄÖÜ][a-zäöüß]+\s+)?(?:[a-zäöüß-]+\s+)?([A-ZÄÖÜ][A-Za-zÄÖÜäöüß-]+)\s+(?:zeig|verdeutlich|beleg|bestätig|ergib|ergab|ergeb|leg|weis|deute|mach)[a-zäöüß]*\b[^,]{0,25},\s+dass\b"#
);

crate::re!(
    MUSTER,
    r#"\b(?:nicht nur|sondern auch|sowohl|gleichzeitig|ergänzend|darüber hinaus|zudem|des weiteren|insgesamt|verdeutlich\w*|integral\w*|Spannungsfeld|ermöglich\w*|dazu beitragen|zu berücksichtigen|zu beachten|gewährleist\w*|maßgeblich\w*|Rahmen|Aspekte?n?|im Hinblick|von (?:großer|zentraler|entscheidender) Bedeutung|(?:zentrale|entscheidende|wichtige) Rolle|stell(?:t|en)\b[^.]*\bdar)\b"#,
    i
);

/// Wie sehr eine Fassung nach KI klingt, kleiner ist besser. Zählt nur unter Fassungen, deren Inhalt stimmt.
fn klang(alt: &str, neu: &str) -> usize {
    // Ein Doppelpunkt ist die kleinste Änderung am Bau, deshalb nur, wenn sonst nichts geht.
    stil(alt, neu) + 3 * MUSTER.count(neu) + 4 * neu.matches(": ").count()
}

/// Hat sich der Bau geändert, und ist der Text dabei nicht schlechter geworden?
fn umgebaut(alte: &[&str], neu: &str) -> bool {
    let alt = alte.join(" ");
    let nah = crate::difflib::str_ratio(&alt, neu);
    // Zwei Sätze nur mit einem Komma zu verbinden, ist kein Umbau.
    let geteilt = saetze(neu).len() > alte.len() || neu.contains(": ") && !alt.contains(": ");
    let verb_statt_nomen = NOMINAL.count(neu) < NOMINAL.count(&alt);
    // "Maßnahmen zum Lärmschutz" → "Lärmschutzmaßnahmen" ist kein anderer Anfang.
    let vorn = |t: &str| falten(nomen(t).first().map_or("", String::as_str));
    let (v_alt, v_neu) = (vorn(&alt), vorn(neu));
    let anderer_anfang = !v_neu.contains(&v_alt) && !v_alt.contains(&v_neu) || verb_statt_nomen;
    let gleich = NICHT_ALLEIN.sub(&alt, "\\1icht nur");
    let floskeln_vorher = sentence_issues(&gleich, &gleich).floskel.len();
    // Haupt- und Nebensatz zu tauschen, ist ein Umbau. In einem einfachen Satz nur die Wörter zu drehen, ist keiner.
    let nur_gedreht = nur_umgestellt(&alt, neu) && !(alt.contains(", ") && nah < ZU_NAH);
    // "stellt einen wesentlichen Aspekt dar" → "ist wesentlich": Das Aufgeblasene ist weg, auch das zählt.
    let schlichter = IST_WICHTIG.count(neu) < IST_WICHTIG.count(&alt);
    (nah < ZU_NAH || (geteilt || anderer_anfang || schlichter) && nah < GETEILT_NAH)
        && !nur_gedreht
        && !(MAN.is_match(neu) && !MAN.is_match(&alt))
        && passiv(neu) <= passiv(&alt) + usize::from(verb_statt_nomen)
        && NOMINAL.count(neu) <= NOMINAL.count(&alt)
        && MUSTER.count(neu) <= MUSTER.count(&gleich)
        && sentence_issues(&alt, neu).floskel.len() <= floskeln_vorher
}

/// "Ergänzend" und "Darüber hinaus" lässt das Modell beim Umbauen gern weg. Hinter "kann" passt "außerdem" immer.
fn mit_bindewort(alt: &str, neu: &str) -> String {
    if !AUSSERDEM_VORN.is_match(alt) || AUSSERDEM_WORT.is_match(neu) {
        return neu.to_string();
    }
    match KANN_VORN.search(neu) {
        Some(m) => format!("{} außerdem{}", &neu[..m.end()], &neu[m.end()..]),
        None => neu.to_string(),
    }
}

/// Baut eine Einheit um. `None`: Es kam nichts heraus, das alles sagt und wirklich anders gebaut ist.
pub(super) fn umbauen(
    run: &mut Run,
    masked: &str,
    mapping: &Mapping,
    alte: &[&str],
    davor: &[String],
) -> Result<Option<String>, ModelError> {
    let alt = alte.join(" ");
    let mut auftrag = format!("Text: {alt}");
    let mut pflicht = darf_nicht_fehlen(&alt);
    pflicht.extend(
        woerter(&alt)
            .into_iter()
            .map(|(w, _)| py::lower(&w))
            .filter(|w| KLEINE.contains(&w.as_str())),
    );
    if DIESE_VORN.is_match(&alt) {
        pflicht.push("\"dies\" im ersten Satz".into());
    }
    pflicht.extend(
        ALS_WAS
            .find_iter(&alt)
            .iter()
            .map(|m| m.as_str().to_string()),
    );
    if let Some(m) = WER_SAGT_ES.search(&alt) {
        pflicht.push(format!(
            "{} (zum Beispiel mit \"laut\" oder \"zufolge\")",
            m.g(1)
        ));
    }
    let pflicht = py::unique(pflicht);
    if !pflicht.is_empty() {
        auftrag.push_str(&format!(
            "\nIn jeder Fassung muss vorkommen, wörtlich oder gleichwertig: {}",
            pflicht.join(", ")
        ));
    }
    let bau = auftraege(alte);
    if bau.is_empty() {
        return Ok(None);
    }
    auftrag.push_str("\nAufträge:");
    for (i, a) in bau.iter().enumerate() {
        auftrag.push_str(&format!("\n{}. {a}", i + 1));
    }
    let lies = |zeile: &str| {
        let fassung = aufraeumen(&NUMMER.sub(zeile, ""), &alt, masked, mapping);
        mit_bindewort(&alt, &fassung)
    };
    let mut gute = 0;
    let mut zuletzt = String::new();
    let antwort = run.pruefen_bis(
        &[
            Msg::new("system", anleitung(&alt)),
            Msg::new("user", auftrag),
        ],
        &mut |bisher| {
            let zeile = bisher.lines().last().unwrap_or("");
            if !NUMMER.is_match(zeile) || zeile == zuletzt {
                return false;
            }
            zuletzt = zeile.to_string();
            let fassung = lies(zeile);
            gute +=
                usize::from(umgebaut(alte, &fassung) && maengel(masked, alte, &fassung).is_empty());
            gute == 2
        },
    )?;
    let mut gut: Vec<(usize, String)> = Vec::new();
    let mut fast: Vec<(usize, usize, String, Vec<String>)> = Vec::new();
    for zeile in antwort.lines().filter(|z| NUMMER.is_match(z)) {
        let fassung = lies(zeile);
        let m = maengel(masked, alte, &fassung);
        let anders = umgebaut(alte, &fassung);
        super::protokoll(|| format!("UMBAU {anders} {m:?}\n      {fassung}"));
        if !anders {
            continue;
        }
        if m.is_empty() {
            gut.push((klang(&alt, &fassung), fassung));
        } else if m.len() <= MAENGEL_HOECHSTENS {
            fast.push((m.len(), klang(&alt, &fassung), fassung, m));
        }
    }
    let anfaenge: Vec<String> = davor.iter().rev().take(3).map(|s| anfang(s)).collect();
    gut.sort_by_key(|(p, f)| (anfaenge.contains(&anfang(f)), *p));
    let gut: Vec<String> = gut.into_iter().map(|(_, f)| f).collect();
    if let Some(text) = beste(run, masked, mapping, alte, &gut)? {
        return Ok(Some(text));
    }
    // Fehlt nur eine Kleinigkeit, ist sie schnell nachgetragen.
    fast.sort_by_key(|(n, p, _, _)| (*n, *p));
    for (_, _, fassung, m) in fast.into_iter().take(NACHBESSERN) {
        let antwort = run.pruefen(&[
            Msg::new("system", NACHBESSERER),
            Msg::new(
                "user",
                format!(
                    "Vorlage: {alt}\nNeuer Text: {fassung}\nMängel am neuen Text:\n- {}",
                    m.join("\n- ")
                ),
            ),
        ])?;
        let neu = aufraeumen(&antwort, &alt, masked, mapping);
        let m = maengel(masked, alte, &neu);
        let anders = umgebaut(alte, &neu);
        super::protokoll(|| format!("NACHGEBESSERT {anders} {m:?}\n      {neu}"));
        if anders && m.is_empty() {
            if let Some(text) = beste(run, masked, mapping, alte, &[neu])? {
                return Ok(Some(text));
            }
        }
    }
    Ok(None)
}

/// Die erste Fassung, die nach der Korrektur noch stimmt und eine gute Note bekommt.
fn beste(
    run: &mut Run,
    masked: &str,
    mapping: &Mapping,
    alte: &[&str],
    fassungen: &[String],
) -> Result<Option<String>, ModelError> {
    let alt = alte.join(" ");
    for fassung in fassungen {
        let antwort = run.pruefen(&[
            Msg::new("system", KORREKTOR),
            Msg::new("user", format!("Satz: {fassung}")),
        ])?;
        let mut sauber = fassung.clone();
        if !NUR_URTEIL.is_match(&antwort) {
            sauber = aufraeumen(&antwort, &alt, masked, mapping);
        }
        if sauber != *fassung
            && !(umgebaut(alte, &sauber) && maengel(masked, alte, &sauber).is_empty())
        {
            super::protokoll(|| format!("KORREKTUR VERWORFEN {sauber}"));
            sauber = fassung.clone();
        }
        let urteil = run.pruefen(&[
            Msg::new("system", NOTE_UMBAU),
            Msg::new("user", format!("Text A: {alt}\nText B: {sauber}")),
        ])?;
        let note = note_aus(&urteil);
        super::protokoll(|| format!("UMBAU-NOTE {note} {sauber}"));
        if note <= SCHLECHTESTE_NOTE {
            return Ok(Some(sauber));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAGE: &str = "Die Untersuchung zeigt, dass die Leistung einer Mühle nicht allein von der Größe der Flügel abhängt, \
                        sondern auch von der Lage des Hügels ⟦Qa⟧.";
    const WARTUNG: &str = "Eine regelmäßige Wartung der Flügel kann dazu beitragen, Risse zu vermeiden und den Ertrag langfristig zu \
                           erhöhen.";

    fn hinweise(alt: &str, neu: &str) -> String {
        let alte = saetze(alt);
        let alte: Vec<&str> = alte.iter().map(String::as_str).collect();
        maengel(&format!("Davor steht etwas. {alt}"), &alte, neu).join(" | ")
    }

    fn gut(alt: &str, neu: &str) {
        assert_eq!(hinweise(alt, neu), "", "{neu}");
        let alte = saetze(alt);
        let alte: Vec<&str> = alte.iter().map(String::as_str).collect();
        let alt = alte.join(" ");
        assert!(
            umgebaut(&alte, neu),
            "nicht umgebaut: {neu}\nÄhnlich {:.2}, gedreht {}, passiv {}/{}, Nomen {}/{}, Muster {}/{}, Floskeln {:?}",
            crate::difflib::str_ratio(&alt, neu),
            nur_umgestellt(&alt, neu),
            passiv(neu),
            passiv(&alt),
            NOMINAL.count(neu),
            NOMINAL.count(&alt),
            MUSTER.count(neu),
            MUSTER.count(&alt),
            sentence_issues(&alt, neu).floskel,
        );
    }

    fn schlecht(alt: &str, neu: &str, grund: &str) {
        let h = hinweise(alt, neu);
        assert!(h.contains(grund), "{neu}\n{h}");
    }

    #[test]
    fn anders_gebaut_und_nichts_verloren() {
        gut(
            LAGE,
            "Die Lage des Hügels bestimmt laut der Untersuchung die Leistung einer Mühle mit, nicht nur die Größe der Flügel ⟦Qa⟧.",
        );
        gut(
            LAGE,
            "Wie viel eine Mühle leistet, hängt der Untersuchung zufolge nicht nur von der Größe der Flügel ab, sondern auch \
             von der Lage des Hügels ⟦Qa⟧.",
        );
        gut(
            LAGE,
            "Die Untersuchung zeigt: Neben der Größe der Flügel beeinflusst auch die Lage des Hügels die Leistung einer Mühle ⟦Qa⟧.",
        );
        gut(
            WARTUNG,
            "Wenn die Flügel regelmäßig gewartet werden, kann das helfen, Risse zu vermeiden und den Ertrag langfristig zu erhöhen.",
        );
        gut(
            "Während Müller auf gleichmäßigen Wind angewiesen sind, um feines Mehl zu mahlen, empfinden Nachbarn bereits leise \
             Flügel häufig als störend ⟦Qa⟧.",
            "Um feines Mehl zu mahlen, brauchen Müller gleichmäßigen Wind, während Nachbarn bereits leise Flügel häufig als \
             störend empfinden ⟦Qa⟧.",
        );
        gut(
            "Durch den Einsatz von Kugellagern lässt sich die Reibung der schweren Welle um bis zu 20 % senken ⟦Qa⟧.",
            "Kugellager können die Reibung der schweren Welle um bis zu 20 % senken ⟦Qa⟧.",
        );
        gut(
            "Die Befunde verdeutlichen, dass die Wartung nicht als lästige Pflicht, sondern als fester Teil des Betriebs \
             verstanden werden sollte.",
            "Als fester Teil des Betriebs sollte die Wartung laut den Befunden verstanden werden, nicht als lästige Pflicht.",
        );
    }

    #[test]
    fn aufgeblasenes_wird_schlicht() {
        for (alt, neu) in [
            (
                "Insgesamt stellt diese Mühle einen wesentlichen Aspekt der Dorfgeschichte dar.",
                "Für die Dorfgeschichte ist diese Mühle insgesamt wesentlich.",
            ),
            (
                "Zudem spielt die Lage der Flügel eine zentrale Rolle bei der Planung des Betriebs.",
                "Bei der Planung des Betriebs ist außerdem die Lage der Flügel entscheidend.",
            ),
            (
                "Zudem ist die Wartung der alten Welle von großer Bedeutung.",
                "Wichtig ist außerdem die Wartung der alten Welle.",
            ),
        ] {
            gut(alt, neu);
        }
        schlecht(
            "Insgesamt stellt diese Mühle einen wesentlichen Aspekt der Dorfgeschichte dar.",
            "Für die Geschichte ist diese Mühle insgesamt wesentlich.",
            "Dorfgeschichte",
        );
        schlecht(
            "Zudem spielt die Lage der Flügel eine zentrale Rolle bei der Planung des Betriebs.",
            "Bei der Planung des Betriebs gibt es außerdem die Lage der Flügel.",
            "wichtig",
        );
    }

    #[test]
    fn eine_quelle_bleibt_bei_genau_ihrem_satz() {
        schlecht(
            LAGE,
            "Die Leistung einer Mühle hängt laut der Untersuchung nicht nur von der Größe der Flügel ab. Auch die Lage des \
             Hügels zählt ⟦Qa⟧.",
            "genau ein Satz",
        );
        schlecht(
            LAGE,
            "Laut der Untersuchung ⟦Qa⟧ bestimmt die Lage des Hügels die Leistung einer Mühle mit, nicht nur die Größe der Flügel.",
            "ans Ende",
        );
    }

    #[test]
    fn was_verloren_geht_faellt_auf() {
        // "arbeitete hier" ist weg.
        schlecht(
            "Von 1709 bis 1711 arbeitete hier Johann Müller, der vor allem für den Norden eine große Rolle als Baumeister und \
             Zeichner spielte.",
            "Als Baumeister spielte Johann Müller von 1709 bis 1711 eine große Rolle, vor allem für den Norden, und war Zeichner.",
            "arbeitete",
        );
        // Das erste von zwei Eigenschaftswörtern ist weg.
        schlecht(
            "Zudem ist wichtig, dass die Pläne auf eine direkte und einfache Weise zugänglich gemacht werden.",
            "Zudem ist wichtig, dass die Pläne auf eine einfache und zugängliche Weise bereitgestellt werden.",
            "direkte",
        );
        schlecht(
            "Während Müller Wind brauchen, empfinden Nachbarn bereits leise Flügel häufig als störend.",
            "Bereits leise Flügel empfinden Nachbarn häufig, während Müller Wind brauchen.",
            "störend",
        );
        schlecht(
            "Die Schatten, die durch Balken oder andere Teile wie Flügel, Wellen oder Räder entstehen, sind lang.",
            "Lang sind die Schatten, die durch Balken oder andere Teile wie Flügel, Wellen, Räder entstehen.",
            "oder",
        );
        schlecht(
            "Dies ermöglichte Müller die genaue Untersuchung einer alten Mühle.",
            "Müller untersuchte dies an einer alten Mühle genau.",
            "ermöglicht",
        );
    }

    #[test]
    fn worauf_sich_ein_wort_bezieht_bleibt_klar() {
        schlecht(
            "Drei dieser sieben Müller sollen am Bau beteiligt gewesen sein, während vier von ihnen beim Mahlen halfen.",
            "Während vier von ihnen beim Mahlen halfen, sollen drei dieser sieben Müller am Bau beteiligt gewesen sein.",
            "Fürwort",
        );
        schlecht(
            "Insgesamt stellt diese Mühle einen wichtigen Teil des Dorfes dar.",
            "Das Dorf hat eine Mühle, die insgesamt einen wichtigen Teil darstellt.",
            "diese",
        );
        schlecht(
            "Da die Mühle alt ist, erscheint ein Vergleich in diesem Sinne sinnvoll.",
            "Ein Vergleich ist sinnvoll, da die Mühle alt ist. In diesem Sinne.",
            "Verb",
        );
    }

    #[test]
    fn was_vertauscht_ist_faellt_auf() {
        schlecht(
            "Während Müller Wind brauchen, empfinden Nachbarn bereits leise Flügel häufig als störend.",
            "Nachbarn empfinden leise Flügel bereits häufig als störend, während Müller Wind brauchen.",
            "bereits",
        );
        schlecht(
            WARTUNG,
            "Der Ertrag erhöht sich langfristig, wenn die Flügel regelmäßig gewartet werden, und das kann dazu beitragen, Risse \
             zu vermeiden.",
            "in jedem Teil",
        );
        schlecht(
            "Die Befunde zeigen, dass die Wartung keine lästige Pflicht sein sollte.",
            "Laut den Befunden sollte die Wartung kein lästiger Pflicht sein, kein nachträgliche Aufgabe.",
            "Endung",
        );
    }

    #[test]
    fn falsche_endungen_fallen_auf() {
        for falsch in [
            "Die Pflege senkt die damit verbundenen technischen Unsicherheit.",
            "Kugellager senken die schweren Reibung.",
        ] {
            assert!(DIE_FALSCH.is_match(falsch), "{falsch}");
        }
        for richtig in [
            "Die Pflege senkt die damit verbundene technische Unsicherheit.",
            "Die Pflege senkt die damit verbundenen technischen Unsicherheiten.",
            "Müller, die zwischen Planung und Bau vermitteln, sind selten.",
            "Wegen der schweren Reibung steht die Mühle.",
        ] {
            assert!(!DIE_FALSCH.is_match(richtig), "{richtig}");
        }
    }

    #[test]
    fn nur_die_woerter_zu_drehen_ist_kein_umbau() {
        for (alt, neu) in [
            (
                "Auf dem Hügel haben sich breite Flügel als wirksam erwiesen.",
                "Breite Flügel haben sich auf dem Hügel als wirksam erwiesen.",
            ),
            (
                "Maßnahmen zum Lärmschutz sollten daher die Nachbarn berücksichtigen.",
                "Lärmschutzmaßnahmen sollten daher die Nachbarn berücksichtigen.",
            ),
        ] {
            assert!(!umgebaut(&[alt], neu), "{neu}");
        }
    }

    #[test]
    fn saetze_mit_quelle_bleiben_allein() {
        let s = |t: &str| (t.to_string(), false);
        let absatz = [
            s("Die Mühle steht auf einem Hügel."),
            s("Sie hat vier Flügel."),
            s("Die Flügel sind aus Holz ⟦Qa⟧."),
            s("Das Holz ist alt."),
        ];
        assert_eq!(einheiten(&absatz), vec![0..2, 2..3, 3..4]);
        // Eine Quelle mitten im Satz belegt nur den Teil davor. Den baut niemand um.
        assert!(einheiten(&[s(
            "Die Flügel sind aus Holz ⟦Qa⟧ und die Welle ist aus Eisen."
        )])
        .is_empty());
    }

    #[test]
    fn die_auftraege_kommen_aus_dem_satz() {
        let a = auftraege(&[LAGE]);
        assert_eq!(a[0], "Fang an mit \"Größe der Flügel\".");
        assert!(a.contains(&"Fang an mit \"Wie\".".to_string()), "{a:?}");
        assert!(a.iter().all(|a| !a.contains("zwei Sätze")), "{a:?}");
        let a = auftraege(&[WARTUNG]);
        assert_eq!(a[0], "Fang an mit \"Wenn\". Mach aus \"Wartung\" ein Verb.");
        assert!(a.iter().any(|a| a.contains("zwei Sätze")), "{a:?}");
    }

    #[test]
    fn ein_vergessenes_ausserdem_kommt_wieder_hinein() {
        assert_eq!(
            mit_bindewort(
                "Ergänzend ermöglicht eine Kontrolle der Flügel, früh auf Risse zu reagieren.",
                "Wer die Flügel kontrolliert, kann früh auf Risse reagieren.",
            ),
            "Wer die Flügel kontrolliert, kann außerdem früh auf Risse reagieren."
        );
        let schon_da = "Außerdem kann die Mühle mahlen.";
        assert_eq!(mit_bindewort("Zudem mahlt die Mühle.", schon_da), schon_da);
    }
}
