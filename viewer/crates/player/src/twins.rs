//! Two invented games that are the same but for one thing: what the page says of a moment has to be the same in both, if that thing is only known
//! later (`later`), or if it happened where the team did not see it (`unseen`). One rule a test, and each proves too that the thing does show where
//! it is known.
use crate::waits::presses;
use crate::more::foes;
use crate::Replay;
use ovr_format::*;
use std::sync::LazyLock;

const NOW: Ms = 20_000;
const N: usize = (SEGMENT_MS / PLACE_MS) as usize;
/// Red's jungler was seen last at this moment.
const GONE: Ms = 15_000;

/// Blue's 0 stands across from red's 5, both in sight. Red's jungler 6 walks to the east, out of sight since `GONE`.
#[derive(Clone)]
struct World {
    meta: Meta,
    tables: Tables,
    shown: Shown,
    coach: Coach,
    part: Segment,
    fights: Fights,
    purses: Purses,
}
fn card(t: Ms, t1: Ms, lead: i16) -> Fight {
    let side = |p| vec![Fighter { player: p, hp: 600, hp_max: 800, damage: 450, does: Does::Fights, ready: vec![] }];
    // (word and times go together, else the page waits)
    let (says, kill, die) = if lead > 0 { (Says::Ahead, 42, 300) } else { (Says::Behind, 300, 42) };
    let why = String::new();
    Fight { t, t1, says, lead, kill, die, falls: [Some(5), None], why, back: None, turret: None, sides: [side(0), side(5)], unseen: vec![], gone: vec![] }
}
fn advice(t: Ms, t1: Ms, now: &str) -> Advice {
    Advice { t, t1, now: now.into(), why: "why".into(), next: None, mark: Mark::None, did: None }
}
fn note(t: Ms, t1: Ms, name: &str) -> Moment {
    Moment { t, t1, name: name.into(), detail: "how it went".into(), ask: None, mark: Mark::Bad, tool: "trade".into() }
}
fn draw(t: Ms, t1: Ms) -> Draw {
    Draw { t, t1, shape: Shape::Say, tone: Tone::Plain, text: "here".into() }
}
fn casts(w: &mut World, h: u8, row: (Ms, u8, Ms)) {
    w.tables.players[usize::from(h)].cooldowns.push(row);
    w.part.casts.extend(presses(h, &[row]));
}
fn world() -> World {
    let stands = |at: Point| Champion {
        places: Places::new(&vec![at; N + 1]),
        hp: Steps::new([(0, 600)]),
        hp_max: Steps::new([(0, 800)]),
        seen: vec![(0, SEGMENT_MS)],
        ..Default::default()
    };
    let mut champions: Vec<Champion> = (0..10).map(|h| stands([1000 + h * 1000, 12_000])).collect();
    (champions[0], champions[5]) = (stands([5000, 5000]), stands([5600, 5000]));
    champions[6].places = Places::new(&(0..=N).map(|i| [i as i16 * 10, 0]).collect::<Vec<_>>());
    champions[6].seen = vec![(0, GONE)];
    let player = |h: usize| Player {
        champion: "Zac".into(),
        name: format!("P{h}"),
        spells: ["Q", "W", "E", "R", "Flash", if h % 5 == 1 { "SummonerSmite.png" } else { "Dot" }].map(String::from).to_vec(),
        ..Default::default()
    };
    let meta = Meta { end: SEGMENT_MS, players: (0..10).map(player).collect(), pov: Some(0), ..Default::default() };
    let table = PlayerTable { level: Steps::new([(0, 3)]), gold: Steps::new([(0, 500)]), cooldowns: vec![(2000, 0, 24_000)], ..Default::default() };
    let coach = Coach { moments: vec![note(5000, 8000, "Should have gone in")], plan: vec![advice(18_000, 22_000, "Go in")], draws: vec![draw(19_000, 21_000)] };
    World {
        meta,
        tables: Tables { players: vec![table; 10], ..Default::default() },
        shown: Shown::default(),
        coach,
        part: Segment { champions, casts: (0..10).flat_map(|h| presses(h, &[(2000, 0, 24_000)])).collect(), ..Default::default() },
        fights: Fights { me: Some(0), why_not: String::new(), list: vec![card(19_000, 21_000, 40)] },
        purses: Purses { of: vec![Steps::new([(0, 500)]); 10] },
    }
}
fn open(w: &World) -> Replay {
    let f = write(&w.meta, &w.tables, Some(&w.coach), Some(&w.shown), std::slice::from_ref(&w.part));
    let f = with_ranges(f, &Ranges { from: vec![Steps::new([(0, 700)]); 10], body: vec![Steps::new([(0, 50)]); 10], marked: vec![] });
    let mut r = Replay::default();
    r.push(&with_purses(with_fights(f, &w.fights), &w.purses)).unwrap();
    r.look_with(Some(Team::Blue));
    r
}
/// What the page has for player 0 and his team. When something will end is not said, so it does not count.
fn page(r: &Replay, t: Ms) -> Vec<(&'static str, String)> {
    let (me, at, blue) = (0, f64::from(t), Some(Team::Blue));
    let (you, all) = (Some(me), r.champions(at));
    let open: Vec<_> = r.notes_in_order(you).into_iter().filter(|i| r.note_open(you, t, *i, None, false)).map(|i| &r.coach(you).moments[i]).collect();
    let there = |w| r.visible_to(blue, w, at);
    let gold = |p| r.gold_for(blue, p, at, 1500).iter().map(|g| (p, *g, r.paid_at(blue, g))).collect::<Vec<_>>();
    let small = (r.units_for(blue, at).map(|u| (u.unit.id, u.at, u.hp)).collect::<Vec<_>>(), r.pings_for(blue, at, 1500).collect::<Vec<_>>());
    let seen: Vec<_> = all.iter().filter(|c| r.seen_by(blue, c, t)).collect();
    vec![
        ("now", format!("{:?}", r.advice(you, t).map(|a| Advice { t1: 0, ..a.clone() }))),
        ("note", format!("{:?}", r.note_at(you, t, None, |_| true).map(|i| &r.coach(you).moments[i]))),
        ("notes", format!("{open:?}")),
        ("draws", format!("{:?}", r.draws(you, t).map(|d| Draw { t1: 0, ..d.clone() }).collect::<Vec<_>>())),
        ("strip", format!("{:?}", r.stretches_until(me, t))),
        ("fight", format!("{:?}", r.fight_card(you, t).map(|f| f.map(|f| Fight { t1: 0, ..f })))),
        ("champions", format!("{seen:?}")),
        ("panel", format!("{:?}", (0..10).map(|h| r.score_for(blue, h, t)).collect::<Vec<_>>())),
        ("lost", format!("{:?}", r.all_lost(me, t))),
        ("keys", format!("{:?}", foes(me).map(|p| r.keys(p, t)).collect::<Vec<_>>())),
        ("above", format!("{:?}", foes(me).map(|p| r.above(me, p, t, r.in_fights(me, t)[usize::from(p)])).collect::<Vec<_>>())),
        ("camps", format!("{:?}", r.camp_counts(me, t))),
        ("small map", format!("{small:?} {:?}", r.gone_for(blue, t).collect::<Vec<_>>())),
        ("heads", format!("{:?} {:?}", r.levels(&all, at, 1500, there), (0..10).map(gold).collect::<Vec<_>>())),
        ("circles", format!("{:?}", (r.own_circle(&all, me, t), r.circles(&all, me, t, false), r.duel(&all, me, t)))),
    ]
}
/// The one game all are held against, made once; and the same with red's jungler in sight all the time.
static ONE: LazyLock<(World, Replay)> = LazyLock::new(|| {
    let w = world();
    let r = open(&w);
    (w, r)
});
static IN_SIGHT: LazyLock<Replay> = LazyLock::new(|| {
    let mut w = ONE.0.clone();
    in_sight(&mut w);
    open(&w)
});
fn in_sight(w: &mut World) {
    w.part.champions[6].seen = vec![(0, SEGMENT_MS)];
}
fn twin(change: impl Fn(&mut World)) -> Replay {
    let mut w = ONE.0.clone();
    change(&mut w);
    open(&w)
}
/// What the page says otherwise at `t`.
fn differs(one: &Replay, two: &Replay, t: Ms) -> Vec<&'static str> {
    page(one, t).into_iter().zip(page(two, t)).filter(|(a, b)| a != b).map(|(a, _)| a.0).collect()
}
/// `change` is of a moment after `NOW`: nothing of it now, and `what` says it at `then`.
fn later(then: Ms, what: &str, change: impl Fn(&mut World)) {
    let two = twin(change);
    assert_eq!(differs(&ONE.1, &two, NOW), [""; 0], "told before it happened");
    let d = differs(&ONE.1, &two, then);
    assert!(d.contains(&what), "{what} does not show it at all: {d:?}");
}
/// `change` is of red's jungler while blue does not see him: nothing of it now, and `what` says it had he been in sight.
fn unseen(what: &str, change: impl Fn(&mut World)) {
    assert_eq!(differs(&ONE.1, &twin(&change), NOW), [""; 0], "nobody of blue saw that");
    let seen = twin(|w| {
        in_sight(w);
        change(w);
    });
    let d = differs(&IN_SIGHT, &seen, NOW);
    assert!(d.contains(&what), "{what} does not show it at all: {d:?}");
}

