use crate::*;
use ovr_player::format::*;
use ovr_scene::stage::{Actor, Drawn, Shape};
use ovr_scene::{name_hash, Area, Course, Kind, Spell, Stops, Strike, Timing};

mod aloft;
mod borne;
mod course;
mod ground;
mod heard;
mod laid;
mod sight;
mod effects;

const N: usize = (SEGMENT_MS / PLACE_MS) as usize;

/// A made-up game of two segments. Champion 0 stands and shoots champion 1 at 1.0 s, casts at 4.0 s, walks east from 6.0 s to 50 s with a dash at
/// 8.0 s, a cast that is broken off at 10.1 s, and dies at 50 s for 5 s. A minion walks, strikes and dies. A turret shoots.
fn game() -> Replay {
    game_with(|_| ())
}
fn game_with(change: impl Fn(&mut Tables)) -> Replay {
    game_of(change, |_| ())
}
/// `unit` changes its one minion.
fn game_of(change: impl Fn(&mut Tables), unit: impl Fn(&mut Unit)) -> Replay {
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
        let mut minion = Unit {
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
        unit(&mut minion);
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
    let mut tables = Tables {
        players: vec![PlayerTable { dead: vec![(50_000, Some(55_000))], ..Default::default() }, PlayerTable::default()],
        buildings: vec![turret],
        ..Default::default()
    };
    change(&mut tables);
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
    Timings { patch: String::new(), characters: vec![one("sru_chaosminionranged"), one("test"), one("turret")], ..Default::default() }
}
fn with(f: impl Fn(&dyn Fn(f64) -> Stage)) {
    let (r, timings, index) = (game(), timings(), Index::default());
    let things = [Thing { model: "unit/turret".into(), name: "T".into(), at: [5010., 7., 5000.], turn: 0., scale: 1. }];
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &things, ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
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
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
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
        let (_, k) = a(10_130.).before[0];
        assert!(k > 0. && k < 1. && a(10_400.).before.is_empty(), "the spell still fades out");
        assert!(plays(&a(20_500.), "Stunned"));
    });
}
/// A spell first takes its caster into the ground; the dash is its second press, which the replay does not name. Only a blow between both tells, or that it came up elsewhere, and no other cast.
/// Somebody else with the same clip and the same dash keeps the one of the cast: a hop after an attack, or a jump of the spell before, says nothing of theirs.
#[test]
fn the_dash_after_a_blow_has_the_spells_own_clip_for_it() {
    let clip_of = |name: &str, more: Vec<Cast>, blow: Option<Ms>, jumps: Vec<u16>, own: bool| {
        let attacks = blow.iter().map(|t| Attack { t: *t, target: None, fired: None, hit: None, stopped: Some(1500), slot: None, spell: None }).collect();
        let me = Champion { places: Places::new(&(0..=N).map(|i| [i as i16 * 30, 0]).collect::<Vec<_>>()), jumps, dashes: vec![(1500, 1550, false), (1560, 1900, false)], attacks, ..Default::default() };
        let segment = Segment { t0: 0, champions: vec![me], casts: [vec![north("TestQ", 0, 1000, 100)], more].concat(), ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![Player { champion: name.into(), ..Default::default() }], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables { players: vec![PlayerTable::default()], ..Default::default() }, None, None, &[segment])).unwrap();
        let (mut k, index) = (timings(), Index::default());
        k.characters.retain(|c| c.name == "test");
        k.characters[0].name = name.to_lowercase();
        if own {
            k.characters.iter_mut().for_each(|c| c.clips.push((name_hash("Spell1_Dash"), 0.4)));
            k.characters.iter_mut().for_each(|c| c.clips.sort_by_key(|c| c.0));
        }
        let o = Options { timings: &k, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let now = who(&stage(&r, 1600., &o), 0).now.clone();
        (now.clips[0], (now.t * 10.).round())
    };
    let clip_with = |more, blow, jumps, own| clip_of("Locke", more, blow, jumps, own);
    let clip = |blow, jumps, own| clip_with(vec![], blow, jumps, own);
    let (dive, dash) = (name_hash("Spell1"), name_hash("Spell1_Dash"));
    assert_eq!(clip(Some(1400), vec![], true), (dash, 1.), "from where it begins");
    assert_eq!(clip(None, vec![12], true), (dash, 1.));
    let other = |slot: u8, windup| clip_with(vec![Cast { total: windup, ..north("TestQ2", slot, 1450, windup) }], Some(1400), vec![], true).0;
    assert!(other(0, 100) != dash && other(1, 0) == dash, "the dash of a cast with a clip; one without has nothing to do with it");
    assert_eq!([clip(None, vec![], true), clip(Some(900), vec![9, 15], true), clip(Some(1400), vec![12], false)].map(|c| c.0), [dive; 3]);
    assert_eq!([clip_of("Kalista", vec![], Some(1400), vec![], true), clip_of("Zed", vec![], None, vec![12], true)].map(|c| c.0), [dive; 2]);
}
#[test]
fn a_windup_for_programs_without_a_replay_changes_no_picture() {
    let (r, index) = (game(), Index::default());
    let all = |t: &Timings| -> Vec<Stage> {
        let o = Options { timings: t, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        (0..400).map(|i| stage(&r, 3900. + i as f64 * 16., &o)).collect()
    };
    let plain = all(&timings());
    let mut more = timings();
    let me = more.characters.iter_mut().find(|c| c.name == "test").unwrap();
    me.spells.push(Spell { name: format!("testq{}", Timing::WINDUP), cast: Some(0.75), ..Default::default() });
    assert_eq!((me.windup_without_replay("TestQ"), me.windup_without_replay("testw")), (Some(0.75), None));
    assert!(all(&more) == plain);
    // the spell's own number does: that is why it does not stand there
    let mut own = timings();
    own.characters.iter_mut().flat_map(|c| &mut c.spells).for_each(|s| s.cast = Some(0.75));
    assert!(all(&own) != plain);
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
fn another_body_while_the_buff_lasts() {
    let model = |champion: &str, buff: &str, t: f64| {
        let me = Champion { places: Places::new(&vec![[0, 0]; N + 1]), forms: vec![(2000, 5000, buff.into())], ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![Player { champion: champion.into(), ..Default::default() }], ..Default::default() };
        let tables = Tables { players: vec![PlayerTable::default()], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &tables, None, None, &[Segment { t0: 0, champions: vec![me], ..Default::default() }])).unwrap();
        let (timings, index) = (Timings::default(), Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        who(&stage(&r, t, &o), 0).model.clone()
    };
    assert_eq!([1990., 2010., 5010.].map(|t| model("Gnar", "gnartransform", t)), ["champion/gnar_0", "unit/gnarbig", "champion/gnar_0"]);
    assert_eq!(model("Gnar", "eliser", 2010.), "champion/gnar_0", "a buff that is not his");
    assert_eq!(model("Jayce", "jayceismelee", 2010.), "champion/jayce_0", "the same body, other clips");
}
#[test]
fn who_is_frozen_stands_still_in_the_own_colours() {
    // (a stun freezes as well as an item does, and the replay does not say which)
    let me = Champion { places: Places::new(&vec![[0, 0]; N + 1]), frozen: vec![(2000, 5000)], ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }], ..Default::default() };
    let tables = Tables { players: vec![PlayerTable::default()], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &tables, None, None, &[Segment { t0: 0, champions: vec![me], ..Default::default() }])).unwrap();
    let (timings, index) = (timings(), Index::default());
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    let at = |t| who(&stage(&r, t, &o), 0).clone();
    assert!(at(2100.).now == at(4000.).now && at(5100.).now != at(5600.).now);
    assert_eq!([1000., 3000., 6000.].map(|t| at(t).tint), [[1.; 3]; 3]);
}
#[test]
fn her_body_goes_without_the_ball_that_lies_elsewhere() {
    let champion = || Champion { places: Places::new(&vec![[0, 0]; N + 1]), ..Default::default() };
    let hidden = |who: &str, owner: u8, t: f64| {
        let players = [who, "Test"].map(|c| Player { champion: c.into(), ..Default::default() }).to_vec();
        let tables = Tables { players: vec![PlayerTable::default(); 2], ..Default::default() };
        let ball = Unit { owner: Some(owner), ..borne::thing("OriannaBall", 2000, Some(5000), vec![]) };
        let part = Segment { t0: 0, champions: vec![champion(), champion()], units: vec![ball], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[part])).unwrap();
        let (timings, index) = (Timings::default(), Index::default());
        let o = Options {
            timings: &timings,
            index: &index,
            model: &|_| None,
            things: &[],
            ground: &|_, _| 0.,
            view: None,
            follow: None,
            colours: Default::default(),
            bare: &[],
            lit: &|_, _| false,
        };
        stage(&r, t, &o).actors.iter().find(|a| a.id == 0).unwrap().parts.len()
    };
    assert_eq!([1990., 2010., 5010.].map(|t| hidden("Orianna", 0, t)), [0, 3, 0]);
    assert_eq!((hidden("Orianna", 1, 2010.), hidden("Test", 0, 2010.)), (0, 0), "somebody else's ball, and somebody without one");
}
#[test]
fn her_body_goes_without_the_ball_that_a_friend_has() {
    // (sent there with her E at 2.0 s, and away again with her Q at 5.0 s)
    let to = |view: Option<Team>, friend_seen: bool, target: u32, away: i16, t: f64| {
        let cast = |slot, t, target| Cast { by: 0, slot, t, aim: None, target, stopped: false, spell: "s".into(), windup: 250, total: 250, until: None };
        let seen = |yes| if yes { vec![(0, 30_000)] } else { vec![] };
        let champions = [(0, true), (away, friend_seen)].map(|x| Champion { places: Places::new(&vec![[x.0, 0]; N + 1]), seen: seen(x.1), ..Default::default() }).to_vec();
        let part = Segment { t0: 0, champions, casts: vec![cast(2, 2000, Some(target)), cast(0, 5000, None)], ..Default::default() };
        let players = ["Orianna", "Test"].map(|c| Player { champion: c.into(), ..Default::default() }).to_vec();
        let tables = Tables { players: vec![PlayerTable::default(); 2], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &tables, None, None, &[part])).unwrap();
        crate::champion::ball_is_out(&r, view, 0, t)
    };
    let hidden = |target, away, t| to(None, false, target, away, t);
    assert_eq!([2200., 2300., 5200., 5300.].map(|t| hidden(1, 900, t)), [false, true, true, false]);
    // (too far from her it comes back; on herself it is hers)
    assert_eq!([hidden(1, 1400, 2400.), hidden(0, 900, 2400.)], [false, false]);
    // (it would tell the other team where that friend is, if they do not see them)
    assert_eq!([true, false].map(|seen| to(Some(Team::Red), seen, 1, 1400, 2400.)), [false, true]);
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
        stage(&r, 1000., &Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false })
            .actors
            .len()
    };
    // both champions are blue, nobody ever saw the red minion
    assert_eq!((seen(None), seen(Some(Team::Blue)), seen(Some(Team::Red))), (3, 2, 1));
    // the first one dies at 50 s where red does not see it: no body lies there for red
    let body = |view| {
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        stage(&r, 52_000., &o).actors.iter().any(|a| a.id == 0)
    };
    assert_eq!([body(None), body(Some(Team::Blue)), body(Some(Team::Red))], [true, true, false]);
}

