//! The bottom lane of a recorded game.
use crate::trace::{At, Attack, Blow, Cast, LOOK, Laner, Minion, On, Stand, Trace, far};
use ovr_format::{PLAYERS, SEGMENT_MS, UnitKind, Who};
use ovr_player::Replay;
use ovr_scene::Timings;
use ovr_train::fight::{along, how_far};
use std::collections::BTreeMap;

/// The minutes of a lane: from when the waves have met, and before teams begin to walk about.
pub const FROM: u32 = 90_000;
pub const TO: u32 = 480_000;
/// Farther from the middle of the lane than this is not in it; and so far up and down it goes.
const ASIDE: f64 = 1700.;
const UP: f64 = 4200.;
/// Who is this near is a guest.
const NEAR: f64 = 2200.;
/// Of those who play as marksmen and are not in the last hit game: the range of their attacks (wiki, each champion's statistics).
const OTHERS: [(&str, f64); 8] = [("Draven", 550.), ("Twitch", 550.), ("Samira", 500.), ("Aphelios", 550.), ("Smolder", 550.), ("Yunara", 575.), ("Corki", 550.), ("Nilah", 225.)];
const MARKSMEN: [&str; 16] = [
    "Ashe", "Caitlyn", "Ezreal", "Jhin", "Jinx", "Kaisa", "Kalista", "KogMaw", "Lucian", "MissFortune", "Sivir", "Tristana", "Varus", "Vayne", "Xayah", "Zeri",
];

fn in_lane(at: At) -> bool {
    let s = how_far(at);
    s.abs() < UP && far(along(s), at) < ASIDE
}
/// The range of a marksman; None: not played as one.
fn range_of(champion: &str) -> Option<f64> {
    let known = MARKSMEN.iter().find(|n| n.eq_ignore_ascii_case(champion)).map(|n| ovr_train::stats::champion(n, 1, &Timings::default()).arm.range);
    known.or_else(|| OTHERS.iter().find(|o| o.0.eq_ignore_ascii_case(champion)).map(|o| o.1))
}

/// None: the two sides do not have a marksman each there, or too little is known.
pub fn trace(r: &Replay) -> Option<Trace> {
    let (meta, tables) = (r.meta()?, r.tables()?);
    let looks = ((TO.min(r.end()).checked_sub(FROM)?) / LOOK) as usize;
    let mut all = vec![vec![Stand::default(); looks]; PLAYERS];
    for (i, t) in (FROM..).step_by(LOOK as usize).take(looks).enumerate() {
        for c in r.champions(t.into()) {
            let here = !c.dead && c.recall.is_none() && in_lane(c.at);
            all[usize::from(c.player)][i] =
                Stand { at: c.at, hp: c.hp.unwrap_or(0).into(), full: c.hp_max.unwrap_or(0).into(), level: c.level.unwrap_or(1), here };
        }
    }
    // The two of each side who are there most; who has the more minions is the marksman.
    let mut ids = vec![];
    for red in [false, true] {
        let mut side: Vec<usize> = (0..5).map(|i| i + 5 * usize::from(red)).collect();
        side.sort_by_key(|h| std::cmp::Reverse(all[*h].iter().filter(|s| s.here).count()));
        side.truncate(2);
        side.sort_by_key(|h| std::cmp::Reverse(tables.players[*h].minions.iter().filter(|t| **t < TO).count()));
        range_of(&meta.players[side[0]].champion)?;
        ids.extend(side);
    }
    let guests = (0..looks).map(|i| {
        let near = |p: At| ids.iter().any(|h| all[*h][i].here && far(all[*h][i].at, p) < NEAR);
        (0..PLAYERS).filter(|h| !ids.contains(h)).any(|h| all[h][i].hp > 0. && near(all[h][i].at))
    });
    let guests: Vec<bool> = guests.collect();
    let (minions, numbers) = minions(r, looks, &ids);
    let on = |w: Option<Who>| match w {
        Some(w) if (w as usize) < PLAYERS => ids.iter().position(|h| *h == w as usize).map_or(On::Other, On::Laner),
        Some(w) => numbers.get(&w).map_or(On::Other, |i| On::Minion(*i)),
        None => On::Other,
    };
    let mut laners = vec![];
    for (n, h) in ids.iter().enumerate() {
        let (mut attacks, mut casts) = (BTreeMap::new(), BTreeMap::new());
        for t in (FROM..TO).step_by(SEGMENT_MS as usize) {
            let Some(b) = r.champion_body(*h as u8, t.into()) else { continue };
            attacks.extend(b.c.attacks.iter().map(|a| (a.t, Attack { t: a.t, on: on(a.target), stopped: a.stopped.is_some() && a.hit.is_none() })));
            let ready = |slot: u8, t: u32| tables.players[*h].cooldowns.iter().rev().find(|c| c.1 == slot && c.0 + 50 < t).map(|c| c.2);
            let cast = |c: &ovr_format::Cast| Cast { t: c.t, slot: c.slot, aim: c.aim.map(|p| p.map(f64::from)), ready: ready(c.slot, c.t) };
            casts.extend(b.casts().filter(|c| c.slot < 6 && !c.stopped).map(|c| ((c.t, c.slot), cast(c))));
        }
        let champion = meta.players[*h].champion.clone();
        let range = range_of(&champion).unwrap_or(550.);
        laners.push(Laner {
            champion,
            red: *h >= 5,
            marksman: n % 2 == 0,
            range,
            stands: std::mem::take(&mut all[*h]),
            attacks: attacks.into_values().collect(),
            casts: casts.into_values().collect(),
        });
    }
    let who = |w: Who| ids.iter().position(|h| *h == w as usize);
    let hits = r.shown()?.hits.iter().filter(|h| (FROM..TO).contains(&h.t));
    let blows = hits.filter_map(|h| Some(Blow { t: h.t, by: who(h.by)?, to: who(h.to)?, much: h.amount.into() })).filter(|b| b.by != b.to).collect();
    Some(Trace { from: FROM, laners, minions, blows, guests })
}
/// The minions that come down the lane, and the place of each by its number in the replay.
fn minions(r: &Replay, looks: usize, ids: &[usize]) -> (Vec<Minion>, BTreeMap<Who, usize>) {
    let (mut v, mut numbers): (Vec<Minion>, BTreeMap<Who, usize>) = Default::default();
    for i in 0..looks {
        for u in r.units(f64::from(FROM + i as u32 * LOOK)) {
            let (kind, x) = (u.unit.kind, u.unit);
            if !matches!(kind, UnitKind::Melee | UnitKind::Caster | UnitKind::Siege | UnitKind::Super) || !in_lane(u.at) {
                continue;
            }
            let n = *numbers.entry(x.id).or_insert_with(|| {
                let died = x.gone.map(|t| (t, x.killer.and_then(|k| ids.iter().position(|h| *h == k as usize))));
                let full = f64::from(u.hp_max.unwrap_or(0));
                v.push(Minion { red: x.team == ovr_format::Team::Red, siege: matches!(kind, UnitKind::Siege | UnitKind::Super), first: i, places: vec![], hps: vec![], full, died });
                v.len() - 1
            });
            // (out of the lane for a moment: it is where it was)
            while v[n].first + v[n].places.len() <= i {
                v[n].places.push(u.at);
                v[n].hps.push(u.hp.unwrap_or(0).into());
            }
        }
    }
    (v, numbers)
}
