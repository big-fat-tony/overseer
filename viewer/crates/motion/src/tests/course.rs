//! Grounds that do not just lie where a spell was cast.
use super::*;
use ovr_scene::{Bend, Course, Pet};

/// Champion 0 walks north from the origin, 30 units each tenth of a second, and looks east from 2.0 s on.
fn walks(area: Area, change: impl Fn(&mut Segment), f: impl Fn(&dyn Fn(f64) -> Vec<Shape>, &dyn Fn(f64, [f64; 2]) -> f64)) {
    let me = Champion {
        places: Places::new(&(0..=N).map(|i| [0, i as i16 * 30]).collect::<Vec<_>>()),
        look: Steps::new([(0, 0), (2000, 900)]),
        ..Default::default()
    };
    let mut segment = Segment { t0: 0, champions: vec![me], casts: vec![north("S", 0, 1000, 0)], ..Default::default() };
    change(&mut segment);
    let mana = Steps::new([(0, 100), (1000, 87), (4000, 87)]);
    let meta = Meta { end: 30_000, players: vec![Player { champion: "A".into(), ..Default::default() }], ..Default::default() };
    let mut r = Replay::default();
    segment.champions[0].mana = mana;
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default()], ..Default::default() }, None, None, &[segment])).unwrap();
    let timings = Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), spells: vec![of_s("s", area)], ..Default::default() }], ..Default::default() };
    let index = Index::default();
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    let c = r.casts(1000., 500).next().unwrap();
    f(&|t| stage(&r, t, &o).shapes.into_iter().map(|d| d.shape).collect(), &|t, p| outside(&r, &o, c, t, p).unwrap().round());
}
/// Middles of the areas with this radius, whole numbers.
fn round(v: &[Shape], size: f32) -> Vec<[i32; 2]> {
    let one = |s: &Shape| match s {
        Shape::Disc { at, radius, inner: 0., .. } if *radius == size => Some(at.map(|x| x.round() as i32)),
        _ => None,
    };
    let mut v: Vec<_> = v.iter().filter_map(one).collect();
    v.sort();
    v.dedup();
    v
}
#[test]
fn a_cone_goes_and_turns_with_him() {
    let a = |course| Area { kind: Kind::Cone, range: vec![600.], angle: Some(30.), lasts: Some(4.), at_once: true, course, ..Default::default() };
    walks(
        a(Course::Faced),
        |_| (),
        |shapes, out| {
            assert_eq!((out(1500., [0., 900.]), out(3000., [500., 900.])), (0., 0.));
            assert!(out(3000., [0., 1300.]) > 100., "he looks east by now");
            assert_eq!((round(&shapes(3000.), 600.), round(&shapes(5100.), 600.)), (vec![[0, 900]], vec![]));
        },
    );
    walks(
        a(Course::Carried),
        |s| s.casts[0].until = Some(3500),
        |shapes, out| {
            assert_eq!(out(3000., [0., 1300.]), 0., "the way it was cast");
            assert_eq!((round(&shapes(3400.), 600.), round(&shapes(3600.), 600.)), (vec![[0, 1020]], vec![]), "until he stops");
        },
    );
}
#[test]
fn a_trail_lies_where_he_walked_until_he_puts_it_off() {
    let a = Area { kind: Kind::Line, half: vec![100.], lasts: Some(2.), course: Course::Walked, ..Default::default() };
    let again = |s: &mut Segment| s.casts.push(north("S", 0, 5000, 0));
    walks(a, again, |shapes, out| {
        // on at 300; at 4 s the ground from 2 s on is there
        assert_eq!((out(2000., [0., 310.]), out(4000., [0., 600.]), out(4000., [0., 400.])), (0., 0., 100.));
        assert_eq!((out(4000., [150., 900.]), out(6000., [0., 1700.])), (50., 100.), "nothing after it was put off");
        let bands = |t: f64| shapes(t).iter().filter(|s| matches!(s, Shape::Piece { .. })).count();
        assert!(bands(6900.) > 0 && bands(7100.) == 0, "the second cast costs nothing: it lays nothing");
    });
}
#[test]
fn around_his_shadows_or_his_ball() {
    let unit = |id: u32, born: Ms, gone: Option<Ms>, at: Point| Unit {
        id: 0x4000_0000 + id,
        kind: UnitKind::Caster,
        team: Team::Blue,
        name: Some("Thing".into()),
        owner: Some(0),
        born,
        gone,
        killer: None,
        legs: vec![Leg { t: born, speed: 0, path: vec![at], dash: false }],
        hp: Steps::default(),
        hp_max: Steps::default(),
        strikes: Marks::default(),
        starts: Marks::default(),
        slots: vec![],
        windups: vec![],
        walked: 0,
        seen: [vec![], vec![]],
    };
    let a = |alone, radius| {
        let pet = Pet { name: "thing".into(), alone, radius, carriers: vec!["flies".into()], ..Pet::default() };
        Area { kind: Kind::Around, radius: vec![300.], pet: Some(pet), ..Default::default() }
    };
    let two = |s: &mut Segment| s.units = vec![unit(1, 100, None, [1000, 0]), unit(2, 500, None, [2000, 0])];
    walks(a(false, vec![200.]), two, |shapes, out| {
        let v = shapes(1010.);
        assert_eq!((round(&v, 300.).len(), round(&v, 200.)), (1, vec![[1000, 0], [2000, 0]]));
        assert_eq!(out(1000., [2250., 0.]), 50.);
    });
    // there is only one ball: where it is now, not where it lay; and without any he has it
    walks(a(true, vec![]), two, |shapes, _| assert_eq!(round(&shapes(1010.), 300.), [[2000, 0]]));
    walks(a(true, vec![]), |s| s.units = vec![unit(1, 100, Some(900), [1000, 0])], |shapes, _| assert_eq!(round(&shapes(1010.), 300.).len(), 1));
    walks(a(true, vec![]), |s| s.units = vec![unit(1, 100, Some(900), [1000, 0])], |_, out| assert_eq!(out(1000., [0., 650.]), 50.));
}
#[test]
fn what_flies_in_a_bow_hits_along_it() {
    let bend = Some(Bend { side: [1.6, -1.2], apart: [0.; 2] });
    let a = Area { kind: Kind::Circle, range: vec![1000.], radius: vec![100.], half: vec![70.], bend, ..Default::default() };
    let still = |s: &mut Segment| s.champions[0].places = Places::new(&vec![[0, 0]; N + 1]);
    walks(a, still, |_, out| {
        // a thousand to the north, 350 to the right in its middle
        assert_eq!((out(1000., [350., 500.]), out(1000., [0., 1000.])), (0., 0.));
        assert!(out(1000., [0., 500.]) > 150. && out(1000., [-350., 500.]) > 500.);
    });
}
#[test]
fn before_and_behind_him() {
    let a = Area { kind: Kind::Line, range: vec![500.], half: vec![100.], course: Course::Both, ..Default::default() };
    walks(a, |_| (), |_, out| assert_eq!((out(1000., [0., 790.]), out(1000., [0., -190.]), out(1000., [0., -300.])), (0., 0., 100.)));
}
#[test]
fn what_is_held_goes_off_when_it_is_let_go() {
    let a = Area { kind: Kind::Around, radius: vec![350.], charged: true, ..Default::default() };
    walks(
        a,
        |s| s.casts[0].until = Some(3000),
        |shapes, _| {
            assert_eq!((round(&shapes(2900.), 350.).len(), round(&shapes(3010.), 350.).len(), round(&shapes(3400.), 350.).len()), (0, 1, 0));
        },
    );
    // a leap a while after it: hits along its way, and not before it
    let a = Area { kind: Kind::Dash, half: vec![55.], charged: true, ..Default::default() };
    let leaps = |s: &mut Segment| s.champions[0].dashes = vec![(3000, 3500, false)];
    walks(a, leaps, |shapes, out| {
        assert_eq!((out(3100., [0., 1000.]), out(3100., [105., 1000.])), (0., 50.));
        let bands = |t: f64| shapes(t).iter().filter(|s| matches!(s, Shape::Band { half: 55., .. })).count();
        assert!(bands(2900.) == 0 && bands(3200.) > 0);
    });
}
#[test]
fn a_trail_has_a_gap_where_he_blinked() {
    let a = Area { kind: Kind::Line, half: vec![100.], lasts: Some(5.), course: Course::Walked, ..Default::default() };
    // on at 1.0 s; at 3.0 s he is 400 further on, as with Flash
    let blinks = |s: &mut Segment| {
        let at = |i: usize| i as i16 * 30 + if i >= 30 { 400 } else { 0 };
        s.champions[0].places = Places::new(&(0..=N).map(|i| [0, at(i)]).collect::<Vec<_>>());
    };
    walks(a, blinks, |_, out| {
        assert_eq!((out(4000., [0., 1400.]), out(4000., [0., 600.])), (0., 0.), "after it and before it");
        assert_eq!(out(4000., [0., 1070.]), 100., "none where he never walked: he left at 870");
    });
}
#[test]
fn a_trail_goes_on_however_long_it_is_on() {
    let a = Area { kind: Kind::Line, half: vec![100.], lasts: Some(2.), course: Course::Walked, ..Default::default() };
    let me = |k: usize| Champion {
        places: Places::new(&(0..=N).map(|i| [0, ((k * N + i) * 10) as i16]).collect::<Vec<_>>()),
        mana: Steps::new([(0, 100), (1000, 87)]),
        ..Default::default()
    };
    let part = |k: usize| Segment {
        t0: (k * N) as Ms * 100,
        champions: vec![me(k)],
        casts: if k == 0 { vec![north("S", 0, 1000, 0)] } else { vec![] },
        ..Default::default()
    };
    let meta = Meta { end: 90_000, players: vec![Player { champion: "A".into(), ..Default::default() }], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default()], ..Default::default() }, None, None, &[part(0), part(1), part(2)])).unwrap();
    let timings = Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), spells: vec![of_s("s", a)], ..Default::default() }], ..Default::default() };
    let index = Index::default();
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    let there = [5000., 25_000., 32_000., 40_000., 70_000.].map(|t| stage(&r, t, &o).shapes.iter().any(|d| matches!(d.shape, Shape::Piece { .. })));
    assert_eq!(there, [true; 5]);
}
/// What a spell around its caster draws after 1.0 s: how strong its ground is at the most, 0 for none, and how many lines it has.
fn ground_and_lines(radius: f32, hurt: bool, t: f64) -> (f32, usize) {
    let a = Area { kind: Kind::Around, radius: vec![radius], at_once: true, ..Default::default() };
    let dealt = Dealt { t: 1000, to: 1, spell: Some("S".into()) };
    let v = drawn_colours(a, |_, _| (), Vec::from_iter(hurt.then_some(dealt)), t);
    let ground = |d: &Drawn| matches!(d.shape, Shape::Disc { radius: r, inner: 0., .. } if r > 100.).then_some(d.colour[3]);
    let line = |d: &&Drawn| matches!(d.shape, Shape::Disc { radius: r, inner, .. } if r == radius && inner > 0.9);
    (v.iter().filter_map(ground).fold(0., f32::max), v.iter().filter(line).count())
}
#[test]
fn what_would_fill_the_view_has_only_its_line() {
    let (near, large) = (ground_and_lines(500., false, 1010.), ground_and_lines(1650., false, 1010.));
    assert!(near.0 > 0.3 && near.1 == 1, "{near:?}");
    assert_eq!((large, ground_and_lines(1650., true, 1010.)), ((0., 1), (0., 1)));
    let hurt = ground_and_lines(900., true, 1010.);
    assert!(hurt.0 > 0. && hurt.0 <= 0.1 && hurt.1 == 1, "{hurt:?}");
    assert_eq!(ground_and_lines(25000., false, 1010.), (0., 0), "anywhere on the map is no area");
}
#[test]
fn a_large_ground_that_stays_is_faint_as_long_as_it_lies_there() {
    let at = |radius: f32, t: f64| {
        let a = Area { kind: Kind::Around, radius: vec![radius], at_once: true, lasts: Some(8.), ..Default::default() };
        let ground = |d: &Drawn| matches!(d.shape, Shape::Disc { radius: r, inner: 0., .. } if r > 100.).then_some(d.colour[3]);
        drawn_colours(a, |_, _| (), vec![], t).iter().filter_map(ground).fold(0., f32::max)
    };
    assert!([1010., 5000., 8500.].iter().all(|t| at(750., *t) > 0. && at(750., *t) <= 0.1), "nobody has to be hurt");
    assert_eq!((at(750., 9500.), at(1650., 5000.)), (0., 0.), "it is over, and what only shows who is there");
}
#[test]
fn the_same_ground_on_the_same_spot_is_drawn_once() {
    // (the hit of the second press belongs to both)
    let a = || Area { kind: Kind::Around, radius: vec![500.], at_once: true, ..Default::default() };
    leaps_and_casts(vec![of_s("s", a())], vec![north("S", 0, 3000, 0), north("S", 0, 3000, 0)], vec![], |r, o| {
        let v = stage(r, 3010., o).shapes;
        assert_eq!(v.iter().filter(|d| matches!(d.shape, Shape::Disc { radius: 500., inner: 0., .. })).count(), 1);
    });
}
#[test]
fn whom_a_large_ground_hits_has_a_ring() {
    // champion 1 stands 800 away
    let rings = |radius: f32, hurt: bool| {
        let a = Area { kind: Kind::Around, radius: vec![radius], at_once: true, ..Default::default() };
        let dealt = Dealt { t: 1000, to: 1, spell: Some("S".into()) };
        let v = drawn_with(a, |_, _| (), Vec::from_iter(hurt.then_some(dealt)), 1010.);
        v.iter().filter(|s| matches!(s, Shape::Disc { at: [0., 800.], radius, .. } if *radius < 100.)).count()
    };
    assert_eq!([rings(1000., true), rings(1000., false), rings(740., true)], [1, 0, 1]);
}
