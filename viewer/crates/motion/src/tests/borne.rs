//! Grounds that something else than the cast sets off.
use super::*;
use ovr_scene::{Course, Pet};

/// Champion 0 stands at the origin, champion 1 800 north of him.
fn plays(spells: Vec<Spell>, change: impl Fn(&mut Segment), f: impl Fn(&Replay, &Options)) {
    let stands = |z: i16| Champion { places: Places::new(&vec![[0, z]; N + 1]), look: Steps::new([(0, 900)]), ..Default::default() };
    let mut segment = Segment { t0: 0, champions: vec![stands(0), stands(800)], casts: vec![north("S", 0, 1000, 0)], ..Default::default() };
    change(&mut segment);
    let player = |c: &str| Player { champion: c.into(), ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![player("A"), player("B")], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default(); 2], ..Default::default() }, None, None, &[segment])).unwrap();
    let (timings, index) = (Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), spells, ..Default::default() }] }, Index::default());
    f(&r, &Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, bare: &[] });
}
fn out(r: &Replay, o: &Options, t: f64, p: [f64; 2]) -> f64 {
    outside(r, o, r.casts(t, 9000).next().unwrap(), t, p).unwrap().round()
}
#[test]
fn a_cone_with_each_of_his_attacks() {
    let a = Area { kind: Kind::Cone, range: vec![400.], angle: Some(60.), lasts: Some(4.), course: Course::Struck, ..Default::default() };
    let blow = |t: Ms| Attack { t, target: Some(1), fired: None, hit: Some(t + 300), stopped: None, slot: None, spell: None };
    plays(
        vec![of_s("s", a)],
        |s| s.champions[0].attacks = vec![blow(2000), blow(7000)],
        |r, o| {
            // towards the one he attacks, not where he looks
            assert_eq!((out(r, o, 2300., [0., 390.]), out(r, o, 2300., [0., 450.])), (0., 50.));
            assert!(out(r, o, 2300., [300., 0.]) > 0.);
            assert_eq!((discs(r, o, 1500., 400.), discs(r, o, 2310., 400.) > 0, discs(r, o, 7310., 400.)), (0, true, 0), "only while it lasts");
        },
    );
}
#[test]
fn the_cast_is_the_first_of_the_blows() {
    let a = Area { kind: Kind::Cone, range: vec![400.], angle: Some(60.), lasts: Some(4.), course: Course::Struck, ..Default::default() };
    plays(
        vec![of_s("s", a)],
        |s| s.casts[0].windup = 250,
        |r, o| {
            // he looks east
            assert_eq!((out(r, o, 1250., [390., 0.]), out(r, o, 1250., [450., 0.])), (0., 50.));
            assert_eq!((discs(r, o, 900., 400.), discs(r, o, 1260., 400.) > 0, discs(r, o, 1700., 400.)), (0, true, 0));
        },
    );
}
#[test]
fn the_part_cast_with_it_says_its_form() {
    let line = |half: f32| Area { kind: Kind::Line, range: vec![1000.], half: vec![half], ..Default::default() };
    let whole = Area { forms: vec!["small".into(), "big".into()], ..line(10.) };
    let with = |part: &'static str| move |s: &mut Segment| s.casts.push(Cast { slot: SLOT_PART, ..north(part, 0, 1000, 0) });
    for (part, half) in [("Small", 50.), ("Big", 100.), ("Other", 10.)] {
        plays(vec![of_s("s", whole.clone()), of_s("small", line(50.)), of_s("big", line(100.))], with(part), |r, o| {
            assert_eq!(out(r, o, 1000., [200., 500.]), 200. - half, "{part}");
        });
    }
}
#[test]
fn its_middle_is_always_so_far_before_him() {
    let a = Area { kind: Kind::Circle, range: vec![700.], radius: vec![300.], ahead: 150., ..Default::default() };
    plays(vec![of_s("s", a)], |_| (), |r, o| assert_eq!((out(r, o, 1000., [0., 460.]), out(r, o, 1000., [0., -160.])), (10., 10.)));
}
#[test]
fn lines_beside_the_one_to_the_aim() {
    let a = Area { kind: Kind::Line, range: vec![1000.], half: vec![50.], fan: vec![0.5], ..Default::default() };
    let at = |by: f64| [by.sin() * 800., by.cos() * 800.];
    plays(
        vec![of_s("s", a)],
        |_| (),
        |r, o| {
            assert_eq!((out(r, o, 1000., at(0.)), out(r, o, 1000., at(0.5))), (0., 0.));
            assert!(out(r, o, 1000., at(-0.5)) > 100. && out(r, o, 1000., at(0.25)) > 100.);
        },
    );
}
#[test]
fn around_where_it_comes_down() {
    let a = Area { kind: Kind::Circle, radius: vec![250.], course: Course::Lands, ..Default::default() };
    let falls = Projectile { by: 0, slot: 0, t: 1500, from: [0, 0], to: [300, 300], speed: 500, end: Some(2300), spell: "Ball".into() };
    plays(
        vec![of_s("s", Area { kind: Kind::OnSelf, ..Default::default() }), of_s("ball", a)],
        |s| s.projectiles = vec![falls.clone()],
        |r, o| {
            assert_eq!((discs(r, o, 1400., 250.), discs(r, o, 1600., 250.) > 0, discs(r, o, 2310., 250.) > 0, discs(r, o, 2700., 250.)), (0, true, true, 0));
            assert_eq!(out(r, o, 2300., [300., 580.]), 30.);
        },
    );
}
#[test]
fn a_trap_goes_off_only_with_a_hit() {
    let pet = Pet { name: "trap".into(), radius: vec![350.], ..Pet::default() };
    let a = Area { kind: Kind::Circle, radius: vec![90.], course: Course::Trap, pet: Some(pet), ..Default::default() };
    let lies = |s: &mut Segment| {
        s.units = vec![Unit {
            id: 0x4000_0001,
            kind: UnitKind::Caster,
            team: Team::Blue,
            name: Some("Trap".into()),
            owner: Some(0),
            born: 100,
            gone: Some(9000),
            killer: None,
            legs: vec![Leg { t: 100, speed: 0, path: vec![[0, 700]], dash: false }],
            hp: Steps::default(),
            hp_max: Steps::default(),
            strikes: Marks::default(),
            starts: Marks::default(),
            slots: vec![],
            windups: vec![],
            walked: 0,
            seen: [vec![], vec![]],
        }]
    };
    let hurts = |s: &mut Segment| {
        lies(s);
        s.champions[0].dealt = vec![Dealt { t: 9000, to: 1, spell: Some("S".into()) }];
    };
    plays(vec![of_s("s", a.clone())], hurts, |r, o| assert_eq!((discs(r, o, 8900., 350.), discs(r, o, 9050., 350.) > 0), (0, true)));
    plays(vec![of_s("s", a)], lies, |r, o| assert_eq!(discs(r, o, 9050., 350.), 0, "it ran out"));
}
