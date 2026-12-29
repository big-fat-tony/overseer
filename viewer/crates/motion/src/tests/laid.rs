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
    let places = Places::new(&(0..=N).map(|i| way(i as i16)).collect::<Vec<_>>());
    let me = Champion { places, dashes, seen: vec![(0, until)], mana: Steps::new([(0, 100), (1000, 87)]), ..Default::default() };
    let aimed = Cast { aim: Some([0, 1000]), ..north("S", 0, 1000, 0) };
    let segment = Segment { t0: 0, champions: vec![me], casts: vec![aimed], ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![Player { champion: "A".into(), ..Default::default() }], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default()], ..Default::default() }, None, None, &[segment])).unwrap();
    let timings = Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), spells: vec![of_s("s", area)], ..Default::default() }] };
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
#[test]
fn a_leap_leaves_pieces_where_it_has_passed() {
    let area = Area { kind: Kind::Dash, half: vec![100.], lasts: Some(2.), ..Default::default() };
    let at = |t| seen_by(None, area.clone(), "s/laid", vec![(1000, 1600, false)], t).iter().map(|p| p.at[2].round()).collect::<Vec<_>>();
    assert_eq!((at(1250.), at(2500.)), (vec![300., 360.], vec![300., 360., 420., 480.]));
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
fn what_is_held_goes_with_its_caster_until_it_is_over() {
    let at = |t| seen_by(None, Area::default(), "s/held", vec![], t).iter().map(|p| (p.at[2].round(), p.over.is_some())).collect::<Vec<_>>();
    assert_eq!([900., 1500., 2900., 3200., 3600.].map(at), [vec![], vec![(450., false)], vec![(870., false)], vec![(960., true)], vec![]]);
}
