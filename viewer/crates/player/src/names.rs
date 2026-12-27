//! The champions named in a sentence, so that each can have the colour of their side of the map.
use crate::format::{Meta, Team};

/// The sentence in pieces; a champion's name is a piece of its own, with the team. A name that both teams have stays without one.
pub fn names<'a>(s: &'a str, m: &Meta) -> Vec<(&'a str, Option<Team>)> {
    let mut out = vec![];
    let (mut from, mut at) = (0, 0);
    while let Some(c) = s[at..].chars().next() {
        let begins = !s[..at].ends_with(char::is_alphanumeric);
        let fits = |n: &str| !n.is_empty() && s[at..].starts_with(n) && !s[at + n.len()..].starts_with(char::is_alphanumeric);
        // (the longest: a name can begin like another)
        let name = m.players.iter().map(|p| p.name.as_str()).filter(|n| begins && fits(n)).max_by_key(|n| n.len());
        let Some(name) = name else {
            at += c.len_utf8();
            continue;
        };
        let has = |team: &[crate::format::Player]| team.iter().any(|p| p.name == name);
        let (blue, red) = m.players.split_at(m.players.len().min(5));
        let to = at + name.len();
        if has(blue) != has(red) {
            if from < at {
                out.push((&s[from..at], None));
            }
            out.push((&s[at..to], Some(if has(blue) { Team::Blue } else { Team::Red })));
            from = to;
        }
        at = to;
    }
    if from < s.len() {
        out.push((&s[from..], None));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Player;

    fn game() -> Meta {
        let players = ["Vi", "Kha'Zix", "Ahri", "Ashe", "Lux", "Viktor", "Vi", "Zed", "Jinx", "Nunu & Willump"];
        Meta { players: players.map(|n| Player { name: n.into(), ..Default::default() }).into(), ..Default::default() }
    }
    #[test]
    fn a_name_has_its_team() {
        use Team::{Blue, Red};
        assert_eq!(names("Ashe killed Jinx", &game()), [("Ashe", Some(Blue)), (" killed ", None), ("Jinx", Some(Red))]);
        assert_eq!(names("Kha'Zix's Q, Nunu & Willump.", &game()), [("Kha'Zix", Some(Blue)), ("'s Q, ", None), ("Nunu & Willump", Some(Red)), (".", None)]);
        assert_eq!(names("", &game()), []);
    }
    #[test]
    fn only_whole_names_of_one_team() {
        for s in ["Luxury and Ashen, Jinxed", "Vi is on both sides", "nobody · 5 €"] {
            assert_eq!(names(s, &game()), [(s, None)]);
        }
        assert_eq!(names("Viktor", &game()), [("Viktor", Some(Team::Red))]);
        assert_eq!(names("Ashe", &Meta::default()), [("Ashe", None)]);
    }
}
