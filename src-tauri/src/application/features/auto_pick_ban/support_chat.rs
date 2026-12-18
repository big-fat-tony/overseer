//! Reads our support's pillar from a champ select chat message ("ill go naut", "enchanter",
//! "lux or zyra"), so the bot-lane pick can be made around it. Plain word lookup: a champion
//! named decides, else a few keywords; negated words don't count, and anything mixed or asked
//! back gives no answer.

use crate::domain::champ_select::pillar::{of_support, Pillar};

/// Chat names for support-capable champions: (word as typed, champion name). Two-word names
/// are written joined ("tahmkench"); the tokenizer tries each pair of words joined as well.
const CHAMPIONS: &[(&str, &str)] = &[
    // Engage
    ("leona", "Leona"),
    ("leo", "Leona"),
    ("nautilus", "Nautilus"),
    ("naut", "Nautilus"),
    ("nauti", "Nautilus"),
    ("rell", "Rell"),
    ("alistar", "Alistar"),
    ("ali", "Alistar"),
    ("thresh", "Thresh"),
    ("tresh", "Thresh"),
    ("blitzcrank", "Blitzcrank"),
    ("blitz", "Blitzcrank"),
    ("pyke", "Pyke"),
    ("rakan", "Rakan"),
    ("maokai", "Maokai"),
    ("mao", "Maokai"),
    ("poppy", "Poppy"),
    // Enchanter
    ("lulu", "Lulu"),
    ("milio", "Milio"),
    ("nami", "Nami"),
    ("janna", "Janna"),
    ("soraka", "Soraka"),
    ("raka", "Soraka"),
    ("yuumi", "Yuumi"),
    ("yumi", "Yuumi"),
    ("karma", "Karma"),
    ("sona", "Sona"),
    ("renata", "Renata Glasc"),
    ("renataglasc", "Renata Glasc"),
    ("braum", "Braum"),
    // Other: mages, poke, roamers, off-meta
    ("lux", "Lux"),
    ("xerath", "Xerath"),
    ("xer", "Xerath"),
    ("zyra", "Zyra"),
    ("brand", "Brand"),
    ("velkoz", "Vel'Koz"),
    ("vel", "Vel'Koz"),
    ("swain", "Swain"),
    ("ziggs", "Ziggs"),
    ("senna", "Senna"),
    ("bard", "Bard"),
    ("morgana", "Morgana"),
    ("morg", "Morgana"),
    ("tahmkench", "Tahm Kench"),
    ("tahm", "Tahm Kench"),
    ("kench", "Tahm Kench"),
    ("tk", "Tahm Kench"),
    ("seraphine", "Seraphine"),
    ("sera", "Seraphine"),
    ("zilean", "Zilean"),
    ("zil", "Zilean"),
    ("taric", "Taric"),
    ("neeko", "Neeko"),
    ("hwei", "Hwei"),
    ("mel", "Mel"),
    ("heimerdinger", "Heimerdinger"),
    ("heimer", "Heimerdinger"),
    ("zoe", "Zoe"),
    ("annie", "Annie"),
    ("veigar", "Veigar"),
    ("elise", "Elise"),
    ("teemo", "Teemo"),
    ("shaco", "Shaco"),
    ("galio", "Galio"),
    ("sett", "Sett"),
    ("pantheon", "Pantheon"),
    ("panth", "Pantheon"),
    ("shen", "Shen"),
    ("zac", "Zac"),
    ("amumu", "Amumu"),
    ("malphite", "Malphite"),
    ("malph", "Malphite"),
    ("fiddlesticks", "Fiddlesticks"),
    ("fiddle", "Fiddlesticks"),
];

