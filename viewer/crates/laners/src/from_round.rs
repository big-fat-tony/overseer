//! The same of a round of the last hit game: played on and looked at.
use crate::trace::{Attack, Blow, Cast, LOOK, Laner, Minion, On, Stand, Trace};
use ovr_format::{PLAYERS, UnitKind, Who};
use ovr_train::farm::Farm;
use ovr_train::fight::{self, FOE, Fight, ME};
use std::collections::BTreeMap;

const HANDS: u32 = 25;
/// Plays so many ms on. `hands`: what the player does, asked every [`HANDS`] ms.
pub fn trace(g: &mut Farm, ms: u32, mut hands: impl FnMut(&mut Farm)) -> Trace {
    let who = |g: &Farm| [ME, FOE].iter().filter_map(|w| g.fight.laner(*w)).map(laner).collect::<Vec<_>>();
    let mut t = Trace { from: g.now() as u32, laners: who(g), ..Default::default() };
    let mut numbers: BTreeMap<Who, usize> = BTreeMap::new();
    let (mut attacks, mut casts) = ([BTreeMap::new(), BTreeMap::new()], BTreeMap::new());
    let mut blows = 0;
    while (g.now() as u32) < t.from + ms && !g.over() {
        look(&g.fight, &mut t, &mut numbers);
        for (n, l) in [ME, FOE].iter().filter_map(|w| g.fight.laner(*w)).enumerate() {
            attacks[n].extend(l.swings.iter().rev().take(4).map(|s| (s.begins as u32, (s.on, s.stopped.is_some()))));
        }
        let all = g.past.iter().map(|p| &p.live).chain(g.under.iter().map(|u| &u.live));
        casts.extend(all.map(|l| (l.begins as u32, (l.shot.slot, l.to))));
        t.blows.extend(g.fight.hits.iter().filter(|h| h.t > blows && h.by < PLAYERS as Who && h.on < PLAYERS as Who).map(|h| Blow {
            t: h.t,
            by: usize::from(h.by == FOE),
            to: usize::from(h.on == FOE),
            much: h.much,
        }));
        blows = g.fight.now;
        for _ in 0..LOOK / HANDS {
            hands(g);
            g.go_on(HANDS.into());
        }
    }
    for (l, v) in t.laners.iter_mut().zip(attacks) {
        let on = |w: Who| if w < PLAYERS as Who { On::Laner(usize::from(w == FOE)) } else { numbers.get(&w).map_or(On::Other, |i| On::Minion(*i)) };
        l.attacks = v.into_iter().map(|(t, (w, stopped))| Attack { t, on: on(w), stopped }).collect();
    }
    if let Some(l) = t.laners.get_mut(1) {
        // (what the cast before it left is not asked for here)
        l.casts = casts.into_iter().map(|(t, (slot, aim))| Cast { t, slot, aim: Some(aim), ready: None }).collect();
    }
    t
}
fn laner(l: &fight::Laner) -> Laner {
    Laner { champion: l.champion.into(), red: l.id == FOE, marksman: true, range: l.body.arm.range, stands: vec![], attacks: vec![], casts: vec![] }
}
fn look(f: &Fight, t: &mut Trace, numbers: &mut BTreeMap<Who, usize>) {
    let i = t.guests.len();
    t.guests.push(false);
    for (n, l) in [ME, FOE].iter().filter_map(|w| f.laner(*w)).enumerate() {
        t.laners[n].stands.push(Stand { at: l.walk.at, hp: l.hp.max(0.), full: l.body.hp, level: l.level as i32, here: l.lives() });
    }
    for m in &f.minions {
        let n = *numbers.entry(m.id).or_insert_with(|| {
            t.minions.push(Minion { red: m.red, siege: m.kind == UnitKind::Siege, first: i, places: vec![], hps: vec![], full: m.stats.hp, died: None });
            t.minions.len() - 1
        });
        let x = &mut t.minions[n];
        match m.gone {
            None => {
                x.places.push(m.at(f.t()));
                x.hps.push(m.hp);
            }
            Some((at, by)) => x.died = Some((at, by.filter(|b| *b < PLAYERS as Who).map(|b| usize::from(b == FOE)))),
        }
    }
}
