//! With the eyes of one team: what it sees tells nothing of whom it does not see.
use super::*;

/// Champion 5 stands east of champion 0 and is gone from the sight of blue at 2.0 s; then it is at `there`. Champion 0 shoots it, hurts it with a spell
/// at 2.6 s, and a blue minion strikes it at 3.0 s.
fn at(there: Point, view: Option<Team>, t: f64) -> Stage {
    game_at(there, view, t, Some(1000.))
}
/// `missile`: how fast the shots are; None: blows by hand.
fn game_at(there: Point, view: Option<Team>, t: f64, missile: Option<f32>) -> Stage {
    seen_at(&played(there, 5), view, t, missile)
}
/// A red minion that can stand in the place of champion 5: gone from sight at 2.0 s, at `there` from 2.2 s on.
const PREY: Who = 0x4000_0002;
/// `whom` they shoot at and strike: champion 5 or `PREY`.
fn played(there: Point, whom: Who) -> Replay {
    played_seen(there, whom, vec![(0, 2000)])
}
/// `seen`: when blue sees them.
fn played_seen(there: Point, whom: Who, seen: Vec<(Ms, Ms)>) -> Replay {
    let stands = |p: Point| Champion { places: Places::new(&vec![p; N + 1]), look: Steps::new([(0, 900)]), ..Default::default() };
    let mut champions: Vec<Champion> = (0..6).map(|h| stands([0, h * 2500])).collect();
    champions[0].attacks = vec![Attack { t: 2000, target: Some(whom), fired: Some(2400), hit: Some(3400), stopped: None, slot: None, spell: None }];
    champions[0].dealt = vec![Dealt { t: 2600, to: 5, spell: Some("S".into()) }];
    champions[5].places = Places::new(&(0..=N).map(|i| if i < 22 { [800, 0] } else { there }).collect::<Vec<_>>());
    champions[5].seen = seen.clone();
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
        strikes: Marks::new([(3000, whom)]),
        starts: Marks::default(),
        slots: vec![],
        windups: vec![],
        walked: 0,
        seen: [vec![], vec![]],
    };
    let stands = |t, p| Leg { t, speed: 0, path: vec![p], dash: false };
    let prey = Unit {
        id: PREY,
        team: Team::Red,
        legs: vec![stands(100, [800, 0]), stands(2200, there)],
        strikes: Marks::default(),
        seen: [seen, vec![]],
        ..minion.clone()
    };
    let units = if whom == PREY { vec![minion, prey] } else { vec![minion] };
    let segment = Segment { t0: 0, champions, units, casts: vec![north("S", 0, 2000, 250)], ..Default::default() };
    let players = (0..6).map(|h| Player { champion: if h == 0 { "a" } else { "b" }.into(), ..Default::default() }).collect();
    let mut r = Replay::default();
    let tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
    r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
    r
}
fn seen_at(r: &Replay, view: Option<Team>, t: f64, missile: Option<f32>) -> Stage {
    let area = Area { kind: Kind::Around, radius: vec![300.], ..Default::default() };
    let shoots = Strike { spell: "a".into(), clip: "Attack1".into(), cast: 0.25, total: 1.25, missile };
    let one = |name: &str, spells| Timing { name: name.into(), attacks: vec![shoots.clone()], spells, ..Default::default() };
    let characters = vec![one("a", vec![of_s("s", area)]), one("b", vec![]), one("sru_orderminionranged", vec![])];
    let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
    stage(r, t, &Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false })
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
fn a_unit_faces_where_another_unit_was_seen_last() {
    let turn = |there, view, t| who(&seen_at(&played(there, PREY), view, t, None), 0x4000_0001).turn;
    for t in [2600., 2900., 3100.] {
        assert_eq!(turn(NORTH, BLUE, t), turn(WEST, BLUE, t), "at {t}");
    }
    assert_ne!(turn(NORTH, None, 2950.), turn(WEST, None, 2950.));
}
#[test]
fn a_shot_flies_to_where_a_unit_was_seen_last() {
    let bolts = |there, view, t| seen_at(&played(there, PREY), view, t, Some(1000.)).shapes.into_iter().filter(|d| matches!(d.shape, Shape::Bolt { .. })).collect::<Vec<_>>();
    for t in [2500., 2900., 3300.] {
        let v = bolts(NORTH, BLUE, t);
        assert!(!v.is_empty() && v == bolts(WEST, BLUE, t), "at {t}");
        assert_ne!(bolts(NORTH, None, t), bolts(WEST, None, t));
    }
}
#[test]
fn when_a_blow_begins_tells_nothing_of_how_far_its_target_is() {
    // only its hit is known: the shot is reckoned backwards from there
    let known = Timing { attacks: vec![Strike { spell: "a".into(), clip: "Attack1".into(), cast: 0.25, total: 1.25, missile: Some(1000.) }], ..Default::default() };
    let k = clips::Clips { t: Some(&known), ..Default::default() };
    let blow = [ovr_player::Swing { start: None, fired: None, slot: None, target: 5, hit: Some(3000) }];
    let start = |there, view| unit::swing((&played(there, 5), view), &k, &blow, 2950., |_| [0., 800.]).unwrap().start;
    assert_eq!(start(NORTH, BLUE), start(WEST, BLUE));
    assert_ne!(start(NORTH, None), start(WEST, None));
    // nor of where it comes back into sight just before the hit; one that is seen all the time is another matter
    for whom in [5, PREY] {
        let blow = [ovr_player::Swing { target: whom, ..blow[0] }];
        let start = |there, seen| unit::swing((&played_seen(there, whom, seen), BLUE), &k, &blow, 2950., |_| [0., 800.]).unwrap().start;
        let back = || vec![(0, 2000), (2980, 9000)];
        assert_eq!(start(NORTH, back()), start(WEST, back()), "{whom}");
        // (nor of a gap that is over in a moment)
        let gap = || vec![(0, 2720), (2780, 9000)];
        assert_eq!(start(NORTH, gap()), start(WEST, gap()), "{whom}");
        // (nor of where it comes into sight after the blow may have begun)
        let late = || vec![(0, 1000), (1400, 9000)];
        assert_eq!(start(NORTH, late()), start(WEST, late()), "{whom}");
        assert_ne!(start(NORTH, vec![(0, 9000)]), start(WEST, vec![(0, 9000)]), "{whom}");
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
fn a_ground_does_not_wait_for_a_hit_on_somebody_out_of_sight() {
    // (they are hurt at 2.6 s, and are seen again just then)
    let shapes = |there, seen, view| seen_at(&played_seen(there, 5, seen), view, 2450., Some(1000.)).shapes;
    let back = || vec![(0, 2000), (2550, 9000)];
    assert_eq!(shapes([100, 0], back(), BLUE), shapes(WEST, back(), BLUE));
    // in sight all the time it does wait
    let always = || vec![(0, 9000)];
    let ground = |there| shapes(there, always(), BLUE).into_iter().filter(|d| matches!(d.shape, Shape::Disc { radius: 300., .. })).collect::<Vec<_>>();
    assert_ne!(ground([100, 0]), ground(WEST));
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
        let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        // (that he casts something is seen by whoever sees him: a ring at his own feet)
        discs(&r, &o, 2300., 300.) > 0
    };
    let red = Some(Team::Red);
    assert_eq!([r(None, vec![]), r(Some(Team::Blue), vec![]), r(red, vec![(1000, 9000)]), r(red, vec![])], [true, true, true, false]);
}
/// She gives her ball to a friend 1000 away at 1.0 s and lets it burst at 2.0 s; red sees her all the time, and the friend or not. Where that ground is.
#[test]
fn what_a_friend_out_of_sight_has_is_told_nowhere() {
    let grounds = |view, friend: Vec<(Ms, Ms)>| {
        let mut seen = vec![vec![(0, 30_000)], friend].into_iter();
        let champions = (0..6).map(|h| Champion { places: Places::new(&vec![[0, h * 1000]; N + 1]), seen: seen.next().unwrap_or_default(), ..Default::default() });
        let gives = Cast { target: Some(1), aim: None, ..north("Throws", 2, 1000, 0) };
        let segment = Segment { t0: 0, champions: champions.collect(), casts: vec![gives, north("S", 0, 2000, 250)], ..Default::default() };
        let players = (0..6).map(|h| Player { champion: if h == 0 { "a" } else { "b" }.into(), ..Default::default() }).collect();
        let tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
        let pet = ovr_scene::Pet { name: "ball".into(), alone: true, carriers: vec!["throws".into()], ..Default::default() };
        let area = Area { kind: Kind::Around, radius: vec![300.], pet: Some(pet), ..Default::default() };
        let mut throws = of_s("throws", Area::default());
        throws.root = "throws".into();
        let characters = vec![Timing { name: "a".into(), spells: vec![of_s("s", area), throws], ..Default::default() }];
        let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let round = |d: &Drawn| if let Shape::Disc { at, radius: 300., .. } = d.shape { Some(at) } else { None };
        let mut all: Vec<_> = stage(&r, 2300., &o).shapes.iter().filter_map(round).collect();
        all.dedup();
        all
    };
    let (red, there) = (Some(Team::Red), vec![[0., 1000.]]);
    assert_eq!([grounds(None, vec![]), grounds(red, vec![(0, 9000)]), grounds(red, vec![])], [there.clone(), there, vec![]]);
}
/// A thing of nobody's or red's stands at `at` from 2.0 s on, when blue has lost sight of it: does the stage have it, and all that is in the stage.
fn in_the_dark(kind: UnitKind, team: Team, at: Point, view: Option<Team>, seen: Ms) -> (bool, String) {
    let to = Leg { t: 2000, speed: 0, path: vec![at], dash: false };
    let thing = Unit { kind, team, owner: None, name: (team == Team::Neutral).then(|| "Gromp".into()), seen: [vec![(0, seen)], vec![]], ..super::borne::thing("", 1000, None, vec![to]) };
    let champions = (0..6).map(|h| Champion { places: Places::new(&vec![[0, h * 2500]; N + 1]), ..Default::default() }).collect();
    let players = (0..6).map(|_| Player { champion: "a".into(), ..Default::default() }).collect();
    let tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[Segment { t0: 0, champions, units: vec![thing], ..Default::default() }])).unwrap();
    let characters = vec![Timing { name: "a".into(), ..Default::default() }];
    let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
    let s = stage(&r, 2600., &Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false });
    (s.actors.iter().any(|a| a.id == 0x4000_0001), format!("{:?} {:?}", s.actors, s.shapes))
}
#[test]
fn a_ward_a_minion_or_a_monster_in_the_dark_is_told_to_nobody() {
    for (kind, team) in [(UnitKind::WardStealth, Team::Red), (UnitKind::Caster, Team::Red), (UnitKind::SmallMonster, Team::Neutral)] {
        let at = |place, view, seen| in_the_dark(kind, team, place, view, seen);
        assert_eq!(at(NORTH, BLUE, 1500).1, at(WEST, BLUE, 1500).1, "{kind:?}: where it went");
        assert!(at(NORTH, BLUE, 9000).0 && at(NORTH, BLUE, 9000).1 != at(WEST, BLUE, 9000).1, "{kind:?}: in sight it is there");
    }
}
/// Champion 0 shoots north at 2.0 s over ground that red sees, and hurts a monster far away that red does not see at 2.6 s, with a spell of that name.
/// Is the shot still there for red at 3.0 s?
#[test]
fn what_hurts_somebody_out_of_sight_does_not_end_a_shot_in_sight() {
    let flies = |hit: Option<Option<&str>>| {
        let stands = Leg { t: 1000, speed: 0, path: vec![[3000, 0]], dash: false };
        let monster = Unit { kind: UnitKind::SmallMonster, team: Team::Neutral, seen: [vec![(0, 30_000)], vec![]], ..super::borne::thing("", 1000, None, vec![stands]) };
        let mut champions: Vec<_> = (0..6).map(|h| Champion { places: Places::new(&vec![[0, h * 2500]; N + 1]), seen: vec![(0, 30_000)], ..Default::default() }).collect();
        champions[0].dealt = hit.map(|spell| Dealt { t: 2600, to: monster.id, spell: spell.map(String::from) }).into_iter().collect();
        let players = (0..6).map(|h| Player { champion: if h == 0 { "a" } else { "b" }.into(), ..Default::default() }).collect();
        let tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
        let segment = Segment { t0: 0, champions, units: vec![monster], casts: vec![north("S", 0, 2000, 0)], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
        let area = Area { kind: Kind::Line, range: vec![2000.], half: vec![60.], speed: Some(1000.), stops: Stops::AtFirst, ..Default::default() };
        let characters = vec![Timing { name: "a".into(), spells: vec![of_s("s", area)], ..Default::default() }];
        let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
        let view = Some(Team::Red);
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        stage(&r, 3000., &o).shapes.iter().any(|d| matches!(d.shape, Shape::Bolt { .. }))
    };
    assert_eq!([flies(None), flies(Some(None)), flies(Some(Some("S")))], [true, true, false], "none, one without a name, and its own");
}
/// Champion 0 lays something down that arrives at 4.0 s; red sees them until 3.2 s only. They press again at 3.5 s, or not.
#[test]
fn a_second_press_out_of_sight_is_not_told() {
    let lies = Area { kind: Kind::Circle, range: vec![1000.], radius: vec![200.], speed: Some(1000.), lasts: Some(5.), ..Default::default() };
    let again = Area { kind: Kind::OnSelf, ..Default::default() };
    let look = |presses: bool, view, t| {
        let me = Champion { places: Places::new(&vec![[0, 0]; N + 1]), seen: vec![(0, 3200)], ..Default::default() };
        let casts = [north("S", 0, 3000, 0), north("Stoggle", 0, 3500, 0)].into_iter().take(1 + usize::from(presses)).collect();
        let segment = Segment { t0: 0, champions: vec![me], casts, ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![Player { champion: "A".into(), ..Default::default() }], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables { players: vec![PlayerTable::default()], ..Default::default() }, None, None, &[segment])).unwrap();
        let characters = vec![Timing { name: "a".into(), spells: vec![of_s("s", lies.clone()), of_s("stoggle", again.clone())], ..Default::default() }];
        let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        format!("{:?}", stage(&r, t, &o).shapes)
    };
    for t in [3400., 3600., 3990., 4050., 4600.] {
        assert_eq!(look(true, Some(Team::Red), t), look(false, Some(Team::Red), t), "at {t}");
    }
    // (who sees all sees it burst as it arrives)
    assert_ne!(look(true, None, 4600.), look(false, None, 4600.));
}
/// Champion 0 stands at 0 0 in red's sight and throws "s"; its star leaves at `t` from `from`, 2000 units east of him or beside him, and flies north. Red
/// sees the ground north of 1500 only. What is drawn, the shot of its look, and whether champion 5, in its way, is told to step aside.
fn star(t: Ms, from: Point, view: Option<Team>, now: f64) -> (String, usize, bool) {
    star_at(3500, t, from, view, now)
}
/// The same, with champion 5 so far north.
fn star_at(north_of: i16, t: Ms, from: Point, view: Option<Team>, now: f64) -> (String, usize, bool) {
    called("smissile", north_of, t, from, view, now)
}
/// The same, with another name for the star.
fn called(spell: &str, north_of: i16, t: Ms, from: Point, view: Option<Team>, now: f64) -> (String, usize, bool) {
    seen_since(0, spell, north_of, t, from, view, now)
}
/// The same, with champion 0 in red's sight from `since` on.
fn seen_since(since: Ms, spell: &str, north_of: i16, t: Ms, from: Point, view: Option<Team>, now: f64) -> (String, usize, bool) {
    let stands = |at| Champion { places: Places::new(&vec![at; N + 1]), seen: vec![(0, 30_000)], ..Default::default() };
    let shot = Projectile { by: 0, slot: 0, t, from, to: [from[0], 4000], speed: 1000, end: None, spell: spell.into() };
    let cast = Cast { windup: 250, total: 250, ..north("S", 0, 1750, 0) };
    let mut champions = vec![stands([0, 0]); 6];
    champions[0].seen = vec![(since, 30_000)];
    champions[5] = stands([from[0], north_of]);
    let segment = Segment { t0: 0, champions, casts: vec![cast], projectiles: vec![shot], ..Default::default() };
    let players = (0..6).map(|_| Player { champion: "a".into(), ..Default::default() }).collect();
    let tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
    let line = Area { kind: Kind::Line, half: vec![50.], range: vec![4000.], speed: Some(1000.), flies: true, ..Default::default() };
    let mut missile = of_s(spell, line.clone());
    missile.root = "s".into();
    let characters = vec![Timing { name: "a".into(), spells: vec![of_s("s", line), missile], ..Default::default() }];
    let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
    let lit = |_: f64, at: [f64; 2]| at[1] >= 1500.;
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &lit };
    let looks = crate::effects::shots(&r, now, &o, &|_| true);
    let shapes = stage(&r, now, &o).shapes;
    let shapes: Vec<_> = shapes.iter().filter(|d| matches!(d.shape, Shape::Band { .. } | Shape::Bolt { .. })).collect();
    let step = crate::step(&r, &timings, 5, now, &|_, _| true, &lit).is_some();
    (format!("{shapes:?} {:?}", looks.iter().map(|x| (x.start, x.from, x.at)).collect::<Vec<_>>()), looks.len(), step)
}
#[test]
fn what_runs_around_a_wall_does_not_show_where_it_set_out() {
    let drawn = |spell| called(spell, 3500, 2000, [100, 0], None, 3400.);
    let (star, wall) = (drawn("smissile"), drawn("SWallFollowMis"));
    assert_eq!((star.1, wall.1), (1, 0), "its look");
    assert!(star.0.contains("Bolt") && !wall.0.contains("Bolt"), "its light: {}", wall.0);
}
#[test]
fn a_shot_from_something_unseen_shows_from_where_it_comes_into_sight() {
    let red = Some(Team::Red);
    let nothing = ("[] []".to_string(), 0, false);
    for now in [1900., 2100., 3400.] {
        assert_eq!(star(2000, [2000, 0], red, now), nothing, "in the wind-up and in the dark, at {now}");
        assert_ne!(star(2000, [2000, 0], None, now).0, nothing.0, "with everybody's eyes, at {now}");
        assert_ne!(star(2000, [100, 0], red, now).0, nothing.0, "at himself, whom they see, at {now}");
    }
    let (drawn, looks, step) = star(2000, [2000, 0], red, 4500.);
    assert!(looks == 1 && step && drawn.contains("1500.0") && !drawn.contains(" 0.0], to: [1950.0"), "{drawn}");
    assert_eq!(star(1940, [2000, -60], red, 4500.), (drawn, looks, step), "from further back it is the same");
    assert!(star(2000, [100, 0], red, 2500.).2, "one of his own is known at once");
    // but not where he threw it from, if he came into sight only then
    assert_eq!(seen_since(2100, "smissile", 3500, 2000, [100, 0], red, 2500.), nothing);
    let (drawn, looks, _) = seen_since(2100, "smissile", 3500, 2000, [100, 0], red, 4500.);
    assert!(looks == 1 && drawn.contains("1500.0") && !drawn.contains(" 0.0], to: [50.0"), "{drawn}");
    assert_eq!(star_at(1700, 2000, [2000, 0], red, 3250.), nothing, "close to one of theirs, but still in the dark: nobody has seen it yet");
    assert_eq!(star_at(1700, 2000, [2000, 0], red, 3600.).1, 1, "in sight");
}
/// Champion 0, whom red never sees, stands at `him` and shoots north from 0 0 at 2.0 s, 1000 units a second, as far as `to`; red sees the ground between
/// the two of `light` only.
struct Unseen {
    him: Point,
    casts: bool,
    light: [f64; 2],
    /// From when on that ground is seen.
    dawn: f64,
    to: i16,
    end: Option<Ms>,
    /// So many more of the same, a thousand units further back each: in the dark.
    more: i16,
    /// From when on red does see champion 0, and that much sooner the cast, whose data then says that it waits 0.3 s.
    seen: Option<Ms>,
    late: Ms,
    /// Whether the replay has the shot too.
    shot: bool,
    /// Where he stands from then on that red sees him.
    then: Option<Point>,
}
const UNSEEN: Unseen = Unseen { him: [0, 0], casts: true, light: [1500., 2500.], dawn: 0., to: 4000, end: None, more: 0, seen: None, late: 0, shot: true, then: None };
/// From where to where its bands and its bolt go at `now`, how many other shapes there are, from where to where its look flies, and all of the picture.
type Glimpse = (Vec<[f32; 2]>, usize, Vec<[f32; 2]>, String);
fn glimpse(u: &Unseen, now: f64) -> Glimpse {
    use ovr_scene::effects::{Effect, Effects, On, Use};
    let flies = ["smissile", "s"].map(|n| Use { what: name_hash(n), on: On::Flies, effect: 0, start: 0., goes: false, at: [0.; 3] });
    let looks = Effects { effects: vec![Effect { emitters: vec![], lasts: 5., fades: 1., faint: true }], uses: flies.into(), ..Default::default() };
    let mut champions = vec![Champion { places: Places::new(&vec![[9000, 0]; N + 1]), ..Default::default() }; 6];
    let stands = |i: usize| if u.seen.is_some_and(|s| i as Ms * PLACE_MS >= s) { u.then.unwrap_or(u.him) } else { u.him };
    champions[0].places = Places::new(&(0..=N).map(stands).collect::<Vec<_>>());
    champions[0].seen = u.seen.map(|t| (t, 30_000)).into_iter().collect();
    let shot = |n: i16| Projectile { by: 0, slot: 0, t: 2000, from: [0, -1000 * n], to: [0, u.to], speed: 1000, end: u.end, spell: "smissile".into() };
    let projectiles = (0..=u.more).filter(|_| u.shot).map(shot).collect();
    let cast = Cast { windup: 250, total: 250, ..north("S", 0, 1750 - u.late, 0) };
    let segment = Segment { t0: 0, champions, casts: if u.casts { vec![cast] } else { vec![] }, projectiles, ..Default::default() };
    let players = (0..6).map(|_| Player { champion: "a".into(), ..Default::default() }).collect();
    let tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
    let line = Area { kind: Kind::Line, half: vec![50.], range: vec![4000.], speed: Some(1000.), flies: true, ..Default::default() };
    let mut missile = of_s("smissile", line.clone());
    missile.root = "s".into();
    let characters = vec![Timing { name: "a".into(), spells: vec![of_s("s", Area { delay: (u.late > 0).then_some(0.3), ..line }), missile], ..Default::default() }];
    let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
    let lit = |t: f64, at: [f64; 2]| t >= u.dawn && (u.light[0]..u.light[1]).contains(&at[1]);
    let red = Some(Team::Red);
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: red, follow: None, colours: Default::default(), bare: &[], lit: &lit };
    let mut s = stage(&r, now, &o);
    let ways = s.shapes.iter().filter_map(|d| match d.shape {
        Shape::Band { from, to, half: 50. } => Some([from[1], to[1]]),
        Shape::Bolt { at, tail, .. } => Some([tail[2], at[2]]),
        _ => None,
    });
    let ways: Vec<_> = ways.collect();
    let other = s.shapes.len() - ways.len();
    let drawn = format!("{:?}", s.shapes);
    crate::effects::effects(&r, now, &o, &crate::effects::Looks { file: &|n| (n == "a_0").then_some(&looks), me: None, others: 1. }, &mut s);
    (ways, other, s.effects.iter().map(|p| [p.from[2], p.at[2]]).collect(), format!("{drawn} {:?} {:?}", s.effects, s.actors))
}
#[test]
fn a_shot_of_somebody_out_of_sight_shows_over_seen_ground_only() {
    let is = |u: &Unseen, now| {
        let (ways, other, look, _) = glimpse(u, now);
        assert_eq!((other, ways.is_empty()), (0, look.is_empty()), "no lane and no ring, and its look with it, at {now}");
        // neither behind it in the fog nor before it
        assert!(ways.iter().all(|w| look[0][0] <= w[0] && w[1] <= look[0][1]), "{ways:?} {look:?} at {now}");
        look
    };
    // out of the fog at 1500 and into it again at 2500
    assert_eq!([1900., 2100., 3400., 4600., 5900.].map(|now| is(&UNSEEN, now).len()), [0; 5]);
    assert_eq!(is(&UNSEEN, 4000.), [[1600., 2000.]], "from where it is surely in the light");
    assert_eq!([3575., 3625., 4375., 4425.].map(|now| is(&UNSEEN, now).len()), [0, 1, 1, 0]);
    // all of its way is seen, they are not; and none of it is
    assert_eq!(is(&Unseen { light: [-100., 9000.], ..UNSEEN }, 3000.), [[0., 1000.]]);
    assert!(is(&Unseen { light: [9000., 9900.], ..UNSEEN }, 4000.).is_empty());
    // what is left of it as it ends, over seen ground or in the dark
    let ended = |light| glimpse(&Unseen { light, end: Some(4000), ..UNSEEN }, 4200.).2.len();
    assert_eq!([ended([1500., 2500.]), ended([0., 1500.])], [1, 0]);
    // (and not if that ground comes into sight only after it)
    let after = |dawn| glimpse(&Unseen { end: Some(4000), dawn, ..UNSEEN }, 4200.).2.len();
    assert_eq!([after(3990.), after(4100.)], [1, 0]);
}
#[test]
fn a_shot_that_left_out_of_sight_flies_once_when_they_come_into_it() {
    let u = |casts| Unseen { casts, light: [-100., 9000.], seen: Some(2500), late: 200, ..UNSEEN };
    let [with, without] = [true, false].map(|casts| glimpse(&u(casts), 3000.));
    assert!(!without.0.is_empty());
    assert_eq!((with.0, with.2), (without.0, without.2), "nothing made up beside it");
}
/// The shot of a cast that the replay does not have as one, let go at 2.0 s out of sight by somebody who comes into it at 2.5 s: red sees the ground between
/// 1500 and 2500 only.
#[test]
fn a_shot_of_a_cast_from_the_dark_shows_over_seen_ground_only() {
    let shot = Unseen { shot: false, then: Some([300, 700]), seen: Some(2500), ..UNSEEN };
    let is = |u: &Unseen, now| {
        let (ways, other, looks, _) = glimpse(u, now);
        (ways, other, looks)
    };
    // neither lane nor look before it is there, nor when it is over dark ground again: and so nothing of where he stood
    for now in [2600., 3000., 3400., 4600., 5900.] {
        assert_eq!(is(&shot, now), (vec![], 0, vec![]), "at {now}");
    }
    for now in [2600., 3000., 3400.] {
        assert_eq!(is(&Unseen { him: [800, -400], ..shot }, now), (vec![], 0, vec![]), "from elsewhere, at {now}");
    }
    let (ways, _, looks) = is(&shot, 4000.);
    assert!(!ways.is_empty() && ways.iter().all(|w| w[0].min(w[1]) >= 1500.), "{ways:?}");
    assert!(looks.len() == 1 && looks[0][0] >= 1500. && looks[0][1] == 2000., "{looks:?}");
    // who saw him let it go sees all of its way
    let (ways, _, looks) = is(&Unseen { seen: Some(1000), then: None, ..shot }, 3000.);
    assert!(ways.iter().any(|w| w[0] == 0.) && looks == [[0., 1000.]], "{ways:?} {looks:?}");
}
#[test]
fn a_shot_of_somebody_out_of_sight_tells_neither_where_they_are_nor_what_becomes_of_it() {
    for now in [3400., 3600., 4000., 4600.] {
        let is = glimpse(&UNSEEN, now).3;
        assert_eq!(is, glimpse(&Unseen { him: [3000, 700], ..UNSEEN }, now).3, "elsewhere, at {now}");
        assert_eq!(is, glimpse(&Unseen { casts: false, ..UNSEEN }, now).3, "the cast nobody saw, at {now}");
        assert_eq!(is, glimpse(&Unseen { to: 3000, end: Some(4900), ..UNSEEN }, now).3, "where and when it ends, at {now}");
    }
    for now in [3600., 4000., 4400.] {
        assert_eq!(glimpse(&UNSEEN, now).3, glimpse(&Unseen { more: 13, ..UNSEEN }, now).3, "how many are still in the dark, at {now}");
    }
}
/// Champion 0 of blue shoots north from its own place at 2.0 s, with 1000 units a second, at champion 5, who stands 3500 away: the shot and its look end at
/// the edge of the light for red alone, but not on the last stretch before them.
#[test]
fn a_shot_of_the_others_ends_at_the_light() {
    use ovr_scene::effects::{Effect, Effects, On, Use};
    let looks = Effects { effects: vec![Effect { emitters: vec![], lasts: 5., fades: 0., faint: true }], uses: vec![Use { what: name_hash("smissile"), on: On::Flies, effect: 0, start: 0., goes: false, at: [0.; 3] }], ..Default::default() };
    let marks = |view, now: f64, bare: &[(u8, u8)]| {
        let stands = |at| Champion { places: Places::new(&vec![at; N + 1]), seen: vec![(0, 30_000)], ..Default::default() };
        let mut champions = vec![stands([9000, 0]); 6];
        (champions[0], champions[5]) = (stands([0, 0]), stands([0, 3500]));
        let shot = Projectile { by: 0, slot: 0, t: 2000, from: [0, 0], to: [0, 4000], speed: 1000, end: None, spell: "smissile".into() };
        let segment = Segment { t0: 0, champions, projectiles: vec![shot], ..Default::default() };
        let players = (0..6).map(|_| Player { champion: "a".into(), ..Default::default() }).collect();
        let tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
        let line = Area { kind: Kind::Line, half: vec![50.], range: vec![4000.], speed: Some(1000.), flies: true, ..Default::default() };
        let characters = vec![Timing { name: "a".into(), spells: vec![of_s("smissile", line)], ..Default::default() }];
        let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare, lit: &|_, _| false };
        let mut s = stage(&r, now, &o);
        crate::effects::effects(&r, now, &o, &crate::effects::Looks { file: &|n| (n == "a_0").then_some(&looks), me: None, others: 1. }, &mut s);
        let bolts: Vec<f32> = s.shapes.iter().filter(|d| matches!(d.shape, Shape::Bolt { .. })).map(|d| d.lit).collect();
        (bolts, s.effects.iter().filter(|p| p.flies).map(|p| p.lit).collect::<Vec<_>>())
    };
    let both = |lit: f32| (vec![lit], vec![lit]);
    let red = Some(Team::Red);
    // (it comes up before that: half there at 575 units and 2925 from where it began)
    assert_eq!([marks(red, 4000., &[]), marks(red, 4800., &[]), marks(red, 5100., &[])], [both(1.), both(1.), both(0.)]);
    assert_eq!([marks(BLUE, 4000., &[]), marks(None, 4000., &[]), marks(red, 4000., &[(0, 0)])], [both(0.), both(0.), both(0.)], "the last: the dodge list shows it");
    let half = marks(red, 4925., &[]);
    assert!([half.0[0], half.1[0]].iter().all(|x| (x - 0.5).abs() < 0.02), "{half:?}");
}
/// The ground of a spell ends where the watching team's light does, if the other team cast it: its outline as its look.
#[test]
fn the_ground_of_the_others_ends_at_the_light() {
    use ovr_scene::effects::{Effect, Effects, On, Use};
    let use_of = |on, effect| Use { what: name_hash("s"), on, effect, start: 0., goes: false, at: [0.; 3] };
    let looks = Effects { effects: vec![Effect { emitters: vec![], lasts: 5., fades: 0., faint: false }; 2], uses: vec![use_of(On::Casts, 0), use_of(On::Lands, 1)], ..Default::default() };
    // champion 0, who casts it, is of the blue team; red sees him all the time
    let champions = (0..6).map(|h| Champion { places: Places::new(&vec![[0, h * 2500]; N + 1]), seen: vec![(0, 30_000)], ..Default::default() }).collect();
    let players = (0..6).map(|h| Player { champion: if h == 0 { "a" } else { "b" }.into(), ..Default::default() }).collect();
    let tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
    let segment = Segment { t0: 0, champions, casts: vec![north("S", 0, 2000, 250)], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
    let r = &r;
    let marks = |kind, view, bare: bool| {
        let area = Area { kind, range: vec![1000.], radius: vec![300.], half: vec![60.], ..Default::default() };
        let characters = vec![Timing { name: "a".into(), spells: vec![of_s("s", area)], ..Default::default() }];
        let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let mut s = stage(r, 2300., &o);
        let ground = |d: &&Drawn| !matches!(d.shape, Shape::Bolt { .. } | Shape::Beam { .. });
        if bare {
            return s.shapes.iter().filter(ground).map(|d| d.lit > 0.).collect::<Vec<_>>();
        }
        crate::effects::effects(r, 2300., &o, &crate::effects::Looks { file: &|n| (n == "a_0").then_some(&looks), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| p.lit > 0.).collect()
    };
    for (view, cut) in [(None, false), (BLUE, false), (Some(Team::Red), true)] {
        for kind in [Kind::Around, Kind::Circle, Kind::Line] {
            let all = marks(kind, view, true);
            // (the ring at his feet is where he is, and he is in sight)
            assert!(all.len() > 1 && all.iter().any(|l| *l) == cut, "{kind:?} {view:?}: {all:?}");
        }
        assert_eq!(marks(Kind::Around, view, false).first(), Some(&cut), "{view:?}");
        assert_eq!(marks(Kind::OnSelf, view, false).first(), Some(&false), "{view:?}");
    }
}
#[test]
fn a_hit_nobody_saw_hides_no_look_and_moves_no_blow() {
    use ovr_scene::effects::{Effect, Effects, On, Use};
    // champion 0 is of the blue team and hurts champion 5, whom blue sees from the first time of `sight` to its second
    let game = |sight: (Ms, Ms), dealt: &[Ms], attacks: Vec<Attack>, area: Area, t: f64| {
        let mut champions: Vec<Champion> = (0..6).map(|h| Champion { places: Places::new(&vec![[0, h * 40]; N + 1]), ..Default::default() }).collect();
        champions[5].seen = vec![sight];
        champions[0].dealt = dealt.iter().map(|t| Dealt { t: *t, to: 5, spell: Some("S".into()) }).collect();
        champions[0].attacks = attacks;
        let players = (0..6).map(|h| Player { champion: if h == 0 { "a" } else { "b" }.into(), ..Default::default() }).collect();
        let tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
        let segment = Segment { t0: 0, champions, casts: vec![north("S", 0, 1000, 0)], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
        let characters = vec![Timing { name: "a".into(), spells: vec![of_s("s", area)], ..Default::default() }];
        let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: BLUE, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let looks = Effects {
            effects: vec![Effect { emitters: vec![], lasts: 0.4, fades: 0., faint: false }],
            uses: vec![Use { what: name_hash("s"), on: On::Hits, effect: 0, start: 0., goes: false, at: [0.; 3] }],
            ..Default::default()
        };
        let mut s = stage(&r, t, &o);
        let shapes = s.shapes.clone();
        crate::effects::effects(&r, t, &o, &crate::effects::Looks { file: &|n| (n == "a_0").then_some(&looks), me: None, others: 1. }, &mut s);
        (shapes, s.effects.len())
    };
    let look = |from, dealt: &[Ms]| game((from, 30_000), dealt, vec![], Area::default(), 2500.).1;
    assert_eq!([look(0, &[2000, 2400]), look(2200, &[2000, 2400]), look(2200, &[2000])], [0, 1, 0], "the second one of two in sight belongs to the first");
    // an attack that bears the spell, and its damage a moment after the hit
    let blow = |until, dealt: &[Ms]| {
        let area = Area { kind: Kind::Cone, range: vec![300.], angle: Some(60.), lasts: Some(5.), course: Course::Struck, ..Default::default() };
        game((0, until), dealt, vec![Attack { t: 2000, target: Some(5), fired: None, hit: Some(2300), stopped: None, slot: None, spell: None }], area, 2200.).0
    };
    assert!(!blow(1900, &[]).is_empty() && blow(1900, &[2360]) == blow(1900, &[]), "it tells nothing of one out of sight");
    assert_ne!(blow(30_000, &[2360]), blow(30_000, &[]), "in sight it does");
}
/// Champion 0 of blue shoots champion 5 of red, who goes out of sight before the shot lands; red never sees champion 0.
#[test]
fn nothing_is_heard_out_of_the_dark() {
    let r = played(NORTH, 5);
    let shoots = Strike { spell: "aattack".into(), clip: "Attack1".into(), cast: 0.25, total: 1.25, missile: Some(1000.) };
    let timings = Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), attacks: vec![shoots], ..Default::default() }], ..Default::default() };
    let of = |view| crate::heard::heard(&r, &timings, view, 1000., 3900.).into_iter().map(|h| (h.t, h.spell)).collect::<Vec<_>>();
    let is = |t: f64, name: &str| (t, name.to_string());
    assert_eq!(of(None), [is(2000., "aattack"), is(2400., "aattack"), is(3400., "aattack"), is(2600., "s"), is(2600., "s"), is(2000., "s"), is(2250., "s")]);
    assert_eq!(of(BLUE), [is(2000., "aattack"), is(2400., "aattack"), is(2000., "s"), is(2250., "s")], "it would tell where the shot lands");
    assert_eq!(of(Some(Team::Red)), []);
}
/// Champion 0 dies in the eyes of red and goes on doing something out of sight: that is not heard, but the blow that killed them is.
#[test]
fn who_fell_in_sight_is_not_heard_from_the_dark() {
    let stands = |z: i16, seen| Champion { places: Places::new(&vec![[0, z]; N + 1]), look: Steps::new([(0, 0)]), seen, ..Default::default() };
    let mut champions: Vec<Champion> = (0..6).map(|h| stands(h * 100, vec![(0, if h == 0 { 1900 } else { 30_000 })])).collect();
    let hit = |t| Attack { t: t - 300, target: Some(0), fired: None, hit: Some(t), stopped: None, slot: None, spell: None };
    champions[5].attacks = vec![hit(2003), hit(2800)];
    let segment = Segment { champions, casts: vec![Cast { t: 1800, ..north("S", 0, 1800, 250) }, Cast { t: 2400, ..north("S", 0, 2400, 250) }], ..Default::default() };
    let mut players = vec![PlayerTable::default(); 6];
    players[0].dead = vec![(2000, Some(9000))];
    let meta = Meta { end: 30_000, players: (0..6).map(|_| Player { champion: "a".into(), ..Default::default() }).collect(), ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &Tables { players, ..Default::default() }, None, None, &[segment])).unwrap();
    let shoots = Strike { spell: "aattack".into(), clip: "Attack1".into(), cast: 0.25, total: 1.25, missile: None };
    let timings = Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), attacks: vec![shoots], ..Default::default() }], ..Default::default() };
    let of = |view, kind| crate::heard::heard(&r, &timings, view, 1000., 3000.).into_iter().filter(|h| h.kind == kind).map(|h| (h.t, h.by)).collect::<Vec<_>>();
    use ovr_league::sounds::Kind::{Cast as Begins, Hit};
    assert_eq!(of(Some(Team::Red), Hit), [(2003., 5)]);
    assert_eq!(of(Some(Team::Red), Begins), [(2000., 0), (1703., 5), (2500., 5), (1800., 0)]);
    assert_eq!(of(None, Hit).len(), 2);
}