/// Words that say a kind of support without naming a champion. Singular "heal" is left out:
/// in bot lane chat it is usually the summoner spell ("take heal").
const KEYWORDS: &[(&str, Pillar)] = &[
    ("engage", Pillar::Engage),
    ("engager", Pillar::Engage),
    ("tank", Pillar::Engage),
    ("hook", Pillar::Engage),
    ("hooks", Pillar::Engage),
    ("allin", Pillar::Engage),
    ("melee", Pillar::Engage),
    ("cc", Pillar::Engage),
    ("enchanter", Pillar::Enchanter),
    ("enchant", Pillar::Enchanter),
    ("enchanted", Pillar::Enchanter),
    ("peel", Pillar::Enchanter),
    ("peeler", Pillar::Enchanter),
    ("shield", Pillar::Enchanter),
    ("shields", Pillar::Enchanter),
    ("heals", Pillar::Enchanter),
    ("healer", Pillar::Enchanter),
    ("buffs", Pillar::Enchanter),
    ("mage", Pillar::Other),
    ("poke", Pillar::Other),
    ("apsupp", Pillar::Other),
    ("apsupport", Pillar::Other),
    ("roam", Pillar::Other),
    ("roamer", Pillar::Other),
];

/// Words that negate what follows them within a few words ("dont play engage").
const NEGATORS: &[&str] = &[
    "not", "dont", "didnt", "cant", "wont", "never", "except", "without", "isnt", "aint", "hate",
];

/// How many words after a negator are still negated.
const NEGATION_REACH: usize = 3;

/// Words that turn the message into a question back to us ("what do you want").
const ASKS: &[&str] = &["what", "wat", "wut", "which", "pref"];

/// The pillar our support says they'll play, if the message says so clearly. A champion named
/// decides; else keywords do. Negated words are ignored; two pillars, or a question back to us,
/// give `None`.
pub fn classify(text: &str) -> Option<Pillar> {
    let words = tokenize(text);
    if words.iter().any(|w| ASKS.contains(&w.as_str())) {
        return None;
    }

    let mut champions = Vec::new();
    let mut keywords = Vec::new();
    let mut negated_until = 0; // words before this index are negated
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        // Punctuation ends a clause, and with it any negation: "not engage, enchanter".
        if w == BREAK {
            negated_until = 0;
            i += 1;
            continue;
        }
        if starts_negation(&words, i) {
            negated_until = i + 1 + NEGATION_REACH;
            i += 1;
            continue;
        }
        // "no" only negates the next word: "no enchanter", but "no im leona".
        if w == "no" {
            negated_until = negated_until.max(i + 2);
            i += 1;
            continue;
        }

        let (hit, used) = match words.get(i + 1).map(|next| format!("{w}{next}")) {
            Some(pair) if lookup(&pair).is_some() => (lookup(&pair), 2),
            _ => (lookup(w), 1),
        };
        if let Some(hit) = hit {
            if i >= negated_until {
                match hit {
                    Hit::Champion(p) => champions.push(p),
                    Hit::Keyword(p) => keywords.push(p),
                }
            }
        }
        i += used;
    }

    agree(&champions).or_else(|| {
        if champions.is_empty() {
            agree(&keywords)
        } else {
            None
        }
    })
}

enum Hit {
    Champion(Pillar),
    Keyword(Pillar),
}

/// The token `tokenize` puts where a clause ends.
const BREAK: &str = ",";

