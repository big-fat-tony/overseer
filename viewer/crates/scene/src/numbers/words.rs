//! A formula in the words of a tooltip: "125 (60 + 65% AP)", or without the number what is in the brackets. And the words of an ability with its gaps filled.
use super::{Abilities, Line, Said, Share, Stat};

fn short(x: f64) -> String {
    // (from 10 on whole numbers, as in the game)
    let s = if x.abs() >= 9.95 { format!("{x:.0}") } else { format!("{x:.2}") };
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').into() } else { s }
}
/// Of a formula: a rounded base must not look like another one.
fn exact(x: f64) -> String {
    let s = format!("{x:.2}");
    s.trim_end_matches('0').trim_end_matches('.').into()
}
fn name(stat: Stat, share: Share) -> String {
    let all = match stat {
        Stat::AbilityPower => "AP",
        Stat::Attack => "AD",
        Stat::Armor => "armor",
        Stat::MagicResist => "magic resist",
        Stat::Health => "max health",
        Stat::Mana => "max mana",
        Stat::CritChance => "crit chance",
        Stat::CritDamage => "crit damage",
        Stat::AttackSpeed => "attack speed",
        Stat::MoveSpeed => "move speed",
        Stat::Haste => "ability haste",
        Stat::Lethality => "lethality",
    };
    match share {
        Share::All => all.into(),
        Share::Base => format!("base {all}"),
        Share::Bonus => format!("bonus {}", all.trim_start_matches("max ")),
    }
}
impl Line {
    /// Only the formula. `percent`: the words behind it say "%", or the game shows it so.
    fn formula(&self, percent: bool) -> String {
        let unit = if percent { "%" } else { "" };
        let mut parts = vec![];
        // ("crit damage - 100%": a share itself, and what is taken away stands last)
        if let [(Stat::CritDamage, Share::All, x)] = self.by[..] {
            let of = if x == 1. { name(Stat::CritDamage, Share::All) } else { format!("{}% of {}", exact(x * 100.), name(Stat::CritDamage, Share::All)) };
            return match self.base * 100. {
                0. => of,
                b if b < 0. => format!("{of} - {}%", exact(-b)),
                b => format!("{}% + {of}", exact(b)),
            };
        }
        if self.base != 0. || (self.by.is_empty() && self.each == 0.) {
            parts.push((self.base < 0., format!("{}{unit}", exact(self.base.abs()))));
        }
        for (stat, share, x) in &self.by {
            // (a share of a hundred that grows with a stat: so much for every 100 of it)
            let words = if percent { format!("{}% per 100 {}", exact(x.abs() * 100.), name(*stat, *share)) } else { format!("{}% {}", exact(x.abs() * 100.), name(*stat, *share)) };
            parts.push((*x < 0., words));
        }
        if self.each != 0. {
            parts.push((self.each < 0., format!("{}{unit} per stack", exact(self.each.abs()))));
        }
        let mut out = String::new();
        for (i, (minus, p)) in parts.iter().enumerate() {
            out += match (i, minus) {
                (0, false) => "",
                (0, true) => "-",
                (_, false) => " + ",
                (_, true) => " - ",
            };
            out += p;
        }
        out
    }
    /// `value`: with somebody's stats, if they are known.
    pub fn say(&self, value: Option<f64>, percent: bool) -> String {
        let percent = percent || self.percent;
        let formula = self.formula(percent);
        match value.filter(|_| !self.plain()) {
            Some(v) => format!("{}{} ({formula})", short(v), if percent { "%" } else { "" }),
            None => formula,
        }
    }
}

impl Said {
    fn formula(&self, percent: bool) -> String {
        match self {
            Said::Line(l) => l.formula(percent || l.percent),
            Said::Sum(v) => v.iter().map(|s| s.formula(percent)).collect::<Vec<_>>().join(" + "),
            Said::Times(a, b) => format!("{} x {}", a.factor(), b.factor()),
            Said::Waits(s) => format!("{} before haste", s.formula(percent)),
        }
    }
    fn factor(&self) -> String {
        let f = self.formula(false);
        let one = match self {
            Said::Line(l) => usize::from(l.base != 0.) + l.by.len() < 2,
            Said::Times(..) => true,
            _ => false,
        };
        if one { f } else { format!("({f})") }
    }
    /// `value`: with somebody's stats, if they are known.
    pub fn say(&self, value: Option<f64>, percent: bool) -> String {
        match (self, value) {
            (Said::Line(l), _) => l.say(value, percent),
            (_, Some(v)) => format!("{}{} ({})", short(v), if percent { "%" } else { "" }, self.formula(percent)),
            _ => self.formula(percent),
        }
    }
}