/// Champion 0 at the origin casts one spell north at 1.0 s that goes off at 1.5 s; champion 1 stands 800 north. The flat shapes at a time.
fn drawn(area: Area, change: impl Fn(&mut Cast, &mut Vec<Projectile>), t: f64) -> Vec<Shape> {
    drawn_with(area, change, vec![], t)
}
/// `dealt`: the damage champion 0 did.
fn drawn_with(area: Area, change: impl Fn(&mut Cast, &mut Vec<Projectile>), dealt: Vec<Dealt>, t: f64) -> Vec<Shape> {
    drawn_colours(area, change, dealt, t).into_iter().map(|d| d.shape).collect()
}
fn drawn_colours(area: Area, change: impl Fn(&mut Cast, &mut Vec<Projectile>), dealt: Vec<Dealt>, t: f64) -> Vec<Drawn> {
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
    let (timings, index) = (Timings { patch: String::new(), characters: vec![a], ..Default::default() }, Index::default());
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    stage(&r, t, &o).shapes
}
/// The same with several spells of one ability: champion 0 stands at the origin, then leaps back 100 at 1.0 s and north by 600 from 1.2 s to 1.8 s.
fn leaps_and_casts(spells: Vec<Spell>, casts: Vec<Cast>, ranks: Vec<(Ms, u8, u8)>, f: impl Fn(&Replay, &Options)) {
    let z = |i: usize| if i <= 10 { 0 } else { (i.clamp(12, 18) as i16 - 12) * 100 - 100 };
    let me = Champion {
        places: Places::new(&(0..=N).map(|i| [0, z(i)]).collect::<Vec<_>>()),
        dashes: vec![(1000, 1100, false), (1200, 1800, false)],
        ..Default::default()
    };
    let segment = Segment { t0: 0, champions: vec![me], casts, ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![Player { champion: "A".into(), ..Default::default() }], ..Default::default() };
    let shown = ovr_player::format::Shown { ranks: vec![ranks], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default()], ..Default::default() }, None, Some(&shown), &[segment])).unwrap();
    let (timings, index) = (Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), spells, ..Default::default() }], ..Default::default() }, Index::default());
    f(&r, &Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false });
}
fn of_s(name: &str, area: Area) -> Spell {
    Spell { name: name.into(), root: "s".into(), slot: Some(0), area, ..Default::default() }
}
fn north(spell: &str, slot: u8, t: Ms, windup: u16) -> Cast {
    Cast { by: 0, slot, t, aim: Some([0, 2000]), target: None, stopped: false, spell: spell.into(), windup, total: 500, until: None }
}
fn discs(r: &Replay, o: &Options, t: f64, size: f32) -> usize {
    stage(r, t, o).shapes.iter().filter(|d| matches!(d.shape, Shape::Disc { radius, .. } if radius == size)).count()
}
#[test]
fn a_leap_hits_along_its_way_and_where_it_lands() {
    let area = Area { kind: Kind::Dash, range: vec![9000.], half: vec![150.], radius: vec![300.], ..Default::default() };
    leaps_and_casts(vec![of_s("s", area)], vec![north("S", 0, 1000, 0)], vec![], |r, o| {
        let c = r.casts(1500., 3000).next().unwrap();
        let out = |x, z| outside(r, o, c, 1500., [x, z]).unwrap().round();
        // from -100 to 500, as far ahead and back as to its sides; 300 around where it ends
        assert_eq!((out(150., 0.), out(160., 0.), out(0., -300.), out(0., 850.), out(300., 500.)), (0., 10., 50., 50., 0.));
        assert_eq!((discs(r, o, 1100., 300.), discs(r, o, 1810., 300.) > 0), (0, true));
    });
}
#[test]
fn a_thrust_in_the_middle_of_a_leap_is_a_spin() {
    let thrust = Area { kind: Kind::Line, range: vec![1000.], half: vec![90.], speed: Some(1200.), ..Default::default() };
    let circle = Area { kind: Kind::Around, radius: vec![195.], ..Default::default() };
    // his leap goes from 1200 to 1800; (a lane, a shot, discs) so long after the press
    let drawn = |spell: &str, t: Ms, spins: bool, later: f64| {
        let n = std::cell::Cell::new((false, false, 0));
        let mut spells = vec![of_s(&spell.to_lowercase(), thrust.clone())];
        spells.extend(spins.then(|| Spell { slot: None, ..of_s(&format!("{}#spin", spell.to_lowercase()), circle.clone()) }));
        leaps_and_casts(spells, vec![north(spell, 0, t, 100)], vec![], |r, o| {
            let all: Vec<_> = stage(r, t as f64 + later, o).shapes.into_iter().map(|d| d.shape).collect();
            let wide = |s: &Shape| matches!(s, Shape::Band { half, .. } if *half == 90.);
            let shot = all.iter().any(|s| matches!(s, Shape::Bolt { .. }));
            n.set((all.iter().any(wide), shot, discs(r, o, t as f64 + later, 195.)));
        });
        n.get()
    };
    let spin = |later| drawn("YasuoQ3Wrapper", 1300, true, later);
    assert!([50., 300., 499., 510.].iter().all(|l| matches!(spin(*l), (false, false, 1..))), "around him until he stands, then the flash");
    assert_eq!(spin(1200.), (false, false, 0), "gone after that");
    assert_eq!([50., 300.].map(|l| drawn("YasuoQ3Wrapper", 1300, false, l)), [(false, false, 0); 2], "nothing where its size is not known");
    for t in [1800, 3000] {
        assert_eq!([50., 300.].map(|l| drawn("YasuoQ3Wrapper", t, true, l)), [(true, false, 0), (true, true, 0)], "as ever when he is down again");
    }
    assert!(drawn("S", 1300, true, 50.).0, "another spell");
}
#[test]
fn a_press_during_a_dash_has_a_look_of_its_own() {
    use ovr_scene::effects::{Effects, On, Use};
    let id = ovr_scene::name_hash;
    let look = |what: &str| Use { what: id(what), on: On::Casts, effect: 0, start: 0., goes: false, at: [0.; 3] };
    let e = |uses: &[&str]| {
        let mut uses: Vec<Use> = uses.iter().map(|w| look(w)).collect();
        uses.sort_by_key(|u| u.what);
        Effects { uses, ..Default::default() }
    };
    let (both, one) = (e(&["S", "S#spin"]), e(&["S"]));
    // (his leap goes from 1200 to 1800)
    leaps_and_casts(vec![], [1190, 1300, 1800].map(|t| north("S", 0, t, 0)).to_vec(), vec![], |r, _| {
        let what = |e: &Effects| r.casts(2000., 3000).map(|c| crate::presses::what(r, e, c, On::Casts, 2000)).collect::<Vec<_>>();
        assert_eq!(what(&both), [id("S"), id("S#spin"), id("S")]);
        assert_eq!(what(&one), [id("S"); 3]);
    });
}
/// Pressed at 1.1 s, and the champion leaps from 1.2 s on: until then nobody knows that it is a leap.
#[test]
fn a_leap_is_known_once_it_begins() {
    use ovr_scene::effects::{Effects, On, Use};
    let id = ovr_scene::name_hash;
    let e = Effects { uses: vec![Use { what: id("S#leap"), on: On::Hits, effect: 0, start: 0., goes: false, at: [0.; 3] }], ..Default::default() };
    leaps_and_casts(vec![], vec![north("S", 0, 1100, 0)], vec![], |r, _| {
        let what = |by| r.casts(2000., 3000).map(|c| crate::presses::what(r, &e, c, On::Hits, by)).collect::<Vec<_>>();
        assert_eq!([1150, 1199, 1200, 1900].map(what), [[id("S")], [id("S")], [id("S#leap")], [id("S#leap")]]);
    });
}
#[test]
fn what_a_charged_spell_lets_go_is_drawn() {
    let held = Area { kind: Kind::Around, radius: vec![200.], charged: true, ..Default::default() };
    let let_go = Area { kind: Kind::Around, radius: vec![400.], ..Default::default() };
    let casts = || vec![north("S", 0, 3000, 0), north("S2", SLOT_PART, 4000, 250)];
    leaps_and_casts(vec![of_s("s", held), of_s("s2", let_go.clone())], casts(), vec![], |r, o| {
        assert_eq!((discs(r, o, 3500., 400.), discs(r, o, 4100., 400.), discs(r, o, 4260., 400.)), (0, 1, 2));
        assert!(r.casts(4100., 3000).all(|c| c.slot == 0), "not one of its casts");
    });
    // a spell with an area of its own is not drawn twice
    leaps_and_casts(vec![of_s("s", Area { radius: vec![200.], ..let_go.clone() }), of_s("s2", let_go)], casts(), vec![], |r, o| {
        assert_eq!(discs(r, o, 4260., 400.), 0);
    });
}
#[test]
fn used_again_it_sets_off_what_lies_there() {
    let lies = Area { kind: Kind::Circle, radius: vec![250.], lasts: Some(5.), ..Default::default() };
    let set_off = Area { kind: Kind::OnSelf, ..Default::default() };
    leaps_and_casts(vec![of_s("s", lies), of_s("s2", set_off)], vec![north("S", 0, 3000, 0), north("S2", 0, 4500, 0)], vec![], |r, o| {
        let flash = |t| stage(r, t, o).shapes.iter().any(|d| matches!(d.shape, Shape::Disc { radius: 250., inner: 0., .. }) && d.colour[3] > 0.4);
        assert_eq!((flash(3010.), flash(4400.), flash(4510.), flash(4900.)), (true, false, true, false));
        let again = r.casts(4500., 3000).find(|c| c.spell == "S2").unwrap();
        assert_eq!(outside(r, o, again, 4500., [0., 2300.]).map(f64::round), Some(50.));
    });
}
#[test]
fn an_area_he_blinks_into_goes_with_him() {
    // he stands at the origin, is 1000 north from 3.0 s on, and walks east from 3.5 s
    let at = |i: usize| [(i.clamp(35, 65) as i16 - 35) * 20, if i < 30 { 0 } else { 1000 }];
    let seen = |jumps: Vec<u16>, t: f64| {
        let me = Champion { places: Places::new(&(0..=N).map(at).collect::<Vec<_>>()), jumps, ..Default::default() };
        let mut c = north("S", 0, 2000, 0);
        c.aim = Some([0, 1000]);
        let segment = Segment { t0: 0, champions: vec![me], casts: vec![c], ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![Player { champion: "A".into(), ..Default::default() }], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables { players: vec![PlayerTable::default()], ..Default::default() }, None, None, &[segment])).unwrap();
        let area = Area { kind: Kind::Circle, radius: vec![500.], delay: Some(0.95), lasts: Some(3.), ..Default::default() };
        let timings = Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), spells: vec![of_s("s", area)], ..Default::default() }], ..Default::default() };
        let index = Index::default();
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let s = stage(&r, t, &o);
        s.shapes.iter().find_map(|d| if let Shape::Disc { at, radius: 500., .. } = d.shape { Some(at) } else { None })
    };
    assert_eq!((seen(vec![30], 2500.), seen(vec![30], 5000.)), (Some([0., 1000.]), Some([300., 1000.])));
    assert_eq!(seen(vec![], 5000.), Some([0., 1000.]), "he walked there: it lies where it was cast");
}
#[test]
fn a_lane_does_not_tell_of_a_flash_before_it() {
    // cast at 1.0 s at a place 1000 north; he flashes 400 east at 1.3 s, and the shot leaves from there at 1.5 s
    let lane_at = |flash: Option<usize>, t: f64| {
        let at = |i: usize| [if flash.is_some_and(|f| i >= f) { 400 } else { 0 }, 0];
        let me = Champion { places: Places::new(&(0..=N).map(at).collect::<Vec<_>>()), jumps: flash.map(|f| f as u16).into_iter().collect(), ..Default::default() };
        let mut c = north("S", 0, 1000, 500);
        c.aim = Some([0, 1000]);
        let (from, to) = if flash.is_some() { ([400, 0], [-343, 1857]) } else { ([0, 0], [0, 2000]) };
        let shot = Projectile { by: 0, slot: 0, t: 1500, from, to, speed: 1000, end: Some(3500), spell: "SMis".into() };
        let segment = Segment { t0: 0, champions: vec![me], casts: vec![c], projectiles: vec![shot], ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![Player { champion: "A".into(), ..Default::default() }], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables { players: vec![PlayerTable::default()], ..Default::default() }, None, None, &[segment])).unwrap();
        let area = |flies| Area { kind: Kind::Line, range: vec![2000.], half: vec![60.], flies, ..Default::default() };
        let timings = Timings { patch: String::new(), characters: vec![Timing { name: "a".into(), spells: vec![of_s("s", area(false)), of_s("smis", area(true))], ..Default::default() }], ..Default::default() };
        let index = Index::default();
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let s = stage_with(&r, t, &o, Areas::Usual, false);
        let whole = s.areas.iter().find_map(|a| if let [Shape::Band { from, to, .. }] = a.whole[..] { Some([from, to].map(|p| p.map(f32::round))) } else { None });
        whole.unwrap()
    };
    // (the replay may have the new place only a step after the shot left)
    for step in [13, 16] {
        assert_eq!([1010., 1200.].map(|t| lane_at(Some(step), t)), [1010., 1200.].map(|t| lane_at(None, t)), "before the flash all is as if there were none");
    }
    assert_eq!([1350., 1490.].map(|t| lane_at(Some(13), t)), [[[400., 0.], [-343., 1857.]]; 2], "after it, as the shot will fly");
}
#[test]
fn cones_beyond_the_aim_and_sizes_by_rank() {
    let cone = |by: f32| Area { kind: Kind::Cone, range: vec![500., 700.], angle: Some(30.), radius: vec![by], ..Default::default() };
    leaps_and_casts(vec![of_s("s", cone(-125.))], vec![north("S", 0, 3000, 0)], vec![(0, 0, 1), (2000, 0, 2)], |r, o| {
        let c = r.casts(3000., 3000).next().unwrap();
        let out = |z| outside(r, o, c, 3000., [0., z]).unwrap().round();
        assert_eq!((out(1800.), out(1900.), out(2575.), out(2600.)), (75., 0., 0., 25.), "700 from 125 before the aim, at rank 2");
    });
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
fn who_leaps_onto_a_circle_themself_throws_nothing() {
    // goes off at 1.5 s, 0.9 s on the way and 0.5 s in the air
    let a = |course| Area { kind: Kind::Circle, range: vec![900.], radius: vec![250.], speed: Some(1000.), delay: Some(0.5), course, ..Default::default() };
    let flies = |course| drawn(a(course), |_, _| (), 2000.).iter().any(|s| matches!(s, Shape::Bolt { .. }));
    assert_eq!((flies(Course::Stays), flies(Course::Comes)), (true, false));
    let full = |t| drawn(a(Course::Comes), |_, _| (), t).iter().any(|s| matches!(s, Shape::Disc { radius, inner: 0., .. } if radius.round() == 250.));
    assert_eq!((full(2850.), full(2910.)), (false, true));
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
fn a_missile_that_bursts_in_a_cross() {
    let a = || Area { kind: Kind::Line, range: vec![1000.], half: vec![55.], radius: vec![300.], course: Course::Both, flies: true, ..Default::default() };
    let shot = |_: &mut Cast, v: &mut Vec<Projectile>| {
        v.push(Projectile { by: 0, slot: 0, t: 1500, from: [0, 0], to: [0, 1000], speed: 1000, end: Some(2500), spell: "SMis".into() })
    };
    let arms = |t| {
        let v = drawn(a(), shot, t);
        let of = |s: &Shape| if let Shape::Band { from, to, half: 55. } = s { Some([from, to].map(|p| p.map(f32::round))) } else { None };
        v.iter().filter_map(of).filter(|b| (b[0][0] - b[1][0]).hypot(b[0][1] - b[1][1]) == 600.).collect::<Vec<_>>()
    };
    assert!(arms(2400.).is_empty());
    let v = arms(2510.);
    assert!(v.iter().any(|b| b[0][0] == b[1][0] && b[1][1] == 1300.) && v.iter().any(|b| b[0][1] == 1000. && b[1][1] == 1000.), "{v:?}");
}
#[test]
fn used_again_it_sets_off_what_still_flies() {
    let flies = Area { kind: Kind::Line, range: vec![1000.], half: vec![100.], radius: vec![200.], speed: Some(1000.), ..Default::default() };
    let again = Area { kind: Kind::OnSelf, ..Default::default() };
    leaps_and_casts(vec![of_s("s", flies), of_s("s2", again)], vec![north("S", 0, 3000, 0), north("S2", 0, 3500, 0)], vec![], |r, o| {
        let burst = |t| discs(r, o, t, 200.) > 0;
        assert_eq!((burst(3490.), burst(3510.)), (false, true));
        let c = r.casts(3500., 3000).find(|c| c.spell == "S2").unwrap();
        // (he stands at 500; it has come to 1000)
        assert_eq!([1200., 1250.].map(|z| outside(r, o, c, 3500., [0., z]).unwrap().round()), [0., 50.]);
    });
}
#[test]
fn pressed_again_while_it_flies_it_bursts_as_it_arrives() {
    let lies = || Area { kind: Kind::Circle, range: vec![1000.], radius: vec![200.], speed: Some(1000.), lasts: Some(5.), ..Default::default() };
    let again = || Area { kind: Kind::OnSelf, ..Default::default() };
    // (it leaves at 3000 and arrives, 1000 away, at 4000)
    let bursts = |second: &'static str, at| {
        let when = std::cell::Cell::new(0.);
        leaps_and_casts(vec![of_s("s", lies()), of_s(second, again())], vec![north("S", 0, 3000, 0), north(second, 0, at, 0)], vec![], |r, o| {
            let c = r.casts(3500., 3000).find(|c| c.spell == "S").unwrap();
            when.set(spells::landing(r, o, c, 4600.).unwrap().hits);
        });
        when.get()
    };
    assert_eq!([3500, 4500].map(|at| bursts("stoggle", at)), [4000., 4500.]);
    assert_eq!(bursts("s2", 3500), 4000., "without a second press that ends it, it hits where it lands");
}
#[test]
fn a_leap_that_somebody_stops_at_once_hits_around_him() {
    let a = |course| Area { kind: Kind::Dash, range: vec![600.], half: vec![50.], radius: vec![800.], course, ..Default::default() };
    let hurt = |to| Dealt { t: 1500, to, spell: Some("S".into()) };
    let round = |a, d: &[Dealt]| drawn_with(a, |_, _| (), d.to_vec(), 1510.).iter().any(|s| matches!(s, Shape::Disc { radius: 800., .. }));
    assert_eq!((round(a(Course::Struck), &[hurt(1)]), round(a(Course::Struck), &[])), (true, false), "only when it hurt somebody");
}
#[test]
fn a_leap_ends_at_whom_he_runs_into() {
    // he leaps north from 1.2 s to 1.8 s; champion 1 is 250 beside his way, and is hurt or not
    let round = |cast: Ms, hurt: Option<Ms>| {
        let a = Area { kind: Kind::Dash, range: vec![600.], half: vec![50.], radius: vec![200.], course: Course::Struck, ..Default::default() };
        let z = |i: usize| (i.clamp(12, 18) as i16 - 12) * 100;
        let dealt = hurt.map(|t| Dealt { t, to: 1, spell: Some("S".into()) }).into_iter().collect();
        let me =
            Champion { places: Places::new(&(0..=N).map(|i| [0, z(i)]).collect::<Vec<_>>()), dashes: vec![(1200, 1800, false)], dealt, ..Default::default() };
        let it = Champion { places: Places::new(&vec![[250, 200]; N + 1]), ..Default::default() };
        let segment = Segment { t0: 0, champions: vec![me, it], casts: vec![north("S", 0, cast, 0)], ..Default::default() };
        let player = |c: &str| Player { champion: c.into(), ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![player("A"), player("B")], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables { players: vec![PlayerTable::default(); 2], ..Default::default() }, None, None, &[segment])).unwrap();
        let characters = vec![Timing { name: "a".into(), spells: vec![of_s("s", a)], ..Default::default() }];
        let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        discs(&r, &o, 1410., 200.) > 0
    };
    assert!(round(1200, Some(1400)), "in the middle of the leap");
    assert!(!round(1200, None), "nobody was hurt");
    assert!(round(1390, Some(1400)), "the cast is told while he is on his way");
}
#[test]
fn a_leap_after_a_blow_flashes_as_it_hurts() {
    // he leaps from 2.0 s to 2.6 s past champion 1, who is hurt at 2.2 s
    let a = Area { kind: Kind::Circle, range: vec![400.], radius: vec![150.], half: vec![100.], course: Course::Comes, ..Default::default() };
    let z = |i: usize| (i.clamp(20, 26) as i16 - 20) * 100;
    let me = Champion {
        places: Places::new(&(0..=N).map(|i| [0, z(i)]).collect::<Vec<_>>()),
        dashes: vec![(2000, 2600, false)],
        // (and once before it, where the leap will go: that is not the leap's)
        dealt: vec![Dealt { t: 1600, to: 1, spell: Some("S".into()) }, Dealt { t: 2200, to: 1, spell: Some("S".into()) }],
        ..Default::default()
    };
    let it = Champion { places: Places::new(&vec![[50, 150]; N + 1]), ..Default::default() };
    let segment = Segment { t0: 0, champions: vec![me, it], casts: vec![north("S", 0, 1000, 0)], ..Default::default() };
    let player = |c: &str| Player { champion: c.into(), ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![player("A"), player("B")], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default(); 2], ..Default::default() }, None, None, &[segment])).unwrap();
    let characters = vec![Timing { name: "a".into(), spells: vec![of_s("s", a)], ..Default::default() }];
    let (timings, index) = (Timings { patch: String::new(), characters, ..Default::default() }, Index::default());
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    // the brightest whole lane of the leap
    let bright = |t| {
        let of = |d: &Drawn| matches!(d.shape, Shape::Band { half: 100., .. }).then_some(d.colour[3]);
        stage(&r, t, &o).shapes.iter().filter_map(of).fold(0., f32::max)
    };
    assert!(bright(2210.) > bright(2190.) && bright(2210.) > bright(2590.), "{} {} {}", bright(2190.), bright(2210.), bright(2590.));
    let ring = |t| stage(&r, t, &o).shapes.iter().any(|d| matches!(d.shape, Shape::Disc { at: [50., 150.], .. }));
    assert!(ring(1610.) && !ring(2210.), "a ring on whom it hurt outside of its ground");
    let left = |t| stage_with(&r, t, &o, Areas::Never, false).shapes;
    assert!(left(1610.).is_empty() && left(2210.).is_empty(), "and nothing of it without the areas");
    let of = |areas, hits| stage_with(&r, 1610., &o, areas, hits);
    let (all, usual) = (of(Areas::Always, true), of(Areas::Usual, true));
    assert!(all.areas.is_empty() && !usual.areas.is_empty() && usual.shapes == all.shapes, "as long as no look takes its place the usual picture has every area");
    assert!(of(Areas::Never, true).shapes.len() < all.shapes.len() && of(Areas::Always, false).shapes.len() < all.shapes.len());
}
#[test]
fn a_line_that_begins_behind_him() {
    let a = Area { kind: Kind::Line, range: vec![400.], half: vec![290., 345.], ahead: -300., ..Default::default() };
    leaps_and_casts(vec![of_s("s", a)], vec![north("S", 0, 3000, 0)], vec![(0, 0, 2)], |r, o| {
        let c = r.casts(3000., 3000).next().unwrap();
        // (he stands at 500)
        let out = |x, z| outside(r, o, c, 3000., [x, z]).unwrap().round();
        assert_eq!((out(0., 200.), out(0., 150.), out(345., 900.), out(355., 950.)), (0., 50., 0., 51.));
    });
}
#[test]
fn a_circle_that_hits_later() {
    let a = || Area { kind: Kind::Circle, range: vec![900.], radius: vec![250.], delay: Some(0.6), ..Default::default() };
    // cast at 1.0 s, thrown at 1.5 s, hits at 2.1 s
    let bright =
        |t| drawn_colours(a(), |_, _| (), vec![], t).iter().any(|d| matches!(d.shape, Shape::Disc { radius: 250., inner: 0., .. }) && d.colour[3] > 0.4);
    assert_eq!([1600., 2090., 2110., 2900.].map(bright), [false, false, true, false]);
}
#[test]
fn a_blow_and_then_the_leap_after_it() {
    // the blow is where he aims; he leaps at 1.0 s (first back, then north from 1.2 s)
    let a = Area { kind: Kind::Circle, range: vec![400.], radius: vec![150.], half: vec![100.], course: Course::Comes, ..Default::default() };
    let f = |casts: Vec<Cast>, t: f64, p: [f64; 2]| {
        let v = std::cell::Cell::new(0.);
        leaps_and_casts(vec![of_s("s", a.clone())], casts, vec![], |r, o| v.set(outside(r, o, r.casts(t, 3000).next().unwrap(), t, p).unwrap().round()));
        v.get()
    };
    let one = || vec![Cast { aim: Some([0, 2000]), ..north("S", 0, 500, 0) }];
    // the blow: 150 around (0, 400)
    assert_eq!((f(one(), 520., [0., 550.]), f(one(), 520., [0., 560.])), (0., 10.));
    // the leap from 1.0 s on: 100 to each side of his way
    assert_eq!((f(one(), 520., [90., -50.]) > 0., f(one(), 1050., [90., -50.]), f(one(), 1050., [110., -50.])), (true, 0., 10.));
}
/// (areas that flash, the brightest of them; rings that flash around champion 1; areas that stay faintly)
fn flashes(area: Area, dealt: &[Dealt], change: impl Fn(&mut Cast), t: f64) -> (usize, f32, usize, usize) {
    let v = drawn_colours(area, |c, _| change(c), dealt.to_vec(), t);
    let disc = |d: &&Drawn, ring: bool| matches!(d.shape, Shape::Disc { inner, .. } if (inner > 0.) == ring);
    let whole: Vec<f32> = v.iter().filter(|d| disc(d, false)).map(|d| d.colour[3]).collect();
    let on = v.iter().filter(|d| disc(d, true) && matches!(d.shape, Shape::Disc { at: [0., 800.], radius, .. } if radius < 100.));
    let faint = whole.iter().filter(|a| (0.05..0.11).contains(*a)).count();
    (whole.iter().filter(|a| **a > 0.2).count(), whole.iter().copied().fold(0., f32::max), on.count(), faint)
}
#[test]
fn what_hits_several_times_flashes_each_time() {
    let area = |radius| Area { kind: Kind::Around, radius: vec![radius], ..Default::default() };
    let there = || Area { kind: Kind::Circle, range: vec![900.], radius: vec![250.], ..Default::default() };
    let hit = |t, spell: &str| Dealt { t, to: 1, spell: Some(spell.into()) };
    // it goes off at 1500; champion 1 stands in it, and takes damage at 2000, 2500 and 3000
    let v = [hit(2000, "S"), hit(2500, "SMis"), hit(3000, "S")];
    let at = |t| flashes(there(), &v, |_| (), t);
    assert_eq!((at(1510.).0, at(1510.).3), (0, 1), "there, but nobody was hurt yet");
    for t in [2000., 2500., 3000.] {
        let (n, bright, rings, _) = at(t + 5.);
        assert!(n == 1 && bright > 0.4 && rings == 0, "at {t}");
        assert_eq!(at(t - 5.).0, 0, "not before {t}");
    }
    assert_eq!((at(2400.).3, at(3400.)), (1, (0, 0., 0, 0)), "stays between two hits, not after the last");
    // out of its reach: around the one it hit
    let at = |t| flashes(area(300.), &v, |_| (), t);
    assert_eq!([1995., 2005., 2350., 2505.].map(|t| at(t).2), [0, 1, 0, 1]);
    assert_eq!((at(1510.).0, at(2005.).0), (1, 0), "the area flashes as it lands, as always");
    // another spell, and one that never went off
    let other = [hit(2000, "X"), Dealt { t: 2500, to: 1, spell: None }];
    assert_eq!((flashes(there(), &other, |_| (), 2005.).0, flashes(there(), &other, |_| (), 2505.).0), (0, 0));
    assert_eq!(flashes(there(), &v, |c| c.stopped = true, 2005.).0, 0);
}
#[test]
fn a_long_channel_flashes_to_its_end() {
    // longer than casts are looked for otherwise, over the time a cast stays in the pieces of the file
    let v: Vec<Dealt> = (0..20).map(|i| Dealt { t: 2000 + i * 500, to: 1, spell: Some("S".into()) }).collect();
    let area = || Area { kind: Kind::Circle, range: vec![900.], radius: vec![250.], ..Default::default() };
    assert!(v.iter().all(|h| flashes(area(), &v, |_| (), h.t as f64 + 5.).0 == 1));
    assert_eq!(flashes(area(), &v, |_| (), 12_000.).0, 0);
}
#[test]
fn damage_close_to_the_landing_is_the_landing() {
    let area = || Area { kind: Kind::Circle, range: vec![900.], radius: vec![250.], ..Default::default() };
    let at = |hit: Ms, t| flashes(area(), &[Dealt { t: hit, to: 1, spell: Some("S".into()) }], |_| (), t);
    // later than worked out (1500), and sooner
    assert_eq!((at(1560, 1510.).0, at(1560, 1565.).0, at(1450, 1455.).0), (0, 1, 1));
    assert!(at(1450, 1505.).1 < 0.4, "one flash, not two");
}
/// When the first cast lands, as `view` knows it (at `t`, or once it is clear): it goes off at 1.0 s with no windup, aimed at [0, 800]; `notes` are (leaves, ends, to).
fn lands_with(area: Area, notes: &[(Ms, Ms, i16)], view: Option<Team>, change: impl Fn(&mut Segment)) -> f64 {
    lands_at(area, notes, view, change, 1400.).unwrap()
}
fn lands_at(area: Area, notes: &[(Ms, Ms, i16)], view: Option<Team>, change: impl Fn(&mut Segment), t: f64) -> Option<f64> {
    let cast = |t| Cast { by: 0, slot: 0, t, aim: Some([0, 800]), target: None, stopped: false, spell: "S".into(), windup: 0, total: 0, until: None };
    let note = |n: &(Ms, Ms, i16)| Projectile { by: 0, slot: 0, t: n.0, from: [0, 0], to: [0, n.2], speed: 1300, end: Some(n.1), spell: "SMis".into() };
    let stands = |_| Champion { places: Places::new(&[[0, 0]; N + 1]), ..Default::default() };
    let mut part =
        Segment { champions: (0..10).map(stands).collect(), casts: vec![cast(1000)], projectiles: notes.iter().map(note).collect(), ..Default::default() };
    change(&mut part);
    let meta = Meta { end: 30_000, players: vec![Player { champion: "A".into(), ..Default::default() }; 10], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default(); 10], ..Default::default() }, None, None, &[part])).unwrap();
    let one = |name: &str, area| Spell { name: name.into(), root: "s".into(), slot: Some(0), area, ..Default::default() };
    let missile = Area { kind: Kind::Line, half: vec![60.], flies: true, ..Default::default() };
    let a = Timing { name: "a".into(), spells: vec![one("s", area), one("smis", missile)], ..Default::default() };
    let (timings, index) = (Timings { patch: String::new(), characters: vec![a], ..Default::default() }, Index::default());
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    crate::spells::landing(&r, &o, &cast(1000), t).map(|x| x.hits)
}
/// Orianna's ball: it is thrown in sight of the others, but flies from somewhere in the dark.
#[test]
fn when_an_area_lands_does_not_tell_from_how_far_away_its_shot_came() {
    let lands = |view, far: i16, end| {
        let area = Area { kind: Kind::Circle, range: vec![900.], radius: vec![250.], speed: Some(1000.), ..Default::default() };
        lands_with(area, &[(1000, end, 800)], Some(view), |s| {
            s.champions[0].seen = vec![(0, SEGMENT_MS)];
            s.projectiles[0].from = [far, 800];
        })
        .round()
    };
    assert_eq!([lands(Team::Red, 900, 1700), lands(Team::Red, 500, 1300)], [1800.; 2], "as if she threw it herself");
    assert_eq!([lands(Team::Blue, 900, 1700), lands(Team::Blue, 500, 1300)], [1700., 1300.]);
}
#[test]
fn an_area_waits_for_the_missile_that_leaves_later() {
    let area = || Area { kind: Kind::Circle, range: vec![900.], radius: vec![350.], ..Default::default() };
    let lands = |notes: &[_]| lands_with(area(), notes, None, |_| ());
    // thrown twice: the first one counts
    assert_eq!(lands(&[(1570, 2170, 800), (1270, 1870, 800)]), 1870.);
    // none comes, too late, or elsewhere; and where the data says when it lands
    assert_eq!([lands(&[]), lands(&[(1450, 2050, 800)]), lands(&[(1270, 1870, 300)])], [1000.; 3]);
    assert_eq!(lands_with(Area { delay: Some(0.5), ..area() }, &[(1270, 1870, 800)], None, |_| ()), 1500.);
    // whether it comes is not known before it does, nor that it will not
    let known = |notes: &[_], t| lands_at(area(), notes, None, |_| (), t);
    assert_eq!([1000., 1260., 1270.].map(|t| known(&[(1270, 1870, 800)], t)), [None, None, Some(1870.)]);
    assert_eq!([1260., 1399., 1400.].map(|t| known(&[], t)), [None, None, Some(1000.)]);
}
#[test]
fn a_shot_that_leaves_later_and_from_behind_flies_once() {
    // cast at 1.0 s with 0.5 s of windup; the data says it leaves 0.6 s later, in the replay it does after 0.25 s, 600 behind
    let a = || Area { kind: Kind::Line, range: vec![3000.], half: vec![100.], speed: Some(1000.), delay: Some(0.6), ..Default::default() };
    let shot = |t| Projectile { by: 0, slot: 0, t, from: [0, -600], to: [300, 2400], speed: 1000, end: Some(t + 3000), spell: "SMis".into() };
    let of = |leaves: Option<Ms>, t| drawn(a(), |_, p| p.extend(leaves.map(shot)), t);
    // (its own is 100 to each side, the one in the replay 60)
    let wide = |v: &[Shape], size| v.iter().any(|s| matches!(s, Shape::Band { half, .. } if *half == size));
    let late = of(Some(1750), 2300.);
    assert!(wide(&late, 60.) && !wide(&late, 100.), "{late:?}");
    // none in the replay, or one that comes too late to be its own
    assert!(wide(&of(None, 2300.), 100.) && wide(&of(Some(2200), 2300.), 100.));
    // before it leaves, nothing tells of it
    assert_eq!([1200., 1600., 1740.].map(|t| of(Some(1750), t)), [1200., 1600., 1740.].map(|t| of(None, t)));
}
#[test]
fn a_held_lane_shows_until_it_is_let_go() {
    // held from 1.0 s, for 2 s at most
    let of = |stops, until: Option<Ms>, t| {
        let area = Area { kind: Kind::Line, range: vec![700.], half: vec![100.], charged: true, stops, ..Default::default() };
        let held = |c: &mut Cast, _: &mut Vec<Projectile>| (c.windup, c.total, c.until) = (0, 2000, until);
        let v = drawn_colours(area, held, vec![], t);
        // (how far it has filled, and how strong)
        let fill = v.iter().find_map(|d| match d.shape {
            Shape::Band { from: [0., 0.], to, half: 100. } => Some((to[1], d.colour[3])),
            _ => None,
        });
        (fill, format!("{v:?}"))
    };
    let lane = |until, t| of(Stops::Unknown, until, t);
    assert_eq!(lane(Some(2500), 2000.).0, Some((350., 0.16)), "half of the time, half of it");
    assert_eq!(lane(Some(2500), 2000.).1, lane(Some(2100), 2000.).1, "when it is let go is not told before");
    assert_eq!(lane(Some(2500), 2510.).0.map(|x| (x.0, x.1 > 0.35)), Some((700., true)), "all of it as it hits");
    // over, nobody knows until when, or one that turns and shoots only then
    assert_eq!([lane(Some(2500), 2900.).0, lane(None, 2000.).0, lane(Some(900), 2000.).0, of(Stops::Never, Some(2500), 2000.).0], [None; 4]);
}
#[test]
fn a_spell_on_somebody_shows_as_it_takes_hold_of_them() {
    // cast on champion 1, 800 north, at 1.0 s with 0.5 s of windup; its first damage comes at once, or a second later
    let of = |hit: Ms, t| {
        let dealt = vec![Dealt { t: hit, to: 1, spell: Some("S".into()) }];
        drawn_with(Area { kind: Kind::Target, range: vec![700.], ..Default::default() }, |c, _| c.target = Some(1), dealt, t)
    };
    let line = |v: &[Shape]| v.iter().any(|s| matches!(s, Shape::Band { from: [0., 0.], to: [0., 800.], .. }));
    assert_eq!([1510, 2500].map(|hit| [1400., 1560., 2400.].map(|t| line(&of(hit, t)))), [[false, true, false]; 2]);
}
#[test]
fn a_shot_that_another_part_sends_off_flies_once() {
    // cast at 1.5 s without a windup, at (0, 5000); what flies is another part, from `from` on, after 0.2 s
    let a = || Area { kind: Kind::Line, range: vec![5000.], half: vec![100.], speed: Some(1000.), ..Default::default() };
    let of = |from: Option<[i16; 2]>, windup: u16, t| {
        let shot = |from| Projectile { by: 0, slot: 0, t: 1700, from, to: [0, 5000], speed: 1000, end: Some(6000), spell: "SMis".into() };
        let change = |c: &mut Cast, p: &mut Vec<_>| {
            (c.t, c.windup) = (1500 - Ms::from(windup), windup);
            p.extend(from.map(shot));
        };
        let v = drawn(a(), change, t);
        [100., 60.].map(|size| v.iter().any(|s| matches!(s, Shape::Band { half, .. } if *half == size)))
    };
    // from him, and from elsewhere: only that one, and nothing before it leaves
    for from in [[0, 0], [900, 0]] {
        assert_eq!([1650., 2200.].map(|t| of(Some(from), 0, t)), [[false; 2], [false, true]]);
    }
    // none comes (nothing of Ryze's R is ever recorded as flying): as the data says
    assert_eq!([1650., 2200.].map(|t| of(None, 0, t)), [[true, false]; 2]);
    // with a windup the first part flies itself, and the other one is a second part of it
    assert_eq!(of(Some([0, 200]), 250, 2200.), [true, true]);
}
#[test]
fn a_missile_that_leaves_later_is_of_the_last_cast_and_in_sight() {
    let area = || Area { kind: Kind::Circle, range: vec![900.], radius: vec![350.], ..Default::default() };
    let note = [(1270, 1870, 800)];
    // cast again in between: it may be that one's
    let again = |t| lands_with(area(), &note, None, |s| s.casts.push(Cast { t, ..s.casts[0].clone() }));
    assert_eq!([again(1200), again(1300)], [1000., 1870.]);
    // the other team loses sight of her before she throws, or after
    let lost = |t| lands_with(area(), &note, Some(Team::Red), |s| s.champions[0].seen = vec![(0, t)]);
    assert_eq!([lost(1200), lost(1400)], [1000., 1870.]);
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
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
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
    let o = Options { timings: &t, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    let c = r.casts(4500., 3000).next().unwrap().clone();
    let far = |p| outside(&r, &o, &c, 4500., p).unwrap().round();
    assert_eq!((far([40., 100.]), far([80., 100.]), far([0., 600.]), far([80., 540.])), (0., 30., 100., 50.));
}
/// An attack of 0.29 s is 0.24 s long for somebody who attacks 1.5 times as fast, if half of it counts.
#[test]
fn the_clip_of_an_attack_goes_faster_by_the_share_that_its_record_says() {
    let half = Spell { name: format!("strong/attack{}", Timing::SHARE), cast: Some(0.5), ..Default::default() };
    let t = Timing { spells: vec![half], ..Default::default() };
    let at = |who: &str, faster: f64| t.sped(who, faster).map(|x| (x * 100.).round());
    assert_eq!([at("strong/attack", 1.), at("strong/attack", 1.5), at("strong/attack", 2.)], [Some(100.), Some(120.), Some(133.)]);
    assert_eq!(at("other/attack", 2.), None, "it goes as drawn");
}
/// The recording says when an ordinary shot leaves; what the share is for has none.
#[test]
fn the_share_of_an_ordinary_attack_changes_nothing_in_a_replay() {
    let strike = Strike { spell: "slowbasicattack".into(), clip: "Attack1".into(), cast: 0.3, total: 1.5, missile: None };
    let share = Spell { name: format!("slowbasicattack{}", Timing::SHARE), cast: Some(0.25), ..Default::default() };
    let without = Timing { attacks: vec![strike], attack_speed: 0.7, ..Default::default() };
    let with = Timing { spells: vec![share], ..without.clone() };
    assert_eq!((without.windup_share(), with.windup_share()), (1., 0.25));
    let r = game();
    let b = r.champion_body(0, 1100.).unwrap();
    let rate = |t: &Timing| crate::champion::attack_rate(&b, &clips::Clips { t: Some(t), ..Default::default() }, &b.c.attacks[0]);
    assert_eq!(rate(&without), rate(&with));
}
#[test]
fn an_attack_begun_under_a_state_is_the_one_the_state_says() {
    let own = Spell { name: "strong/attack".into(), clip: "Special".into(), ..Default::default() };
    let k = clips::Clips { instead: Some((1000, 2000, &own)), ..Default::default() };
    let at = |t, stopped| k.instead(&Attack { t, target: None, fired: None, hit: Some(t + 300), stopped, slot: Some(64), spell: None }).is_some();
    assert_eq!([at(1500, None), at(1500, Some(1533)), at(900, None), at(2100, None)], [true, true, false, false]);
    assert!(!at(1500, Some(1700)), "really broken off");
    // and so is what it shows on whom it hits
    let t = Timings { characters: vec![Timing { name: "a".into(), attacks: vec![Strike { spell: "plain".into(), ..Default::default() }], ..Default::default() }], ..Default::default() };
    let makes = |t0| crate::effects::makes(&t, "a", &k, &Attack { t: t0, target: None, fired: None, hit: Some(t0 + 300), stopped: None, slot: Some(64), spell: None }).unwrap();
    assert_eq!([makes(1500), makes(2100)], ["strong/attack", "plain"]);
}
#[test]
fn an_attack_with_a_name_of_its_own_goes_off_at_the_usual_time() {
    // (its record says 0.48 s, the usual one is 0.25 s)
    let at = |came| clips::goes_off(0.48, 0.25, came);
    assert_eq!([at(None), at(Some(0.23)), at(Some(0.3)), at(Some(0.6))], [0.25, 0.25, 0.3, 0.48]);
    assert_eq!([None, Some(0.1), Some(0.4)].map(|c| clips::goes_off(0.25, 0.38, c)), [0.38, 0.25, 0.38], "nor is it always later");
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
    let at = |t| unit::swing((&r, None), &k, &v, t, |_| [0., 0.]);
    assert!(at(19_990.).is_none());
    let b = at(20_100.).unwrap();
    assert_eq!((b.start, b.went, b.hit, b.landed), (20_000., 20_267., 20_900, true));
    // it hit nobody: the arm goes up all the same
    let b = at(24_100.).unwrap();
    assert_eq!((b.start, b.went, b.landed), (24_000., 24_250., false));
}
#[test]
fn a_turrets_shot_leaves_and_hits_as_much_sooner_as_its_file_says() {
    let (r, timings) = (game(), timings());
    let k = clips::Clips { t: timings.of("turret"), ..Default::default() };
    let s = |start: Option<Ms>, late, hit| ovr_player::Swing { start, fired: start.map(|s| s + late), slot: None, target: 1, hit };
    let at = |one: ovr_player::Swing, t| unit::flown((&r, None), &k, &one, true, t, |_| [0., 0.]).map(|b| (b.0.start, b.0.went, b.0.hit));
    // (its file has 0.25 s)
    let late = s(Some(20_000), 350, Some(20_900));
    assert_eq!([at(late, 20_249.), at(late, 20_250.)], [None, Some((20_000., 20_250., 20_800))]);
    assert_eq!(at(s(Some(20_000), 200, Some(20_900)), 21_000.), Some((20_000., 20_200., 20_900)), "never later than the replay has it");
    assert_eq!(at(s(Some(20_000), 350, None), 21_000.), None, "it did a champion no damage: nobody knows why");
    let known = |turret| unit::flown((&r, None), &k, &s(None, 0, Some(20_900)), turret, 21_000., |_| [0., 0.]).map(|b| (b.0.start, b.0.went, b.0.hit));
    assert_eq!(known(true), known(false), "without a start it is as any other");
}
#[test]
fn only_caster_minions_and_turrets_shoot_when_their_file_says() {
    // it begins at 3.0 s, leaves by the replay at 3.35 s and hits champion 0 at 4.2 s; the file has 0.25 s
    let (mut timings, index) = (timings(), Index::default());
    timings.characters.insert(1, Timing { name: "sru_chaosminionsiege".into(), ..timings.characters[0].clone() });
    let of = |kind| {
        let r = game_of(|_| (), |u| (u.kind, u.strikes, u.starts, u.windups) = (kind, Marks::new([(4200, 0)]), Marks::new([(3000, 0)]), vec![350]));
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let s = crate::effects::shots(&r, 4000., &o, &|_| true).into_iter().find(|s| s.by == 0x4000_1000).unwrap();
        (s.start, s.end)
    };
    assert_eq!([of(UnitKind::Caster), of(UnitKind::Siege)], [(3250., 4100.), (3350., 4200.)]);
}
#[test]
fn a_minions_shot_keeps_its_teams_shape_in_the_colour_of_the_side_it_is_shown_as() {
    let (mut timings, index) = (timings(), Index::default());
    timings.characters.iter_mut().find(|c| c.name == "sru_chaosminionranged").unwrap().attacks[0].spell = "chaosblow".into();
    let r = game_of(|_| (), |u| (u.kind, u.strikes, u.starts, u.windups) = (UnitKind::Caster, Marks::new([(4200, 0)]), Marks::new([(3000, 0)]), vec![350]));
    let of = |follow| {
        let colours = Colours::of(follow);
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours, bare: &[], lit: &|_, _| false };
        crate::effects::shots(&r, 4000., &o, &|_| true).into_iter().find(|s| s.by == 0x4000_1000).unwrap().spell
    };
    assert_eq!([of(Some(0)), of(Some(5))], ["chaosblow", "chaosblow/other"]);
}
#[test]
fn a_turrets_shot_ends_at_whom_it_hits_wherever_they_went() {
    // it begins at 29.0 s and hits champion 0 at 30.0 s, who walks on all the while; its file has 0.25 s
    let r = game_with(|t| (t.buildings[0].starts, t.buildings[0].windups) = (Marks::new([(29_000, 0)]), vec![350]));
    let (timings, index) = (timings(), Index::default());
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    let at = |t| crate::effects::shots(&r, t, &o, &|_| true).into_iter().find(|s| s.by == 0x4000_2000).map(|s| (s.start, s.end, s.at[0]));
    let place = |t| r.place_of(0, t).unwrap()[0] as f32;
    assert!(at(29_240.).is_none() && place(29_900.) > place(29_250.) + 100.);
    let (start, end, x) = at(29_950.).unwrap();
    assert!((start, end) == (29_250., 29_900.) && (x - place(29_900.)).abs() < 1., "{start} {end} {x}");
    assert!(stage(&r, 29_890., &o).shapes.len() > stage(&r, 29_910., &o).shapes.len(), "and the plain one is gone then");
}
#[test]
fn a_shot_flies_on_to_where_its_target_fell() {
    // the minion walks from (0, 3000) to (0, 0), 300 a second, and is gone at 6.0 s: at (0, 1230). The turret at (0, 0) shoots at 5.0 s
    let (timings, index) = (timings(), Index::default());
    let all = |view, seen: Vec<(Ms, Ms)>, begins: Ms| {
        let r = game_of(
            |t| (t.buildings[0].at, t.buildings[0].starts, t.buildings[0].windups) = ([0, 0], Marks::new([(begins, 0x4000_1000)]), vec![250]),
            |u| (u.gone, u.seen) = (Some(6000), [seen.clone(), vec![]]),
        );
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let of = |t| crate::effects::shots(&r, t, &o, &|_| true).into_iter().find(|s| s.by == 0x4000_2000).map(|s| (s.start, s.end, s.at[2].round(), s.hits));
        [begins + 240, 5700, 6200, 7000].map(|t| of(f64::from(t)))
    };
    // (1230 at 1000 a second)
    let [before, first, flies, there] = all(None, vec![], 5000);
    assert!(before.is_none() && flies.is_some_and(|f| (f.0, f.1) == (5250., 6480.) && f.2 > 900. && f.2 < 1000.), "{flies:?}");
    assert_eq!(there, Some((5250., 6480., 1230., None)), "and no flash is known of a turret");
    let blue = Some(Team::Blue);
    assert_eq!(all(blue, vec![(100, 6000)], 5000)[1..3], [first, flies]);
    assert_eq!(all(blue, vec![(100, 5900)], 5000)[1..3], [first, None], "nobody saw where it fell, and nothing says so before");
    assert!(first.is_some());
    assert_eq!(all(None, vec![], 4000)[2], None, "it should have been hit long before it fell");
}
#[test]
fn helpers_with_a_champions_name_are_not_drawn() {
    let r = game();
    assert!(crate::unit::helper(&r, "test") && crate::unit::helper(&r, "other"));
    assert!(!crate::unit::helper(&r, "sru_blue") && !crate::unit::helper(&r, "monkeyking"));
}