/// Lower-case words of letters and digits, with `BREAK` for each `, ; . ! ? /`. Apostrophes are
/// dropped first so "don't" is "dont" and "vel'koz" is "velkoz".
fn tokenize(text: &str) -> Vec<String> {
    let text = text.to_lowercase().replace(['\'', '’'], "");
    let mut words = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if matches!(c, ',' | ';' | '.' | '!' | '?' | '/') {
            words.push(BREAK.to_string());
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// Whether the word at `i` opens a negation: a negator, or "but" after "anything".
fn starts_negation(words: &[String], i: usize) -> bool {
    let w = words[i].as_str();
    NEGATORS.contains(&w)
        || (w == "but"
            && i > 0
            && matches!(words[i - 1].as_str(), "anything" | "everything" | "anyone"))
}

/// A word as a champion or a keyword, also with a plural "s" taken off ("enchanters").
fn lookup(word: &str) -> Option<Hit> {
    let exact = |w: &str| {
        CHAMPIONS
            .iter()
            .find(|(nick, _)| *nick == w)
            .map(|(_, name)| Hit::Champion(of_support(name)))
            .or_else(|| {
                KEYWORDS
                    .iter()
                    .find(|(kw, _)| *kw == w)
                    .map(|(_, p)| Hit::Keyword(*p))
            })
    };
    exact(word).or_else(|| word.strip_suffix('s').and_then(exact))
}

/// The one pillar all mentions agree on.
fn agree(pillars: &[Pillar]) -> Option<Pillar> {
    let first = *pillars.first()?;
    pillars.iter().all(|p| *p == first).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(cases: &[(&str, Option<Pillar>)]) {
        for (text, want) in cases {
            assert_eq!(classify(text), *want, "{text:?}");
        }
    }

    #[test]
    fn champion_named_decides() {
        check(&[
            ("ill go naut", Some(Pillar::Engage)),
            ("blitz", Some(Pillar::Engage)),
            ("I'll play Leona", Some(Pillar::Engage)),
            ("thresh", Some(Pillar::Engage)),
            ("ali", Some(Pillar::Engage)),
            ("lulu", Some(Pillar::Enchanter)),
            ("raka", Some(Pillar::Enchanter)),
            ("yumi lol", Some(Pillar::Enchanter)),
            ("renata glasc", Some(Pillar::Enchanter)),
            ("braum", Some(Pillar::Enchanter)),
            ("vel'koz", Some(Pillar::Other)),
            ("tk", Some(Pillar::Other)),
            ("tahm kench", Some(Pillar::Other)),
            ("going xer", Some(Pillar::Other)),
            ("BARD", Some(Pillar::Other)),
        ]);
    }

    #[test]
    fn champion_beats_keywords() {
        check(&[
            ("ill go lulu, tank meta sucks", Some(Pillar::Enchanter)),
            ("naut for engage", Some(Pillar::Engage)),
        ]);
    }

    #[test]
    fn several_champions_must_agree() {
        check(&[
            ("lux or zyra", Some(Pillar::Other)),
            ("naut or leo", Some(Pillar::Engage)),
            ("lulu or leona", None),
            ("nami / thresh", None),
        ]);
    }

    #[test]
    fn keywords_without_a_champion() {
        check(&[
            ("enchanter", Some(Pillar::Enchanter)),
            ("i play enchanters mostly", Some(Pillar::Enchanter)),
            ("engage", Some(Pillar::Engage)),
            ("im a tank player", Some(Pillar::Engage)),
            ("all in sup", Some(Pillar::Engage)),
            ("mage supp", Some(Pillar::Other)),
            ("ap supp", Some(Pillar::Other)),
            ("i like to poke", Some(Pillar::Other)),
        ]);
    }

    #[test]
    fn negated_words_dont_count() {
        check(&[
            ("not engage", None),
            ("no enchanter", None),
            ("dont play engage", None),
            ("don't play engage", None),
            ("anything but enchanter", None),
            ("not engage, enchanter", Some(Pillar::Enchanter)),
            ("no im leona", Some(Pillar::Engage)),
            ("i dont play lulu, ill go naut", Some(Pillar::Engage)),
        ]);
    }

    #[test]
    fn questions_and_mixes_give_nothing() {
        check(&[
            ("engage or enchanter?", None),
            ("what do you want", None),
            ("which do u pref", None),
            ("leona? or what", None),
        ]);
    }

    #[test]
    fn ordinary_chat_gives_nothing() {
        check(&[
            ("gg", None),
            ("ok", None),
            ("ty", None),
            ("can you hover", None),
            ("", None),
            ("take heal", None),
            ("ally team diff", None),
            ("hi all", None),
            ("enchnter", None),
            ("im the ally to this lane", None),
        ]);
    }

    #[test]
    fn every_nickname_names_a_known_champion() {
        for (nick, name) in CHAMPIONS {
            assert_eq!(classify(nick), Some(of_support(name)), "{nick}");
        }
    }
}
