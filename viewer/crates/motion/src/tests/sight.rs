//! With the eyes of one team: what it sees tells nothing of whom it does not see.
use super::*;

/// Champion 5 stands east of champion 0 and is gone from the sight of blue at 2.0 s; then it is at `there`. Champion 0 shoots it, hurts it with a spell
/// at 2.6 s, and a blue minion strikes it at 3.0 s.
fn at(there: Point, view: Option<Team>, t: f64) -> Stage {
    game_at(there, view, t, Some(1000.))
}
/// `missile`: how fast the shots are; None: blows by hand.
fn game_at(there: Point, view: Option<Team>, t: f64, missile: Option<f32>) -> Stage {
    let stands = |p: Point| Champion { places: Places::new(&vec![p; N + 1]), look: Steps::new([(0, 900)]), ..Default::default() };
    let mut champions: Vec<Champion> = (0..6).map(|h| stands([0, h * 2500])).collect();
    champions[0].attacks = vec![Attack { t: 2000, target: Some(5), fired: Some(2400), hit: Some(3400), stopped: None, slot: None, spell: None }];
    champions[0].dealt = vec![Dealt { t: 2600, to: 5, spell: Some("S".into()) }];
    champions[5].places = Places::new(&(0..=N).map(|i| if i < 22 { [800, 0] } else { there }).collect::<Vec<_>>());
    champions[5].seen = vec![(0, 2000)];
    let minion = Unit {
        id: 0x4000_0001,
        kind: UnitKind::Caster,
        team: Team::Blue,
        name: None,
        owner: None,
        born: 100,
        gone: None,
        killer: None,
        legs: vec![Leg { t: 100, speed: 0, path: vec![[0, 800]], dash: false }],
        hp: Steps::default(),
        hp_max: Steps::default(),
        strikes: Marks::new([(3000, 5)]),
        starts: Marks::default(),
        slots: vec![],
        windups: vec![],
        walked: 0,
        seen: [vec![], vec![]],
    };
    let segment = Segment { t0: 0, champions, units: vec![minion], casts: vec![north("S", 0, 2000, 250)], ..Default::default() };
    let players = (0..6).map(|h| Player { champion: if h == 0 { "a" } else { "b" }.into(), ..Default::default() }).collect();
    let mut r = Replay::default();
    let tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
    r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
    let area = Area { kind: Kind::Around, radius: vec![300.], ..Default::default() };
    let shoots = Strike { spell: "a".into(), clip: "Attack1".into(), cast: 0.25, total: 1.25, missile };
    let one = |name: &str, spells| Timing { name: name.into(), attacks: vec![shoots.clone()], spells, ..Default::default() };
    let characters = vec![one("a", vec![of_s("s", area)]), one("b", vec![]), one("sru_orderminionranged", vec![])];
    let (timings, index) = (Timings { patch: String::new(), characters }, Index::default());
    stage(&r, t, &Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, bare: &[] })
}
const NORTH: Point = [800, 3000];
const WEST: Point = [-900, 0];
const BLUE: Option<Team> = Some(Team::Blue);

#[test]
fn a_unit_faces_where_its_target_was_seen_last() {
    let turn = |there, view, t| who(&game_at(there, view, t, None), 0x4000_0001).turn.to_degrees().round();
    for t in [2600., 2900., 3100.] {
        assert_eq!(turn(NORTH, BLUE, t), turn(WEST, BLUE, t), "at {t}");
    }
    assert_eq!((turn(NORTH, BLUE, 2950.), turn(NORTH, None, 2950.)), (135., 20.));
}
#[test]
fn a_shot_flies_to_where_its_target_was_seen_last() {
    let bolts = |there, view, t| at(there, view, t).shapes.into_iter().filter(|d| matches!(d.shape, Shape::Bolt { .. })).collect::<Vec<_>>();
    for t in [2500., 2900., 3300.] {
        let v = bolts(NORTH, BLUE, t);
        assert!(!v.is_empty() && v == bolts(WEST, BLUE, t), "at {t}");
        assert!(bolts(NORTH, None, t) != bolts(WEST, None, t));
    }
}
#[test]
fn a_hit_out_of_sight_draws_nothing() {
    let ring = |there: Point, view| {
        let on = |d: &Drawn| matches!(d.shape, Shape::Disc { at, radius, .. } if radius < 100. && at == there.map(f32::from));
        at(there, view, 2620.).shapes.iter().any(on)
    };
    assert_eq!((ring(NORTH, None), ring(NORTH, Some(Team::Red)), ring(NORTH, BLUE)), (true, false, false));
    assert_eq!(at(NORTH, BLUE, 2620.).shapes, at(WEST, BLUE, 2620.).shapes);
}
#[test]
fn what_he_put_down_is_not_told_to_those_who_do_not_see_it() {
    let r = |view, seen: Vec<(Ms, Ms)>| {
        let thing = Unit { seen: [vec![], seen], ..super::borne::thing("Ball", 1000, None, vec![]) };
        let champions = (0..6).map(|h| Champion { places: Places::new(&vec![[0, h * 2500]; N + 1]), seen: vec![(0, 30_000)], ..Default::default() }).collect();
        let segment = Segment { t0: 0, champions, units: vec![thing], casts: vec![north("S", 0, 2000, 250)], ..Default::default() };
        let players = (0..6).map(|h| Player { champion: if h == 0 { "a" } else { "b" }.into(), ..Default::default() }).collect();
        let tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
        let pet = ovr_scene::Pet { name: "ball".into(), alone: true, carriers: vec!["throws".into()], ..Default::default() };
        let area = Area { kind: Kind::Around, radius: vec![300.], pet: Some(pet), ..Default::default() };
        let characters = vec![Timing { name: "a".into(), spells: vec![of_s("s", area)], ..Default::default() }];
        let (timings, index) = (Timings { patch: String::new(), characters }, Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, bare: &[] };
        // (that he casts something is seen by whoever sees him: a ring at his own feet)
        discs(&r, &o, 2300., 300.) > 0
    };
    let red = Some(Team::Red);
    assert_eq!([r(None, vec![]), r(Some(Team::Blue), vec![]), r(red, vec![(1000, 9000)]), r(red, vec![])], [true, true, true, false]);
}
