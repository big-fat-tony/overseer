//! Champions, minions and own hidden wards in the brush can be seen through, as in the game.
use ovr_player::format::{Team, UnitKind, Who, PLAYERS};
use ovr_player::Replay;
use ovr_scene::sight::{Cover, Watcher};
use ovr_scene::stage::Actor;

/// So much of somebody in the brush is left. Measured in the game's pictures; more of it is easier to find.
pub const IN_BRUSH: f32 = 0.3;
/// So much of a hidden ward there, and between which seconds after it was put down it gets so faint. Measured on four trinkets of the player's own team.
const WARD: f32 = 0.2;
const FAINTER: [f64; 2] = [3000., 5000.];

/// The team of a champion or a minion. Monsters, wards and everything else stay as they are: no picture of the game shows them seen through.
pub fn team(r: &Replay, id: Who, t: f64) -> Option<Team> {
    if (id as usize) < PLAYERS {
        return Some(if id < 5 { Team::Blue } else { Team::Red });
    }
    use UnitKind::*;
    r.unit_body(id, t).map(|b| b.u).filter(|u| matches!(u.kind, Melee | Caster | Siege | Super)).map(|u| u.team)
}

/// Whose somebody is who can be seen through in the brush for `ours`, and how much of them is left there. Of wards only the own ones of a hidden kind: no picture
/// of the game shows a control ward, or one of the others, in the brush.
pub fn left(r: &Replay, ours: Team, id: Who, t: f64) -> Option<(Team, f32)> {
    if let Some(whose) = team(r, id, t) {
        return Some((whose, IN_BRUSH));
    }
    let u = r.unit_body(id, t)?.u;
    let old = ((t - f64::from(u.born) - FAINTER[0]) / (FAINTER[1] - FAINTER[0])).clamp(0., 1.) as f32;
    // (a destroyed one hides no longer)
    let hides = if u.gone.is_some_and(|g| f64::from(g) <= t) { 0. } else { old };
    (u.team == ours && crate::wards::hidden(u.kind)).then_some((ours, IN_BRUSH + (WARD - IN_BRUSH) * hides))
}

/// Enemy champions and minions in the brush that `ours` sees at `t`: the game opens the blades around them too. Nobody unseen is among them, whatever is shown:
/// the open grass would tell where they are.
fn found(r: &Replay, cover: &Cover, ours: Team, t: f64) -> Vec<Watcher> {
    let champions = r.champions(t).into_iter().filter(|c| !c.dead).map(|c| (Who::from(c.player), c.at));
    let units = r.units(t).map(|u| (u.unit.id, u.at));
    let there = |(id, at): (Who, [f64; 2])| {
        let at = at.map(|v| v as f32);
        let other = cover.deep(at, None) > 0. && team(r, id, t).is_some_and(|x| x != ours) && r.visible_to(Some(ours), id, t);
        other.then_some(Watcher { at, range: 0., over_walls: false })
    };
    champions.chain(units).filter_map(there).collect()
}
/// Around whom the brush is open for `ours` at `t`: `eyes`, who sees for it then, and whom it sees.
pub fn opens(r: &Replay, cover: &Cover, ours: Team, t: f64, mut eyes: Vec<Watcher>) -> Vec<Watcher> {
    eyes.extend(found(r, cover, ours, t));
    eyes
}