mod later {
    use super::*;

    #[test]
    fn when_the_word_changes() {
        later(20_500, "now", |w| w.coach.plan = vec![advice(18_000, 20_400, "Go in"), advice(20_400, 25_000, "Back off")]);
    }
    #[test]
    fn a_note_whose_story_still_runs() {
        later(20_500, "note", |w| w.coach.moments.push(note(17_000, 20_100, "Good chance taken")));
    }
    #[test]
    fn a_stretch_that_still_runs() {
        later(24_000, "strip", |w| w.coach.moments.push(note(19_500, 20_100, "Should have gone in")));
    }
    #[test]
    fn a_drawing() {
        later(20_500, "draws", |w| w.coach.draws.push(draw(20_100, 23_000)));
    }
    #[test]
    fn how_the_fight_card_goes_on() {
        later(20_500, "fight", |w| w.fights.list = vec![card(19_000, 20_100, 40), card(20_100, 22_000, -40)]);
    }
    #[test]
    fn a_death() {
        let dies = |w: &mut World| w.tables.players[5].dead = vec![(20_100, Some(28_000))];
        later(20_500, "fight", dies);
        later(20_500, "champions", dies);
        later(20_500, "circles", dies);
    }
    #[test]
    fn health() {
        let hurt = |w: &mut World| w.part.champions[5].hp = Steps::new([(0, 600), (20_100, 100)]);
        later(20_500, "champions", hurt);
        later(20_500, "fight", hurt);
    }
    #[test]
    fn a_step() {
        later(20_500, "champions", |w| {
            let mut v = w.part.champions[5].places.rows();
            v[201..].fill([9000, 5000]);
            w.part.champions[5].places = Places::new(&v);
        });
    }
    #[test]
    fn who_goes_out_of_sight() {
        later(24_000, "lost", |w| w.part.champions[5].seen = vec![(0, 20_100)]);
    }
    #[test]
    fn who_comes_into_sight() {
        later(20_500, "champions", |w| w.part.champions[6].seen.push((20_100, 25_000)));
    }
    #[test]
    fn a_cast() {
        for what in ["keys", "above"] {
            later(20_500, what, |w| casts(w, 5, (20_100, 0, 29_000)));
        }
    }
    #[test]
    fn level_items_minions_and_gold() {
        later(20_500, "panel", |w| w.tables.players[0].level = Steps::new([(0, 3), (20_100, 4)]));
        later(20_500, "panel", |w| w.tables.players[0].items.push((20_100, 0, Some(1055), 1)));
        later(20_500, "panel", |w| w.tables.players[0].minions.push(20_100));
        later(20_500, "panel", |w| w.purses.of[0] = Steps::new([(0, 500), (20_100, 50)]));
    }
    #[test]
    fn what_comes_on_the_small_map() {
        later(20_500, "small map", |w| w.part.units.push(monster(20_100, &[(20_100, 30_000)])));
        later(20_500, "small map", |w| w.part.units.push(monster(5000, &[(20_100, 30_000)])));
        later(20_500, "small map", |w| w.part.pings.push(Ping { by: 1, t: 20_100, kind: None, at: [3000, 3000] }));
    }
    #[test]
    fn what_is_written_over_the_heads() {
        later(20_500, "heads", |w| w.tables.players[5].level = Steps::new([(0, 3), (20_100, 4)]));
        later(20_500, "heads", |w| paid(w, 0, 20_100, 5));
    }
    #[test]
    fn control_and_a_way_home() {
        later(20_500, "champions", |w| w.part.champions[5].control = vec![(20_100, 21_000, "stun".into())]);
        later(20_500, "champions", |w| w.part.champions[5].recall = vec![(20_100, 28_100, true, false)]);
    }
}
/// A monster that stands there from `born`, seen by blue in `seen`.
pub(crate) fn monster(born: Ms, seen: &[(Ms, Ms)]) -> Unit {
    Unit {
        id: 0x4000_3000,
        kind: UnitKind::Monster,
        team: Team::Neutral,
        name: None,
        owner: None,
        born,
        gone: None,
        killer: None,
        legs: vec![Leg { t: 0, speed: 0, path: vec![[700, 700]], dash: false }],
        hp: Steps::default(),
        hp_max: Steps::default(),
        strikes: Marks::default(),
        starts: Marks::default(),
        slots: vec![],
        windups: vec![],
        walked: 0,
        seen: [seen.to_vec(), vec![]],
    }
}
/// Player `p` is paid for `on` at `t`.
fn paid(w: &mut World, p: usize, t: Ms, on: Who) {
    w.shown.gold.resize(10, vec![]);
    w.shown.gold[p].push(Gold { t, on, tenths: 3000 });
}
mod unseen {
    use super::*;

