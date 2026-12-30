//! A round of last hitting as a piece of a replay: the waves, both champions with their attacks, health, damage and gold, as the replay viewer draws them
//! of a game.
use crate::farm::{Event, Farm};
use crate::fight::{FOE, Laner, ME, Minion, Swing};
use crate::film::{Track, along, cast, point, shot, turn};
use crate::game::Past;
use crate::spells::Kind;
use crate::turret::Turret;
use ovr_format::{
    AROUND_MS, Attack, BODY_MS, Building, BuildingKind, Cast, Champion, FLOWN_MS, Gold, Hit, Hurt, Lane, Leg, Marks, Meta, Ms, PLACE_MS, PLAYERS, Player, PlayerTable, SEGMENT_MS,
    SLOT_ATTACK, Segment, Shown, Steps, Tables, Team, Unit,
};

/// Who plays. `me`: Data Dragon's id and name, `skin`: its number.
pub fn meta(me: (&str, &str), skin: u32, g: &Farm) -> Meta {
    let mut players = vec![Player::default(); PLAYERS];
    players[ME as usize] = Player { champion: me.0.into(), name: me.1.into(), skin: Some(skin as u16), ..Default::default() };
    if let Some(f) = &g.fight.foe {
        players[FOE as usize] = Player { champion: f.champion.into(), name: f.name.into(), ..Default::default() };
    }
    // (longer than anybody plays)
    Meta { players, pov: Some(ME as u8), end: 24 * 3_600_000, ..Default::default() }
}
fn laners(g: &Farm) -> impl Iterator<Item = &Laner> {
    std::iter::once(&g.fight.me).chain(&g.fight.foe)
}
/// Levels, deaths and the turrets so far.
pub fn tables(g: &Farm) -> Tables {
    let mut players = vec![PlayerTable::default(); PLAYERS];
    for l in laners(g) {
        let p = &mut players[l.id as usize];
        p.level = Steps::new(l.levels.iter().map(|x| (x.0, x.1 as i32)));
        p.dead = l.deaths.iter().map(|d| (d.0 as Ms, (d.1 < f64::from(Ms::MAX)).then_some(d.1 as Ms))).collect();
    }
    Tables { players, buildings: g.fight.turrets.iter().map(building).collect(), ..Default::default() }
}
/// The gold and the damage that stand over the picture.
pub fn shown(g: &Farm) -> Shown {
    let mut gold = vec![vec![]; PLAYERS];
    gold[ME as usize] = g.paid.iter().map(|(t, on, much)| Gold { t: *t, on: *on, tenths: (much * 10.) as i32 }).collect();
    let hits = g.fight.hits.iter().map(|h| Hit {
        t: h.t,
        by: h.by,
        to: h.on,
        amount: h.much.round() as u32,
        kind: if h.kind == Kind::Magic { Hurt::Magic } else { Hurt::Physical },
        crit: false,
    });
    Shown { gold, hits: hits.collect(), ..Default::default() }
}

