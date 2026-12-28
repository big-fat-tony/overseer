//! Which spells of a champion end at the first unit they hit, from the game's data: a minion in the way keeps them off.
use ovr_player::more::{holds, Throw};
use ovr_scene::{Kind, Spell, Stops, Timings};

/// Champion and slot, which hold or slow too but are not among the key spells.
const MORE: [(&str, u8); 5] = [("braum", 0), ("leblanc", 2), ("tahmkench", 0), ("velkoz", 0), ("zoe", 2)];
/// Left out although the data says that they end at the first: Jhin's W went through a minion in 11 of 21 (example `throws`), Sylas has to dash first,
/// and Elise's does no damage, so nothing says whom it hit. Nunu steers his snowball.
const NOT: [(&str, u8); 4] = [("jhin", 1), ("sylas", 2), ("elise", 2), ("nunu", 1)];
/// Those that catch on walls. The data does not say so.
const WALLS: [(&str, u8); 1] = [("nautilus", 0)];

/// Of each spell on Q W E R that flies in a line from the caster on: how far, how wide, and what ends it. Of the parts of a spell the one that goes
/// farthest counts (Pyke's stab and his hook).
pub fn lines<'a>(t: &'a Timings, champion: &str) -> Vec<(Throw, Stops, &'a str)> {
    let Some(of) = t.of(champion) else { return vec![] };
    let most = |v: &[f32]| v.iter().copied().reduce(f32::max).map(f64::from);
    let whole = |s: &&Spell| s.slot.is_some() && s.root == s.name;
    of.spells
        .iter()
        .filter(whole)
        .filter_map(|s| {
            let parts = || std::iter::once(s).chain(of.spells.iter().filter(|x| x.root == s.root && x.name != s.name)).filter(|x| x.area.kind == Kind::Line);
            let said = parts().filter(|x| x.area.stops != Stops::Unknown);
            let far = said.max_by(|a, b| most(&a.area.range).unwrap_or(0.).total_cmp(&most(&b.area.range).unwrap_or(0.)));
            let from = || far.into_iter().chain(parts());
            let range = from().find_map(|x| most(&x.area.range))?;
            let half = from().find_map(|x| most(&x.area.half))?;
            let slot = s.slot?;
            Some((Throw { slot, range, half, walls: WALLS.contains(&(champion, slot)) }, far.map_or(Stops::Unknown, |x| x.area.stops), s.name.as_str()))
        })
        .collect()
}
/// Those a hook line is drawn for: they end at the first unit, and hold or slow whom they hit.
pub fn throws(t: &Timings, champion: &str) -> Vec<Throw> {
    let is = |slot: u8| (holds(champion, slot) || MORE.contains(&(champion, slot))) && !NOT.contains(&(champion, slot));
    lines(t, champion).into_iter().filter(|l| l.1 == Stops::AtFirst && is(l.0.slot)).map(|l| l.0).collect()
}

#[test]
fn the_part_that_goes_farthest_counts() {
    use ovr_scene::{Area, Timing};
    let spell = |name: &str, slot, range, stops| Spell {
        name: name.into(),
        root: "pykeq".into(),
        slot,
        area: Area { kind: Kind::Line, range: vec![range], half: vec![70.], stops, ..Default::default() },
        ..Default::default()
    };
    let of = |champion: &str| Timings {
        characters: vec![Timing {
            name: champion.into(),
            spells: vec![spell("pykeq", Some(0), 400., Stops::AtChampion), spell("pykeqrange", None, 1100., Stops::AtFirst)],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(throws(&of("pyke"), "pyke"), [Throw { slot: 0, range: 1100., half: 70., walls: false }]);
    assert_eq!(throws(&of("ezreal"), "ezreal"), [], "it only hurts");
    assert!(throws(&of("pyke"), "nautilus").is_empty());
}
