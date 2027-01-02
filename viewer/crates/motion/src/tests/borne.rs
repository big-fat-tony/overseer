//! Grounds that something else than the cast sets off.
use super::*;
use ovr_scene::{Course, Pet};

/// Champion 0 stands at the origin, champion 1 800 north of him.
fn plays(spells: Vec<Spell>, change: impl Fn(&mut Segment), f: impl for<'a> Fn(&'a Replay, &Options<'a>)) {
    let stands = |z: i16| Champion { places: Places::new(&vec![[0, z]; N + 1]), look: Steps::new([(0, 900)]), ..Default::default() };
    let mut segment = Segment { t0: 0, champions: vec![stands(0), stands(800)], casts: vec![north("S", 0, 1000, 0)], ..Default::default() };
    change(&mut segment);
    let player = |c: &str| Player { champion: c.into(), ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![player("A"), player("B")], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default(); 2], ..Default::default() }, None, None, &[segment])).unwrap();
    let (timings, index) = (Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), spells, ..Default::default() }], ..Default::default() }, Index::default());
    f(&r, &Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false });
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
fn a_blow_lands_with_its_own_damage() {
    let a = Area { kind: Kind::Cone, range: vec![400.], angle: Some(60.), lasts: Some(4.), course: Course::Struck, ..Default::default() };
    // something else of his hurt that one 150 ms before the blow
    let early = Attack { t: 2000, target: Some(1), fired: None, hit: Some(2150), stopped: None, slot: None, spell: None };
    let hurts = |s: &mut Segment| {
        s.champions[0].attacks = vec![early.clone()];
        s.champions[0].dealt = vec![Dealt { t: 2300, to: 1, spell: Some("S".into()) }];
    };
    plays(vec![of_s("s", a)], hurts, |r, o| assert_eq!((out(r, o, 2300., [0., 390.]), discs(r, o, 2590., 400.) > 0, discs(r, o, 2610., 400.)), (0., true, 0)));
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
        let flies = |half: f32| Area { speed: Some(1000.), ..line(half) };
        plays(vec![of_s("s", Area { speed: Some(1000.), ..whole.clone() }), of_s("small", flies(50.)), of_s("big", flies(100.))], with(part), |r, o| {
            let shot = crate::effects::shots(r, 1300., o, &|_| true).remove(0);
            assert_eq!(shot.spell, if part == "Other" { "s".into() } else { part.to_lowercase() }, "it looks like that part");
        });
    }
}
#[test]
fn its_middle_is_so_far_beyond_the_aim() {
    let a = Area { kind: Kind::Circle, radius: vec![300.], ahead: 150., ..Default::default() };
    plays(vec![of_s("s", a.clone())], |_| (), |r, o| assert_eq!((out(r, o, 1000., [0., 460.]), out(r, o, 1000., [0., -160.])), (10., 10.)));
    // as far as the aim is, and 200 at most
    let a = Area { range: vec![200.], ..a };
    let near = |s: &mut Segment| s.casts[0].aim = Some([0, 120]);
    plays(vec![of_s("s", a.clone())], |_| (), |r, o| assert_eq!(out(r, o, 1000., [0., 660.]), 10.));
    plays(vec![of_s("s", a)], near, |r, o| assert_eq!(out(r, o, 1000., [0., 580.]), 10.));
}
/// A thing of champion 0 that lies at (0, 700), or goes on from there.
pub(super) fn thing(name: &str, born: Ms, gone: Option<Ms>, more: Vec<Leg>) -> Unit {
    Unit {
        id: 0x4000_0001,
        kind: UnitKind::Caster,
        team: Team::Blue,
        name: Some(name.into()),
        owner: Some(0),
        born,
        gone,
        killer: None,
        legs: std::iter::once(Leg { t: born, speed: 0, path: vec![[0, 700]], dash: false }).chain(more).collect(),
        hp: Steps::default(),
        hp_max: Steps::default(),
        strikes: Marks::default(),
        starts: Marks::default(),
        slots: vec![],
        windups: vec![],
        walked: 0,
        seen: [vec![], vec![]],
    }
}
/// He leaps up 500 ms after his cast at 1000, and comes down 600 east of where he was at 2200.
fn leaps(s: &mut Segment) {
    s.champions[0].places = Places::new(&(0..=N as i16).map(|i| [(i - 18).clamp(0, 4) * 150, 0]).collect::<Vec<_>>());
    s.champions[0].dashes = vec![(1500, 1800, false), (1810, 2200, false), (2600, 2700, false)];
}
#[test]
fn around_where_he_comes_down_later() {
    let a = Area { kind: Kind::Around, radius: vec![250.], course: Course::Comes, ..Default::default() };
    plays(vec![of_s("s", a.clone())], leaps, |r, o| {
        assert_eq!((discs(r, o, 1400., 250.), discs(r, o, 1600., 250.) > 0, discs(r, o, 2210., 250.) > 0, discs(r, o, 2510., 250.)), (0, true, true, 0));
        assert_eq!((out(r, o, 2200., [600., 260.]), out(r, o, 1600., [600., 260.])), (10., 10.));
    });
    // he hangs in the air for a while, and somebody is hurt sooner than usual
    let hangs = |s: &mut Segment| {
        leaps(s);
        s.champions[1].places = Places::new(&vec![[600, 100]; N + 1]);
        s.champions[0].dealt = vec![Dealt { t: 2500, to: 1, spell: Some("S".into()) }];
    };
    let late = Area { delay: Some(0.5), ..a };
    plays(vec![of_s("s", late.clone())], hangs, |r, o| assert_eq!((discs(r, o, 2700., 250.) > 0, discs(r, o, 2810., 250.)), (true, 0)));
    // used again before: then it does not come
    let again = |s: &mut Segment| {
        leaps(s);
        s.casts.push(north("S", 0, 1900, 0));
    };
    plays(vec![of_s("s", late)], again, |r, o| assert_eq!(discs(r, o, 2590., 250.), 0));
}
#[test]
fn only_the_next_of_his_attacks() {
    let a = Area { kind: Kind::Around, radius: vec![250.], lasts: Some(4.), course: Course::Strikes, ..Default::default() };
    let blow = |t: Ms| Attack { t, target: Some(1), fired: None, hit: Some(t + 300), stopped: None, slot: None, spell: None };
    plays(
        vec![of_s("s", a)],
        |s| s.champions[0].attacks = vec![blow(2000), blow(3000)],
        |r, o| {
            assert_eq!(out(r, o, 2300., [0., 1060.]), 10.);
            assert_eq!((discs(r, o, 2310., 250.) > 0, discs(r, o, 3310., 250.)), (true, 0));
        },
    );
}
#[test]
fn along_the_ways_of_what_he_sends() {
    let pet = Pet { name: "guard".into(), ..Pet::default() };
    let a = Area { kind: Kind::Line, half: vec![40.], lasts: Some(0.8), course: Course::Sent, pet: Some(pet), ..Default::default() };
    let goes = |s: &mut Segment| {
        let leg = Leg { t: 1000, speed: 1000, path: vec![[0, 700], [500, 700]], dash: true };
        s.units = vec![thing("Guard", 100, None, vec![leg])];
    };
    plays(vec![of_s("s", a.clone())], goes, |r, o| {
        assert_eq!((out(r, o, 1300., [250., 750.]), out(r, o, 1300., [560., 700.])), (10., 60.));
    });
    // it stays where it is
    let stays = |s: &mut Segment| s.units = vec![thing("Guard", 100, None, vec![])];
    plays(vec![of_s("s", a)], stays, |r, o| assert_eq!(outside(r, o, r.casts(1300., 9000).next().unwrap(), 1300., [0., 700.]), None));
}
#[test]
fn a_line_from_what_came_with_the_cast() {
    let pet = Pet { name: "guard".into(), alone: true, ..Pet::default() };
    let a = Area { kind: Kind::Line, range: vec![500.], half: vec![40.], pet: Some(pet), ..Default::default() };
    let comes = |s: &mut Segment| s.units = vec![thing("Guard", 1010, None, vec![])];
    plays(vec![of_s("s", a)], comes, |r, o| assert_eq!((out(r, o, 1300., [0., 400.]), out(r, o, 1300., [0., 1210.])), (300., 10.)));
}
#[test]
fn a_missile_beside_those_the_replay_has() {
    let line = |flies: bool| Area { kind: Kind::Line, range: vec![1000.], half: vec![50.], speed: Some(1000.), flies, ..Default::default() };
    let friend = Projectile { by: 0, slot: 0, t: 1000, from: [600, 0], to: [600, 1000], speed: 1000, end: Some(2000), spell: "Second".into() };
    let two = |s: &mut Segment| {
        s.casts.push(Cast { slot: SLOT_PART, ..north("First", 0, 1000, 0) });
        s.projectiles = vec![friend.clone()];
    };
    plays(vec![of_s("s", line(false)), of_s("first", line(true)), of_s("second", line(true))], two, |r, o| {
        assert_eq!((out(r, o, 1500., [60., 500.]), out(r, o, 1500., [540., 500.]), out(r, o, 1500., [300., 500.])), (10., 10., 250.));
    });
}
#[test]
fn a_leap_in_pieces_is_one() {
    let a = Area { kind: Kind::Dash, half: vec![50.], ..Default::default() };
    let pieces = |s: &mut Segment| {
        s.champions[0].places = Places::new(&(0..=N as i16).map(|i| [0, (i - 10).clamp(0, 4) * 100]).collect::<Vec<_>>());
        s.champions[0].dashes = vec![(1000, 1200, false), (1200, 1400, false)];
    };
    plays(vec![of_s("s", a)], pieces, |r, o| assert_eq!((out(r, o, 1500., [0., 440.]), out(r, o, 1500., [0., 460.])), (0., 10.)));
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
    let lies = |s: &mut Segment| s.units = vec![thing("Trap", 100, Some(9000), vec![])];
    let hurts = |s: &mut Segment| {
        lies(s);
        s.champions[0].dealt = vec![Dealt { t: 9000, to: 1, spell: Some("S".into()) }];
    };
    plays(vec![of_s("s", a.clone())], hurts, |r, o| assert_eq!((discs(r, o, 8900., 350.), discs(r, o, 9050., 350.) > 0), (0, true)));
    plays(vec![of_s("s", a)], lies, |r, o| assert_eq!(discs(r, o, 9050., 350.), 0, "it ran out"));
}
#[test]
fn a_line_with_each_of_his_attacks_and_a_circle_around_whom_he_strikes() {
    let of = |kind| Area { kind, range: vec![1000.], half: vec![150.], radius: vec![300.], lasts: Some(4.), course: Course::Struck, ..Default::default() };
    let blow = Attack { t: 2000, target: Some(1), fired: None, hit: Some(2300), stopped: None, slot: None, spell: None };
    let strikes = |s: &mut Segment| s.champions[0].attacks = vec![blow.clone()];
    plays(vec![of_s("s", of(Kind::Line))], strikes, |r, o| {
        let at = |x, z| out(r, o, 2300., [x, z]);
        assert_eq!((at(140., 990.), at(160., 500.), at(0., 1050.)), (0., 10., 50.), "through him, as far as it goes");
        // what flies on hits the others a little later, while it is still seen
        assert_eq!(out(r, o, 2550., [140., 500.]), 0.);
        assert!(outside(r, o, r.casts(2700., 9000).next().unwrap(), 2700., [0., 500.]).is_none());
    });
    plays(vec![of_s("s", of(Kind::Around))], strikes, |r, o| {
        assert_eq!((out(r, o, 2300., [0., 510.]), out(r, o, 2300., [0., 450.])), (0., 50.));
        assert_eq!((discs(r, o, 1800., 300.), discs(r, o, 2310., 300.) > 0), (0, true));
    });
}
#[test]
fn an_end_that_hits_only_sometimes_is_seen_when_it_hurts() {
    let hurts = |t: Ms, spell: &str| Dealt { t, to: 1, spell: Some(spell.into()) };
    // a leap from 0 to 400; champion 1 stands 400 beyond its end
    let a = Area { kind: Kind::Dash, half: vec![100.], radius: vec![350.], course: Course::Struck, ..Default::default() };
    let leaps = |dealt: Vec<Dealt>| {
        move |s: &mut Segment| {
            s.champions[0].places = Places::new(&(0..=N as i16).map(|i| [0, (i - 10).clamp(0, 4) * 100]).collect::<Vec<_>>());
            s.champions[0].dashes = vec![(1000, 1400, false)];
            s.champions[0].dealt = dealt.clone();
        }
    };
    let seen = |dealt: Vec<Dealt>| {
        let n = std::cell::Cell::new((0, 0));
        plays(vec![of_s("s", a.clone())], leaps(dealt), |r, o| n.set((discs(r, o, 1440., 350.), discs(r, o, 1460., 350.))));
        (n.get().0, n.get().1 > 0)
    };
    assert_eq!(seen(vec![hurts(1450, "S")]), (0, true), "from when it hurts");
    assert_eq!((seen(vec![]), seen(vec![hurts(1450, "X")]), seen(vec![hurts(1600, "S")])), ((0, false), (0, false), (0, false)));
    // a missile that comes down 200 before him
    let a = Area { kind: Kind::Line, range: vec![600.], half: vec![40.], radius: vec![250.], course: Course::Struck, ..Default::default() };
    let mis = Area { kind: Kind::Line, half: vec![40.], flies: true, ..Default::default() };
    let flies = |dealt: Vec<Dealt>| {
        move |s: &mut Segment| {
            s.projectiles = vec![Projectile { by: 0, slot: 0, t: 1000, from: [0, 0], to: [0, 600], speed: 1000, end: Some(1600), spell: "SMis".into() }];
            s.champions[0].dealt = dealt.clone();
        }
    };
    let spells = || vec![of_s("s", a.clone()), of_s("smis", mis.clone())];
    plays(spells(), flies(vec![hurts(1600, "SMis")]), |r, o| {
        assert_eq!((out(r, o, 1600., [0., 800.]), discs(r, o, 1590., 250.), discs(r, o, 1610., 250.) > 0), (0., 0, true));
    });
    plays(spells(), flies(vec![]), |r, o| assert_eq!((out(r, o, 1600., [0., 800.]), discs(r, o, 1610., 250.)), (200., 0)));
}