/// Lets those of `actors` be seen through who stand in brush and of whom `left` says something. `ours`: whose eyes these are. Of the others only who stands where the brush
/// is open, for behind solid blades nobody would find them. `opens`: around whom it is; asked only if one of the others is in the brush.
pub fn see_through(actors: &mut [Actor], cover: &Cover, ours: Team, left: impl Fn(Who) -> Option<(Team, f32)>, opens: impl Fn() -> Vec<Watcher>) {
    let mut near = None;
    for a in actors {
        // (the place first: nearly nobody is in the brush)
        let mut deep = cover.deep(a.at, None);
        if deep <= 0. {
            continue;
        }
        let Some((whose, left)) = left(a.id) else { continue };
        if whose != ours {
            deep = cover.deep(a.at, Some(near.get_or_insert_with(&opens)));
        }
        // (who hides anyway is not more solid for it)
        a.alpha = a.alpha.min(1. - deep * (1. - left));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_scene::Ground;
    use std::cell::Cell;

    #[test]
    fn who_stands_in_the_brush() {
        // 20 by 20 squares of 50, the west is brush
        let cells = (0..400).map(|i| if i % 20 < 10 { 2 } else { 0 }).collect();
        let c = Cover::new(&Ground { low: [0.; 2], cell: 50., width: 20, height: 20, heights: vec![0.; 400], cells });
        let one = |id, at, alpha| Actor { id, at, alpha, ..Default::default() };
        let asked = Cell::new(0);
        let look = |who: Vec<Actor>, eyes: &[[f32; 2]]| {
            let mut who = who;
            asked.set(0);
            see_through(&mut who, &c, Team::Blue, |id| [Team::Blue, Team::Red].get(id as usize / 5).map(|x| (*x, IN_BRUSH)), || {
                asked.set(asked.get() + 1);
                eyes.iter().map(|at| Watcher { at: *at, range: 900., over_walls: false }).collect()
            });
            who.iter().map(|a| a.alpha).collect::<Vec<_>>()
        };
        let (deep, out) = ([225., 225.], [825., 225.]);
        assert_eq!(look(vec![one(0, deep, 1.), one(4, out, 1.), one(7, out, 1.), one(3, deep, 0.1), one(99, deep, 1.)], &[]), [IN_BRUSH, 1., 1., 0.1, 1.]);
        assert_eq!(asked.get(), 0);
        assert_eq!(look(vec![one(7, deep, 1.), one(8, deep, 1.)], &[out]), [1., 1.], "ours are outside");
        assert_eq!(asked.get(), 1);
        assert_eq!(look(vec![one(7, deep, 1.), one(8, [225., 825.], 1.)], &[[225., 325.]]), [IN_BRUSH, 1.], "one is near, one far");
        let edge = look(vec![one(0, [500., 225.], 1.)], &[])[0];
        assert!(edge > IN_BRUSH + 0.1 && edge < 0.9, "{edge}");
    }
    #[test]
    fn own_hidden_wards_get_fainter_and_no_others() {
        use ovr_player::format::*;
        use {Team::*, UnitKind::*};
        let kinds = [(WardTrinket, Blue), (WardStealth, Blue), (WardControl, Blue), (WardFarsight, Blue), (WardTrinket, Red), (Caster, Red)];
        let unit = |(i, k): (usize, &(UnitKind, Team))| Unit {
            id: 0x4000_0001 + i as Who, kind: k.0, team: k.1, name: None, owner: None, born: 1000, gone: (i == 1).then_some(9000), killer: None,
            legs: vec![Leg { t: 0, speed: 0, path: vec![[1000, 1000]], dash: false }], hp: Steps::default(), hp_max: Steps::default(), strikes: Marks::default(),
            starts: Marks::default(), slots: vec![], windups: vec![], walked: 0, seen: Default::default(),
        };
        let mut r = Replay::default();
        let units = kinds.iter().enumerate().map(unit).collect();
        r.push(&write(&Meta { end: SEGMENT_MS, ..Default::default() }, &Tables::default(), None, None, &[Segment { units, ..Default::default() }])).unwrap();
        let of = |n: Who, t| left(&r, Blue, 0x4000_0000 + n, t).map(|x| (x.0, (x.1 * 100.).round()));
        assert_eq!([1500., 4000., 5000., 8000.].map(|t| of(1, t)), [30., 30., 25., 20.].map(|x| Some((Blue, x))));
        assert_eq!([2, 3, 4, 5, 6].map(|n| of(n, 8000.)), [Some((Blue, 20.)), None, None, None, Some((Red, 30.))]);
        assert_eq!(left(&r, Red, 0x4000_0005, 8000.), Some((Red, WARD)), "it goes by whose eyes these are");
    }
    #[test]
    fn it_opens_around_enemies_only_while_they_are_seen() {
        use ovr_player::format::*;
        // the west is brush, up to 500
        let cells = (0..400).map(|i| if i % 20 < 10 { 2 } else { 0 }).collect();
        let cover = Cover::new(&Ground { low: [0.; 2], cell: 50., width: 20, height: 20, heights: vec![0.; 400], cells });
        let unit = |i: Who, kind, team, x: i16| {
            let legs = vec![Leg { t: 0, speed: 0, path: vec![[x, 200]], dash: false }];
            Unit { id: 0x4000_0001 + i, kind, team, name: None, owner: None, born: 0, gone: None, killer: None, legs, hp: Steps::default(), hp_max: Steps::default(), strikes: Marks::default(), starts: Marks::default(), slots: vec![], windups: vec![], walked: 0, seen: [vec![(1000, 2000)], vec![(1000, 2000)]] }
        };
        use {Team::*, UnitKind::*};
        let units = vec![unit(0, Melee, Red, 200), unit(1, Melee, Red, 800), unit(2, Melee, Blue, 100), unit(3, WardTrinket, Red, 150), unit(4, Monster, Neutral, 50)];
        let stands = |z: i16, seen| Champion { places: Places::new(&vec![[300, z]; (SEGMENT_MS / PLACE_MS) as usize + 1]), seen, ..Default::default() };
        let champions = (0..10).map(|p| stands(p * 50, if p == 7 { vec![(1500, 3000)] } else { vec![] })).collect();
        let mut r = Replay::default();
        r.push(&write(&Meta { end: SEGMENT_MS, ..Default::default() }, &Tables::default(), None, None, &[Segment { champions, units, ..Default::default() }])).unwrap();
        let at = |ours, t| found(&r, &cover, ours, t).iter().map(|w| w.at).collect::<Vec<_>>();
        let (minion, champion) = ([200., 200.], [300., 350.]);
        assert_eq!([500., 1200., 1700., 2500., 3500.].map(|t| at(Blue, t)), [vec![], vec![minion], vec![champion, minion], vec![champion], vec![]]);
        assert_eq!(at(Red, 1200.), [[100., 200.]], "for the others it is their enemies");
    }
    #[test]
    fn minions_too_but_no_wards_and_no_monsters() {
        use ovr_player::format::*;
        let kinds = [(UnitKind::Melee, Team::Blue), (UnitKind::Siege, Team::Red), (UnitKind::WardTrinket, Team::Blue), (UnitKind::Monster, Team::Neutral)];
        let units = kinds.iter().enumerate().map(|(i, k)| Unit { id: 0x4000_0001 + i as Who, kind: k.0, team: k.1, name: None, owner: None, born: 0, gone: None, killer: None, legs: vec![Leg { t: 0, speed: 0, path: vec![[1000, 1000]], dash: false }], hp: Steps::default(), hp_max: Steps::default(), strikes: Marks::default(), starts: Marks::default(), slots: vec![], windups: vec![], walked: 0, seen: Default::default() }).collect();
        let mut r = Replay::default();
        r.push(&write(&Meta { end: SEGMENT_MS, ..Default::default() }, &Tables::default(), None, None, &[Segment { units, ..Default::default() }])).unwrap();
        let of = |id| team(&r, id, 5000.);
        assert_eq!([4, 5, 0x4000_0001, 0x4000_0002, 0x4000_0003, 0x4000_0004, 0x4000_0099].map(of), [Some(Team::Blue), Some(Team::Red), Some(Team::Blue), Some(Team::Red), None, None, None]);
    }
}