/// Takes down a round while it goes on.
#[derive(Default)]
pub struct Film {
    /// The player's and the enemy's.
    tracks: [Track; 2],
    /// The enemy was dead a moment ago.
    dead: bool,
}
impl Film {
    /// Lets the round go on, and takes it down.
    pub fn go_on(&mut self, g: &mut Farm, ms: f64) -> Vec<Event> {
        if g.now() == 0. {
            self.note(g);
        }
        let mut events = vec![];
        let mut left = ms;
        while left > 0. && !g.over() {
            // no farther than to the next place at once
            let some = left.min(f64::from(PLACE_MS - g.now() as Ms % PLACE_MS));
            left -= some;
            events.extend(g.go_on(some));
            self.note(g);
        }
        events
    }
    fn note(&mut self, g: &Farm) {
        let now = g.now();
        let dead = g.fight.foe.as_ref().is_some_and(|f| !f.lives());
        let back = std::mem::replace(&mut self.dead, dead) && !dead;
        for (k, l) in self.tracks.iter_mut().zip(laners(g)) {
            let cast = g.under.iter().rev().find(|u| l.id == FOE && now < u.live.goes).map(|u| turn(u.live.from, u.live.to));
            let strikes = l.swings.last().filter(|s| s.winds(now)).and_then(|s| Some(turn(l.walk.at, g.fight.whereabouts(s.on)?.0)));
            k.note(now as Ms, &l.walk, l.id == FOE && back, cast.or(strikes));
        }
    }
    /// The segment the round is in, as far as it goes.
    pub fn segment(&self, g: &Farm) -> Segment {
        let now = g.now() as Ms;
        let t0 = now / SEGMENT_MS * SEGMENT_MS;
        let mut champions = vec![Champion::default(); PLAYERS];
        for (l, k) in laners(g).zip(&self.tracks) {
            champions[l.id as usize] = Champion {
                hp: Steps::new(l.hps.iter().copied()),
                hp_max: Steps::new(l.fulls.iter().copied()),
                attacks: l.swings.iter().filter(|s| s.begins as Ms + AROUND_MS > t0).map(attack).collect(),
                ..k.champion(now, &l.walk)
            };
        }
        let all = || g.past.iter().map(|p: &Past| (&p.live, p.hit)).chain(g.under.iter().map(|u| (&u.live, None)));
        let mut casts: Vec<Cast> =
            all().filter(|(l, _)| l.begins as Ms + AROUND_MS > t0).flat_map(|(l, _)| std::iter::once(cast(l, 0)).chain(along(l, 0))).collect();
        casts.sort_by_key(|c| c.t);
        let flies = |l: &crate::shot::Live| l.flies() && l.leaves() as Ms <= now && l.leaves() as Ms + FLOWN_MS > t0;
        let projectiles = all().filter(|(l, _)| flies(l)).map(|(l, hit)| shot(l, 0, hit)).collect();
        let units = g.fight.minions.iter().filter(|m| m.gone.is_none_or(|x| x.0 + BODY_MS > t0)).map(unit).collect();
        Segment { t0, champions, casts, projectiles, units, ..Default::default() }
    }
}
fn building(t: &Turret) -> Building {
    Building {
        id: t.id,
        team: if t.red { Team::Red } else { Team::Blue },
        kind: BuildingKind::Outer,
        lane: Lane::Bot,
        at: point(t.at),
        hp: Steps::new(t.hps.iter().copied()),
        hp_max: Some(t.full as i32),
        standing: t.fell.map(|at| (at, false)).into_iter().collect(),
        target: t.targets.clone(),
        strikes: Marks::new(lands(&t.swings)),
        starts: Marks::new(t.swings.iter().map(|s| (s.begins as Ms, s.on))),
        windups: t.swings.iter().map(|s| if s.stopped.is_none() { t.windup() } else { 0 }).collect(),
    }
}
/// Where a blow will land is written before it does: what flies is drawn on its way there.
fn lands(all: &[Swing]) -> Vec<(Ms, u32)> {
    let mut v: Vec<(Ms, u32)> = all.iter().filter_map(|s| Some((s.lands? as Ms, s.on))).collect();
    v.sort_unstable();
    v
}
fn attack(s: &Swing) -> Attack {
    Attack {
        t: s.begins as Ms,
        target: Some(s.on),
        fired: s.fired.then_some(s.fires as Ms),
        hit: s.lands.filter(|_| s.fired).map(|t| t as Ms),
        stopped: s.stopped.map(|t| t as Ms),
        // (one like the next: a champion has two of them at least)
        slot: Some(SLOT_ATTACK + (s.begins as Ms / 100 % 2) as u8),
        spell: None,
    }
}
fn unit(m: &Minion) -> Unit {
    let leg = |l: &crate::fight::Stretch| {
        let path = if crate::far(l.from, l.to) < 1. { vec![point(l.from)] } else { vec![point(l.from), point(l.to)] };
        Leg { t: l.t, speed: m.stats.speed as u16, path, dash: false }
    };
    let ranged = m.stats.arm.missile.is_some();
    Unit {
        id: m.id,
        kind: m.kind,
        team: if m.red { Team::Red } else { Team::Blue },
        name: None,
        owner: None,
        born: m.born,
        gone: m.gone.map(|g| g.0),
        killer: m.gone.and_then(|g| g.1),
        legs: m.legs.iter().map(leg).collect(),
        hp: Steps::new(m.hps.iter().copied()),
        hp_max: Steps::new([(m.born, m.stats.hp as i32)]),
        strikes: Marks::new(lands(&m.swings)),
        starts: Marks::new(m.swings.iter().map(|s| (s.begins as Ms, s.on))),
        slots: vec![SLOT_ATTACK; m.swings.len()],
        windups: m.swings.iter().map(|s| if ranged && s.stopped.is_none() { m.stats.arm.windup as u16 } else { 0 }).collect(),
        walked: 0,
        seen: Default::default(),
    }
}

