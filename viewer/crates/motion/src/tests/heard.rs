//! What sounds, and that nothing sounds out of the dark.
use super::*;
use crate::heard::{heard, heard_instead, Heard, HitAgain};
use ovr_league::sounds::Kind as Sound;

fn over(r: &Replay, view: Option<Team>, since: f64, t: f64) -> Vec<Heard> {
    heard(r, &timings(), view, since, t)
}
fn short(all: &[Heard]) -> Vec<(f64, Sound, &str)> {
    all.iter().map(|h| (h.t, h.kind, &*h.spell)).collect()
}
#[test]
fn an_attack_begins_leaves_and_lands_and_each_is_heard_once() {
    let r = game();
    let all: Vec<Heard> = (0..60).flat_map(|i| over(&r, None, i as f64 * 100., (i + 1) as f64 * 100.)).filter(|h| h.by == 0).collect();
    let v = short(&all);
    assert_eq!(
        v.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(),
        [(1000., Sound::Cast), (1400., Sound::Flight), (1900., Sound::Hit), (4000., Sound::Cast), (4500., Sound::Release)]
    );
    assert_eq!(v[3].2, "testq");
    // (a blow sounds where it lands)
    assert_eq!((all[0].at, all[2].at), ([0., 0.], [0., 800.]));
    assert!(over(&r, None, 1000., 1000.).is_empty() && over(&r, None, 1500., 1000.).is_empty());
}
/// Champions 0 of blue and 5 of red, 800 apart, both in sight until 9 s, as `change` has them.
fn two(change: impl Fn(&mut Segment, &mut Tables)) -> Replay {
    let stands = |h: i16| Champion { places: Places::new(&vec![[0, h * 160]; N + 1]), seen: vec![(0, 9000)], ..Default::default() };
    let mut segment = Segment { champions: (0..6).map(stands).collect(), ..Default::default() };
    let mut tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
    change(&mut segment, &mut tables);
    let players = (0..6).map(|_| Player { champion: "test".into(), ..Default::default() }).collect();
    let mut r = Replay::default();
    r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
    r.finish().unwrap();
    r
}
fn all_of(r: &Replay, view: Option<Team>) -> Vec<Heard> {
    (0..200).flat_map(|i| over(r, view, i as f64 * 100., (i + 1) as f64 * 100.)).collect()
}
#[test]
fn an_ability_leaves_once_and_hits_each_of_them_once() {
    let hurts = |t, to| Dealt { t, to, spell: Some("TestW".into()) };
    let shot = |t, from| Projectile { by: 5, slot: 1, t, from, to: [0, 0], speed: 1000, end: Some(t + 400), spell: "TestW".into() };
    let r = two(|s, _| {
        s.casts = vec![Cast { by: 5, slot: 1, t: 1000, aim: None, target: None, stopped: false, spell: "TestW".into(), windup: 250, total: 250, until: None }];
        // (a fan of two, then one that begins far away)
        s.projectiles = vec![shot(1250, [0, 800]), shot(1260, [0, 800]), shot(1700, [0, 3000])];
        s.champions[5].dealt = vec![hurts(1600, 0), hurts(1650, 1), hurts(1900, 0), hurts(2100, 1)];
    });
    let is = |view| all_of(&r, view).iter().map(|h| (h.t, h.kind, h.on)).collect::<Vec<_>>();
    let mut should = vec![
        (1000., Sound::Cast, None),
        (1250., Sound::Flight, None),
        (1600., Sound::Hit, Some(0)),
        (1600., Sound::Land, Some(0)),
        (1650., Sound::Hit, Some(1)),
    ];
    assert_eq!(is(Some(Team::Blue)), should);
    should.push((1700., Sound::Flight, None));
    assert_eq!(is(None), should, "what comes back begins where nobody may be told of");
}
#[test]
fn who_walks_another_way_hears_a_hit_only_if_there_is_one() {
    let hurts = |t, to, spell: &str| Dealt { t, to, spell: Some(spell.into()) };
    let r = two(|s, _| s.champions[5].dealt = vec![hurts(1600, 0, "TestW"), hurts(1650, 1, "TestW"), hurts(3000, 0, "TestQ")]);
    let is = |walks, hit: Option<f64>, t| {
        let hit = hit.map(|then| HitAgain { by: 5, then, at: [7., 7.] });
        heard_instead(&r, &r, &timings(), 0, (t - 100., t), walks, hit).iter().map(|h| (h.t, h.kind, h.on, h.at == [7., 7.])).collect::<Vec<_>>()
    };
    let then = [(1600., Sound::Hit, Some(0), false), (1600., Sound::Land, Some(0), false), (1650., Sound::Hit, Some(1), false)];
    assert_eq!(is(false, None, 1690.), then, "who does nothing is hit as then");
    assert_eq!(is(true, None, 1690.), then[2..], "the others still are");
    assert_eq!(is(true, Some(1600.), 1800.), [(1800., Sound::Hit, Some(0), true), (1800., Sound::Land, Some(0), true)]);
}
#[test]
fn a_cast_without_a_shot_is_heard_as_it_goes_off() {
    let of = |stopped| {
        let cast = Cast { by: 5, slot: 1, t: 1000, aim: None, target: None, stopped, spell: "TestW".into(), windup: 250, total: 250, until: None };
        all_of(&two(|s, _| s.casts = vec![cast.clone()]), Some(Team::Blue)).iter().map(|h| (h.t, h.kind)).collect::<Vec<_>>()
    };
    assert_eq!((of(false), of(true)), (vec![(1000., Sound::Cast), (1250., Sound::Release)], vec![(1000., Sound::Cast)]));
}
#[test]
fn the_way_home_ends_with_sight() {
    let of = |from, to, done, view| {
        let r = two(|s, _| s.champions[5].recall = vec![(from, to, done, false)]);
        all_of(&r, view).into_iter().map(|h| (h.t, h.spell, h.until)).collect::<Vec<_>>()
    };
    let is = |t, name: &str, until| (t, name.to_string(), until);
    assert_eq!(of(3000, 11_000, true, Some(Team::Red)), [is(3000., "recall", Some(11_000.)), is(11_000., "home", None)]);
    assert_eq!(of(3000, 11_000, true, Some(Team::Blue)), [is(3000., "recall", Some(9000.))]);
    assert_eq!(of(3000, 8000, false, Some(Team::Blue)), [is(3000., "recall", Some(8000.))]);
    assert_eq!(of(3000, 7000, true, Some(Team::Red)), [is(7000., "home", None)], "the fast one sounds different");
    assert_eq!([of(3000, 6000, false, None), of(7000, 15_000, true, Some(Team::Blue)), of(9500, 17_500, true, Some(Team::Blue))], [vec![], vec![], vec![]]);
}
/// Nothing may tell beforehand that it will be broken off, or that it won't.
#[test]
fn a_way_home_sounds_the_same_until_it_ends() {
    for fast in [false, true] {
        let whole = if fast { 4000 } else { 8000 };
        let of = |to, done| {
            let file = with_fast_ways(write(&Meta { end: 30_000, players: vec![Player::default()], ..Default::default() }, &Tables { players: vec![PlayerTable::default()], ..Default::default() }, None, None, &[Segment {
                champions: vec![Champion { places: Places::new(&vec![[0, 0]; N + 1]), seen: vec![(0, 20_000)], recall: vec![(1000, to, done, false)], ..Default::default() }],
                ..Default::default()
            }]), &FastWays { of: vec![if fast { vec![1000] } else { vec![] }] });
            let mut r = Replay::default();
            r.push(&file).unwrap();
            r.finish().unwrap();
            r
        };
        let through = of(1000 + whole, true);
        for end in [1500, 3000, 4900] {
            let broken = of(end, false);
            let until = |r: &Replay| (0..end / 100).flat_map(|i| over(r, Some(Team::Blue), f64::from(i) * 100., f64::from(i + 1) * 100.)).map(|h| (h.t, h.kind, h.spell)).collect::<Vec<_>>();
            assert_eq!(until(&broken), until(&through), "{fast} {end}");
            assert_eq!(until(&broken).len(), usize::from(!fast), "the fast one sounds different");
        }
    }
}
#[test]
fn a_turret_is_heard_and_whom_it_hits_only_in_sight() {
    let r = two(|_, t| {
        t.players[5].dead = vec![(8000, None)];
        t.players[0].dead = vec![(12_000, None)];
        t.buildings = vec![Building {
            id: 0x4000_2000,
            team: Team::Blue,
            kind: BuildingKind::Outer,
            lane: Lane::Mid,
            at: [5000, 5000],
            hp: Steps::default(),
            hp_max: None,
            standing: vec![(15_000, false)],
            target: vec![],
            strikes: Marks::new([(2000, 5), (10_000, 5)]),
            starts: Marks::new([(1500, 5), (9500, 5)]),
            windups: vec![350, 167],
        }];
    });
    let is = |view| all_of(&r, view).iter().map(|h| (h.t, h.by.min(9), h.kind)).collect::<Vec<_>>();
    let (flight, hit, other) = (Sound::Flight, Sound::Hit, Sound::Cast);
    // (the file has 0.25 s: it leaves then, if the replay has it later)
    let blue = [(1750., 9, flight), (2000., 9, hit), (8000., 5, other), (9667., 9, flight), (12_000., 0, other), (15_000., 9, other)];
    assert_eq!(is(Some(Team::Blue)), blue);
    assert!(!is(Some(Team::Red)).contains(&(12_000., 0, other)), "nobody saw them fall");
}