/// `f` with the picture at a time for whom `follow` follows.
fn seen_by(follow: Option<u8>, t: f64) -> Stage {
    let (r, timings, index) = (game(), timings(), Index::default());
    let thing = |kind: &str, x| Thing { model: format!("unit/{kind}"), name: "T".into(), at: [x, 7., 5000.], turn: 1., scale: 1. };
    let things = [thing("turret", 5010.), thing("turret_3", 9000.)];
    let colours = Colours::of(follow);
    stage(&r, t, &Options { timings: &timings, index: &index, model: &|_| None, things: &things, ground: &|_, _| 0., view: None, follow: None, colours, bare: &[], lit: &|_, _| false })
}
#[test]
fn minions_and_towers_look_like_the_followed_players_side() {
    let models = |follow| -> Vec<String> { seen_by(follow, 1000.).actors.into_iter().filter(|a| a.id >= 10).map(|a| a.model).collect() };
    let of_map = ["unit/sru_chaosminionranged", "unit/turret", "unit/turret_3"];
    assert_eq!((models(None), models(Some(0))), (of_map.map(String::from).to_vec(), of_map.map(String::from).to_vec()));
    // (each keeps its own shape, only the colours change)
    assert_eq!(models(Some(5)), ["unit/sru_chaosminionranged_1", "unit/turret_1", "unit/turret_2"]);
}
#[test]
fn the_quick_look_at_who_is_there_finds_the_same() {
    let (r, timings, index) = (game(), timings(), Index::default());
    let things = [Thing { model: "unit/turret".into(), name: "T".into(), at: [5010., 7., 5000.], turn: 1., scale: 2. }];
    for view in [None, Some(Team::Blue), Some(Team::Red)] {
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &things, ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let plain = |s: Stage| -> Vec<_> { s.actors.into_iter().map(|a| (a.id, a.model, a.at, a.height, a.scale)).collect() };
        assert!(bodies(&r, 1000., &o, &|_| false).actors.iter().all(|a| a.id < 10));
        for t in (0..600).map(|i| f64::from(i) * 100.) {
            assert_eq!(plain(bodies(&r, t, &o, &|_| true)), plain(stage(&r, t, &o)), "{t} {view:?}");
        }
    }
}
#[test]
fn only_the_look_goes_with_the_followed_player() {
    let plain = |follow| -> Vec<_> { seen_by(follow, 1000.).actors.into_iter().map(|a| (a.id, a.at, a.turn, a.now)).collect() };
    assert!(plain(None) == plain(Some(5)));
}
#[test]
fn a_shot_has_the_colour_of_its_side() {
    let shot = |follow| seen_by(follow, 1650.).shapes[0].colour[..3].to_vec();
    assert_eq!((shot(None), shot(Some(5))), (spells::colour(Team::Blue, 9).to_vec(), spells::colour(Team::Red, 9).to_vec()));
}
#[test]
fn what_has_one_look_keeps_it() {
    let red = Colours::of(Some(5));
    for (is, shown) in [("unit/inhibitor_3", "unit/inhibitor_2"), ("unit/nexus", "unit/nexus_1"), ("own/turret_red", "own/turret_blue"), ("unit/sruap_turret_order5", "unit/sruap_turret_order5")] {
        assert_eq!(thing_look(is, red), shown);
        assert_eq!(thing_look(is, Colours::default()), is);
    }
}
#[test]
fn a_pack_without_a_sides_body_in_the_other_colour_shows_the_other_sides() {
    for (lacks, has) in [
        ("unit/sru_orderminionmelee_1", "unit/sru_chaosminionmelee"),
        ("unit/sru_chaosminionsuper_1", "unit/sru_orderminionsuper"),
        ("unit/turret_1", "unit/turret_3"),
        ("nexus_2", "nexus"),
    ] {
        assert_eq!(in_its_place(lacks).as_deref(), Some(has));
    }
    for own in ["unit/sru_orderminionmelee", "unit/sru_orderminionmelee_14", "unit/turret_3", "unit/turret", "champion/jinx_1", "unit/turretovergrowth_2"] {
        assert_eq!(in_its_place(own), None, "{own}");
    }
}
#[test]
fn a_shot_at_an_inhibitor_or_a_nexus_flies_to_where_the_file_says_it_stands() {
    let (timings, index) = (timings(), Index::default());
    const CRYSTAL: Who = 0x4000_0071;
    const CORE: Who = 0x4000_0072;
    let at = |target| {
        let mut r = game_of(
            |t| {
                let one = Building { id: CRYSTAL, kind: BuildingKind::Crystal, at: [0, 3400], ..t.buildings[0].clone() };
                t.buildings.push(one);
            },
            |u| (u.kind, u.strikes, u.starts, u.windups) = (UnitKind::Caster, Marks::new([(4200, target)]), Marks::new([(3000, target)]), vec![350]),
        );
        let core = Building { id: CORE, kind: BuildingKind::Core, at: [0, 3500], ..r.tables().unwrap().buildings[0].clone() };
        r.push(&ovr_player::format::with_structures(vec![], &Structures { nexuses: vec![core], open: vec![] })).unwrap();
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let flies = crate::effects::shots(&r, 4000., &o, &|_| true).into_iter().any(|s| s.by == 0x4000_1000);
        (flies, r.place_of(target, 4000.))
    };
    assert_eq!([at(CRYSTAL), at(CORE)], [(true, Some([0., 3400.])), (true, Some([0., 3500.]))]);
    assert_eq!(at(0x4000_0fff), (false, None), "and nothing flies to what nobody knows");
}
#[test]
fn a_nexus_has_the_number_that_the_file_has_for_it() {
    let (timings, index) = (timings(), Index::default());
    const CORE: Who = 0x4000_0072;
    let thing = |model: &str, x| Thing { model: model.into(), name: "T".into(), at: [x, 7., 5000.], turn: 0., scale: 1. };
    let things = [thing("unit/turret", 5010.), thing("unit/nexus", 900.)];
    let ids = |told: bool| {
        let mut r = game();
        let turret = r.tables().unwrap().buildings[0].clone();
        if told {
            let core = Building { id: CORE, kind: BuildingKind::Core, at: [890, 5000], ..turret.clone() };
            r.push(&ovr_player::format::with_structures(vec![], &Structures { nexuses: vec![core], open: vec![] })).unwrap();
        }
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &things, ground: &|_, _| 0., view: Some(Team::Red), follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let of = |s: Stage| ["turret", "nexus"].map(|m| s.actors.iter().find(|a| a.model.ends_with(m)).unwrap().id);
        assert_eq!(of(stage(&r, 1000., &o)), of(bodies(&r, 1000., &o, &|_| true)));
        (of(stage(&r, 1000., &o)), turret.id)
    };
    let ((new, turret), (old, _)) = (ids(true), ids(false));
    assert_eq!((new, old), ([turret, CORE], [turret, 1001]), "in games that do not tell it, one that nobody else has");
}
#[test]
fn who_is_seen_and_what_only_stands_there() {
    with(|at| {
        assert!(who(&at(5000.), 0).seen && !who(&at(52_000.), 0).seen, "a champion, and the body");
        let s = at(5000.);
        assert!(s.actors.iter().any(|a| a.model.contains("minion")) && s.actors.iter().all(|a| a.seen == !a.model.contains("turret")), "a building stands there anyway");
    });
}
#[test]
fn nobody_is_seen_any_more_when_sight_of_them_ends() {
    let me = Champion { places: Places::new(&(0..=N).map(|i| [0, if i < 20 { 0 } else { 400 }]).collect::<Vec<_>>()), jumps: vec![20], seen: vec![(1000, 2000)], ..Default::default() };
    let mut r = Replay::default();
    let meta = Meta { end: 30_000, players: vec![Player::default()], ..Default::default() };
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default()], ..Default::default() }, None, None, &[Segment { t0: 0, champions: vec![me], ..Default::default() }])).unwrap();
    let (timings, index) = (Timings { patch: String::new(), characters: vec![], ..Default::default() }, Index::default());
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: Some(Team::Red), follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    assert_eq!([1999., 2000., 2001.].map(|t| fog::seen(&r, &o, 0, t)), [true, false, false]);
    assert_eq!(fog::known_place(&r, &o, 0, 2500.), Some([0., 0.]), "not where they blinked to just then");
}
/// Champion 0 is 400 further on from 2.0 s on, and leaps from 5.0 to 6.0 s, 100 each tenth: where the line of each begins that the others see.
#[test]
fn a_blink_or_leap_out_of_the_dark_does_not_tell_from_where() {
    let drawn = |seen: Vec<(Ms, Ms)>, t: f64| {
        let z = |i: usize| (i.clamp(50, 60) as i16 - 50) * 100 + if i < 20 { 0 } else { 400 };
        let me = Champion { places: Places::new(&(0..=N).map(|i| [0, z(i)]).collect::<Vec<_>>()), jumps: vec![20], dashes: vec![(5000, 6000, false)], seen, ..Default::default() };
        let player = || Player { champion: "A".into(), ..Default::default() };
        let meta = Meta { end: 30_000, players: (0..6).map(|_| player()).collect(), ..Default::default() };
        let segment = Segment { t0: 0, champions: std::iter::once(me).chain((0..5).map(|_| Champion { places: Places::new(&vec![[5000, 5000]; N + 1]), ..Default::default() })).collect(), ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables { players: vec![PlayerTable::default(); 6], ..Default::default() }, None, None, &[segment])).unwrap();
        let (timings, index) = (Timings { patch: String::new(), characters: vec![], ..Default::default() }, Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: Some(Team::Red), follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        stage(&r, t, &o).shapes.into_iter().map(|d| d.shape).collect::<Vec<_>>()
    };
    let begins = |seen, t| drawn(seen, t).iter().find_map(|s| if let Shape::Band { from, .. } = s { Some(from[1].round()) } else { None });
    let rings = |seen, t| drawn(seen, t).iter().any(|s| matches!(s, Shape::Disc { at: [_, z], .. } if z.round() == 400.));
    assert_eq!([begins(vec![(1000, 9000)], 2100.), begins(vec![(2000, 9000)], 2100.), begins(vec![(1930, 9000)], 2100.)], [Some(0.), None, None]);
    let ring = |seen: Vec<(Ms, Ms)>| rings(seen, 2250.);
    assert_eq!([ring(vec![(1000, 9000)]), ring(vec![(2210, 9000)])], [true, false], "nor where they came out unseen");
    assert_eq!([begins(vec![(1000, 9000)], 5800.), begins(vec![(5500, 9000)], 5800.)], [Some(400.), Some(900.)]);
}
