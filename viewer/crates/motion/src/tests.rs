use crate::*;
use ovr_player::format::*;
use ovr_scene::stage::{Actor, Shape};
use ovr_scene::{name_hash, Area, Kind, Spell, Stops, Strike, Timing};

const N: usize = (SEGMENT_MS / PLACE_MS) as usize;

/// A made-up game of two segments. Champion 0 stands and shoots champion 1 at 1.0 s, casts at 4.0 s, walks east from 6.0 s to 50 s with a dash at
/// 8.0 s, a cast that is broken off at 10.1 s, and dies at 50 s for 5 s. A minion walks, strikes and dies. A turret shoots.
fn game() -> Replay {
    let x = |i: usize| -> i16 {
        let on_foot = |from: usize, to: usize| (i.clamp(from, to) - from) as i16 * 30;
        (on_foot(60, 80) + (i.clamp(80, 83) - 80) as i16 * 150 + on_foot(83, 100) + on_foot(105, 500)).min(30_000)
    };
    let casts = |by: u8| Cast {
        by,
        slot: 0,
        t: 4000,
        aim: Some([0, 1000]),
        target: None,
        stopped: false,
        spell: "TestQ".into(),
        windup: 500,
        total: 1000,
        until: None,
    };
    let segment = |k: usize| {
        let t0 = k as Ms * SEGMENT_MS;
        let places: Vec<Point> = (0..=N).map(|i| [x(k * N + i), 0]).collect();
        let shooter = Champion {
            places: Places::new(&places),
            look: Steps::new(if k == 0 { vec![(0, 1800), (1000, 0), (4000, 0), (6000, 900)] } else { vec![(27_000, 900)] }),
            attack_speed: Steps::new([(0, 100)]),
            attacks: if k == 0 {
                vec![Attack { t: 1000, target: Some(1), fired: Some(1400), hit: Some(1900), stopped: None, slot: None, spell: None }]
            } else {
                vec![]
            },
            dashes: if k == 0 { vec![(8000, 8300, false)] } else { vec![] },
            control: if k == 0 { vec![(20_000, 21_000, "stun".into())] } else { vec![] },
            walked: if k == 0 { 0 } else { x(N) as u32 },
            ..Default::default()
        };
        let other = Champion { places: Places::new(&vec![[0, 800]; N + 1]), look: Steps::new([(0, 1800)]), ..Default::default() };
        let minion = Unit {
            id: 0x4000_1000,
            kind: UnitKind::Caster,
            team: Team::Red,
            name: None,
            owner: None,
            born: 100,
            gone: Some(20_000),
            killer: None,
            legs: vec![Leg { t: 100, speed: 300, path: vec![[0, 3000], [0, 0]], dash: false }],
            hp: Steps::default(),
            hp_max: Steps::default(),
            strikes: Marks::new([(15_000, 0)]),
            starts: Marks::default(),
            slots: vec![],
            windups: vec![],
            walked: 0,
            seen: [vec![], vec![]],
        };
        let mut broken = Cast { t: 10_000, windup: 500, stopped: true, until: Some(10_100), ..casts(0) };
        broken.aim = Some([30_000, 0]);
        Segment {
            t0,
            champions: vec![shooter, other],
            units: if k == 0 { vec![minion] } else { vec![] },
            casts: if k == 0 { vec![casts(0), broken] } else { vec![] },
            ..Default::default()
        }
    };
    let player = |c: &str, skin| Player { champion: c.into(), skin, ..Default::default() };
    let meta = Meta { end: 60_000, players: vec![player("Test", Some(3)), player("Other", None)], ..Default::default() };
    let turret = Building {
        id: 0x4000_2000,
        team: Team::Blue,
        kind: BuildingKind::Outer,
        lane: Lane::Mid,
        at: [5000, 5000],
        hp: Steps::default(),
        hp_max: None,
        standing: vec![(40_000, false)],
        target: vec![],
        strikes: Marks::new([(30_000, 0)]),
        starts: Marks::default(),
        windups: vec![],
    };
    let tables = Tables {
        players: vec![PlayerTable { dead: vec![(50_000, Some(55_000))], ..Default::default() }, PlayerTable::default()],
        buildings: vec![turret],
        ..Default::default()
    };
    let mut r = Replay::default();
    r.push(&write(&meta, &tables, None, None, &[segment(0), segment(1)])).unwrap();
    r.finish().unwrap();
    r
}
fn timings() -> Timings {
    let strike = |clip: &str, missile| Strike { spell: "a".into(), clip: clip.into(), cast: 0.25, total: 1.25, missile };
    let mut clips: Vec<_> = [("Attack1", 1.25), ("Run", 1.), ("Idle1", 4.), ("Death", 2.), ("Spell1", 1.), ("Stunned", 1.), ("Respawn", 1.), ("Dash", 0.3)]
        .iter()
        .map(|c| (name_hash(c.0), c.1))
        .collect();
    clips.sort_by_key(|c| c.0);
    let one = |name: &str| Timing {
        name: name.into(),
        speed: 300.,
        attack_speed: 0.8,
        attack_ratio: 0.8,
        attacks: vec![strike("Attack1", Some(1000.))],
        spells: vec![Spell { name: "testq".into(), clip: "Spell1".into(), cast: Some(0.25), total: Some(1.), ..Default::default() }],
        clips: clips.clone(),
        paces: vec![(name_hash("Run"), 300.)],
        ..Default::default()
    };
    Timings { patch: String::new(), characters: vec![one("sru_chaosminionranged"), one("test"), one("turret")] }
}
fn with(f: impl Fn(&dyn Fn(f64) -> Stage)) {
    let (r, timings, index) = (game(), timings(), Index::default());
    let things = [Thing { model: "unit/turret".into(), name: "T".into(), at: [5010., 7., 5000.], turn: 0., scale: 1. }];
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &things, ground: &|_, _| 0., view: None, follow: None };
    f(&|t| stage(&r, t, &o));
}
fn who(s: &Stage, id: u32) -> &Actor {
    s.actors.iter().find(|a| a.id == id).unwrap()
}
fn plays(a: &Actor, clip: &str) -> bool {
    a.now.clips.first() == Some(&name_hash(clip))
}