    /// Between the last look and now.
    const THEN: Ms = 17_000;

    #[test]
    fn where_he_walks() {
        unseen("champions", |w| {
            let mut v = w.part.champions[6].places.rows();
            v[155..].fill([9000, 5000]);
            w.part.champions[6].places = Places::new(&v);
        });
    }
    #[test]
    fn his_health() {
        unseen("champions", |w| w.part.champions[6].hp = Steps::new([(0, 600), (THEN, 100)]));
    }
    #[test]
    fn what_he_gains() {
        unseen("panel", |w| w.tables.players[6].level = Steps::new([(0, 3), (THEN, 4)]));
        unseen("panel", |w| w.tables.players[6].items.push((THEN, 0, Some(1055), 1)));
        unseen("panel", |w| w.tables.players[6].minions.push(THEN));
    }
    #[test]
    fn what_he_casts() {
        for what in ["keys", "above"] {
            unseen(what, |w| casts(w, 6, (THEN, 0, 29_000)));
        }
    }
    #[test]
    fn his_way_home() {
        unseen("champions", |w| w.part.champions[6].recall = vec![(THEN, 25_000, true, false)]);
    }
    /// Without a twin in which it is seen: the same thing where blue does see it.
    fn hidden(what: &str, hides: impl Fn(&mut World), shows: impl Fn(&mut World)) {
        assert_eq!(differs(&ONE.1, &twin(hides), NOW), [""; 0], "blue did not see that");
        assert!(differs(&ONE.1, &twin(shows), NOW).contains(&what), "{what} does not show it at all");
    }
    #[test]
    fn a_unit_in_the_dark() {
        hidden("small map", |w| w.part.units.push(monster(5000, &[(6000, 19_900)])), |w| w.part.units.push(monster(5000, &[(6000, 20_100)])));
    }
    #[test]
    fn a_ping_of_the_others() {
        let ping = |by| move |w: &mut World| w.part.pings.push(Ping { by, t: 19_500, kind: None, at: [3000, 3000] });
        hidden("small map", ping(6), ping(1));
    }
    #[test]
    fn when_a_camp_comes_back() {
        let camp = |w: &mut World| w.shown.camps.push(Camp { name: "gromp".into(), at: [2000, 8000], up: 5000, cleared: Some(THEN), next: Some(90_000) });
        assert_eq!(differs(&ONE.1, &twin(camp), NOW), [""; 0], "nobody can tell who saw it");
        let dragon = |w: &mut World| w.shown.camps.push(Camp { name: "dragon_fire".into(), at: [9800, 4400], up: 5000, cleared: Some(THEN), next: Some(90_000) });
        assert_eq!([None, Some(Team::Blue)].map(|team| twin(camp).gone_for(team, NOW).count()), [1, 0]);
        assert_eq!(twin(dragon).gone_for(Some(Team::Blue), NOW).count(), 1, "a dragon's fall is told to all");
    }
    #[test]
    fn a_new_level_of_his() {
        unseen("heads", |w| w.tables.players[6].level = Steps::new([(0, 3), (19_500, 4)]));
    }
    #[test]
    fn gold_of_the_others() {
        hidden("heads", |w| paid(w, 5, 19_500, 0), |w| paid(w, 0, 19_500, 5));
    }
    #[test]
    fn where_he_is_when_gold_is_paid_for_him() {
        // (that it was paid is told, over the one who gets it; where he is is not)
        let two = |x: Point| twin(move |w| {
            let mut v = w.part.champions[6].places.rows();
            v[155..].fill(x);
            w.part.champions[6].places = Places::new(&v);
            paid(w, 0, 19_500, 6);
        });
        assert_eq!(differs(&two([3000, 3000]), &two([9000, 9000]), NOW), [""; 0]);
        let at = |r: &Replay, team| r.paid_at(team, &Gold { t: 19_500, on: 6, tenths: 3000 });
        assert_eq!([None, Some(Team::Blue)].map(|team| at(&two([3000, 3000]), team)), [Some([3000., 3000.]), None]);
    }
    #[test]
    fn gold_is_told_to_nobody() {
        for h in [5, 6] {
            assert_eq!(differs(&ONE.1, &twin(|w| w.tables.players[h].gold = Steps::new([(0, 500), (3000, 900)])), NOW), [""; 0]);
            assert_eq!(differs(&ONE.1, &twin(|w| w.purses.of[h] = Steps::new([(0, 500), (3000, 900)])), NOW), [""; 0]);
        }
    }
}