/// The end of the first sentence, not of a number or name in a gap. The tags that follow it belong to it.
fn sentence(s: &str) -> usize {
    let (b, mut deep, mut i) = (s.as_bytes(), 0, 0);
    while i < b.len() {
        match b[i] {
            b'{' => deep += 1,
            b'}' => deep -= 1,
            b'<' if deep <= 0 && i > 0 && s[i..].starts_with("<br") => return i,
            b'.' if deep <= 0 && b.get(i + 1).is_none_or(|c| *c == b' ' || *c == b'<' || *c == b'{') => return i + 1,
            _ => {}
        }
        i += 1;
    }
    s.len()
}
/// Does a gap between these words say how much damage is done? (The marks of damage also stand around attack damage and mana that somebody gets.)
fn hurts(before: &str, after: &str) -> bool {
    let Some((_, inside)) = before.rsplit_once("Damage>") else { return false };
    let opened = before[..before.len() - inside.len()].rfind('<').is_some_and(|i| !before[i..].starts_with("</"));
    let said = after.split("</").next().unwrap_or("").trim().to_lowercase();
    opened && !["attack damage", "mana"].iter().any(|k| said.ends_with(k))
}
/// `words` with every "{{ name }}" and "{{ name*100 }}" filled. `of`: (name, times, "%" follows, it is damage) to what stands there instead, the "%" with it. None: one of them is not
/// known, and words with a hole say nothing.
fn filled(words: &str, of: &impl Fn(&str, f64, bool, bool) -> Option<String>, missing: &mut bool) -> Option<String> {
    let (mut out, mut rest) = (String::new(), words);
    while let Some((before, then)) = rest.split_once("{{") {
        let (gap, after) = then.split_once("}}")?;
        out += before;
        rest = after;
        let gap = gap.trim().to_ascii_lowercase();
        // (what other parts of the game would add: nothing)
        if gap.starts_with("spellmodifier") {
            continue;
        }
        let (name, times) = match gap.split_once('*') {
            Some((n, x)) => (n.trim(), x.trim().parse().ok()?),
            None => (gap.as_str(), 1.),
        };
        let percent = rest.starts_with('%');
        let said = of(name, times, percent, hurts(&words[..words.len() - then.len()], rest));
        // (what is only a remark in brackets, like "(max 5)", can go)
        let Some(said) = said else {
            let (a, b) = (out.rfind('('), rest.find(')'));
            let (a, b) = (a.filter(|a| !out[*a..].contains(')'))?, b.filter(|b| !rest[..*b].contains('('))?);
            // (a tag that closes in there was opened before)
            if out[a..].contains("</") || rest[..b].contains("{{") && rest[..b].matches("{{").count() != rest[..b].matches("}}").count() {
                return None;
            }
            out.truncate(a);
            let left = out.trim_end().len();
            out.truncate(left);
            rest = &rest[b + 1..];
            *missing = true;
            continue;
        };
        out += &said;
        rest = rest.strip_prefix('%').unwrap_or(rest);
    }
    out += rest;
    // (small pictures, "%i:name%")
    while let Some(i) = out.find("%i:") {
        let e = out[i + 3..].find('%')?;
        out.replace_range(i..i + e + 4, "");
    }
    Some(out)
}
/// The words of an ability with its numbers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub words: String,
    /// A sentence or a remark had to go because something in it is not known here.
    pub missing: bool,
    /// There is a number with "~": from the formula, not proven on real hits.
    pub worked_out: bool,
}
impl Abilities {
    /// The words of an ability (0-3) with all its numbers; `stat`: what is known of the champion's stats. None: that is what the ability does, so without it the words would mislead.
    pub fn say(&self, slot: usize, words: &str, rank: usize, level: usize, stat: impl Fn(Stat, Share) -> Option<f64>) -> Option<Told> {
        let marked = std::cell::Cell::new(false);
        let of = |name: &str, times: f64, percent: bool, hurts: bool| {
            let said = self.part(slot, name)?.said(rank, level)?.times(times);
            // ("slows by -0.9%" is 90%)
            let said = match &said {
                Said::Line(l) if percent && l.plain() && l.base < 0. && l.base > -1. => said.times(-100.),
                _ => said,
            };
            // (without any haste the wait is just what it is)
            let said = match said {
                Said::Waits(s) if stat(Stat::Haste, Share::All) == Some(0.) => *s,
                s => s,
            };
            // (that haste shortens a wait is not a matter of the hits)
            let value = said.value(&stat).filter(|_| self.sure[slot] || self.worked_out(slot) || matches!(said, Said::Waits(_)));
            // (only damage was ever held against real hits; what needs no stat is not worked out)
            let mark = value.is_some() && !(self.sure[slot] && hurts) && !matches!(&said, Said::Line(l) if l.plain());
            marked.set(marked.get() || mark);
            Some(format!("{}{}", if mark { "~" } else { "" }, said.say(value, percent)))
        };
        let (mut out, mut rest, mut missing) = (String::new(), words, false);
        while !rest.is_empty() {
            let (one, after) = rest.split_at(sentence(rest));
            rest = after;
            match filled(one, &of, &mut missing) {
                Some(s) => out += &s,
                // (also what is healed or shielded is what the ability does)
                None if ["Damage>", "<healing>", "<shield>"].iter().any(|t| one.contains(t)) => return None,
                // (and the first one, which the others go on from)
                None if out.is_empty() => return None,
                None => missing = true,
            }
        }
        (!out.trim().is_empty()).then(|| Told { worked_out: marked.get() && out.contains('~'), words: out, missing })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(base: f64, by: &[(Stat, Share, f64)]) -> Line {
        Line { base, by: by.to_vec(), ..Default::default() }
    }
    const AP: (Stat, Share, f64) = (Stat::AbilityPower, Share::All, 0.65);
    #[test]
    fn the_number_and_what_it_is_made_of() {
        assert_eq!(line(60., &[AP]).say(Some(125.4), false), "125 (60 + 65% AP)");
        assert_eq!(line(60., &[AP]).say(None, false), "60 + 65% AP");
        assert_eq!(line(0., &[(Stat::Attack, Share::Bonus, 1.1)]).say(None, false), "110% bonus AD");
        assert_eq!(line(8.25, &[]).say(Some(8.25), false), "8.25", "nothing to add: said once");
        assert_eq!(line(0., &[]).say(None, false), "0");
    }
    #[test]
    fn a_share_of_a_hundred_grows_by_the_hundred() {
        let l = line(4., &[(Stat::AbilityPower, Share::All, 0.02)]);
        assert_eq!(l.say(Some(6.), true), "6% (4% + 2% per 100 AP)");
        assert_eq!(Line { percent: true, ..line(25., &[]) }.say(None, false), "25%");
    }
    #[test]
    fn stacks_and_less() {
        let l = Line { each: 2., ..line(10., &[(Stat::Armor, Share::All, -0.1)]) };
        assert_eq!(l.say(None, false), "10 - 10% armor + 2 per stack");
    }
    #[test]
    fn a_number_only_where_real_hits_fit_it() {
        use super::super::Part::*;
        let damage = Sum(vec![Rank(vec![10., 20.]), Of(Stat::AbilityPower, Share::All, Box::new(Is(0.5)))]);
        let mut of = vec![(crate::name_hash("damage"), damage), (crate::name_hash("odd"), Is(-0.9))];
        of.sort_by_key(|x| x.0);
        let mut a = Abilities { of: [of, vec![], vec![], vec![]], ..Default::default() };
        let say = |a: &Abilities, words: &str| a.say(0, words, 2, 1, |_, _| Some(100.)).map(|s| s.words);
        assert_eq!(say(&a, "{{ damage }} hurt").unwrap(), "20 + 50% AP hurt");
        a.sure[0] = true;
        assert_eq!(say(&a, "<magicDamage>{{ damage }}</magicDamage> hurt").unwrap(), "<magicDamage>70 (20 + 50% AP)</magicDamage> hurt");
        assert_eq!(say(&a, "slows by {{ odd }}%").unwrap(), "slows by 90%");
        assert_eq!(say(&a, "slows by {{ odd*-100 }}%").unwrap(), "slows by 90%");
    }
    #[test]
    fn a_number_that_no_hit_proves_has_a_mark() {
        let damage = super::super::Part::Of(Stat::AbilityPower, Share::All, Box::new(super::super::Part::Is(0.5)));
        let mut a = Abilities { of: [vec![(crate::name_hash("x"), damage)], vec![], vec![], vec![]], ..Default::default() };
        let words = "<magicDamage>{{ x }} magic damage</magicDamage>, <shield>{{ x }}</shield>";
        let say = |a: &Abilities| a.say(0, words, 1, 1, |_, _| Some(100.)).map(|t| (t.words, t.worked_out)).unwrap();
        assert_eq!(say(&a), ("<magicDamage>50% AP magic damage</magicDamage>, <shield>50% AP</shield>".into(), false));
        a.set_worked_out(0);
        assert_eq!(say(&a), ("<magicDamage>~50 (50% AP) magic damage</magicDamage>, <shield>~50 (50% AP)</shield>".into(), true));
        a.sure[0] = true;
        assert_eq!(say(&a), ("<magicDamage>50 (50% AP) magic damage</magicDamage>, <shield>~50 (50% AP)</shield>".into(), true), "nobody compared the shield");
    }
    #[test]
    fn a_wait_without_haste_is_only_a_number() {
        use super::super::Part;
        let wait = Part::Times(Box::new(Part::Is(24.)), Box::new(Part::less_with_haste()));
        let a = Abilities { of: [vec![(crate::name_hash("x"), wait)], vec![], vec![], vec![]], ..Default::default() };
        let say = |haste: Option<f64>| a.say(0, "{{ x }} s", 1, 1, |_, _| haste).map(|t| (t.words, t.worked_out)).unwrap();
        assert_eq!(say(Some(0.)), ("24 s".into(), false));
        assert_eq!(say(Some(20.)), ("~20 (24 before haste) s".into(), true));
        assert_eq!(say(None), ("24 before haste s".into(), false));
    }
    #[test]
    fn attack_damage_and_mana_are_no_damage() {
        assert!(hurts("deals <magicDamage>", " magic damage</magicDamage>") && hurts("<trueDamage>5 plus ", "</trueDamage>"));
        assert!(!hurts("<magicDamage>5</magicDamage> and ", ".") && !hurts("gets <physicalDamage>", " Attack Damage</physicalDamage>") && !hurts("gets ", " Health"));
    }
    #[test]
    fn what_is_not_known_goes_but_never_the_damage() {
        let mut of = vec![(crate::name_hash("damage"), super::super::Part::Is(7.))];
        of.sort_by_key(|x| x.0);
        let a = Abilities { of: [of, vec![], vec![], vec![]], ..Default::default() };
        let say = |words: &str| a.say(0, words, 1, 1, |_, _| None).map(|t| (t.words, t.missing));
        assert_eq!(say("Hits for {{ damage }}. Back in {{ x.1 }} s. Good").unwrap(), ("Hits for 7. Good".into(), true));
        assert_eq!(say("Hits for {{ damage }} (at most {{ x }} times).").unwrap(), ("Hits for 7.".into(), true));
        assert_eq!(say("Hits for {{ damage }}.").unwrap(), ("Hits for 7.".into(), false));
        assert_eq!(say("Fine. <magicDamage>{{ x }}</magicDamage>."), None);
        assert_eq!(say("Only {{ x }}."), None);
    }
    #[test]
    fn a_product_and_a_wait() {
        let crit = Said::Line(line(-1., &[(Stat::CritDamage, Share::All, 1.)]));
        let shot = Said::Line(line(50., &[(Stat::Attack, Share::All, 1.)]));
        let chance = Said::Line(line(0., &[(Stat::CritChance, Share::All, 0.3)]));
        let more = Said::Sum(vec![Said::Line(line(1., &[])), Said::Times(Box::new(chance), Box::new(crit))]);
        assert_eq!(Said::Times(Box::new(shot), Box::new(more)).say(Some(120.), false), "120 ((50 + 100% AD) x (1 + 30% crit chance x (crit damage - 100%)))");
        assert_eq!(Said::Line(line(0.55, &[(Stat::CritDamage, Share::All, 0.45)])).say(None, false), "55% + 45% of crit damage");
        assert_eq!(Said::Waits(Box::new(Said::Line(line(24., &[])))).say(Some(20.), false), "20 (24 before haste)");
    }
    #[test]
    fn every_gap_or_nothing() {
        let of = |n: &str, x: f64, p: bool, _: bool| (n != "gone").then(|| format!("[{n} {x} {p}]"));
        let filled = |words: &str, of: &dyn Fn(&str, f64, bool, bool) -> Option<String>| super::filled(words, &of, &mut false);
        assert_eq!(filled("a {{ One }} b {{ two*100 }}% c{{ spellmodifierdescriptionappend }}", &of).unwrap(), "a [one 1 false] b [two 100 true] c");
        assert_eq!(filled("a {{ one }} {{ gone }}", &of), None);
        assert_eq!(filled("a {{ one", &of), None);
        assert_eq!(filled("plain", &of).unwrap(), "plain");
        assert_eq!(filled("5% %i:one%%i:two% x", &of).unwrap(), "5%  x");
    }
}