#[test]
fn a_jump_shows_what_playing_shows() {
    let (r, timings, index) = (game(), timings(), Index::default());
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None };
    let forward: Vec<Stage> = (0..3750).map(|i| stage(&r, i as f64 * 16., &o)).collect();
    let fresh = game();
    for i in (0..3750).rev().step_by(37) {
        assert!(stage(&fresh, i as f64 * 16., &o) == forward[i], "at {} ms", i * 16);
    }
}
#[test]
fn a_shot_leaves_when_the_arm_is_there() {
    with(|at| {
        // drawn: after 0.25 s; in the game: after 0.4 s
        let act = |t| who(&at(t), 0).now.clone();
        assert!(plays(who(&at(1200.), 0), "Attack1"));
        assert!((act(1200.).t - 0.125).abs() < 1e-3 && (act(1400.).t - 0.25).abs() < 1e-3, "{:?}", act(1400.));
        assert!((act(1500.).t - 0.35).abs() < 1e-3, "then on as fast as its attack speed says");
        let bolts = |t| at(t).shapes.len();
        assert_eq!((bolts(1390.), bolts(1410.), bolts(1890.), bolts(1910.)), (0, 1, 1, 0));
        let Shape::Bolt { at, .. } = at(1650.).shapes[0].shape else { panic!() };
        assert!((at[2] - 400.).abs() < 2., "half the way at half the time");
    });
}
#[test]
fn turns_the_short_way_and_takes_time() {
    with(|at| {
        let turn = |t| (who(&at(t), 0).turn.to_degrees()).rem_euclid(360.);
        assert!((turn(999.) - 180.).abs() < 0.1 && (turn(1400.) - 0.).abs() < 0.1);
        let half = turn(1090.);
        assert!((half - 90.).abs() < 1. || (half - 270.).abs() < 1., "{half}");
        assert!((turned(350., 10., 1000.) - 370.).abs() < 1e-9 && (turned(10., 350., 5.) - 5.).abs() < 1e-9);
    });
}
#[test]
fn casts_dashes_and_what_breaks_them() {
    with(|at| {
        let a = |t| who(&at(t), 0).clone();
        assert!(plays(&a(4200.), "Spell1") && (a(4500.).now.t - 0.25).abs() < 1e-3);
        assert!(plays(&a(7000.), "Run") && plays(&a(8100.), "Dash") && plays(&a(8400.), "Run"));
        assert!(plays(&a(10_050.), "Spell1") && !plays(&a(10_110.), "Spell1"), "broken off");
        let (_, k) = a(10_130.).before.expect("the spell still fades out");
        assert!(k > 0. && k < 1. && a(10_400.).before.is_none());
        assert!(plays(&a(20_500.), "Stunned"));
    });
}
#[test]
fn feet_go_as_far_as_the_body() {
    with(|at| {
        let phase = |t| who(&at(t), 0).now.t;
        assert!((phase(26_000.) - phase(25_000.) - 1.).abs() < 1e-3, "300 units a second, drawn for 300");
        assert!((phase(30_050.) - phase(29_950.) - 0.1).abs() < 1e-3, "over the border of two segments");
        assert_eq!(who(&at(25_000.), 0).speed, Some(300.));
    });
}
#[test]
fn dies_stays_and_comes_back() {
    with(|at| {
        let a = |t| who(&at(t), 0).clone();
        assert!(plays(&a(49_990.), "Run") && plays(&a(50_010.), "Death"));
        assert_eq!((a(54_000.).at, a(54_000.).now.t), (a(50_000.).at, 4.));
        assert!(plays(&a(55_100.), "Respawn") && plays(&a(57_000.), "Idle1"));
        assert_eq!((a(100.).model.as_str(), a(100.).height), ("champion/test_3", None));
    });
}
#[test]
fn a_minion_strikes_falls_and_fades() {
    with(|at| {
        let m = |t: f64| at(t).actors.iter().find(|a| a.id == 0x4000_1000).cloned();
        assert!(m(50.).is_none() && plays(&m(1000.).unwrap(), "Run"));
        assert!((m(1000.).unwrap().turn.to_degrees().abs() - 180.).abs() < 0.1, "south");
        // it hits at 15 s, and its shot is under way for as long as we let one be, 1.5 s; the arm goes up 0.25 s before
        assert!(plays(&m(13_200.).unwrap(), "Idle1") && plays(&m(13_300.).unwrap(), "Attack1"));
        assert!((m(13_500.).unwrap().now.t - 0.25).abs() < 1e-3 && at(14_000.).shapes.len() == 1);
        assert!(m(19_000.).unwrap().alpha == 1. && plays(&m(20_100.).unwrap(), "Death"));
        assert!(m(23_900.).unwrap().alpha < 0.5 && m(24_100.).is_none());
    });
}
#[test]
fn a_turret_shoots_and_falls() {
    with(|at| {
        let b = |t| who(&at(t), 0x4000_2000).clone();
        assert_eq!((b(1000.).model.as_str(), b(1000.).height, b(1000.).at), ("unit/turret", Some(7.), [5010., 5000.]));
        assert!(!at(29_900.).shapes.is_empty() && at(30_010.).shapes.is_empty());
        assert!(plays(&b(39_000.), "Idle1") && plays(&b(41_000.), "Death"));
    });
}
#[test]
fn only_what_a_team_sees() {
    let (r, timings, index) = (game(), timings(), Index::default());
    let seen = |view| {
        stage(&r, 1000., &Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None }).actors.len()
    };
    // both champions are blue, nobody ever saw the red minion
    assert_eq!((seen(None), seen(Some(Team::Blue)), seen(Some(Team::Red))), (3, 2, 1));
}