/// These check that the replay viewer reads what is written here as it is meant.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::farm::tests::{plays, round};
    use crate::game::Mode;
    use crate::{At, far};
    use ovr_format::{Section, UnitKind, Who};
    use ovr_player::Replay;

    fn replay(g: &Farm) -> Replay {
        let mut r = Replay::default();
        r.take(Section::Meta(meta(("Ashe", "Ashe"), 0, g)));
        r
    }
    fn show(r: &mut Replay, f: &Film, g: &Farm) {
        r.take(Section::Tables(tables(g)));
        r.take(Section::Shown(shown(g)));
        r.take(Section::Segment(f.segment(g)));
    }
    /// Somebody who attacks the nearest minion all the time.
    fn go(r: &mut Replay, f: &mut Film, g: &mut Farm, ms: u32, mut each: impl FnMut(&Replay, &Farm)) {
        for i in 0..ms / 40 {
            if i % 25 == 0 {
                g.sweep(crate::fight::along(300.));
            }
            f.go_on(g, 40.);
            if i % 5 == 0 {
                show(r, f, g);
                each(r, g);
            }
        }
    }
    fn at(r: &Replay, h: u8, t: f64) -> At {
        r.champions(t).iter().find(|c| c.player == h).unwrap().at
    }

    #[test]
    fn everybody_is_where_they_are_with_the_health_they_have() {
        let mut g = round(Mode::Practice(3), &["ball"], 3);
        let (mut r, mut f) = (replay(&g), Film::default());
        // (over the border of two segments)
        go(&mut r, &mut f, &mut g, 34_000, |r, g| {
            let t = g.now();
            assert!(far(at(r, 0, t), g.fight.me.walk.at) < 3. && far(at(r, 5, t), g.fight.foe.as_ref().unwrap().walk.at) < 3.);
            let there: Vec<_> = r.units(t).collect();
            let alive: Vec<&Minion> = g.fight.minions.iter().filter(|m| m.lives()).collect();
            assert_eq!(there.len(), alive.len());
            for (u, m) in there.iter().zip(alive) {
                assert!(far(u.at, m.at(t)) < 3., "{:?} {:?}", u.at, m.at(t));
                assert_eq!((u.unit.id, u.hp, u.hp_max), (m.id, Some(m.hp.ceil() as i32), Some(m.stats.hp as i32)));
            }
            let me = &r.champions(t)[0];
            assert_eq!((me.hp, me.hp_max, me.level), (Some(g.fight.me.hp.ceil() as i32), Some(g.fight.me.body.hp as i32), Some(g.fight.me.level as i32)));
        });
        assert!(g.fight.minions.iter().any(|m| m.kind == UnitKind::Siege) || g.fight.minions.len() > 12);
    }
    #[test]
    fn attacks_and_blows_are_read_as_such() {
        let mut g = round(Mode::Practice(1), &[], 3);
        let (mut r, mut f) = (replay(&g), Film::default());
        go(&mut r, &mut f, &mut g, 14_000, |_, _| ());
        let t = g.now();
        let b = r.champion_body(0, t).unwrap();
        let arrived = b.c.attacks.iter().filter(|a| a.hit.is_some_and(|h| f64::from(h) <= t)).count();
        assert!(arrived >= 3 && b.c.attacks.iter().all(|a| a.fired.is_none_or(|x| x > a.t)));
        for u in r.unit_bodies(t).filter(|b| b.u.kind == UnitKind::Caster) {
            assert!(!u.swings().is_empty() && u.swings().iter().all(|s| s.start.is_some()), "{:?}", u.swings());
        }
    }
    #[test]
    fn a_turret_is_read_with_its_health_its_target_and_its_shots() {
        let mut g = round(Mode::Practice(1), &[], 3);
        let (mut r, mut f) = (replay(&g), Film::default());
        let id = crate::fight::tests::put(&mut g.fight, UnitKind::Siege, true, [10_900., 1300.], 835.);
        g.fight.turrets[0].look(0, &[]);
        f.go_on(&mut g, 3000.);
        g.fight.turrets[0].hit(3000, 1000.);
        show(&mut r, &f, &g);
        let t = &g.fight.turrets[0];
        let now = r.buildings(3000).find(|b| b.building.id == t.id).unwrap();
        assert!(now.standing && now.hp == Some(t.hp.ceil() as i32) && t.hp < t.full && now.building.hp_max == Some(t.full as i32) && now.target == Some(id));
        let swings = r.building_swings(0);
        assert_eq!(swings.iter().map(|s| (s.start, s.fired, s.target)).collect::<Vec<_>>(), t.swings.iter().map(|s| (Some(s.begins as Ms), Some(s.fires as Ms), s.on)).collect::<Vec<_>>());
        assert!(swings.len() == 3 && swings[..2].iter().all(|s| s.hit.is_some_and(|h| h < 3000)));
        g.fight.turrets[0].hit(3100, 1e6);
        show(&mut r, &f, &g);
        assert!(!r.buildings(3200).any(|b| b.building.id == turret_id() && b.standing));
    }
    fn turret_id() -> Who {
        crate::turret::IDS[0]
    }
    #[test]
    fn gold_and_damage_stand_over_who_they_are_for() {
        let mut g = round(Mode::Practice(1), &["ball"], 3);
        let (mut r, mut f) = (replay(&g), Film::default());
        plays(&mut g, 25, 220.);
        f.go_on(&mut g, 5.);
        show(&mut r, &f, &g);
        assert!(g.count.last_hits > 0);
        let (t, on, much) = g.paid[0];
        let paid = r.gold_for(None, 0, f64::from(t) + 100., 1000);
        assert!(paid.iter().any(|x| x.on == on && f64::from(x.tenths) == much * 10.));
        let hits: Vec<Who> = r.numbers(f64::from(t) + 100., 1000, None, Some(0), |_| true).map(|h| h.to).collect();
        assert!(hits.contains(&on));
    }
    #[test]
    fn a_dead_enemy_is_dead_and_comes_back() {
        let mut g = round(Mode::Practice(1), &["ball"], 1);
        let (mut r, mut f) = (replay(&g), Film::default());
        f.go_on(&mut g, 2000.);
        g.kill_the_enemy();
        f.go_on(&mut g, 1000.);
        show(&mut r, &f, &g);
        let foe = |r: &Replay, t: f64| r.champions(t).iter().find(|c| c.player == 5).map(|c| (c.dead, c.at)).unwrap();
        assert!(foe(&r, g.now()).0);
        f.go_on(&mut g, 14_300.);
        show(&mut r, &f, &g);
        let (dead, at) = foe(&r, g.now());
        assert!(!dead && far(at, g.fight.foe.as_ref().unwrap().walk.at) < 3.);
    }
}
