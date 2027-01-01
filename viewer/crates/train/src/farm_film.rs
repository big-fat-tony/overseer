//! A round of last hitting as a piece of a replay: the waves, both champions with their attacks, health, damage and gold, as the replay viewer draws them
//! of a game.
use crate::farm::{Event, Farm};
use crate::fight::{FOE, Laner, ME, Minion, Swing};
use crate::film::{Track, along, cast, point, shot, turn};
use crate::game::{Past, STEP};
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
                attacks: l.swings.iter().filter(|s| s.begins as Ms + AROUND_MS > t0 && !forgotten(s, &l.swings, now)).map(attack).collect(),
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
    let mut v: Vec<(Ms, u32)> = all.iter().filter_map(|s| Some((arrives(s.lands?), s.on))).collect();
    v.sort_unstable();
    v
}
/// Never before it does: cut off, a moment just ahead would be one that is over, and be heard twice.
fn arrives(t: f64) -> Ms {
    t.ceil() as Ms
}
/// So long after it did its damage nothing is seen or heard any more of an attack but how the body goes on after it.
const HEARD_MS: Ms = 100;
/// Who broke off an attack does not go on with the one before it.
fn forgotten(s: &Swing, all: &[Swing], now: Ms) -> bool {
    let broken = all.last().is_some_and(|l| l.stopped.is_some() && l.begins > s.begins);
    broken && s.landed && s.lands.is_some_and(|t| arrives(t) + HEARD_MS < now)
}
/// The step in which something that is due at `t` happens.
fn in_step(t: f64) -> Ms {
    (t / f64::from(STEP)).ceil() as Ms * STEP
}
fn attack(s: &Swing) -> Attack {
    // (nothing flies: as a recording has it, which says only when such a blow lands. With a start too there would be a shot for a moment, and its sound)
    let at_once = s.lands == Some(s.fires);
    Attack {
        t: s.begins as Ms,
        target: Some(s.on),
        // (told before it does: the clip is drawn so that it goes off then, and not as fast as the file has it until it jumps there)
        fired: (s.stopped.is_none() && !at_once).then_some(s.fires as Ms),
        hit: if at_once { Some(in_step(s.fires)) } else { s.lands.filter(|_| s.fired).map(arrives) },
        stopped: s.stopped.map(|t| t as Ms),
        slot: Some(SLOT_ATTACK + s.which),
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
        slots: m.swings.iter().map(|s| SLOT_ATTACK + s.which).collect(),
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
    use crate::fight::Fight;
    use crate::{At, far, turret};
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
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Then {
        Stands,
        Walks,
        /// While the first shot is in the air.
        Falls,
    }
    /// Blue's turret shoots at a siege minion; the turrets are told only when there is news, as the game does it.
    /// `each`: after every picture, what the replay has of the shots, and since when. How often they were told comes back.
    fn shot_at(then: Then, ms: f64, mut each: impl FnMut(&Fight, &[ovr_player::Swing], f64)) -> usize {
        let mut g = round(Mode::Practice(1), &[], 3);
        let from = [10_900., 1300.];
        let on = crate::fight::tests::put(&mut g.fight, UnitKind::Siege, true, from, 1e6);
        if then == Then::Walks {
            g.fight.minions.last_mut().unwrap().legs = vec![crate::fight::Stretch { t: 0, from, to: [11_250., 1450.] }];
        }
        let (mut r, mut f, mut told, mut often) = (replay(&g), Film::default(), None, 0);
        while g.now() < ms {
            let since = g.now();
            f.go_on(&mut g, 8.);
            let m = g.fight.minions.iter_mut().find(|m| m.id == on).unwrap();
            if then == Then::Falls && m.gone.is_none() && g.fight.turrets[0].swings.iter().any(|s| s.flies()) {
                // (the turret lets go of it at once, the shot learns of it in the next step)
                m.gone = Some((g.fight.now, None));
                g.fight.turrets[0].aim(g.fight.now, None);
            }
            let news = Some(turret::news(&g.fight.turrets));
            if told != news {
                r.take(Section::Tables(tables(&g)));
                (told, often) = (news, often + 1);
            }
            each(&g.fight, r.building_swings(0), since);
        }
        often
    }
    #[test]
    fn a_turrets_shot_hits_once_and_when_it_hurts() {
        for then in [Then::Stands, Then::Walks] {
            let (mut hits, mut hurt, mut landed) = (vec![], vec![], 0);
            shot_at(then, 6000., |f, swings, since| {
                let now = f.t();
                hits.extend(swings.iter().filter(|s| s.hit.is_some_and(|h| f64::from(h) > since && f64::from(h) <= now)).map(|_| now));
                let n = f.turrets[0].swings.iter().filter(|s| s.landed).count();
                hurt.extend((landed..n).map(|_| now));
                landed = n;
            });
            assert!(hits == hurt && hits.len() >= 3, "{then:?}: {hits:?} {hurt:?}");
        }
    }
    #[test]
    fn a_turrets_shot_hits_nobody_who_died_before() {
        let mut shots = vec![];
        shot_at(Then::Falls, 1200., |_, swings, _| shots = swings.to_vec());
        assert!(shots[0].fired.is_some() && shots[0].hit.is_none(), "{shots:?}");
    }
    #[test]
    fn turrets_are_not_told_of_for_nothing() {
        // (the target, and of each shot that it begins, leaves and arrives)
        let mut shots = 0;
        let often = shot_at(Then::Stands, 6000., |_, swings, _| shots = swings.len());
        assert!(often <= 2 + 3 * shots && often < 20, "{often} for {shots}");
    }
    /// The player attacks a siege minion that stands still, and only that happens.
    fn duel() -> (Farm, Film, Who) {
        let mut g = round(Mode::Practice(1), &[], 3);
        let at = g.fight.me.walk.at;
        let on = crate::fight::tests::put(&mut g.fight, UnitKind::Siege, true, [at[0] + 400., at[1]], 1e6);
        g.attack(on);
        (g, Film::default(), on)
    }
    fn mine(f: &Film, g: &Farm) -> Vec<Attack> {
        f.segment(g).champions[0].attacks.clone()
    }
    /// Somebody who reaches far and has no shot, as the pack says of some.
    #[test]
    fn a_blow_without_a_shot_is_told_as_one_that_only_lands() {
        let (mut g, mut f, on) = duel();
        g.fight.me.body.arm = crate::stats::Arm { windup: 301.3, missile: None, ..g.fight.me.body.arm };
        let (mut told, mut hurt) = (vec![], 1);
        while g.fight.me.swings.len() < 3 {
            f.go_on(&mut g, 1.);
            let (v, hps) = (mine(&f, &g), &g.fight.minion(on).unwrap().hps);
            assert!(v.iter().all(|a| a.fired.is_none() && a.hit.is_some()), "{v:?}");
            told.extend(v.iter().filter_map(|a| a.hit));
            // (in the very picture in which it hurts)
            assert_eq!(v.iter().filter(|a| a.hit.is_some_and(|h| f64::from(h) <= g.shown())).count(), hps.len() - 1);
            hurt = hps.len();
        }
        told.sort_unstable();
        told.dedup();
        // (the third has only begun)
        let hps: Vec<Ms> = g.fight.minion(on).unwrap().hps[1..].iter().map(|h| h.0).collect();
        assert!(hurt == 3 && told.len() == 3 && hps == told[..2], "{told:?} {hps:?}");
    }
    #[test]
    fn a_blow_without_a_shot_at_who_died_before_never_lands() {
        let (mut g, mut f, on) = duel();
        g.fight.me.body.arm.missile = None;
        f.go_on(&mut g, 200.);
        assert!(mine(&f, &g)[0].hit.is_some());
        g.fight.minions.iter_mut().find(|m| m.id == on).unwrap().gone = Some((g.fight.now, None));
        f.go_on(&mut g, 400.);
        let a = mine(&f, &g)[0].clone();
        assert!(a.hit.is_none() && a.fired.is_none() && a.stopped.is_some_and(|t| t < 250), "{a:?}");
    }
    #[test]
    fn when_a_shot_will_leave_is_told_from_the_start() {
        let (mut g, mut f, _) = duel();
        f.go_on(&mut g, 20.);
        let first = mine(&f, &g)[0].clone();
        assert!(first.fired.is_some_and(|t| f64::from(t) > g.now()) && first.hit.is_none());
        f.go_on(&mut g, 1000.);
        assert_eq!(mine(&f, &g)[0].fired, first.fired, "and stays as it was");
        g.stop();
        f.go_on(&mut g, 1000.);
        g.attack(first.target.unwrap());
        f.go_on(&mut g, 20.);
        g.stop();
        let last = mine(&f, &g).last().cloned().unwrap();
        assert!(last.stopped.is_some() && last.fired.is_none(), "one that was broken off never leaves");
    }
    #[test]
    fn each_shot_leaves_and_arrives_in_one_picture_only() {
        let (mut g, mut f, _) = duel();
        let (mut left, mut came, mut since) = (0, 0, 0.);
        while g.now() < 9000. {
            f.go_on(&mut g, 8.);
            let new = |t: Option<Ms>| t.is_some_and(|t| f64::from(t) > since && f64::from(t) <= g.now()) as usize;
            for a in mine(&f, &g) {
                left += new(a.fired);
                came += new(a.hit);
            }
            since = g.now();
        }
        let shots = g.fight.me.swings.iter().filter(|s| s.landed).count();
        assert!(shots >= 5 && came == shots && left == g.fight.me.swings.iter().filter(|s| s.fired).count(), "{left} {came} {shots}");
    }
    #[test]
    fn who_breaks_off_an_attack_does_not_go_on_with_the_one_before() {
        let (mut g, mut f, on) = duel();
        let period = g.fight.me.body.arm.period;
        f.go_on(&mut g, period + 20.);
        assert_eq!(mine(&f, &g).len(), 2);
        g.stop();
        f.go_on(&mut g, 20.);
        let left = mine(&f, &g);
        assert!(left.len() == 1 && left[0].stopped.is_some());
        g.attack(on);
        f.go_on(&mut g, 20.);
        assert!(mine(&f, &g).iter().any(|a| a.fired.is_some()));
    }
    #[test]
    fn which_attack_it_is_is_told() {
        let (mut g, mut f, _) = duel();
        g.fight.me.champion = "Kaisa";
        f.go_on(&mut g, 6500.);
        let slots: Vec<u8> = mine(&f, &g).iter().map(|a| a.slot.unwrap() - SLOT_ATTACK).collect();
        assert_eq!(slots[..4], [0, 1, 2, 0]);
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