/// Champion 0 at the origin casts one spell north at 1.0 s that goes off at 1.5 s; champion 1 stands 800 north. The flat shapes at a time.
fn drawn(area: Area, change: impl Fn(&mut Cast, &mut Vec<Projectile>), t: f64) -> Vec<Shape> {
    drawn_with(area, change, vec![], t)
}
/// `dealt`: the damage champion 0 did.
fn drawn_with(area: Area, change: impl Fn(&mut Cast, &mut Vec<Projectile>), dealt: Vec<Dealt>, t: f64) -> Vec<Shape> {
    let mut c = Cast { by: 0, slot: 0, t: 1000, aim: Some([0, 5000]), target: None, stopped: false, spell: "S".into(), windup: 500, total: 500, until: None };
    let mut projectiles = vec![];
    change(&mut c, &mut projectiles);
    let stands = |z: i16| Champion { places: Places::new(&vec![[0, z]; N + 1]), ..Default::default() };
    let segment = Segment { t0: 0, champions: vec![Champion { dealt, ..stands(0) }, stands(800)], casts: vec![c], projectiles, ..Default::default() };
    let player = |c: &str| Player { champion: c.into(), ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![player("A"), player("B")], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default(); 2], ..Default::default() }, None, None, &[segment])).unwrap();
    let one = |name: &str, area: Area| Spell { name: name.into(), root: "s".into(), slot: Some(0), area, ..Default::default() };
    let missile = Area { kind: Kind::Line, half: vec![60.], flies: true, ..Default::default() };
    let a = Timing { name: "a".into(), spells: vec![one("s", area), one("smis", missile)], ..Default::default() };
    let (timings, index) = (Timings { patch: String::new(), characters: vec![a] }, Index::default());
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None };
    stage(&r, t, &o).shapes.into_iter().map(|d| d.shape).collect()
}
/// (how far it reaches from its start, half) of the widest band.
fn lane(v: &[Shape]) -> Option<(f32, f32)> {
    let bands = v.iter().filter_map(|s| if let Shape::Band { from, to, half } = s { Some(((to[0] - from[0]).hypot(to[1] - from[1]), *half)) } else { None });
    bands.max_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)))
}
#[test]
fn a_circle_fills_flashes_and_goes() {
    let a = || Area { kind: Kind::Circle, range: vec![900.], radius: vec![250.], ..Default::default() };
    let disc = |t| {
        let v = drawn(a(), |_, _| (), t);
        v.iter().filter_map(|s| if let Shape::Disc { at, radius, inner: 0., .. } = s { Some((*at, radius.round())) } else { None }).next()
    };
    assert_eq!((disc(990.), disc(1250.)), (None, Some(([0., 900.], 125.))), "as far as its range, half filled");
    assert_eq!((disc(1510.), disc(1900.)), (Some(([0., 900.], 250.)), None));
    assert!(drawn(a(), |c, _| (c.stopped, c.until) = (true, Some(1200)), 1300.).is_empty(), "broken off");
    let late = Area { delay: Some(0.5), lasts: Some(2.), ..a() };
    assert!([1900., 3900.].iter().all(|t| !drawn(late.clone(), |_, _| (), *t).is_empty()) && drawn(late, |_, _| (), 4100.).is_empty());
}
#[test]
fn a_lane_is_the_way_of_its_missile() {
    let a = || Area { kind: Kind::Line, range: vec![1000.], half: vec![60.], ..Default::default() };
    let shot = |_: &mut Cast, v: &mut Vec<Projectile>| {
        v.push(Projectile { by: 0, slot: 0, t: 1500, from: [0, 0], to: [0, 1200], speed: 1200, end: Some(2500), spell: "SMis".into() })
    };
    assert_eq!(lane(&drawn(a(), |_, _| (), 1490.)).map(|l| l.0.round()), Some(980.), "to its range");
    assert_eq!(lane(&drawn(a(), shot, 1490.)).map(|l| l.0.round()), Some(1176.), "as its missile will fly");
    let bolt = |v: Vec<Shape>| v.iter().find_map(|s| if let Shape::Bolt { at, .. } = s { Some(at[2].round()) } else { None });
    assert_eq!(bolt(drawn(a(), shot, 2000.)), Some(600.));
    // no missile in the replay: as fast as the data says, to its range or on and on
    let fast = |range| Area { speed: Some(1000.), range, ..a() };
    assert_eq!(bolt(drawn(fast(vec![1000.]), |_, _| (), 2000.)), Some(500.));
    assert_eq!((bolt(drawn(fast(vec![1000.]), |_, _| (), 2600.)), bolt(drawn(fast(vec![]), |_, _| (), 3500.))), (None, Some(2000.)));
}
#[test]
fn a_shot_ends_at_the_first_it_hits() {
    let a = |stops| Area { kind: Kind::Line, range: vec![2000.], half: vec![60.], speed: Some(1000.), stops, ..Default::default() };
    let hit = |t, to, spell: Option<&str>| Dealt { t, to, spell: spell.map(String::from) };
    let flies = |stops, dealt: &[Dealt], t| drawn_with(a(stops), |_, _| (), dealt.to_vec(), t).iter().any(|s| matches!(s, Shape::Bolt { .. }));
    // it leaves at 1500, and champion 1 is 800 away
    let v = [hit(2200, 1, Some("SMis"))];
    assert_eq!([2190., 2200., 3000.].map(|t| flies(Stops::AtFirst, &v, t)), [true, false, false]);
    assert!([Stops::Never, Stops::Unknown].iter().all(|s| flies(*s, &v, 3000.)), "it goes on");
    // another spell, the wrong moment, and something without a place
    for other in [hit(2200, 1, Some("X")), hit(1700, 1, Some("SMis")), hit(2200, 0x4000_0001, None)] {
        assert!(flies(Stops::AtFirst, &[other], 3000.));
    }
    // it bursts where it was
    let v = drawn_with(a(Stops::AtChampion), |_, _| (), v.to_vec(), 2210.);
    assert!(v.iter().any(|s| matches!(s, Shape::Disc { at, .. } if at[0].abs() < 1. && (675. ..=800.).contains(&at[1]))), "{v:?}");
}
#[test]
fn delays_and_speeds_that_change() {
    let bolt = |a: Area, change: &dyn Fn(&mut Cast, &mut Vec<Projectile>), t| {
        drawn(a, change, t).iter().find_map(|s| if let Shape::Bolt { at, .. } = s { Some(at[2].round()) } else { None })
    };
    let a = |delay, gains| Area { kind: Kind::Line, range: vec![2000.], half: vec![60.], speed: Some(1000.), delay, gains, ..Default::default() };
    assert_eq!((bolt(a(Some(0.2), None), &|_, _| (), 1650.), bolt(a(Some(0.2), None), &|_, _| (), 2000.)), (None, Some(300.)));
    assert_eq!(bolt(a(None, Some((1000., 2000.))), &|_, _| (), 2000.), Some(625.));
    // around the caster, as the cast begins or after its windup
    let round = |at_once, t| {
        let v = drawn(Area { kind: Kind::Around, radius: vec![300.], at_once, ..Default::default() }, |_, _| (), t);
        v.iter().any(|s| matches!(s, Shape::Disc { radius: 300., inner: 0., .. }))
    };
    assert_eq!((round(true, 1010.), round(true, 1510.), round(false, 1010.), round(false, 1510.)), (true, false, false, true));
}
#[test]
fn a_missile_in_the_replay_keeps_its_end() {
    let area = Area { kind: Kind::Line, half: vec![60.], speed: Some(100.), gains: Some((1800., 2000.)), flies: true, ..Default::default() };
    let known = |m: &Projectile, t: f64| {
        let (r, index) = (game(), Index::default());
        let mut timings = timings();
        let who = r.meta().unwrap().players[m.by as usize].champion.to_lowercase();
        let c = timings.characters.iter_mut().find(|c| c.name == who).unwrap();
        c.spells.push(Spell { name: "back".into(), area: area.clone(), ..Default::default() });
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None };
        missile_at(&r, &o, m, t).unwrap()[1].round()
    };
    // 1000 units in a second: slow at first, there in time
    let mut m = Projectile { by: 0, slot: 0, t: 1000, from: [0, 0], to: [0, 1000], speed: 1000, end: Some(2000), spell: "Back".into() };
    assert_eq!((known(&m, 1000.), known(&m, 1500.), known(&m, 2000.)), (0., 275., 1000.));
    // removed on its way: as fast as the data says
    m.speed = 100;
    assert_eq!(known(&m, 1500.), 275.);
}
#[test]
fn cones_targets_and_what_is_not_known() {
    let cone = drawn(Area { kind: Kind::Cone, range: vec![700.], angle: Some(30.), ..Default::default() }, |_, _| (), 1510.);
    assert!(cone.iter().any(|s| matches!(s, Shape::Disc { radius: 700., turn, angle, .. } if turn.abs() < 1e-3 && (angle - 30f32.to_radians()).abs() < 1e-3)));
    let at_one = |c: &mut Cast, _: &mut Vec<Projectile>| (c.target, c.aim) = (Some(1), None);
    let v = drawn(Area { kind: Kind::Target, speed: Some(1600.), ..Default::default() }, at_one, 1750.);
    assert!(matches!(v[..], [Shape::Bolt { at, .. }] if (at[2] - 400.).abs() < 1.));
    let v = drawn(Area::default(), |_, _| (), 1250.);
    assert!(matches!(v[..], [Shape::Disc { at: [0., 0.], .. }]), "only a ring at the feet: {v:?}");
}
#[test]
fn units_outside_an_area() {
    let (r, timings, index) = (game(), timings(), Index::default());
    let mut t = timings;
    t.characters[1].spells[0].area = Area { kind: Kind::Line, half: vec![50.], range: vec![500.], ..Default::default() };
    let o = Options { timings: &t, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None };
    let c = r.casts(4500., 3000).next().unwrap().clone();
    let far = |p| outside(&r, &o, &c, 4500., p).unwrap().round();
    assert_eq!((far([40., 100.]), far([80., 100.]), far([0., 600.]), far([80., 540.])), (0., 30., 100., 50.));
}
#[test]
fn an_attack_plays_the_clip_of_its_slot_or_name() {
    let strike = |spell: &str, clip: &str, cast| Strike { spell: spell.into(), clip: clip.into(), cast, total: 1., missile: None };
    let mut lengths: Vec<_> = ["Attack1", "Attack3", "Crit", "Special"].iter().map(|c| (name_hash(c), 1.)).collect();
    lengths.sort_by_key(|c| c.0);
    let t = Timing {
        // the second has no clip, and keeps its place
        attacks: vec![strike("a", "Attack1", 0.25), strike("b", "", 0.25), strike("c", "Attack3", 0.3)],
        crits: vec![strike("d", "Crit", 0.4)],
        spells: vec![Spell { name: "testspecial".into(), clip: "Special".into(), ..Default::default() }],
        clips: lengths,
        ..Default::default()
    };
    let k = clips::Clips { t: Some(&t), ..Default::default() };
    assert_eq!((k.attack(Some(66), None, 0), k.attack(Some(73), None, 5)), (Some(("Attack3", 0.3)), Some(("Crit", 0.4))));
    assert_eq!(k.attack(Some(51), Some(clips::elf("TestSpecial")), 0), Some(("Special", 0.25)));
    // without a clip, or nothing known of it: one of those that have one
    assert!([k.attack(Some(65), None, 1), k.attack(None, None, 1), k.attack(Some(51), Some(1), 1)].iter().all(|a| *a == Some(("Attack3", 0.3))));
}
#[test]
fn a_swing_is_as_the_replay_says() {
    let (r, timings) = (game(), timings());
    let k = clips::Clips { t: timings.of("turret"), ..Default::default() };
    let s = |start, fired, hit| ovr_player::Swing { start, fired, slot: None, target: 1, hit };
    let v = [s(Some(20_000), Some(20_267), Some(20_900)), s(Some(24_000), None, None)];
    let at = |t| unit::swing(&r, &k, &v, t, |_| [0., 0.]);
    assert!(at(19_990.).is_none());
    let b = at(20_100.).unwrap();
    assert_eq!((b.start, b.went, b.hit, b.landed), (20_000., 20_267., 20_900, true));
    // it hit nobody: the arm goes up all the same
    let b = at(24_100.).unwrap();
    assert_eq!((b.start, b.went, b.landed), (24_000., 24_250., false));
}