/// What is drawn at `now` for red of a round area of champion 0, whom they never see: cast at 2.0 s from `him` with the name `spell`, 300 wide around 0 3000,
/// there about 1 s later if `flies`, or with a shot that leaves 0.03 s after the cast and ends then. Red sees the ground north of `edge`, and that from `dawn` on.
fn lain(spell: &str, him: Point, flies: bool, shot: bool, edge: f64, dawn: f64, now: f64) -> String {
    lain_after(None, spell, him, flies, shot, edge, dawn, now)
}
/// The same, and they cast it before, at this time and aim.
#[allow(clippy::too_many_arguments)]
fn lain_after(before: Option<(Ms, Point)>, spell: &str, him: Point, flies: bool, shot: bool, edge: f64, dawn: f64, now: f64) -> String {
    use ovr_scene::effects::{Effect, Effects, On, Use};
    let use_ = |on, effect| Use { what: name_hash(spell), on, effect, start: 0., goes: false, at: [0.; 3] };
    let look = || Effect { emitters: vec![], lasts: 5., fades: 1., faint: true };
    let looks = Effects { effects: vec![look(), look()], uses: vec![use_(On::Lands, 0), use_(On::Marks, 1)], ..Default::default() };
    let mut champions = vec![Champion { places: Places::new(&vec![[9000, 0]; N + 1]), ..Default::default() }; 6];
    champions[0].places = Places::new(&vec![him; N + 1]);
    let down = Projectile { by: 0, slot: 0, t: 2030, from: him, to: [0, 3000], speed: 1000, end: Some(3000), spell: format!("{spell}missile") };
    let cast = Cast { aim: Some([0, 3000]), ..north(spell, 0, 2000, 0) };
    let earlier = before.map(|(t, aim)| Cast { aim: Some(aim), ..north(spell, 0, t, 0) });
    let segment = Segment { t0: 0, champions, casts: earlier.into_iter().chain([cast]).collect(), projectiles: if shot { vec![down] } else { vec![] }, ..Default::default() };
    let players = (0..6).map(|_| Player { champion: "a".into(), ..Default::default() }).collect();
    let tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
    let round = Area { kind: Kind::Circle, radius: vec![300.], range: vec![3000.], speed: flies.then_some(3000.), delay: Some(0.5), ..Default::default() };
    let characters = vec![Timing { name: "a".into(), spells: vec![of_s(spell, round)], ..Default::default() }];
    let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
    let lit = |t: f64, at: [f64; 2]| t >= dawn && at[1] >= edge;
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: Some(Team::Red), follow: None, colours: Default::default(), bare: &[], lit: &lit };
    let mut s = stage(&r, now, &o);
    let files = |f: &str| (f == "a_0").then_some(&looks);
    crate::effects::effects(&r, now, &o, &crate::effects::Looks { file: &files, me: None, others: 1. }, &mut s);
    if s.shapes.is_empty() && s.effects.is_empty() { String::new() } else { format!("{:?} {:?}", s.shapes, s.effects) }
}
#[test]
fn an_area_of_somebody_out_of_sight_shows_where_all_of_its_ground_is_seen() {
    let at = |now| lain("SwainW", [0, 0], true, false, 2600., 0., now);
    assert_eq!([2100., 2900., 3050.].map(at), [""; 3], "not before it surely lies there");
    assert!(at(3150.).contains("300.0"), "{}", at(3150.));
    assert_eq!(lain("SwainW", [0, 0], true, false, 2800., 0., 3150.), "", "a piece of it in the dark");
    let dawn = |dawn, now| lain("SwainW", [0, 0], true, false, 2600., dawn, now);
    assert_eq!((dawn(3200., 3150.), dawn(3200., 3300.)), (String::new(), at(3300.)), "as soon as the light comes");
    assert_eq!(lain("SorakaW", [0, 0], true, false, 2600., 0., 3150.), "", "of others nobody knows");
}
/// Whether red is shown at `now` Miss Fortune's E in the dark around 0 3000: it lies there from 2.06 s on, hits at 2.56 s and goes on until 4.56 s. Champion 5
/// of red is at `stands` from `since` on and before that far away, is hurt by `hurt` and falls at `falls`.
fn rained(stands: Point, since: Ms, hurt: Option<(Ms, &str)>, falls: Option<Ms>, now: f64) -> bool {
    let mut champions = vec![Champion { places: Places::new(&vec![[9000, 0]; N + 1]), ..Default::default() }; 6];
    champions[0].places = Places::new(&vec![[0, 0]; N + 1]);
    champions[0].dealt = hurt.into_iter().map(|(t, spell)| Dealt { t, to: 5, spell: Some(spell.into()) }).collect();
    champions[5].places = Places::new(&(0..=N).map(|i| if (i as Ms) * PLACE_MS < since { [9000, 0] } else { stands }).collect::<Vec<_>>());
    let name = "MissFortuneScatterShot";
    let segment = Segment { champions, casts: vec![Cast { aim: Some([0, 3000]), ..north(name, 0, 2000, 0) }], ..Default::default() };
    let players = (0..6).map(|_| Player { champion: "a".into(), ..Default::default() }).collect();
    let mut tables = Tables { players: vec![PlayerTable::default(); 6], ..Default::default() };
    tables.players[5].dead = falls.map(|t| (t, None)).into_iter().collect();
    let mut r = Replay::default();
    r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[segment])).unwrap();
    let round = Area { kind: Kind::Circle, radius: vec![200.], range: vec![3000.], delay: Some(0.5), lasts: Some(2.), ..Default::default() };
    let spells = vec![Spell { root: name.to_lowercase(), ..of_s(name, round) }];
    let (timings, index) = (Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), spells, ..Default::default() }], ..Default::default() }, Index::default());
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: Some(Team::Red), follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    !stage(&r, now, &o).shapes.is_empty()
}
#[test]
fn an_area_in_the_dark_shows_from_when_it_has_met_one_of_them() {
    let (far, e) = ([9000, 0], "missfortunescattershot");
    assert!(!rained(far, 0, None, None, 3100.), "nobody is in it");
    let comes = |now| rained([0, 3150], 3000, None, None, now);
    assert_eq!([2850., 3050., 4000.].map(comes), [false, true, true], "from when somebody stands in it");
    assert!(!rained([0, 3250], 0, None, None, 3100.), "beside it");
    let hurt = |now| rained(far, 0, Some((3000, e)), None, now);
    assert_eq!([2950., 3050., 4000.].map(hurt), [false, true, true], "from when it hurts somebody");
    assert!(!rained(far, 0, Some((3000, "missfortunericochetshot")), None, 3100.), "by another spell");
    assert!(!rained([0, 3000], 0, None, Some(1000), 3100.), "who has fallen there says nothing");
    assert!(!rained([0, 3000], 4800, None, None, 4850.), "nor who comes when it is over");
}
#[test]
fn who_stands_where_an_area_from_the_dark_is_about_to_hit_is_not_warned() {
    // (cast at 2.0 s, there from 2.06 s on, hits at 2.56 s)
    let stands = |now| rained([0, 3000], 0, None, None, now);
    assert_eq!([2050., 2200., 2550., 2570.].map(stands), [false, false, false, true]);
}
#[test]
fn an_area_tells_nothing_of_where_they_are() {
    for now in [2900., 3150., 3600.] {
        let from = |him| lain("SwainW", him, true, false, 2600., 0., now);
        assert_eq!(from([0, 0]), from([3000, 3000]), "at {now}");
    }
}
#[test]
fn with_a_shot_an_area_lies_there_when_that_is_down() {
    let of = |shot, now| lain("SwainW", [0, 0], true, shot, 2600., 0., now);
    assert!(of(true, 2950.).is_empty() && !of(true, 3050.).is_empty() && of(false, 3050.).is_empty());
    // (without a speed in the data)
    let of = |shot, now| !lain("SorakaQ", [0, 0], false, shot, 2600., 0., now).is_empty();
    assert_eq!([2010., 2040., 2950., 3050.].map(|now| of(true, now)), [false, false, false, true], "nor before the shot has left");
    assert_eq!([2010., 2070.].map(|now| of(false, now)), [false, true], "if none leaves it lies there soon");
}
#[test]
fn the_shot_of_the_next_cast_does_not_bring_an_old_area_back() {
    // (only its ring: what is seen of where it came down lasts longer)
    let rings = |before| lain_after(before, "SwainW", [0, 0], true, true, 2600., 0., 3050.).split("Played").next().map(|s| s.matches("radius: 300.0").count());
    assert_eq!(rings(Some((100, [100, 3000]))), rings(None));
    assert!(rings(None) > Some(0));
}
