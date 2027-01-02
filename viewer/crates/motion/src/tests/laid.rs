//! What is laid over the ground and what is held on its caster.
use super::*;
use crate::effects::{effects, Looks};
use ovr_scene::effects::{Effect, Effects, On, Played, Use};
use ovr_scene::Course;

/// Champion 0 of blue walks north, 30 units each tenth of a second, and casts at 1.0 s; red sees them until 3.0 s. `name`: of the look; it is worn or laid
/// for 2 s.
fn seen_by(view: Option<Team>, area: Area, name: &str, dashes: Vec<(Ms, Ms, bool)>, t: f64) -> Vec<Played> {
    walks(|i| [0, i * 30], 3000, view, area, name, dashes, t)
}
/// The same on another way, each tenth of a second, and seen until then.
fn walks(way: fn(i16) -> [i16; 2], until: Ms, view: Option<Team>, area: Area, name: &str, dashes: Vec<(Ms, Ms, bool)>, t: f64) -> Vec<Played> {
    casts_after(0, way, until, view, area, name, dashes, t)
}
/// The same, and the cast goes off `windup` ms after it began.
#[allow(clippy::too_many_arguments)]
fn casts_after(windup: u16, way: fn(i16) -> [i16; 2], until: Ms, view: Option<Team>, area: Area, name: &str, dashes: Vec<(Ms, Ms, bool)>, t: f64) -> Vec<Played> {
    let places = Places::new(&(0..=N).map(|i| way(i as i16)).collect::<Vec<_>>());
    let me = Champion { places, dashes, seen: vec![(0, until)], mana: Steps::new([(0, 100), (1000, 87)]), ..Default::default() };
    let aimed = Cast { aim: Some([0, 1000]), ..north("S", 0, 1000, windup) };
    let segment = Segment { t0: 0, champions: vec![me], casts: vec![aimed], ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![Player { champion: "A".into(), ..Default::default() }], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default()], ..Default::default() }, None, None, &[segment])).unwrap();
    let timings = Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), spells: vec![of_s("s", area)], ..Default::default() }], ..Default::default() };
    let index = Index::default();
    let o = Options { timings: &timings, index: &index, colours: Default::default(), model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, bare: &[], lit: &|_, _| false };
    let one = |what: &str, effect| Use { what: name_hash(what), on: On::Marks, effect, start: 2., goes: false, at: [0.; 3] };
    let mut uses = vec![one(name, 0), one(&format!("{name}/foe"), 1)];
    uses.sort_by_key(|u| (u.what, u.on));
    let e = Effects { effects: vec![Effect { emitters: vec![], lasts: f32::MAX, fades: 0.5, faint: false }; 2], uses, ..Default::default() };
    let mut s = stage(&r, t, &o);
    effects(&r, t, &o, &Looks { file: &|n| (n == "a_0").then_some(&e), me: None, others: 1. }, &mut s);
    s.effects
}
#[test]
fn a_trail_is_laid_in_pieces_that_stay() {
    let area = || Area { kind: Kind::Line, half: vec![100.], lasts: Some(2.), course: Course::Walked, ..Default::default() };
    let at = |view, t| seen_by(view, area(), "s/laid", vec![], t);
    assert!(at(None, 990.).is_empty());
    let first = &at(None, 1700.);
    assert_eq!(first.iter().map(|p| (p.at[2].round(), (p.age * 10.).round())).collect::<Vec<_>>(), [(300., 7.), (390., 4.), (480., 1.)]);
    let then = at(None, 3200.);
    let same = then.iter().find(|p| p.seed == first[0].seed).expect("still there");
    assert!(same.at == first[0].at && same.strength < 1., "it goes with its ground");
    assert!(at(None, 5000.).iter().all(|p| p.at[2] > 700.), "and is gone");
    // the other team sees its own look, and nothing that was laid out of its sight
    assert!(at(Some(Team::Red), 2900.).iter().all(|p| p.effect == 1) && at(Some(Team::Blue), 2900.).iter().all(|p| p.effect == 0));
    assert_eq!(at(Some(Team::Red), 4900.).iter().filter(|p| p.at[2] > 900.).count(), 0);
}
#[test]
fn the_last_piece_does_not_say_where_to_they_went_out_of_sight() {
    let area = Area { kind: Kind::Line, half: vec![100.], lasts: Some(2.), course: Course::Walked, ..Default::default() };
    // to the north, and from 2.8 s on to the east
    let way = |i: i16| [(i - 28).max(0) * 30, i.min(28) * 30];
    let last = |view| walks(way, 2850, Some(view), area.clone(), "s/laid", vec![], 2950.).iter().find(|p| p.at[2] == 840.).map(|p| p.ahead);
    assert_eq!((last(Team::Blue), last(Team::Red)), (Some([30., 0.]), Some([0., 30.])));
}
/// Champion 0 of blue walks north through two segments, has their trail on from 1.0 s until 33.0 s and, `again`, from 33.3 s on: what lies there at `t`.
fn long_trail(again: bool, t: f64) -> Vec<f32> {
    let segment = |t0: Ms, casts: Vec<Cast>, mana: Vec<(u32, i32)>| {
        let places = Places::new(&(0..=N).map(|i| [0, ((t0 / PLACE_MS) as usize + i) as i16 * 10]).collect::<Vec<_>>());
        let me = Champion { places, seen: vec![(t0, t0 + SEGMENT_MS)], mana: Steps::new(mana.into_iter().map(|(x, v)| (x as _, v as _))), ..Default::default() };
        Segment { t0, champions: vec![me], casts, ..Default::default() }
    };
    let cast = |t| Cast { aim: Some([0, 1000]), ..north("S", 0, t, 0) };
    let mut later = vec![cast(33_000)];
    later.extend(again.then(|| cast(33_300)));
    let all = [segment(0, vec![cast(1000)], vec![(0, 100), (1000, 87)]), segment(30_000, later, vec![(30_000, 87), (33_300, 74)])];
    let meta = Meta { end: 60_000, players: vec![Player { champion: "A".into(), ..Default::default() }], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default()], ..Default::default() }, None, None, &all)).unwrap();
    let area = Area { kind: Kind::Line, half: vec![100.], lasts: Some(2.), course: Course::Walked, ..Default::default() };
    let timings = Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), spells: vec![of_s("s", area)], ..Default::default() }], ..Default::default() };
    let index = Index::default();
    let o = Options { timings: &timings, index: &index, colours: Default::default(), model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, bare: &[], lit: &|_, _| false };
    let uses = vec![Use { what: name_hash("s/laid"), on: On::Marks, effect: 0, start: 2., goes: false, at: [0.; 3] }];
    let e = Effects { effects: vec![Effect { emitters: vec![], lasts: f32::MAX, fades: 0.5, faint: false }], uses, ..Default::default() };
    let mut s = stage(&r, t, &o);
    effects(&r, t, &o, &Looks { file: &|n| (n == "a_0").then_some(&e), me: None, others: 1. }, &mut s);
    s.effects.iter().map(|p| p.at[2].round()).collect()
}
#[test]
fn a_trail_that_was_on_for_long_stays_its_time_after_it_is_put_out() {
    let on = long_trail(false, 32_900.);
    let out = long_trail(false, 33_600.);
    assert!(on.len() >= 6 && out.len() >= 4, "{on:?} {out:?}");
    assert!(out.iter().all(|z| *z <= 3300.) && long_trail(false, 36_000.).is_empty(), "no longer than its time");
    // (and with a new one the old one does not go)
    let both = long_trail(true, 33_600.);
    assert!(out.iter().all(|z| both.contains(z)) && both.len() > out.len(), "{both:?}");
}
#[test]
fn whether_a_trail_is_put_on_or_out_is_not_told_to_who_does_not_see_it_any_more() {
    let area = Area { kind: Kind::Line, half: vec![100.], lasts: Some(2.), course: Course::Walked, ..Default::default() };
    let at = |until, view| walks(|i| [0, i * 30], until, Some(view), area.clone(), "s/laid", vec![], 1200.).len();
    assert_eq!([at(1050, Team::Red), at(3000, Team::Red), at(1050, Team::Blue)], [0, 1, 1]);
}
#[test]
fn a_leap_leaves_pieces_where_it_has_passed() {
    let area = Area { kind: Kind::Dash, half: vec![100.], lasts: Some(2.), ..Default::default() };
    let at = |t| seen_by(None, area.clone(), "s/laid", vec![(1000, 1600, false)], t).iter().map(|p| p.at[2].round()).collect::<Vec<_>>();
    assert_eq!((at(1250.), at(2500.)), (vec![300., 375.], vec![300., 375., 450.]));
}
#[test]
fn what_falls_into_a_circle_goes_on_as_long_as_its_record_says() {
    let area = Area { kind: Kind::Circle, radius: vec![300.], delay: Some(0.5), ..Default::default() };
    let at = |t| seen_by(None, area.clone(), "s/laid", vec![], t);
    assert!(at(1400.).is_empty());
    let all = at(9000.);
    assert_eq!((at(2450.).len(), all.len()), (10, 20));
    assert!(all.iter().all(|p| p.at[0].hypot(p.at[2] - 1000.) <= 300.));
    assert!(all.iter().any(|p| p.at[0] > 100.) && all.iter().any(|p| p.at[0] < -100.));
}
#[test]
fn where_a_circle_lands_is_told_only_to_who_saw_it_go_off() {
    // (she casts as far as she can, so it lands at another place for each step she takes)
    let area = Area { kind: Kind::Circle, radius: vec![100.], range: vec![400.], delay: Some(0.5), ..Default::default() };
    let at = |until, view| casts_after(250, |i| [0, i * 30], until, view, area.clone(), "s/laid", vec![], 2500.).iter().map(|p| p.at).collect::<Vec<_>>();
    let all = at(3000, None);
    assert!(!all.is_empty() && all.iter().all(|p| (675. ..=875.).contains(&p[2])), "{all:?}");
    assert_eq!([at(3000, Some(Team::Red)), at(1300, Some(Team::Red)), at(1100, Some(Team::Blue))], [all.clone(), all.clone(), all], "as before for who saw it");
    assert_eq!(at(1100, Some(Team::Red)), [[0f32; 3]; 0], "out of sight before it went off");
}
#[test]
fn what_is_held_goes_with_its_caster_until_it_is_over() {
    // (what lies on the body of who holds it needs to know whose that is)
    assert_eq!(seen_by(None, Area::default(), "s/held", vec![], 1500.).iter().map(|p| p.worn).collect::<Vec<_>>(), [Some(0)]);
    let at = |t| seen_by(None, Area::default(), "s/held", vec![], t).iter().map(|p| (p.at[2].round(), p.over.is_some())).collect::<Vec<_>>();
    assert_eq!([900., 1500., 2900., 3200., 3600.].map(at), [vec![], vec![(450., false)], vec![(870., false)], vec![(960., true)], vec![]]);
}
/// Champion 0 of blue throws two mines, 600 apart; they lie from 1.3 s on, for 2 s. Champion 5 of red stands on the first and is hurt at 2.0 s.
#[test]
fn a_mine_lies_where_it_arrived_until_it_hurts_somebody_they_see() {
    let there = |view: Option<Team>, hidden: bool, lit: bool, t: f64| {
        let still = |at: [i16; 2]| Champion { places: Places::new(&vec![at; N + 1]), seen: if hidden { vec![] } else { vec![(0, 30_000)] }, ..Default::default() };
        let mut champions: Vec<_> = (0..10).map(|i| still(if i == 5 { [1000, 1000] } else { [0, 0] })).collect();
        champions[0].dealt = vec![Dealt { t: 2000, to: 5, spell: Some("S".into()) }];
        let mine = |x| Projectile { by: 0, slot: 2, t: 1000, from: [1300, 1000], to: [x, 1000], speed: 1000, end: Some(1300), spell: "S3".into() };
        let segment = Segment { t0: 0, champions, projectiles: vec![mine(1000), mine(1600)], ..Default::default() };
        let players = (0..10).map(|_| Player { champion: "A".into(), ..Default::default() }).collect();
        let mut r = Replay::default();
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
        let part = Spell { name: "s3".into(), root: "s".into(), ..of_s("s3", Area { flies: true, ..Default::default() }) };
        let whole = Spell { root: "s".into(), ..of_s("s", Area::default()) };
        let timings = Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), spells: vec![whole, part], ..Default::default() }], ..Default::default() };
        let index = Index::default();
        let o = Options { timings: &timings, index: &index, colours: Default::default(), model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, bare: &[], lit: &|_, _| lit };
        let uses = vec![Use { what: name_hash("s3/left"), on: On::Marks, effect: 0, start: 2., goes: false, at: [0.; 3] }];
        let e = Effects { effects: vec![Effect { emitters: vec![], lasts: f32::MAX, fades: 0.5, faint: false }], uses, ..Default::default() };
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == "a_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| p.at[0].round()).collect::<Vec<_>>()
    };
    let (both, one) = (vec![1000., 1600.], vec![1600.]);
    assert_eq!([1200., 1900., 2100., 3800.].map(|t| there(None, false, true, t)), [vec![], both.clone(), one.clone(), vec![]]);
    // whom blue does not see sets none off for them, and nothing does on ground they do not see
    assert_eq!([(true, true), (false, false), (false, true)].map(|x| there(Some(Team::Blue), x.0, x.1, 2100.)), [both.clone(), both, one.clone()]);
    // red sees them only on ground it sees
    assert_eq!([false, true].map(|lit| there(Some(Team::Red), false, lit, 2100.)), [vec![], one]);
}
/// Champion 0 of blue stands at the middle and sends a missile east at 1.0 s; one piece comes up ahead at once, one to the right 0.5 s later.
#[test]
fn pieces_come_up_around_where_a_missile_set_out() {
    let seen = |seen: (Ms, Ms), view: Option<Team>, lit: bool, t: f64| {
        let still = |_| Champion { places: Places::new(&vec![[0, 0]; N + 1]), seen: vec![seen], ..Default::default() };
        let missile = Projectile { by: 0, slot: 2, t: 1000, from: [100, 0], to: [400, 0], speed: 400, end: Some(1750), spell: "S3".into() };
        let segment = Segment { t0: 0, champions: (0..10).map(still).collect(), projectiles: vec![missile], ..Default::default() };
        let players = (0..10).map(|_| Player { champion: "A".into(), ..Default::default() }).collect();
        let mut r = Replay::default();
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
        let (timings, index) = (Timings::default(), Index::default());
        let o = Options { timings: &timings, index: &index, colours: Default::default(), model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, bare: &[], lit: &|_, _| lit };
        let one = |start, at| Use { what: name_hash("s3/around"), on: On::Marks, effect: 0, start, goes: false, at };
        let uses = vec![one(0., [0., 0., 100.]), one(0.5, [50., 0., 0.])];
        let e = Effects { effects: vec![Effect { emitters: vec![], lasts: 0.4, fades: 0., faint: false }], uses, ..Default::default() };
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == "a_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| [p.at[0].round(), p.at[2].round()]).collect::<Vec<_>>()
    };
    let there = |view, lit, t| seen((0, 30_000), view, lit, t);
    assert_eq!([900., 1100., 1450., 1600.].map(|t| there(None, false, t)), [vec![], vec![[100., 0.]], vec![], vec![[0., -50.]]]);
    // the others only on ground they see
    assert_eq!([(Team::Blue, false), (Team::Red, false), (Team::Red, true)].map(|x| there(Some(x.0), x.1, 1100.).len()), [1, 0, 1]);
    // and only while they see whose it is: not if that one threw it out of sight, or has gone since
    assert_eq!([(1050, 30_000), (0, 1050), (0, 30_000)].map(|s| seen(s, Some(Team::Red), true, 1100.).len()), [0, 0, 1]);
}
/// A minion and, 0.8 s later, one more of red fall beside where a missile of blue sets out at 6.0 s; one of blue falls there too, and one of red far off.
/// Red sees who picks it up from 3.0 to 3.5 s and again from 5.0 s on, and never what lies there.
#[test]
fn what_is_picked_up_lies_there_since_the_last_it_can_have_come_from() {
    let there = |view: Option<Team>, lit: bool, t: f64| {
        let unit = |id, team, x, gone| Unit { id, kind: UnitKind::Caster, team, name: None, owner: None, born: 100, gone: Some(gone), killer: Some(0), legs: vec![Leg { t: 100, speed: 0, path: vec![[x, 1000]], dash: false }], hp: Steps::default(), hp_max: Steps::default(), strikes: Marks::default(), starts: Marks::default(), slots: vec![], windups: vec![], walked: 0, seen: Default::default() };
        let units = vec![unit(0x4000_1000, Team::Red, 1100, 1000), unit(0x4000_1001, Team::Red, 900, 1800), unit(0x4000_1002, Team::Blue, 1000, 3000), unit(0x4000_1003, Team::Red, 1400, 3500), unit(0x4000_1004, Team::Red, 1000, 5500)];
        let shot = Projectile { by: 0, slot: 9, t: 6000, from: [1000, 1000], to: [0, 0], speed: 400, end: Some(6500), spell: "S3".into() };
        let champions = (0..10).map(|_| Champion { places: Places::new(&vec![[0, 0]; N + 1]), seen: vec![(3000, 3500), (5000, 5900)], ..Default::default() }).collect();
        let segment = Segment { t0: 0, champions, units, projectiles: vec![shot], ..Default::default() };
        let players = (0..10).map(|_| Player { champion: "A".into(), ..Default::default() }).collect();
        let mut r = Replay::default();
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
        let (timings, index) = (Timings::default(), Index::default());
        let o = Options { timings: &timings, index: &index, colours: Default::default(), model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, bare: &[], lit: &|_, _| lit };
        let one = |n: &str, effect| Use { what: name_hash(n), on: On::Marks, effect, start: 0., goes: false, at: [0.; 3] };
        let mut uses = vec![one("s3/lies", 0), one("s3/lies/foe", 1)];
        uses.sort_by_key(|u| (u.what, u.on));
        let look = || Effect { emitters: vec![], lasts: f32::MAX, fades: 0., faint: false };
        let e = Effects { effects: vec![look(), look()], uses, ..Default::default() };
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == "a_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| (p.effect, p.at[0], (p.age * 10.).round())).collect::<Vec<_>>()
    };
    // (who falls half a second before is not the one: it takes longer to come down)
    assert_eq!([2900., 3100., 5900., 6100.].map(|t| there(None, false, t)), [vec![], vec![(0, 1000., 1.)], vec![(0, 1000., 29.)], vec![]]);
    assert_eq!([true, false].map(|lit| there(Some(Team::Blue), lit, 3100.).iter().map(|p| p.0).collect::<Vec<_>>()), [vec![0], vec![]]);
    // (only what is picked up is known: it would say to the others that somebody comes for it, whether they see who does or not)
    assert_eq!([3100., 4000., 5100.].map(|t| [Team::Red, Team::Blue].map(|v| there(Some(v), true, t).len())), [[0, 1]; 3]);
}
