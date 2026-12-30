//! A formula in the words of a tooltip: "125 (60 + 65% AP)", or without the number what is in the brackets. And the words of an ability with its gaps filled.
use super::{Abilities, Line, Share, Stat};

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

/// `words` with every "{{ name }}" and "{{ name*100 }}" filled. `of`: (name, times, "%" follows) to what stands there instead, the "%" with it. None: one of them is not
/// known, and words with a hole say nothing.
fn filled(words: &str, of: impl Fn(&str, f64, bool) -> Option<String>) -> Option<String> {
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
        out += &of(name, times, percent)?;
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
impl Abilities {
    /// The words of an ability (0-3) with all its numbers; `stat`: what is known of the champion's stats. None: something in them is not known here.
    pub fn say(&self, slot: usize, words: &str, rank: usize, level: usize, stat: impl Fn(Stat, Share) -> Option<f64>) -> Option<String> {
        filled(words, |name, times, percent| {
            let line = self.part(slot, name)?.line(rank, level)?.times(times);
            // ("slows by -0.9%": the words mean another number than the one of this name)
            if percent && line.plain() && line.base < 0. && line.base > -1. {
                return None;
            }
            let value = line.value(&stat).filter(|_| self.sure[slot]);
            Some(line.say(value, percent))
        })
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
        let say = |a: &Abilities, words: &str| a.say(0, words, 2, 1, |_, _| Some(100.));
        assert_eq!(say(&a, "{{ damage }} hurt").unwrap(), "20 + 50% AP hurt");
        a.sure[0] = true;
        assert_eq!(say(&a, "{{ damage }} hurt").unwrap(), "70 (20 + 50% AP) hurt");
        assert_eq!(say(&a, "slows by {{ odd }}%"), None);
        assert_eq!(say(&a, "slows by {{ odd*-100 }}%").unwrap(), "slows by 90%");
    }
    #[test]
    fn every_gap_or_nothing() {
        let of = |n: &str, x: f64, p: bool| (n != "gone").then(|| format!("[{n} {x} {p}]"));
        assert_eq!(filled("a {{ One }} b {{ two*100 }}% c{{ spellmodifierdescriptionappend }}", of).unwrap(), "a [one 1 false] b [two 100 true] c");
        assert_eq!(filled("a {{ one }} {{ gone }}", of), None);
        assert_eq!(filled("a {{ one", of), None);
        assert_eq!(filled("plain", of).unwrap(), "plain");
        assert_eq!(filled("5% %i:one%%i:two% x", of).unwrap(), "5%  x");
    }
}
