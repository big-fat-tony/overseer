use super::*;
use crate::effects::{effects, Looks, SHARED};
use ovr_scene::effects::{Effect, Effects, Emitter, On, Use};
use ovr_scene::Model;

fn looks() -> Effects {
    let one = |what: &str, on, effect| Use { what: name_hash(what), on, effect, start: 0., goes: false, at: [0., 50., 0.] };
    let lasts = |lasts, fades| Effect { emitters: vec![], lasts, fades, faint: false };
    let mut uses = vec![one("a", On::Flies, 0), one("a", On::Hits, 1), one("testq", On::Casts, 1)];
    uses.sort_by_key(|u| (u.what, u.on));
    Effects { effects: vec![lasts(f32::MAX, 0.5), lasts(0.4, 0.)], uses, ..Default::default() }
}
#[test]
fn a_hit_does_not_follow_into_the_fog() {
    let (r, timings, index, e) = (game(), timings(), Index::default(), looks());
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    // the turret hits champion 0 at 30.0 s, who walks on
    let hit = |seen: bool| {
        let mut s = stage(&r, 30_300., &o);
        s.actors.retain(|a| seen || a.id != 0);
        effects(&r, 30_300., &o, &Looks { file: &|n| (n == "turret").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().find(|p| !p.flies).expect("the hit").at
    };
    let was = r.place_of(0, 30_000.).unwrap()[0] as f32;
    assert!(hit(true)[0] > was + 50. && (hit(false)[0] - was).abs() < 1., "{:?} {:?} {was}", hit(true), hit(false));
}
/// Champion 1 heals champion 0 of their side: the cast at 2.0 s, the shot from 2.25 to 2.5 s.
#[test]
fn a_heal_shows_on_whom_it_was_for_from_when_their_health_rises() {
    let whole = |[hp, pays]: [&[(Ms, i32)]; 2], target: Option<Who>, [seen, giver]: [(Ms, Ms); 2], from: Point, view, t: f64| {
        let mut champions: Vec<Champion> = (0..6).map(|h| Champion { places: Places::new(&vec![[0, h * 300]; N + 1]), ..Default::default() }).collect();
        (champions[0].hp, champions[1].hp) = (Steps::new(hp.to_vec()), Steps::new(pays.to_vec()));
        (champions[0].seen, champions[1].seen) = (vec![seen], vec![giver]);
        let shot = Projectile { by: 1, slot: 1, t: 2250, from, to: [0, 0], speed: 1200, end: Some(2500), spell: "Mend".into() };
        let segment = Segment { champions, projectiles: vec![shot], casts: vec![Cast { by: 1, target, ..north("W", 1, 2000, 250) }], ..Default::default() };
        let players = vec![Player { champion: "a".into(), ..Default::default() }; 6];
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 30_000, players, ..Default::default() }, &Tables { players: vec![PlayerTable::default(); 6], ..Default::default() }, None, None, &[segment])).unwrap();
        let (timings, index) = (Timings::default(), Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let mut e = looks();
        e.uses = vec![Use { what: name_hash("mend/heals"), on: On::Hits, effect: 1, start: 0., goes: false, at: [0.; 3] }];
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == "a_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects
    };
    let (up, all, on) = ([(0, 500), (2300, 620)], (0, 30_000), Some(0));
    let look = |hp: &[(Ms, i32)], target, seen, view, t| {
        whole([hp, &[]], target, [seen, all], [0, 300], view, t).iter().map(|p| (p.worn, (p.age * 1000.).round())).collect::<Vec<_>>()
    };
    // (while the shot still flies, as soon as the replay tells of it and not a moment before)
    assert_eq!([2290., 2310., 2600.].map(|t| look(&up, on, all, None, t)), [vec![], vec![(on, 10.)], vec![(on, 300.)]]);
    // not before the shot leaves, and later if the health comes later than the shot; not for what they get back by themselves or lose, not for an enemy or nobody
    assert_eq!(look(&[(0, 500), (2010, 620)], on, all, None, 2300.), [(on, 50.)]);
    assert_eq!([2530., 2600.].map(|t| look(&[(0, 500), (2550, 620)], on, all, None, t)), [vec![], vec![(on, 50.)]]);
    assert!(look(&[(0, 500), (2010, 505)], on, all, None, 2600.).is_empty() && look(&[(0, 500), (2010, 400)], on, all, None, 2600.).is_empty());
    assert!(look(&up, Some(5), all, None, 2600.).is_empty() && look(&up, None, all, None, 2600.).is_empty());
    // the other team sees it only on whom it sees
    let red = Some(Team::Red);
    let shown = [all, (0, 2400), (2400, 30_000)].map(|seen| look(&up, on, seen, red, 2600.).len());
    assert_eq!(shown, [1, 0, 0], "nor on whom it sees only after that moment");
    // and only while it sees who gives it, never from where
    let given = |giver, from| whole([&up, &[]], on, [all, giver], from, red, 2600.);
    assert!([(2100, 30_000), (0, 2100), (0, 2400)].iter().all(|seen| given(*seen, [0, 300]).is_empty()));
    assert!(!given(all, [0, 300]).is_empty() && given(all, [0, 300]) == given(all, [700, 0]));
    // told a moment before the cast it is this heal if whoever gives it pays for it just then, and no other
    let early = |t, pays: &[(Ms, i32)]| whole([&[(0, 500), (t, 620)], pays], on, [all, all], [0, 300], None, 2600.).len();
    let paid = [(0, 500), (1997, 450)];
    assert_eq!([early(1997, &paid), early(1997, &[(0, 500)]), early(1997, &[(0, 500), (1900, 450)]), early(1990, &paid)], [1, 0, 0, 0]);
}
/// Champion 0 heals along a line to the north at 1.2 s, aimed at a minion: 1 stands in it, 2 far beside it, 3 in it but gets nothing back.
#[test]
fn a_heal_without_a_shot_shows_on_each_friend_in_it() {
    let line = Area { kind: Kind::Line, range: vec![900.], half: vec![50.], ..Default::default() };
    let (r, k) = changed(line, Some([0, 900]), Some(0x4000_1000), vec![], |s| {
        for (h, x, hp) in [(1, 0, 540), (2, 600, 540), (3, 0, 505)] {
            s.champions[h].places = Places::new(&vec![[x, 400]; N + 1]);
            s.champions[h].hp = Steps::new(vec![(0, 500), (1210, hp)]);
            s.champions[h].seen = vec![(0, 30_000)];
        }
    });
    let mut e = on_spell(On::Hits);
    e.uses.truncate(1);
    e.uses[0].what = name_hash("s/heals");
    let at = |t| ages(&r, &k, &e, None, t).iter().map(|(p, age)| (p[0], p[2], *age)).collect::<Vec<_>>();
    assert_eq!((at(1150.), at(1300.)), (vec![], vec![(0., 400., 0.1)]));
}
/// Two arrows of champion 0 could fly 1,000 units and are gone after 360; a minion stands at 400, champion 5 may.
#[test]
fn an_arrow_hits_whom_it_ended_at_if_that_one_was_hurt() {
    let on = |view: Option<Team>, lit: bool, ends: Ms, hurt: Option<Ms>, stands: i16, hp: &[(Ms, i32)]| {
        let dealt = hurt.map(|t| Dealt { t, to: 0x4000_1000, spell: None }).into_iter().collect();
        let (r, k) = changed(Area::default(), None, None, dealt, |s| {
            let arrow = Projectile { by: 0, slot: 1, t: 1000, from: [0, 0], to: [0, 1000], speed: 1000, end: Some(ends), spell: "Arrow".into() };
            s.projectiles = vec![arrow.clone(), arrow];
            s.champions[5].places = Places::new(&vec![[0, stands]; N + 1]);
            s.champions[5].hp = Steps::new(hp.to_vec());
        });
        let mut e = on_spell(On::Hits);
        e.uses = vec![Use { what: name_hash("arrow/ends"), ..e.uses[0].clone() }];
        ages_on("test_0", &r, &k, &e, (view, lit), f64::from(ends) + 100.).iter().map(|x| x.0[2]).collect::<Vec<_>>()
    };
    let look = |ends, hurt, stands, hp: &[(Ms, i32)]| on(None, false, ends, hurt, stands, hp);
    let (well, loses) = ([(0, 500)], [(0, 500), (1400, 450)]);
    // the minion, once; not if it was not hurt then
    assert_eq!([look(1360, Some(1360), 9000, &well), look(1360, Some(1200), 9000, &well), look(1360, None, 9000, &well)], [vec![400.], vec![], vec![]]);
    // the champion who loses health there, not one who loses none or stands elsewhere, nor beside a minion that was hit
    assert_eq!([look(1360, None, 300, &loses), look(1360, None, 300, &well), look(1360, None, 900, &loses)], [vec![300.], vec![], vec![]]);
    assert_eq!(look(1360, Some(1360), 300, &loses), [400.]);
    // nobody, if it flew its whole way
    assert!(look(2000, None, 1000, &[(0, 500), (2040, 450)]).is_empty());
    // for the team it hit only where they see the ground it ended on
    assert_eq!([false, true].map(|lit| on(Some(Team::Red), lit, 1360, None, 300, &loses).len()), [0, 1]);
}
/// (the turret hits champion 0 at 30.0 s)
#[test]
fn a_hit_sits_as_high_as_the_body_has_the_bone() {
    let (r, index) = (game(), Index::default());
    let hit = |heights: &[(u32, f32)], bone: u32| {
        let mut timings = timings();
        timings.characters.iter_mut().for_each(|c| c.heights = heights.to_vec());
        let mut e = looks();
        e.bones = e.uses.iter().map(|u| if u.on == On::Hits { bone } else { 0 }).collect();
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 7., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let mut s = stage(&r, 30_300., &o);
        effects(&r, 30_300., &o, &Looks { file: &|n| (n == "turret").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().find(|p| !p.flies).expect("the hit").at[1] - 7.
    };
    let body = [(0, 40.), (9, 3.)];
    assert_eq!([hit(&body, 0), hit(&body, 9), hit(&body[..1], 9), hit(&[], 9)], [40., 3., 40., 100.]);
}
/// (the turret hits champion 0 at 30.0 s)
#[test]
fn a_shot_arrives_where_the_hit_sits() {
    let (r, index) = (game(), Index::default());
    let high = |heights: &[(u32, f32)], t: f64| {
        let mut timings = timings();
        timings.characters.iter_mut().for_each(|c| c.heights = heights.to_vec());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 7., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        crate::effects::shots(&r, t, &o, &|_| true).iter().find(|x| x.hits == Some(0)).expect("the shot").at[1] - 7.
    };
    assert_eq!([high(&[(0, 40.)], 30_000.), high(&[], 30_000.)], [40., 100.]);
    assert!(high(&[(0, 40.)], 29_900.) > 60., "it sinks on its way");
}
#[test]
fn whoever_is_hit_is_known_by_the_name_of_their_body() {
    let (r, timings, index) = (game(), timings(), Index::default());
    let b = &r.tables().unwrap().buildings[0];
    let thing = |model: &str, off: f32| Thing { model: model.into(), name: "T".into(), at: [b.at[0] as f32 + off, 7., b.at[1] as f32], turn: 0., scale: 1. };
    let things = [thing("unit/far", 300.), thing("unit/turret_3", 10.)];
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &things, ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    let name = |who| crate::unit::of_whom(&r, 1000., &o, who);
    assert_eq!([0, 0x4000_1000, b.id, 77].map(name), [Some("test".into()), Some("sru_chaosminionranged".into()), Some("turret".into()), None]);
}
/// (champion 0 lets go at 1.4 s, and it is there, 800 units on, at 1.9 s)
#[test]
fn the_look_of_a_shot_comes_out_of_the_hand() {
    use ovr_scene::effects::{Emitter, Form, Value};
    let (r, index, mut e) = (game(), Index::default(), looks());
    let grows = timings();
    let mut whole = timings();
    whole.characters.iter_mut().for_each(|c| c.spells.push(ovr_scene::Spell { name: ovr_scene::Timing::WHOLE.into(), ..Default::default() }));
    let one = |v: &[f32]| Value { numbers: v.to_vec(), ..Default::default() };
    let long = Emitter { bound: one(&[1.]), size: one(&[60.; 3]), place: one(&[0., 0., -100.]), ..Default::default() };
    // (what it leaves behind begins where it does)
    let trail = Emitter { form: Form::Trail(0.), size: one(&[900.; 3]), ..long.clone() };
    e.effects[0].emitters = vec![long, trail];
    let o = |timings| Options { timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
    let much = |timings, t: f64| {
        let o = o(timings);
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        (s.effects.iter().find(|p| p.flies).expect("the shot").scale * 100.).round()
    };
    // it reaches 160 units: half of it is out after 80
    assert_eq!([1400., 1450., 1500., 1800.].map(|t| much(&grows, t)), [10., 50., 100., 100.]);
    // (at its very start nobody can say where it points)
    assert_eq!([1400., 1405., 1450., 1800.].map(|t| much(&whole, t)), [10., 100., 100., 100.], "the pack says it is whole");
}
/// (champion 0 lets go at 1.4 s, and it is there at 1.9 s)
#[test]
fn the_shot_of_an_attack_leaves_from_the_bone_and_ends_in_the_middle() {
    let (r, index) = (game(), Index::default());
    let bone = |name: &str, at| ovr_scene::Bone { name: name.into(), parent: None, rest: ovr_scene::Place { at, ..Default::default() }, inverse: [0.; 12] };
    let placed = |second: &str, at: [f32; 3]| {
        let unused = bone("Buffbone_Glb_Weapon_1", [0.; 3]);
        let skeleton = ovr_scene::Skeleton { bones: [bone("Root", [0.; 3]), bone(second, at)].into_iter().chain((second == "R_Hand").then_some(unused)).collect() };
        Model { skeleton, ..Default::default() }
    };
    let body = |second: &str| placed(second, [0., 170., 75.]);
    let at = |t: f64, bone: Option<&str>, m: &Model, view| {
        let mut timings = timings();
        timings.characters.iter_mut().for_each(|c| c.starts = bone.iter().map(|b| (name_hash("a"), name_hash(b))).collect());
        let model = |_: &str| Some(m);
        let o = Options { timings: &timings, index: &index, model: &model, things: &[], ground: &|_, _| 7., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let all = crate::effects::shots(&r, t, &o, &|_| true);
        let shot = all.iter().find(|s| s.start == 1400.).expect("the shot");
        // (the streak, where nobody has its look)
        let s = stage(&r, t, &o);
        let streak = s.shapes.iter().find_map(|d| if let Shape::Bolt { at, .. } = d.shape { Some(at) } else { None });
        (shot.from, shot.at, streak)
    };
    let from = |bone, m: &Model| at(1650., bone, m, None).0;
    // (they stand at 0, 0 and shoot north)
    let out = |p: [f32; 3]| (p[2].round(), p[1].round());
    let bow = body("Bow");
    assert_eq!(out(from(Some("bow"), &bow)), (75., 177.));
    // no such bone: the weapon's, if that is used, else the hand, else the chest; the chest for a bone behind them; the chest too where the pack does not say
    assert_eq!(["BUFFBONE_GLB_WEAPON_1", "R_Hand"].map(|b| out(from(Some("bow"), &body(b)))), [(75., 177.); 2]);
    assert_eq!([from(Some("bow"), &body("Tail")), from(None, &bow), from(Some("bow"), &placed("Bow", [0., 170., -40.]))].map(out), [(0., 107.); 3]);
    // it started where it did however long it flies, and gets to the middle
    assert_eq!(at(1410., Some("bow"), &bow, None).0, at(1890., Some("bow"), &bow, None).0);
    let end = at(1900., Some("bow"), &bow, None).1;
    assert!((end[1] - 107.).abs() < 0.01 && (end[2] - 800.).abs() < 2., "{end:?}");
    let (_, half, streak) = at(1650., Some("bow"), &bow, None);
    assert!((half[1] - 142.).abs() < 1. && streak.is_some_and(|s| (s[1] - 142.).abs() < 1.), "{half:?} {streak:?}");
}
#[test]
fn a_shot_gets_its_own_look() {
    let (r, timings, index, e) = (game(), timings(), Index::default(), looks());
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    let at = |t: f64, name: &str| {
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == name).then_some(&e), me: Some(1), others: 0.5 }, &mut s);
        s
    };
    // it flies from 1.4 to 1.9 s, at the one who is followed
    let s = at(1650., "test_3");
    let p = &s.effects[0];
    assert_eq!((s.effects.len(), s.shapes.len(), p.effect, p.over, p.strength), (1, 0, 0, None, 1.));
    assert!((p.at[2] - 400.).abs() < 2. && (p.age - 0.25).abs() < 1e-3 && p.ahead[1] > 0.);
    // what is left of it, and the hit
    let s = at(2000., "test_0");
    assert_eq!(s.effects.iter().map(|p| (p.effect, p.flies)).collect::<Vec<_>>(), [(0, true), (1, false)]);
    assert!((s.effects[1].age - 0.1).abs() < 1e-3 && s.effects[1].at == [0., 100., 800.]);
    assert!(at(2600., "test_3").effects.is_empty());
    // no file: the streak stays
    let s = at(1650., "nobody");
    assert_eq!((s.effects.len(), s.shapes.len()), (0, 1));
    // one that is easily missed keeps it too
    let mut e = looks();
    e.effects[0].faint = true;
    let mut s = stage(&r, 1650., &o);
    effects(&r, 1650., &o, &Looks { file: &|n| (n == "test_3").then_some(&e), me: Some(1), others: 0.5 }, &mut s);
    assert_eq!((s.effects.len(), s.shapes.len()), (1, 1));
    // the cast goes with its caster, and is over when it is
    let s = at(4100., "test_3");
    assert_eq!((s.effects.len(), s.effects[0].at, s.effects[0].strength), (1, [0., 50., 0.], 0.5));
    assert!(at(4500., "test_3").effects.is_empty());
}
/// Champion 0 shoots at 1.0 s at champion 5, who walks east; it arrives at 2.0 s, but his team lost sight of him at 1.5 s (or not).
#[test]
fn nothing_points_to_who_is_in_the_fog() {
    let make = |until: Ms| {
        let champion = |i: usize| Champion {
            places: Places::new(&(0..=N).map(|n| if i == 5 { [n as i16 * 40, 800] } else { [0, 0] }).collect::<Vec<_>>()),
            attacks: if i == 0 {
                vec![Attack { t: 600, target: Some(5), fired: Some(1000), hit: Some(2000), stopped: None, slot: None, spell: None }]
            } else {
                vec![]
            },
            seen: if i == 5 { vec![(0, until)] } else { vec![] },
            ..Default::default()
        };
        let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &tables, None, None, &[Segment { champions: (0..10).map(champion).collect(), ..Default::default() }])).unwrap();
        r.finish().unwrap();
        r
    };
    fn at<'a>(r: &'a Replay, t: f64, o: &Options<'a>, look: Option<&'a Effects>) -> Stage {
        let mut s = stage(r, t, o);
        if look.is_some() {
            effects(r, t, o, &Looks { file: &|n| look.filter(|_| n == "test_0"), me: None, others: 1. }, &mut s);
        }
        s
    }
    let (open, fog) = (make(29_000), make(1500));
    let (timings, index, e) = (timings(), Index::default(), looks());
    let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: Some(Team::Blue), follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    let was = fog.place_of(5, 1500.).unwrap()[0] as f32;
    assert!(open.place_of(5, 1900.).unwrap()[0] as f32 > was + 50.);
    // nine tenths of the way to where he was seen last: the streak, and the look of it
    let streak = |r| at(r, 1900., &o, None).shapes.iter().find_map(|d| if let Shape::Bolt { at, .. } = d.shape { Some(at[0]) } else { None }).unwrap();
    let look = |r| at(r, 1900., &o, Some(&e)).effects[0].at[0];
    for x in [streak(&fog), look(&fog)] {
        assert!((x - 0.9 * was).abs() < 1., "{x} {was}");
    }
    assert!(streak(&open) > 0.9 * was + 30. && look(&open) > 0.9 * was + 30.);
    // the hit shows only where it could be seen
    let hits = |r| at(r, 2100., &o, Some(&e)).effects.iter().filter(|p| !p.flies).count();
    assert_eq!((hits(&open), hits(&fog)), (1, 0));
}
/// Champion 5 and a red minion walk east and are seen by blue until 1.5 s; champion 0's spell hit him at 1.4 s.
#[test]
fn no_ring_for_whom_the_team_does_not_see_and_his_place_is_that_of_the_last_look() {
    let walks = |i: usize| if i == 5 { (0..=N).map(|n| [n as i16 * 40, 800]).collect::<Vec<_>>() } else { vec![[0, 0]; N + 1] };
    let champion = |i: usize| Champion {
        places: Places::new(&walks(i)),
        dealt: if i == 0 { vec![Dealt { t: 1400, to: 5, spell: Some("S".into()) }] } else { vec![] },
        seen: if i == 5 { vec![(0, 1500)] } else { vec![] },
        ..Default::default()
    };
    let minion = minion();
    let cast = Cast { by: 0, slot: 0, t: 1000, aim: Some([0, 800]), target: None, stopped: false, spell: "S".into(), windup: 0, total: 0, until: None };
    let part = Segment { champions: (0..10).map(champion).collect(), units: vec![minion], casts: vec![cast], ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &Tables { players: vec![PlayerTable::default(); 10], ..Default::default() }, None, None, &[part])).unwrap();
    r.finish().unwrap();
    let spell = Spell {
        name: "s".into(),
        root: "s".into(),
        slot: Some(0),
        area: Area { kind: Kind::Line, half: vec![60.], ..Default::default() },
        ..Default::default()
    };
    let timings = Timings { patch: String::new(), characters: vec![Timing { name: "test".into(), spells: vec![spell], ..Default::default() }], ..Default::default() };
    let index = Index::default();
    let o = |view| Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    let ring = |view| {
        let s = stage(&r, 1600., &o(view));
        s.shapes.iter().find_map(|d| if let Shape::Disc { at, radius: 95., .. } = d.shape { Some(at[0]) } else { None })
    };
    assert_eq!([ring(None), ring(Some(Team::Blue))], [Some(640.), None], "blue does not see that he was hit");
    let unit = |view| crate::fog::known_place(&r, &o(view), 0x4000_1000, 2000.).unwrap()[0].round();
    assert_eq!([unit(None), unit(Some(Team::Blue)), unit(Some(Team::Red))], [760., 560., 760.]);
}
/// Champion 0 casts "S" at 1.0 s, 200 ms wound up, at a red minion that stands; blue loses sight of it at 1.5 s.
fn at_a_minion(area: Area, aim: Option<Point>, target: Option<Who>, dealt: Vec<Dealt>) -> (Replay, Timings) {
    changed(area, aim, target, dealt, |_| {})
}
fn changed(area: Area, aim: Option<Point>, target: Option<Who>, dealt: Vec<Dealt>, change: impl Fn(&mut Segment)) -> (Replay, Timings) {
    fallen(area, aim, target, dealt, change, None)
}
fn minion() -> Unit {
    Unit {
        id: 0x4000_1000,
        kind: UnitKind::Caster,
        team: Team::Red,
        name: None,
        owner: None,
        born: 100,
        gone: None,
        killer: None,
        legs: vec![Leg { t: 100, speed: 400, path: vec![[0, 3000], [9000, 3000]], dash: false }],
        hp: Steps::default(),
        hp_max: Steps::default(),
        strikes: Marks::default(),
        starts: Marks::default(),
        slots: vec![],
        windups: vec![],
        walked: 0,
        seen: [vec![(100, 1500)], vec![]],
    }
}
/// `dead`: when champion 0 falls.
fn fallen(area: Area, aim: Option<Point>, target: Option<Who>, dealt: Vec<Dealt>, change: impl Fn(&mut Segment), dead: Option<Ms>) -> (Replay, Timings) {
    let champion = |i: usize| Champion {
        places: Places::new(&vec![if i == 5 { [9000, 9000] } else { [0, 0] }; N + 1]),
        dealt: if i == 0 { dealt.clone() } else { vec![] },
        attacks: if i == 0 {
            // (a blow without a shot, and one of which no hit is known)
            let one = |t, hit| Attack { t, target: Some(0x4000_1000), fired: Some(t + 300), hit, stopped: None, slot: None, spell: None };
            vec![one(5000, Some(5300)), one(7000, None)]
        } else {
            vec![]
        },
        ..Default::default()
    };
    let minion = Unit {
        id: 0x4000_1000,
        kind: UnitKind::Caster,
        team: Team::Red,
        name: None,
        owner: None,
        born: 100,
        gone: None,
        killer: None,
        legs: vec![Leg { t: 100, speed: 0, path: vec![[0, 400]], dash: false }],
        hp: Steps::default(),
        hp_max: Steps::default(),
        strikes: Marks::default(),
        starts: Marks::default(),
        slots: vec![],
        windups: vec![],
        walked: 0,
        seen: [vec![(100, 1500), (4000, 9000)], vec![]],
    };
    let cast = Cast { by: 0, slot: 0, t: 1000, aim, target, stopped: false, spell: "S".into(), windup: 200, total: 400, until: None };
    let mut part = Segment { champions: (0..10).map(champion).collect(), units: vec![minion], casts: vec![cast], ..Default::default() };
    change(&mut part);
    let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
    let mut r = Replay::default();
    let mut players = vec![PlayerTable::default(); 10];
    players[0].dead.extend(dead.map(|d| (d, None)));
    r.push(&write(&meta, &Tables { players, ..Default::default() }, None, None, &[part])).unwrap();
    r.finish().unwrap();
    let spell = Spell { name: "s".into(), root: "s".into(), slot: Some(0), area, ..Default::default() };
    let attacks = vec![Strike { spell: "a".into(), clip: String::new(), cast: 0.3, total: 1.2, missile: None }];
    (r, Timings { patch: String::new(), characters: vec![Timing { name: "test".into(), attacks, spells: vec![spell], ..Default::default() }], ..Default::default() })
}
fn on_spell(on: On) -> Effects {
    let mut e = looks();
    e.uses = ["a", "s"].map(|n| Use { what: name_hash(n), on, effect: 1, start: 0., goes: on != On::Lands, at: [0.; 3] }).to_vec();
    e.uses.sort_by_key(|u| (u.what, u.on));
    e
}
fn ages(r: &Replay, timings: &Timings, e: &Effects, view: Option<Team>, t: f64) -> Vec<([f32; 3], f32)> {
    ages_of("test_0", r, timings, e, view, t)
}
fn ages_of(file: &str, r: &Replay, timings: &Timings, e: &Effects, view: Option<Team>, t: f64) -> Vec<([f32; 3], f32)> {
    ages_on(file, r, timings, e, (view, false), t)
}
/// `lit`: the team sees the ground.
fn ages_on(file: &str, r: &Replay, timings: &Timings, e: &Effects, (view, lit): (Option<Team>, bool), t: f64) -> Vec<([f32; 3], f32)> {
    let index = Index::default();
    let o = Options { timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| lit };
    let mut s = stage(r, t, &o);
    effects(r, t, &o, &Looks { file: &|n| (n == file).then_some(e), me: None, others: 1. }, &mut s);
    s.effects.iter().map(|p| (p.at, (p.age * 100.).round() / 100.)).collect()
}
#[test]
fn a_spell_aimed_at_ones_own_minion_is_no_blow() {
    let e = on_spell(On::Hits);
    let shown = |team| {
        let (r, k) = changed(Area::default(), None, Some(0x4000_1000), vec![], |s| s.units.iter_mut().for_each(|u| u.team = team));
        ages(&r, &k, &e, None, 1300.).len()
    };
    assert_eq!((shown(Team::Red), shown(Team::Blue)), (1, 0));
}
#[test]
fn a_hit_shows_on_a_minion() {
    let e = on_spell(On::Hits);
    let there = |age| vec![([0., 100., 400.], age)];
    // aimed at it
    let (r, k) = at_a_minion(Area::default(), None, Some(0x4000_1000), vec![]);
    assert_eq!([1150., 1300., 1700.].map(|t| ages(&r, &k, &e, None, t)), [vec![], there(0.1), vec![]]);
    // it is in the area as it is hurt, or not; what another moment brings is not from the spell
    let round = |radius| Area { kind: Kind::Circle, radius: vec![radius], range: vec![900.], ..Default::default() };
    let hurt = |t| vec![Dealt { t, to: 0x4000_1000, spell: None }];
    let at = |radius, t| {
        let (r, k) = at_a_minion(round(radius), Some([0, 600]), None, hurt(t));
        ages(&r, &k, &e, None, t as f64 + 100.)
    };
    assert_eq!([at(200., 1200), at(100., 1200), at(200., 1600)], [there(0.1), vec![], vec![]]);
    // a blow of an attack, once
    let (r, k) = at_a_minion(Area::default(), None, None, vec![Dealt { t: 5300, to: 0x4000_1000, spell: None }]);
    assert_eq!((ages(&r, &k, &e, None, 5400.), ages(&r, &k, &e, None, 7400.)), (there(0.1), vec![]));
}
/// Yone's Q, pressed as an attack landed: the hit of the spell is no part of the blow 0.23 s before it.
#[test]
fn a_hit_shows_on_a_minion_that_an_attack_met_just_before() {
    let area = Area { kind: Kind::Circle, radius: vec![200.], range: vec![900.], ..Default::default() };
    let shown = |blow: Ms, hurt: &[Ms]| {
        let dealt = hurt.iter().map(|t| Dealt { t: *t, to: 0x4000_1000, spell: None }).collect();
        let (r, k) = changed(area.clone(), Some([0, 600]), None, dealt, |s| {
            (s.champions[0].attacks[0].t, s.champions[0].attacks[0].fired, s.champions[0].attacks[0].hit) = (blow - 200, Some(blow), Some(blow));
        });
        ages(&r, &k, &on_spell(On::Hits), None, 1300.).iter().map(|x| x.1).filter(|x| *x < 0.15).collect::<Vec<_>>()
    };
    assert_eq!([shown(970, &[970, 1200]), shown(1200, &[1200])], [[0.1], [0.1]], "after the blow; the blow itself, once");
    assert_eq!(shown(970, &[1200, 1250]), [0.1], "the next wound of the same spell is no new hit");
}
#[test]
fn a_hit_can_show_only_once_after_each_cast() {
    // he casts at 1.0 s; the second damage under that name is what an item burns, the last one has no cast
    let hurt = [1400, 2600, 9000].map(|t| Dealt { t, to: 5, spell: Some("S".into()) });
    let shown = |once, hurt: &[Dealt]| {
        let (r, k) = at_a_minion(Area::default(), None, None, hurt.to_vec());
        let mut e = on_spell(On::Hits);
        e.uses.iter_mut().for_each(|u| u.goes = once);
        [1500., 2700., 9100.].map(|t| ages(&r, &k, &e, None, t).len())
    };
    assert_eq!((shown(false, &hurt), shown(true, &hurt)), ([1, 1, 1], [1, 0, 0]));
    // (nor is it the hit if that one is missing)
    assert_eq!(shown(true, &hurt[1..]), [0; 3]);
}
/// He presses at 1.0 s and at 1.7 s, each time with a volley of shots, and hurts the same one with all of them.
#[test]
fn a_volley_shows_one_hit_and_the_next_one_another() {
    let shown = |hurt: &[(Ms, &str)], shots: bool| {
        let dealt = hurt.iter().map(|(t, n)| Dealt { t: *t, to: 5, spell: Some(n.to_string()) }).collect();
        let (r, mut k) = changed(Area::default(), None, None, dealt, |s| {
            let again = Cast { t: 1700, ..s.casts[0].clone() };
            s.casts.push(again);
            let shot = |t| Projectile { by: 0, slot: 0, t, from: [0, 0], to: [0, 700], speed: 2600, end: Some(t + 270), spell: "SMis".into() };
            s.projectiles = if shots { vec![shot(1000), shot(1700)] } else { vec![] };
        });
        k.characters[0].spells.iter_mut().filter(|s| s.name == "s").for_each(|s| s.root = "s".into());
        k.characters[0].spells.extend(["smis", "sother"].map(|n| Spell { name: n.into(), root: "s".into(), slot: Some(0), ..Default::default() }));
        let mut e = on_spell(On::Hits);
        e.uses.iter_mut().for_each(|u| u.goes = false);
        ages(&r, &k, &e, None, 1950.).len()
    };
    let volleys = [(1555, "SMis"), (1560, "SMis"), (1870, "SMis"), (1900, "SMis")];
    assert_eq!((shown(&volleys, true), shown(&volleys[2..], true)), (2, 1));
    // (what burns on from the first press is no new hit)
    assert_eq!(shown(&volleys, false), 1);
    // (the last one of the first volley, after the second press)
    assert_eq!(shown(&[(1560, "SMis"), (1720, "SMis")], true), 1);
    // (what is no part of it, an attack just before, is not its hit; another part of it is one more)
    assert_eq!((shown(&[(1560, "Attack"), (1594, "SMis")], true), shown(&[(1560, "SMis"), (1594, "SOther")], true)), (1, 2));
}
#[test]
fn a_hit_on_a_minion_out_of_sight_does_not_show() {
    let e = on_spell(On::Hits);
    let slow = Area { delay: Some(0.4), ..Default::default() };
    let (r, k) = at_a_minion(slow, None, Some(0x4000_1000), vec![]);
    // it arrives at 1.6 s
    let n = |view| ages(&r, &k, &e, view, 1700.).len();
    // (the red team sees its minion, but not who cast it)
    assert_eq!((n(None), n(Some(Team::Blue)), n(Some(Team::Red))), (1, 0, 0));
}
#[test]
fn an_area_shows_as_it_lands() {
    let area = Area { kind: Kind::Circle, radius: vec![200.], range: vec![900.], delay: Some(0.5), ..Default::default() };
    let (r, k) = at_a_minion(area, Some([0, 600]), None, vec![]);
    let at = |on, t| ages(&r, &k, &on_spell(on), None, t);
    assert_eq!((at(On::Lands, 1600.), at(On::Lands, 1800.)), (vec![], vec![([0., 0., 600.], 0.1)]));
    // a look whose parts wait for the blow themselves is there from the press on
    let mut early = on_spell(On::Lands);
    early.uses.iter_mut().for_each(|u| u.goes = true);
    let there = |r: &Replay, view, t| ages(r, &k, &early, view, t);
    assert_eq!([1300., 1350.].map(|t| there(&r, None, t)), [0.3, 0.35].map(|age| vec![([0., 0., 600.], age)]));
    // (but not to a team that does not see who casts it, and not on when it is broken off)
    assert_eq!(there(&r, Some(Team::Red), 1300.), vec![]);
    let (broken, _) = changed(Area::default(), Some([0, 600]), None, vec![], |s| s.casts.iter_mut().for_each(|c| (c.stopped, c.until) = (true, Some(1200))));
    assert_eq!([1150., 1300.].map(|t| there(&broken, None, t).len()), [1, 0]);
    // (nor when they fall before the blow at 1.7 s, but they do not take back one that came)
    let mut long = early.clone();
    long.effects.iter_mut().for_each(|x| (x.lasts, x.fades) = (3., 0.1));
    let falls = |d, t| ages(&fallen(Area::default(), Some([0, 600]), None, vec![], |_| (), Some(d)).0, &k, &long, None, t).len();
    assert_eq!([(1200, 1150.), (1200, 1750.), (1720, 1750.)].map(|(d, t)| falls(d, t)), [1, 0, 1]);
    // and once more a second after that, where it has a look for it
    let mut then = on_spell(On::Lands);
    then.uses.truncate(1);
    then.uses.iter_mut().for_each(|u| (u.what, u.start) = (name_hash("s/then"), 1.));
    assert_eq!([1800., 2600., 2800.].map(|t| ages(&r, &k, &then, None, t)), [vec![], vec![], vec![([0., 0., 600.], 0.1)]]);
    // the same if he leaps after it
    let leaps =
        Area { kind: Kind::Circle, radius: vec![200.], range: vec![900.], delay: Some(0.5), course: Course::Comes, half: vec![100.], ..Default::default() };
    let (q, l) = at_a_minion(leaps, Some([0, 600]), None, vec![]);
    assert_eq!(ages(&q, &l, &on_spell(On::Lands), None, 1800.), [([0., 0., 600.], 0.1)]);
    // what marks it is there before, some only from when it has left
    let marks = |goes, t| {
        let mut e = on_spell(On::Marks);
        e.uses.iter_mut().for_each(|u| u.goes = goes);
        ages(&r, &k, &e, None, t)
    };
    assert_eq!((marks(false, 1300.), marks(false, 1800.)), (vec![([0., 0., 600.], 0.3)], vec![]));
    assert_eq!([1100., 1300., 1800.].map(|t| marks(true, t)), [vec![], vec![([0., 0., 600.], 0.1)], vec![]]);
    // with the swing of an attack, a little before its blow
    assert_eq!([5100., 5280.].map(|t| at(On::Casts, t).len()), [0, 1]);
}
#[test]
fn a_cast_is_whole_until_it_is_broken_off() {
    let cast = |stopped, until| Cast { by: 0, slot: 0, t: 1000, aim: None, target: None, stopped, spell: "S".into(), windup: 200, total: 400, until };
    let at = |c: Cast| [1100., 1300.].map(|t| crate::spells::broken(&c, t));
    assert_eq!(at(cast(true, Some(1200))), [false, true]);
    // when is not known
    assert_eq!(at(cast(true, None)), [true, true]);
    assert_eq!(at(cast(false, Some(1200))), [false, false]);
}
/// Thrown at 1.0 s, with a windup until 1.2 s: a look from the press on whose last part shows the blow is over with who falls before it.
#[test]
fn a_look_that_shows_the_blow_ends_with_who_falls_before_it() {
    let shoots = |shot: Option<Ms>, goes, part: f32, dead, t| {
        let one = |t| Projectile { by: 0, slot: 0, t, from: [0, 0], to: [0, 700], speed: 2600, end: Some(t + 270), spell: "SMis".into() };
        let (r, k) = fallen(Area::default(), None, None, vec![], |s| s.projectiles = shot.map(one).into_iter().collect(), dead);
        let mut e = on_spell(On::Casts);
        e.uses.iter_mut().for_each(|u| u.goes = goes);
        e.effects.iter_mut().for_each(|x| (x.lasts, x.fades, x.emitters) = (3., 0.1, vec![Emitter { start: part, ..Default::default() }]));
        ages(&r, &k, &e, None, t).len()
    };
    let look = |goes, part, dead, t| shoots(None, goes, part, dead, t);
    let there = |part, dead, t| look(false, part, dead, t);
    assert_eq!([1050., 1250.].map(|t| there(0.2, Some(1100), t)), [1, 0]);
    // (one that begins only as it goes off does not begin)
    assert_eq!([1100, 1210].map(|d| look(true, 0., Some(d), 1250.)), [0, 1]);
    // (the replay has its shot: it did go off; one of the cast before says nothing)
    assert_eq!([1190, 900].map(|s| shoots(Some(s), true, 0., Some(1100), 1250.)), [1, 0]);
    // (it came before, or it shows only the press)
    assert_eq!((there(0.2, Some(1210), 1350.), there(0., Some(1100), 1250.)), (1, 1));
}
#[test]
fn what_is_there_while_a_cast_goes_on_ends_as_it_is_broken_off() {
    let at = |view, until, t| {
        let (r, timings) = changed(Area::default(), None, None, vec![], |s| {
            (s.casts[0].total, s.casts[0].until, s.champions[0].seen) = (3000, until, vec![(0, 9000)]);
        });
        let mut e = on_spell(On::Casts);
        e.effects.iter_mut().for_each(|x| (x.lasts, x.fades) = (9., 0.));
        e.uses = [("s", 0), ("s/while", 1), ("s/while/foe", 0)].map(|(n, effect)| Use { what: name_hash(n), effect, goes: false, ..e.uses[0].clone() }).to_vec();
        e.uses.remove(0);
        e.uses.sort_by_key(|u| u.what);
        let index = Index::default();
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| p.effect).collect::<Vec<_>>()
    };
    let blue = Some(Team::Blue);
    // (it is broken off at 1.4 s: before that nothing tells so)
    assert_eq!([(None, 1390.), (Some(1400), 1390.), (Some(1400), 1410.)].map(|(u, t)| at(blue, u, t)), [vec![1], vec![1], vec![]]);
    assert_eq!(at(None, None, 4100.), [0; 0], "it is done");
    assert_eq!(at(Some(Team::Red), None, 1390.), [0], "the other team has a look of its own");
}
#[test]
fn what_only_their_own_team_may_see_of_a_cast_is_not_there_for_the_other() {
    let at = |view| {
        let (r, timings) = changed(Area::default(), None, None, vec![], |s| s.champions[0].seen = vec![(0, 9000)]);
        let mut e = on_spell(On::Casts);
        e.effects.iter_mut().for_each(|x| (x.lasts, x.fades) = (9., 0.));
        e.uses = [("s", 0), ("s/ours", 1)].map(|(n, effect)| Use { what: name_hash(n), effect, goes: false, ..e.uses[0].clone() }).to_vec();
        e.uses.sort_by_key(|u| u.what);
        let index = Index::default();
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let mut s = stage(&r, 1300., &o);
        effects(&r, 1300., &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| p.effect).collect::<Vec<_>>()
    };
    assert_eq!([Some(Team::Blue), None].map(at), [[0, 1], [0, 1]]);
    assert_eq!(at(Some(Team::Red)), [0], "though they see who casts");
}
/// The flash of whoever goes unseen as their cast goes off.
#[test]
fn what_only_their_own_team_may_see_as_a_cast_goes_off_is_never_there_for_the_other() {
    let times = |view, seen: u32| {
        let (r, timings) = changed(Area::default(), None, None, vec![], |s| s.champions[0].seen = vec![(0, seen)]);
        let mut e = on_spell(On::Casts);
        e.uses = vec![Use { what: name_hash("s/ours"), goes: true, ..e.uses[0].clone() }];
        (0..40).map(|i| f64::from(i) * 100.).filter(|t| !ages(&r, &timings, &e, view, *t).is_empty()).count()
    };
    assert!([Some(Team::Blue), None].iter().all(|v| times(*v, 9000) > 0), "their own team, and who looks on without a team");
    assert_eq!([9000, 1300, 1].map(|seen| times(Some(Team::Red), seen)), [0; 3], "seen all along, lost on the way, never seen");
}
#[test]
fn a_shot_does_not_tell_how_far_one_is_who_is_out_of_sight() {
    // hit at 3.0 s, out of blue's sight since 1.5 s; the shot has no start of its own
    let went = |far, view| {
        let away = Leg { t: 1600, speed: 0, path: vec![[0, far]], dash: true };
        let (r, timings) = changed(Area::default(), None, None, vec![], |s| s.units[0].legs.push(away.clone()));
        let index = Index::default();
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let shoots =
            Timing { attacks: vec![Strike { spell: "a".into(), clip: "Attack1".into(), cast: 0.3, total: 1.2, missile: Some(1000.) }], ..Default::default() };
        let k = crate::clips::Clips { t: Some(&shoots), ..Default::default() };
        let one = ovr_player::Swing { start: None, fired: None, slot: None, target: 0x4000_1000, hit: Some(3000) };
        crate::unit::swing((&r, o.view), &k, &[one], 3000., |_| [0., 0.]).unwrap().went
    };
    assert_eq!([went(300, None), went(600, None)], [2700., 2400.]);
    // (as if it were where it was seen last)
    assert_eq!([went(300, Some(Team::Blue)), went(600, Some(Team::Blue))], [2600., 2600.]);
}
/// A shot that the replay does not have, at the minion: it leaves at 1.2 s and takes a second. The minion jumps aside at 1.6 s, unseen by blue.
fn at_whom_it_is_cast(view: Option<Team>, t: f64, change: impl Fn(&mut Segment)) -> Vec<f32> {
    let area = Area { kind: Kind::Target, flies: true, speed: Some(400.), ..Default::default() };
    let away = Leg { t: 1600, speed: 0, path: vec![[400, 400]], dash: true };
    let (r, k) = changed(area, None, Some(0x4000_1000), vec![], |s| {
        s.units[0].legs.push(away.clone());
        change(s);
    });
    ages(&r, &k, &on_spell(On::Flies), view, t).iter().map(|p| p.0[2].round()).collect()
}
#[test]
fn a_shot_at_somebody_does_not_follow_into_the_fog() {
    let at = |view, t| at_whom_it_is_cast(view, t, |_| ());
    assert_eq!([at(None, 1190.), at(None, 1400.)], [vec![], vec![80.]]);
    // half way to where blue saw it last, and gone when it would be there
    assert_eq!([at(Some(Team::Blue), 1700.), at(Some(Team::Blue), 2210.)], [vec![200.], vec![]]);
    assert_eq!(at(None, 1700.), [141.], "it goes after whom it sees");
}
#[test]
fn a_shot_at_somebody_needs_its_caster_in_the_picture_and_is_there_once() {
    assert!(at_whom_it_is_cast(Some(Team::Red), 1400., |_| ()).is_empty(), "red does not see who cast it");
    let own = Projectile { by: 0, slot: 0, t: 1200, from: [0, 0], to: [0, 400], speed: 400, end: Some(2200), spell: "S".into() };
    assert_eq!(at_whom_it_is_cast(None, 1400., |s| s.projectiles.push(own.clone())), [80.]);
}
#[test]
fn a_summoner_spell_shows_where_they_stood_who_fell_to_it() {
    let at = |view, seen: (Ms, Ms)| {
        let (r, k) = changed(Area::default(), None, Some(0x4000_1000), vec![], |s| {
            s.casts[0].slot = 4;
            (s.units[0].gone, s.units[0].seen[0]) = (Some(1000), vec![seen]);
        });
        ages_of(SHARED, &r, &k, &on_spell(On::Hits), view, 1100.)
    };
    let there = vec![([0., 100., 400.], 0.1)];
    assert_eq!([at(None, (100, 1000)), at(Some(Team::Blue), (100, 1000)), at(Some(Team::Blue), (100, 900))], [there.clone(), there, vec![]]);
}
#[test]
fn a_swing_shows_until_it_is_broken_off() {
    let at = |stopped, t| {
        let (r, k) = changed(Area::default(), None, None, vec![], |s| (s.champions[0].attacks[1].fired, s.champions[0].attacks[1].stopped) = (None, stopped));
        ages(&r, &k, &on_spell(On::Casts), None, t).len()
    };
    assert_eq!([at(Some(7250), 7200.), at(Some(7250), 7260.), at(None, 7200.), at(None, 7260.)], [1, 0, 1, 1]);
}
/// (the muzzle a flash is at moves with the arm)
#[test]
fn a_swing_goes_with_the_bone_its_file_names() {
    let (r, k) = changed(Area::default(), None, None, vec![], |_| ());
    let e = Effects { bones: vec![9; 2], ..on_spell(On::Casts) };
    let index = Index::default();
    let o = Options { timings: &k, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
    let mut s = stage(&r, 7200., &o);
    effects(&r, 7200., &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
    assert_eq!(s.effects.iter().map(|p| p.bone).collect::<Vec<_>>(), [9]);
}
#[test]
fn who_breaks_off_an_attack_does_not_go_on_with_the_one_before() {
    let attack = |t, fired, stopped| Attack { t, target: Some(5), fired, hit: fired, stopped, slot: None, spell: None };
    let since = |stopped, t: f64| {
        let (r, k) = changed(Area::default(), None, None, vec![], |s| s.champions[0].attacks = vec![attack(7000, Some(7300), None), attack(7600, None, stopped)]);
        match crate::champion::doing(&r.champion_body(0, t).unwrap(), &crate::clips::Clips { t: k.of("test"), ..Default::default() }, t) {
            crate::champion::Doing::Attack(a) => Some(a.t),
            _ => None,
        }
    };
    assert_eq!([since(Some(7650), 7500.), since(Some(7650), 7640.), since(Some(7650), 7700.), since(None, 7700.)], [Some(7000), Some(7600), None, Some(7600)]);
}
#[test]
fn a_swing_does_not_tell_when_its_blow_comes() {
    // the one before took 300 ms; this one is struck by hand, sooner or later
    let at = |hit, t| {
        let (r, k) = changed(Area::default(), None, None, vec![], |s| (s.champions[0].attacks[1].fired, s.champions[0].attacks[1].hit) = (None, Some(hit)));
        ages(&r, &k, &on_spell(On::Casts), None, t).first().map(|x| x.1)
    };
    assert_eq!([at(7400, 7200.), at(7250, 7200.), at(7250, 7250.)], [Some(0.02), Some(0.02), Some(0.12)]);
}
/// What the clip shows 0.18 s in, whoever attacks twice as fast as it was drawn shows after 0.09 s: so it is in stills of the game.
#[test]
fn a_swing_shows_its_look_where_the_clip_has_it_however_fast() {
    let at = |faster: u32, t| {
        let (r, mut k) = changed(Area::default(), None, None, vec![], |s| s.champions[0].attack_speed = Steps::new([(0, faster as _)]));
        k.characters[0].attacks[0].clip = "Attack1".into();
        (k.characters[0].attack_speed, k.characters[0].attack_ratio) = (1. / 1.2, 1. / 1.2);
        let mut e = on_spell(On::Casts);
        e.uses.iter_mut().for_each(|u| (u.goes, u.start) = (false, 0.18));
        ages(&r, &k, &e, None, t).first().map(|x| x.1)
    };
    assert_eq!([at(100, 7100.), at(100, 7200.), at(200, 7080.), at(200, 7100.)], [None, Some(0.02), None, Some(0.01)]);
}
#[test]
fn a_thing_has_another_look_to_the_other_team() {
    let (r, k) = changed(Area::default(), None, None, vec![], |s| {
        let axe = Unit {
            id: 0x4000_2000,
            kind: UnitKind::Other,
            team: Team::Blue,
            name: Some("Thing".into()),
            owner: Some(0),
            born: 1000,
            gone: Some(9000),
            ..s.units[0].clone()
        };
        s.units.push(Unit { seen: [vec![], vec![(1000, 9000)]], ..axe });
    });
    let mut e = looks();
    let marks = |what: &str, effect| Use { what: name_hash(what), on: On::Marks, effect, start: 0., goes: false, at: [0.; 3] };
    e.uses = vec![marks("thing", 0), marks("thing/foe", 1)];
    e.uses.sort_by_key(|u| (u.what, u.on));
    let n = |e: &Effects, view, t| ages(&r, &k, e, Some(view), t).len();
    // (the other team's is over after 0.4 s)
    assert_eq!([n(&e, Team::Blue, 1200.), n(&e, Team::Red, 1200.), n(&e, Team::Blue, 2000.), n(&e, Team::Red, 2000.)], [1, 1, 1, 0]);
    // without another look they see the same
    e.uses.retain(|u| u.what == name_hash("thing"));
    assert_eq!(n(&e, Team::Red, 2000.), 1);
}
/// The first one, blue, throws something at 1.2 s and falls at 1.4 s: it flies on for red if they saw it, and else they know nothing of it.
#[test]
fn what_the_fallen_threw_flies_on_for_who_saw_them_fall() {
    let bolts = |seen: Vec<(Ms, Ms)>| {
        let stands = |seen| Champion { places: Places::new(&vec![[0, 0]; N + 1]), seen, ..Default::default() };
        let m = Projectile { by: 0, slot: 0, t: 1200, from: [0, 0], to: [0, 2000], speed: 500, end: Some(5200), spell: "S".into() };
        let part =
            Segment { champions: std::iter::once(stands(seen)).chain((1..10).map(|_| stands(vec![]))).collect(), projectiles: vec![m], ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
        let mut players = vec![PlayerTable::default(); 10];
        players[0].dead = vec![(1400, Some(20_000))];
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables { players, ..Default::default() }, None, None, &[part])).unwrap();
        r.finish().unwrap();
        let (timings, index) = (Timings::default(), Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: Some(Team::Red), follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        stage(&r, 3000., &o).shapes.iter().filter(|d| matches!(d.shape, Shape::Bolt { .. })).count()
    };
    assert_eq!([bolts(vec![(1000, 1600)]), bolts(vec![])], [1, 0]);
}
/// The first one casts north at 1.0 s, whatever way the body looks: a line keeps the way of its aim, what is around him goes with the body.
#[test]
fn what_is_cast_in_a_direction_keeps_it() {
    let ahead = |kind, aim| {
        let area = Area { kind, range: vec![900.], ..Default::default() };
        let (r, timings) = at_a_minion(area, Some(aim), None, vec![]);
        let (index, e) = (Index::default(), on_spell(On::Casts));
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let mut s = stage(&r, 1300., &o);
        // (he has turned since)
        s.actors.iter_mut().for_each(|a| a.turn = std::f32::consts::PI);
        effects(&r, 1300., &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| p.ahead.map(|x| x.round() as i32)).collect::<Vec<_>>()
    };
    assert_eq!([ahead(Kind::Line, [0, 600]), ahead(Kind::Cone, [600, 0]), ahead(Kind::Around, [0, 600])], [[[0, 1]], [[1, 0]], [[0, -1]]]);
}
/// Sent 6000 far at 1.0 s with 0.2 s of windup, 1000 a second: it is there long after its cast, for its own team, and flies no further. What has a
/// width can hit somebody, and is not of this kind.
#[test]
fn what_is_sent_to_look_flies_to_its_end() {
    let there = |half: Vec<f32>, view, t| {
        let area = Area { kind: Kind::Line, speed: Some(1000.), flies: true, half, ..Default::default() };
        let (r, k) = changed(area, Some([0, 6000]), None, vec![], |s| s.champions[0].seen = vec![(0, 29_000)]);
        ages(&r, &k, &on_spell(On::Flies), view, t).iter().map(|x| (x.0[2].round(), (x.1 * 10.).round())).collect::<Vec<_>>()
    };
    assert_eq!([1100., 2200., 6200.].map(|t| there(vec![], Some(Team::Blue), t)), [vec![], vec![(1000., 10.)], vec![(5000., 50.)]]);
    assert_eq!([there(vec![], None, 6200.).len(), there(vec![], Some(Team::Red), 6200.).len(), there(vec![], None, 9900.).len()], [1, 0, 0]);
}
/// The same with a width, as Ashe's arrow: it flies on to the edge of the map at 14 870, whoever looks. The other team does not see who shot it, but sees
/// the ground from 8000 on: there it comes into sight.
#[test]
fn what_has_no_range_flies_to_the_edge_of_the_map() {
    let of = |slot, view, t| {
        let area = Area { kind: Kind::Line, speed: Some(1000.), flies: true, half: vec![60.], ..Default::default() };
        let (r, k) = changed(area, Some([0, 6000]), None, vec![], |s| (s.casts[0].slot, s.champions[0].seen) = (slot, vec![]));
        let (index, e) = (Index::default(), on_spell(On::Flies));
        let o = Options { timings: &k, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, p| p[1] > 8000. };
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().filter(|x| x.over.is_none()).map(|x| (x.from[2].round(), x.at[2].round())).collect::<Vec<_>>()
    };
    let there = |view, t| of(3, view, t);
    assert_eq!([2200., 9900., 15_900.].map(|t| there(None, t)), [vec![(0., 1000.)], vec![(0., 8700.)], vec![(0., 14_700.)]]);
    // (of no R that only means that nobody knows its range: gone as before)
    assert!(there(None, 16_300.).is_empty() && of(0, None, 9900.).is_empty());
    // (of one whom they do not see nothing is told)
    assert!([8200., 10_200.].iter().all(|t| there(Some(Team::Red), *t).is_empty()));
}
/// Held from 1.0 s on and thrown at 2.0 s, 1000 a second, as a part with a name of its own: that is what flies, and no part of what is not held.
#[test]
fn what_is_held_and_then_thrown_has_its_look() {
    let there = |charged, t| {
        let held = Area { kind: Kind::Line, half: vec![70.], range: vec![900.], charged, ..Default::default() };
        let throw = Cast { by: 0, slot: SLOT_PART, t: 2000, aim: Some([0, 900]), target: None, stopped: false, spell: "S2".into(), windup: 0, total: 0, until: None };
        let (r, mut k) = changed(held.clone(), Some([0, 900]), None, vec![], |s| s.casts.push(throw.clone()));
        let thrown = Area { speed: Some(1000.), flies: true, charged: false, ..held };
        k.characters[0].spells.push(Spell { name: "s2".into(), root: "s".into(), area: thrown, ..Default::default() });
        let mut e = on_spell(On::Flies);
        e.uses = vec![Use { what: name_hash("s2"), on: On::Flies, effect: 1, start: 0., goes: false, at: [0.; 3] }];
        ages(&r, &k, &e, None, t).iter().map(|x| x.0[2].round()).collect::<Vec<_>>()
    };
    assert_eq!([1900., 2300., 2600.].map(|t| there(true, t)), [vec![], vec![300.], vec![600.]]);
    assert!(there(false, 2300.).is_empty());
}
/// Two shots leave at 1.2 s, 1000 a second to the north, and the replay only has the one that begins so far east of whoever casts.
fn along(name: &str, east: i16, seen: Vec<(Ms, Ms)>) -> (Replay, Timings, Effects) {
    along_as(name, east, seen, |_| {})
}
/// The same, with something else about whoever casts.
fn along_as(name: &str, east: i16, seen: Vec<(Ms, Ms)>, change: impl Fn(&mut Champion)) -> (Replay, Timings, Effects) {
    let area = Area { kind: Kind::Line, half: vec![60.], range: vec![900.], speed: Some(1000.), ..Default::default() };
    let shot = Projectile { by: 0, slot: SLOT_PART, t: 1200, from: [east, 0], to: [east, 900], speed: 1000, end: None, spell: name.into() };
    let (r, mut k) = changed(area.clone(), Some([0, 900]), None, vec![], |s| {
        s.projectiles.push(shot.clone());
        s.champions[0].seen = seen.clone();
        change(&mut s.champions[0]);
    });
    k.characters[0].spells.push(Spell { name: name.into(), root: "s".into(), area: Area { flies: true, ..area }, ..Default::default() });
    let mut e = on_spell(On::Flies);
    e.uses = [name, "luluqmissile"].map(|n| Use { what: name_hash(n), on: On::Flies, effect: 1, start: 0., goes: false, at: [0.; 3] }).to_vec();
    e.uses.sort_by_key(|u| (u.what, u.on));
    (r, k, e)
}
#[test]
fn what_flies_along_does_not_stand_for_ones_own_shot() {
    let there = |name, east, seen: &[(Ms, Ms)], view| {
        let (r, k, e) = along(name, east, seen.to_vec());
        ages(&r, &k, &e, view, 1700.).iter().map(|x| [x.0[0].round(), x.0[2].round()]).collect::<Vec<_>>()
    };
    assert_eq!(there("another", 300, &[], None), [[300., 500.]]);
    assert_eq!(there("luluqmissiletwo", 300, &[], None), [[300., 500.], [0., 500.]]);
    assert_eq!(there("luluqmissiletwo", 20, &[], None), [[20., 500.]], "from the same place: one");
    let own = |seen, view| there("luluqmissiletwo", 300, seen, view).contains(&[0., 500.]);
    assert_eq!([own(&[], Some(Team::Blue)), own(&[(0, 29_000)], Some(Team::Red)), own(&[], Some(Team::Red))], [true, true, false], "nobody is told of one unseen");
}
#[test]
fn both_lanes_do_not_tell_of_a_flash_before_it() {
    // (they leave at 1.2 s; she flashes 400 east at 1.1 s)
    let index = Index::default();
    let lanes = |flash: bool, east: i16, t: f64| {
        let (mut r, k, _) = along("luluqmissiletwo", east, vec![]);
        if flash {
            r = along_as("luluqmissiletwo", east, vec![], |c| {
                c.places = Places::new(&(0..=N).map(|i| [if i >= 11 { 400 } else { 0 }, 0]).collect::<Vec<_>>());
                c.jumps = vec![11];
            })
            .0;
        }
        let o = Options { timings: &k, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let band = |s: &Shape| if let Shape::Band { from, half, .. } = s { (*half > 50.).then_some(from[0].round() as i32) } else { None };
        let mut v: Vec<i32> = crate::stage(&r, t, &o).shapes.iter().filter_map(|d| band(&d.shape)).collect();
        v.sort();
        v.dedup();
        v
    };
    // the other one comes from beside her, from elsewhere, and from where she will be
    for east in [20, 250, 400] {
        assert_eq!(lanes(true, east, 1050.), lanes(false, east, 1050.), "{east}");
    }
    assert_eq!((lanes(true, 20, 1050.), lanes(true, 400, 1050.)), (vec![20], vec![0, 400]));
    assert_eq!((lanes(true, 20, 1150.), lanes(true, 400, 1150.)), (vec![20, 400], vec![400]), "after it, from where she is");
}
#[test]
fn both_shots_have_their_ground() {
    let index = Index::default();
    let of = |name, east| {
        let (r, k, _) = along(name, east, vec![]);
        let o = Options { timings: &k, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let c = r.casts(1300., 1000).next().unwrap();
        let off = |x: f64| crate::spells::outside(&r, &o, c, 1300., [x, 400.]).unwrap().round();
        // (where the lanes that are drawn lie, without their edges)
        let mut lanes: Vec<i32> = crate::stage(&r, 1300., &o).shapes.iter().filter_map(|d| if let Shape::Band { from, half, .. } = d.shape { (half > 50.).then_some(from[0].round() as i32) } else { None }).collect();
        lanes.sort();
        lanes.dedup();
        (off(0.), off(300.), off(180.), lanes)
    };
    assert_eq!(of("another", 300), (240., 0., 60., vec![300]));
    assert_eq!(of("luluqmissiletwo", 300), (0., 0., 60., vec![0, 300]));
    assert_eq!(of("luluqmissiletwo", 20).3, [20], "from the same place: one");
}
/// Begun at 1.0 s and to leave at 1.5 s, 1000 units a second to the north: who falls before that lets nothing go, unless the replay has the shot.
#[test]
fn who_falls_before_the_shot_leaves_lets_none_go() {
    let seen_to = |last: Ms, dead: Option<Ms>, has: bool, view, t| {
        let long = last < 1500;
        let flies = Area { kind: Kind::Line, half: vec![70.], range: vec![900.], speed: Some(1000.), flies: true, ..Default::default() };
        let shot = Projectile { by: 0, slot: 0, t: 1500, from: [0, 0], to: [0, 900], speed: 1000, end: None, spell: "S".into() };
        let change = |s: &mut Segment| {
            s.casts[0].windup = if long { 1000 } else { 500 };
            s.champions[0].seen = vec![(0, last)];
            s.projectiles.extend(has.then(|| shot.clone()));
        };
        let (r, mut k) = fallen(flies, Some([0, 900]), None, vec![], change, dead);
        k.characters[0].spells[0].root = "s".into();
        let index = Index::default();
        let o = Options { timings: &k, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let lane = stage(&r, t, &o).shapes.iter().any(|d| matches!(d.shape, Shape::Band { half: 70., .. }));
        (lane, ages_on("test_0", &r, &k, &on_spell(On::Flies), (view, true), t).len())
    };
    let there = |dead: Option<Ms>, has, view, t| seen_to(dead.unwrap_or(9000), dead, has, view, t);
    for view in [None, Some(Team::Blue), Some(Team::Red)] {
        assert_eq!([None, Some(1600)].map(|dead| there(dead, false, view, 1800.).1), [1, 1], "it had left, {view:?}");
        assert_eq!([1800., 2200.].map(|t| there(Some(1300), false, view, t)), [(false, 0); 2], "never let go, {view:?}");
        assert!(there(Some(1300), true, view, 1800.).1 > 0, "the replay has it, {view:?}");
        assert!(there(Some(1300), false, view, 1200.).0, "nothing says before that he will fall, {view:?}");
    }
    // (they lost sight of him at 1.05 s, and he falls at 1.7 s, before it leaves at 2.0 s: that he did they are not told)
    for t in [1040., 1200., 1750., 1950., 2100., 2300., 2700.] {
        let [lives, fell] = [None, Some(1700)].map(|dead| seen_to(1050, dead, false, Some(Team::Red), t));
        assert_eq!(lives, fell, "at {t}");
    }
    assert_eq!(seen_to(1050, Some(1700), false, Some(Team::Blue), 2300.), (false, 0), "his own team knows");
}
/// The same of what is thrown onto a place, and of what is sent at somebody, where the replay has no shot.
#[test]
fn who_falls_before_it_leaves_throws_nothing_and_sends_nothing() {
    let there = |kind, dead: Option<Ms>, hurts: bool| {
        let area = Area { kind, radius: vec![100.], range: vec![900.], speed: Some(1000.), flies: true, ..Default::default() };
        let (aim, at) = if kind == Kind::Target { (None, Some(5)) } else { (Some([0, 900]), None) };
        let hurt = Dealt { t: 2400, to: 5, spell: Some("S".into()) };
        let change = |s: &mut Segment| {
            s.casts[0].windup = 500;
            s.champions[5].places = Places::new(&vec![[0, 900]; N + 1]);
        };
        let (r, mut k) = fallen(area, aim, at, if hurts { vec![hurt] } else { vec![] }, change, dead);
        k.characters[0].spells[0].root = "s".into();
        ages(&r, &k, &on_spell(On::Flies), None, 1800.).len()
    };
    for kind in [Kind::Circle, Kind::Target] {
        assert_eq!([None, Some(1600), Some(1300)].map(|dead| there(kind, dead, false)), [1, 1, 0], "{kind:?}");
    }
    assert_eq!(there(Kind::Target, Some(1300), true), 1, "it hurt somebody: it had left");
}
/// Charged from 1.0 s on, and the beam at 2.0 s as a part of its own, north: it has a look only under the name for parts, from the caster on, its way,
/// and its beams go to the end of the lane.
#[test]
fn a_part_that_is_cast_by_itself_has_its_look() {
    let there = |name: &str, view, t| {
        let beam = Cast { by: 0, slot: SLOT_PART, t: 2000, aim: Some([0, 900]), target: None, stopped: false, spell: "S2".into(), windup: 0, total: 0, until: None };
        let (r, mut timings) = changed(Area::default(), None, None, vec![], |s| s.casts.push(beam.clone()));
        let lane = Area { kind: Kind::Line, half: vec![70.], range: vec![900.], ..Default::default() };
        timings.characters[0].spells.push(Spell { name: "s2".into(), root: "s".into(), area: lane, ..Default::default() });
        let mut e = on_spell(On::Casts);
        e.uses = vec![Use { what: name_hash(name), on: On::Casts, effect: 1, start: 0., goes: false, at: [0.; 3] }];
        let index = Index::default();
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let mut s = stage(&r, t, &o);
        s.actors.iter_mut().for_each(|a| a.turn = std::f32::consts::PI);
        effects(&r, t, &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| (p.at, p.tied.map(f32::round), p.ahead.map(|x| x.round() as i32), (p.age * 10.).round())).collect::<Vec<_>>()
    };
    assert_eq!([1900., 2200., 2600.].map(|t| there("s2/part", None, t)), [vec![], vec![([0., 0., 0.], [0., 0., 900.], [0, 1], 2.)], vec![]]);
    assert!(there("s2", None, 2200.).is_empty());
    assert!(there("s2/part", Some(Team::Red), 2200.).is_empty(), "red does not see who casts it");
}
/// Cast on a minion at 1.0 s with 0.2 s of windup: a summoner spell shows on it at once, for who sees it.
#[test]
fn a_summoner_spell_shows_on_its_target_at_once() {
    let there = |slot, view| {
        let (r, timings) = changed(Area::default(), None, Some(0x4000_1000), vec![], |s| (s.casts[0].slot, s.units[0].seen[0]) = (slot, vec![(100, 1500)]));
        let (index, e) = (Index::default(), on_spell(On::Hits));
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let mut s = stage(&r, 1100., &o);
        effects(&r, 1100., &o, &Looks { file: &|n| (n == SHARED).then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| (p.at, (p.age * 100.).round())).collect::<Vec<_>>()
    };
    let on = vec![([0., 100., 400.], 10.)];
    // (red does not see who casts it)
    assert_eq!([there(4, None), there(4, Some(Team::Blue)), there(4, Some(Team::Red)), there(0, None)], [on.clone(), on, vec![], vec![]]);
}
/// A teleport lands at 2.0 s, also if the replay has its end a little earlier: who flew until then lands with a look, for who sees it; who stood there broke it off.
#[test]
fn a_teleport_ends_with_a_look_where_it_lands() {
    let there = |step: i16, end, teleport, view| {
        let (r, timings) = changed(Area::default(), None, None, vec![], |s| {
            s.casts.clear();
            s.champions[0].places = Places::new(&(0..=N).map(|i| [0, step * i.min(20) as i16]).collect::<Vec<_>>());
            (s.champions[0].recall, s.champions[0].seen) = (vec![(1000, end, false, teleport)], vec![(0, 1900)]);
        });
        let (index, mut e) = (Index::default(), on_spell(On::Lands));
        e.uses.truncate(1);
        e.uses[0].what = name_hash("teleport");
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let mut s = stage(&r, 2100., &o);
        effects(&r, 2100., &o, &Looks { file: &|n| (n == SHARED).then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| (p.at, (p.age * 100.).round())).collect::<Vec<_>>()
    };
    let on = vec![([0., 0., 3000.], 10.)];
    assert_eq!([there(150, 2000, true, None), there(150, 2000, true, Some(Team::Blue)), there(150, 2000, true, Some(Team::Red))], [on.clone(), on.clone(), vec![]]);
    assert_eq!([there(150, 1600, true, None), there(0, 2000, true, None), there(150, 2000, false, None)], [on, vec![], vec![]]);
}
/// On the way home from 1.0 s to 2.0 s, and there, 3000 north, at once after it. Red sees them until `until`, and nobody of red sees them come home.
#[test]
fn the_way_home_shows_as_long_as_they_are_seen() {
    let there = |until, done, view, t| {
        let (r, timings) = changed(Area::default(), None, None, vec![], |s| {
            s.casts.clear();
            s.champions[0].places = Places::new(&(0..=N).map(|i| [0, if done && i >= 20 { 3000 } else { 0 }]).collect::<Vec<_>>());
            (s.champions[0].jumps, s.champions[0].recall, s.champions[0].seen) = (vec![20], vec![(1000, 2000, done, false)], vec![(0, until)]);
        });
        let mut e = on_spell(On::Casts);
        (e.effects[1].lasts, e.effects[1].fades) = (5., 0.5);
        e.uses = [On::Casts, On::Lands].map(|on| Use { what: name_hash("recall/way"), on, ..e.uses[0].clone() }).into();
        ages_of(SHARED, &r, &timings, &e, view, t).iter().map(|a| a.0[2]).collect::<Vec<_>>()
    };
    let (blue, red) = (Some(Team::Blue), Some(Team::Red));
    assert_eq!([900., 1400., 2100.].map(|t| there(1500, false, blue, t)), [vec![], vec![0.], vec![0.]]);
    assert_eq!([1400., 1700., 2100.].map(|t| there(1500, false, red, t)), [vec![0.], vec![], vec![]]);
    // (who comes home is seen by their own. On the way it does not tell whether they get there)
    assert_eq!([there(2000, true, None, 1400.), there(2000, true, red, 1400.)], [there(2000, false, None, 1400.), there(2000, false, red, 1400.)]);
    assert_eq!([there(2000, true, blue, 2100.).contains(&3000.), there(2000, true, red, 2100.).contains(&3000.)], [true, false]);
}
#[test]
fn what_a_champion_shows_on_the_way_home_is_seen_with_them_and_stays_behind() {
    // (told from 1.0 to 2.0 s, and seen by the others until 1.5 s; the look begins 0.2 s later)
    let ages = |done, view, t| {
        let (r, timings) = changed(Area::default(), None, None, vec![], |s| {
            s.casts.clear();
            (s.champions[0].recall, s.champions[0].seen) = (vec![(1000, 2000, done, false)], vec![(0, 1500)]);
        });
        let mut e = on_spell(On::Casts);
        (e.effects[1].lasts, e.effects[1].fades) = (5., 0.5);
        (e.uses[0].what, e.uses[0].start) = (name_hash("home/part"), 0.2);
        ages(&r, &timings, &e, view, t)
    };
    let (blue, red) = (Some(Team::Blue), Some(Team::Red));
    assert_eq!([1100., 1300., 1700.].map(|t| ages(false, blue, t).len()), [0, 1, 1]);
    assert_eq!([1400., 1700.].map(|t| ages(false, red, t).len()), [1, 0], "as long as they are seen");
    assert_eq!([2300., 2600.].map(|t| ages(false, blue, t).len()), [1, 0], "broken off, it fades");
    assert_eq!(ages(true, blue, 2300.).len(), 0, "not where they come home");
}
/// Broken off at 2.0 s and fading until 2.5 s: who sees them only from 2.1 s on is not told that they were on their way a moment ago.
#[test]
fn a_way_home_broken_off_unseen_does_not_show_as_it_fades() {
    let shows = |from: Ms, view| {
        let (r, timings) = changed(Area::default(), None, None, vec![], |s| {
            s.casts.clear();
            (s.champions[0].recall, s.champions[0].seen) = (vec![(1000, 2000, false, false)], vec![(from, 9000)]);
        });
        let mut e = on_spell(On::Casts);
        (e.effects[1].lasts, e.effects[1].fades, e.uses[0].what) = (5., 0.5, name_hash("home/part"));
        ages(&r, &timings, &e, Some(view), 2300.).len()
    };
    assert_eq!([shows(2100, Team::Red), shows(1900, Team::Red), shows(2100, Team::Blue)], [0, 1, 1]);
}
/// Told from 1.0 s on: the body of whose timings say so begins half a second before, but not before it stands still, and only for who sees it then.
#[test]
fn a_way_home_begins_before_it_is_told_only_for_whom_that_is_known() {
    // (until when they walk, whether it is a teleport, when it is over, what red sees)
    let set = |walks: usize, teleport, to: Ms, seen: Ms, known: bool| {
        let (r, mut k) = changed(Area::default(), None, None, vec![], |s| {
            s.casts.clear();
            s.champions[0].attacks.clear();
            s.champions[0].places = Places::new(&(0..=N).map(|i| [0, 30 * i.min(walks) as i16]).collect::<Vec<_>>());
            (s.champions[0].recall, s.champions[0].seen) = (vec![(1000, to, false, teleport)], vec![(seen, 9000)]);
        });
        if known {
            k.characters[0].spells.insert(0, Spell { name: Timing::SETS_OUT.into(), cast: Some(0.5), ..Spell::default() });
        }
        (r, k)
    };
    let began = |walks, teleport, to, known, t: f64| {
        let (r, k) = set(walks, teleport, to, 0, known);
        match crate::champion::doing(&r.champion_body(0, t).unwrap(), &crate::clips::Clips { t: k.of("test"), ..Default::default() }, t) {
            crate::champion::Doing::Recall(from, _) => Some(from),
            _ => None,
        }
    };
    let since = |walks, teleport, to, t| began(walks, teleport, to, true, t);
    assert_eq!([950., 1050.].map(|t| began(0, false, 9000, false, t)), [None, Some(1000)], "nothing says when they begin");
    for to in [9000, 5000, 1100] {
        assert_eq!([450., 550., 1050.].map(|t| since(0, false, to, t)), [None, Some(500), Some(500)], "as long as it may take");
        assert_eq!([650., 750., 1050.].map(|t| since(7, false, to, t)), [None, Some(700), Some(700)], "walks until 0.7 s");
    }
    assert_eq!([950., 1050.].map(|t| since(0, true, 9000, t)), [None, Some(1000)], "not known of a teleport");
    let mut e = on_spell(On::Casts);
    (e.effects[1].lasts, e.uses[0].what) = (5., name_hash("home/part"));
    let shows = |view, t| {
        let (r, k) = set(0, false, 9000, 1000, true);
        ages(&r, &k, &e, Some(view), t).len()
    };
    assert_eq!([900., 1100.].map(|t| (shows(Team::Red, t), shows(Team::Blue, t))), [(0, 1), (1, 1)], "red sees them from 1.0 s on");
}
/// Broken off at 2.0 s and told again from 2.2 s on: the second begins no sooner than the first is over.
#[test]
fn a_way_home_pressed_again_begins_when_the_last_is_over() {
    let (r, mut k) = changed(Area::default(), None, None, vec![], |s| {
        s.casts.clear();
        s.champions[0].attacks.clear();
        s.champions[0].recall = vec![(1000, 2000, false, false), (2200, 2500, false, false)];
    });
    k.characters[0].spells.insert(0, Spell { name: Timing::SETS_OUT.into(), cast: Some(0.5), ..Spell::default() });
    let since = |t: f64| match crate::champion::doing(&r.champion_body(0, t).unwrap(), &crate::clips::Clips { t: k.of("test"), ..Default::default() }, t) {
        crate::champion::Doing::Recall(from, _) => Some(from),
        _ => None,
    };
    assert_eq!([1950., 2050., 2300., 2600.].map(since), [Some(500), Some(2000), Some(2000), None]);
}
/// On the way home from 1.0 s on, at 0 as they begin and at 600 from 1.2 s on, where red sees them only from 1.4 s on.
#[test]
fn the_way_home_of_who_set_out_unseen_is_where_they_come_into_sight() {
    let there = |seen: Ms, view, t| {
        let (r, timings) = changed(Area::default(), None, None, vec![], |s| {
            s.casts.clear();
            s.champions[0].places = Places::new(&(0..=N).map(|i| [0, if i >= 12 { 600 } else { 0 }]).collect::<Vec<_>>());
            (s.champions[0].jumps, s.champions[0].recall, s.champions[0].seen) = (vec![12], vec![(1000, 9000, false, false)], vec![(seen, 9000)]);
        });
        let mut e = on_spell(On::Casts);
        e.effects[1].lasts = 5.;
        e.uses[0].what = name_hash("recall/way");
        ages_of(SHARED, &r, &timings, &e, view, t).iter().map(|a| a.0[2]).collect::<Vec<_>>()
    };
    let (blue, red) = (Some(Team::Blue), Some(Team::Red));
    assert_eq!([1300., 1500., 3000.].map(|t| there(1400, red, t)), [vec![], vec![600.], vec![600.]]);
    assert_eq!([there(1400, blue, 1500.), there(0, red, 1500.)], [[0.], [0.]], "who saw them begin");
}
/// Thrown from 1.0 s to 1.2 s by one who stood in the west as he began and is in the south as it leaves: its burst points away from where he was seen.
#[test]
fn a_burst_does_not_say_where_it_was_begun_unseen() {
    let ahead = |seen: Ms, view| {
        let area = Area { kind: Kind::Circle, radius: vec![200.], range: vec![1100.], lasts: Some(0.3), ..Default::default() };
        let (r, mut timings) = changed(area, Some([600, 600]), None, vec![], |s| {
            s.casts[0].windup = 200;
            s.champions[0].places = Places::new(&(0..=N).map(|i| if i >= 11 { [600, 0] } else { [0, 600] }).collect::<Vec<_>>());
            (s.champions[0].jumps, s.champions[0].seen) = (vec![11], vec![(seen, 9000)]);
        });
        // (one that lies there until it is set off, or for 0.3 s)
        timings.characters[0].spells[0].root = "s".into();
        timings.characters[0].spells.push(Spell { name: "stoggle".into(), root: "s".into(), ..Default::default() });
        let (index, e) = (Index::default(), on_spell(On::Lands));
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let mut s = stage(&r, 1600., &o);
        effects(&r, 1600., &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| p.ahead.map(|x| x.signum() * f32::from(u8::from(x.abs() > 0.5)))).collect::<Vec<_>>()
    };
    let (blue, red) = (Some(Team::Blue), Some(Team::Red));
    assert_eq!([ahead(0, red), ahead(1150, blue), ahead(1150, red)], [[[1., 0.]], [[1., 0.]], [[0., 1.]]]);
}
/// Thrown east from 1.0 s to 1.5 s, and lies there: it looks east. Another thing in the same place looks to the camera, and so does the axe to a team that
/// saw it neither thrown nor land.
#[test]
fn an_axe_looks_the_way_it_was_thrown() {
    let turn = |name: &str, view, seen: (Ms, Ms), lit: &dyn Fn(f64, [f64; 2]) -> bool| {
        let (r, timings) = changed(Area::default(), None, None, vec![], |s| {
            s.champions[0].seen = vec![seen];
            (s.units[0].team, s.units[0].seen) = (Team::Blue, [vec![(0, 9000)], vec![(0, 9000)]]);
            s.projectiles = vec![Projectile { by: 0, slot: SLOT_OTHER, t: 1000, from: [0, 400], to: [600, 400], speed: 1200, end: Some(1500), spell: "OlafAxeThrow".into() }];
            (s.units[0].name, s.units[0].owner, s.units[0].born) = (Some(name.into()), Some(0), 1520);
        });
        let index = Index::default();
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit };
        stage(&r, 1800., &o).actors.iter().find(|a| a.id == 0x4000_1000).unwrap().turn.to_degrees().round()
    };
    let (never, dark) = ((8000, 9000), |_: f64, _: [f64; 2]| false);
    assert_eq!([turn("OlafAxe", None, never, &dark), turn("Box", None, never, &dark)], [90., 180.]);
    let red = |seen, lit: &dyn Fn(f64, [f64; 2]) -> bool| turn("OlafAxe", Some(Team::Red), seen, lit);
    // (thrown in sight; landed in sight; ground that is lit only later)
    assert_eq!([red((900, 1100), &dark), red(never, &|t, _| t == 1500.), red(never, &|t, _| t > 1700.)], [90., 90., 180.]);
}
/// A comet that flies from 1.0 s to 1.5 s bursts on the ground where it ends, whether or not it hits somebody.
#[test]
fn a_comet_bursts_where_it_lands() {
    let (r, timings) = changed(Area::default(), None, None, vec![], |s| {
        (s.casts, s.projectiles) = (vec![], vec![Projectile { by: 0, slot: SLOT_OTHER, t: 1000, from: [0, 0], to: [0, 600], speed: 1200, end: Some(1500), spell: "Perks_ArcaneComet_Mis".into() }]);
        // (whose it is, the others see all the time)
        s.champions[0].seen = vec![(0, 9000)];
    });
    let mut e = on_spell(On::Lands);
    // (its flight is over at once)
    e.effects[0].fades = 0.;
    e.uses = [(On::Flies, 0), (On::Lands, 1)].map(|(on, effect)| Use { what: name_hash("perks_arcanecomet_mis"), on, effect, ..e.uses[0].clone() }).into();
    let at = |t| ages_of("rune_comet", &r, &timings, &e, None, t).iter().map(|a| a.1).collect::<Vec<_>>();
    assert_eq!([at(1400.), at(1600.)], [vec![0.4], vec![0.1]]);
    let index = Index::default();
    let shown = |view, lit: &dyn Fn(f64, [f64; 2]) -> bool| {
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: Some(view), follow: None, colours: Default::default(), bare: &[], lit };
        let mut s = stage(&r, 1600., &o);
        effects(&r, 1600., &o, &Looks { file: &|n| (n == "rune_comet").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.len()
    };
    // (the second half of its way, or only the first)
    let (there, not_there) = (|_: f64, at: [f64; 2]| at[1] > 300., |_: f64, at: [f64; 2]| at[1] < 300.);
    assert_eq!([shown(Team::Red, &there), shown(Team::Red, &not_there), shown(Team::Blue, &not_there)], [1, 0, 1], "one of the others only on ground in sight");
}
/// Flash at 1.0 s from 0 to 400 north; the places say it at 1.1 s. Each end is shown to whoever sees the champion there, the aim is never used.
#[test]
fn a_flash_shows_each_end_only_to_who_sees_it() {
    let there = |seen: Vec<(Ms, Ms)>, far: i16, view, t| {
        let (r, timings) = changed(Area::default(), None, None, vec![], |s| {
            (s.casts[0].spell, s.casts[0].aim) = ("SummonerFlash".into(), Some([9000, 9000]));
            s.champions[0].places = Places::new(&(0..=N).map(|i| [0, if i < 11 { 0 } else { far }]).collect::<Vec<_>>());
            (s.champions[0].jumps, s.champions[0].seen) = (vec![11], seen.clone());
        });
        let (index, mut e) = (Index::default(), on_spell(On::Lands));
        e.uses = [On::Casts, On::Lands].map(|on| Use { what: name_hash("flash"), on, ..e.uses[0].clone() }).into();
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == SHARED).then_some(&e), me: None, others: 1. }, &mut s);
        s.effects
    };
    let shown = |seen, far, view, t| there(seen, far, view, t).iter().map(|p| p.at[2]).collect::<Vec<_>>();
    let red = |from, to| shown(vec![(from, to)], 400, Some(Team::Red), 1200.);
    assert_eq!([shown(vec![], 400, None, 1050.), shown(vec![], 400, None, 1200.), shown(vec![], 400, Some(Team::Blue), 1200.)], [vec![], vec![0., 400.], vec![0., 400.]]);
    assert_eq!([red(0, 9000), red(0, 1050), red(1100, 9000), red(1150, 9000)], [vec![0., 400.], vec![0.], vec![400.], vec![]]);
    assert_eq!([red(1040, 9000), red(1000, 9000)], [[400.], [400.]], "who comes into sight by landing did not start in sight");
    assert_eq!(shown(vec![], 60, None, 1200.), [0f32; 0], "a step is no jump");
    let start = |far| there(vec![(0, 1050)], far, Some(Team::Red), 1200.);
    assert_eq!((start(400), start(400).len()), (start(-300), 1), "who saw only the start cannot tell where they went");
}
/// Begun at 1.0 s and held until 9.0 s.
#[test]
fn a_look_stays_as_long_as_its_spell_is_held() {
    let (r, k) = changed(Area::default(), None, None, vec![], |s| s.casts[0].until = Some(9000));
    let mut e = on_spell(On::Casts);
    e.uses.iter_mut().for_each(|u| (u.effect, u.goes) = (0, false));
    assert_eq!([2000., 8500., 9800.].map(|t| ages(&r, &k, &e, None, t).len()), [1, 1, 0]);
}
/// The first one casts at 1.0 s and is 900 further on at 1.2 s: by a jump the look stays where it was, on foot it goes along.
#[test]
fn who_jumps_away_leaves_the_look_behind() {
    let at = |jumps: Vec<u16>| {
        let (r, k) = changed(Area::default(), None, None, vec![], |s| {
            s.champions[0].places = Places::new(&(0..=N).map(|i| [0, if i < 12 { 0 } else { 900 }]).collect::<Vec<_>>());
            s.champions[0].jumps = jumps.clone();
        });
        ages(&r, &k, &on_spell(On::Casts), None, 1300.).iter().map(|x| x.0[2]).collect::<Vec<_>>()
    };
    assert_eq!([at(vec![12]), at(vec![])], [[0.], [900.]]);
}
/// What he left behind lies on the ground: for the other team it ends where they stop seeing that. What goes along with him does not.
#[test]
fn a_look_left_behind_ends_at_the_light() {
    let cut = |jumps: Vec<u16>, view| {
        let (r, timings) = changed(Area::default(), None, None, vec![], |s| {
            s.champions[0].places = Places::new(&(0..=N).map(|i| [0, if i < 12 { 0 } else { 900 }]).collect::<Vec<_>>());
            (s.champions[0].jumps, s.champions[0].seen) = (jumps.clone(), vec![(0, 30_000)]);
        });
        let (index, e) = (Index::default(), on_spell(On::Casts));
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let mut s = stage(&r, 1300., &o);
        effects(&r, 1300., &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| p.lit > 0.).collect::<Vec<_>>()
    };
    let (blue, red) = (Some(Team::Blue), Some(Team::Red));
    assert_eq!([cut(vec![12], red), cut(vec![], red), cut(vec![12], blue), cut(vec![12], None)], [[true], [false], [false], [false]]);
}
/// The spell goes off 0.2 s after it was begun at 1.0 s; its look waits 0.27 s for the blow. One that is known to go as fast as they attack waits from the
/// press on, however soon the blow comes: so it is in stills of the game.
#[test]
fn a_look_waits_no_longer_for_the_blow_than_the_blow_takes() {
    let mut e = on_spell(On::Casts);
    e.uses.iter_mut().for_each(|u| u.goes = false);
    e.effects[1].emitters = [0., 0.3, 0.27].map(|start| ovr_scene::effects::Emitter { start, ..Default::default() }).to_vec();
    let thrust = Area { kind: Kind::Line, range: vec![475.], half: vec![90.], delay: Some(0.07), ..Default::default() };
    let age = |area: Area, windup: u16, hasted: bool| {
        let (r, mut k) = changed(area, Some([0, 600]), None, vec![], |s| s.casts[0].windup = windup);
        if hasted {
            k.characters[0].spells.push(Spell { name: format!("s{}", Timing::HASTED), ..Default::default() });
        }
        ages(&r, &k, &e, None, 1100.)[0].1
    };
    assert_eq!([age(thrust.clone(), 200, false), age(thrust.clone(), 270, false), age(thrust.clone(), 330, false)], [0.17, 0.1, 0.1]);
    assert_eq!([age(thrust.clone(), 130, true), age(thrust.clone(), 200, true), age(thrust.clone(), 330, true)], [0.1; 3]);
    assert_eq!(age(Area { speed: Some(1200.), ..thrust }, 200, false), 0.1, "what flies may wait for something else");
}
/// Somebody attacks 1.75 times as fast as usual, and 0.2 s after the press the clip of the spell is 0.35 s old: so is a look that goes with it, and one that
/// does not is 0.2 s old.
#[test]
fn a_look_runs_as_fast_as_the_clip_that_shows_it_if_the_clip_says_so() {
    let age = |paced: Vec<u32>, hasted: bool| {
        let (r, mut k) = changed(Area::default(), Some([0, 600]), None, vec![], |s| s.champions[0].attack_speed = Steps::new([(0, 175)]));
        if hasted {
            k.characters[0].spells.push(Spell { name: format!("s{}", Timing::HASTED), ..Default::default() });
        }
        let mut e = Effects { paced, ..on_spell(On::Casts) };
        e.uses.iter_mut().for_each(|u| u.goes = false);
        ages(&r, &k, &e, None, 1200.)[0].1
    };
    assert_eq!([age(vec![1], true), age(vec![0], true), age(vec![1], false)], [0.35, 0.2, 0.2]);
}
/// Pressed at 1.3 s in the middle of a dash that ends at 1.8 s.
fn a_spin(change: impl Fn(&mut Segment)) -> (Replay, Timings) {
    let (r, mut k) = changed(Area::default(), Some([0, 600]), None, vec![], |s| {
        s.champions[0].places = Places::new(&(0..=N).map(|i| [0, (i.clamp(12, 18) as i16 - 12) * 50]).collect::<Vec<_>>());
        s.champions[0].dashes = vec![(1200, 1800, false)];
        (s.casts[0].t, s.casts[0].spell) = (1300, "YasuoQ1Wrapper".into());
        change(s);
    });
    let area = Area { kind: Kind::Around, radius: vec![195.], ..Default::default() };
    k.characters[0].spells = vec![Spell { name: "yasuoq1wrapper#spin".into(), root: "yasuoq1wrapper".into(), area, ..Default::default() }];
    (r, k)
}
#[test]
fn a_spin_has_its_look_where_and_when_the_dash_ends() {
    let mut e = on_spell(On::Casts);
    e.uses = ["yasuoq1wrapper", "yasuoq1wrapper#spin"].map(|n| Use { what: name_hash(n), effect: 1, ..e.uses[0].clone() }).to_vec();
    e.uses.sort_by_key(|u| (u.what, u.on));
    let (r, k) = a_spin(|_| {});
    assert_eq!([1400., 1700., 1900., 2300.].map(|t| ages(&r, &k, &e, None, t)), [vec![], vec![], vec![([0., 0., 300.], 0.1)], vec![]]);
}
/// Cast at 1.0 s; a dash from 1.5 s. Only after a blow in between is that the second press of the spell, with a look of its own.
#[test]
fn a_second_dash_has_its_look_from_where_it_begins() {
    let mut e = on_spell(On::Casts);
    e.uses = vec![Use { what: name_hash("s/dash"), effect: 1, goes: false, ..e.uses[0].clone() }];
    let ages = |blow: Ms, t: f64| {
        let (r, k) = changed(Area::default(), Some([0, 600]), None, vec![], |s| {
            s.champions[0].dashes = vec![(1500, 1900, false)];
            s.champions[0].attacks = vec![Attack { t: blow, target: None, fired: None, hit: None, stopped: Some(1500), slot: None, spell: None }];
        });
        let (mut r, mut k) = (r, k);
        let mut meta = r.meta().unwrap().clone();
        meta.players[0].champion = "Locke".into();
        r.take(Section::Meta(meta));
        k.characters[0].name = "locke".into();
        ages_of("locke_0", &r, &k, &e, None, t).iter().map(|x| x.1).collect::<Vec<_>>()
    };
    assert_eq!([ages(1400, 1450.), ages(1400, 1600.), ages(900, 1600.)], [vec![], vec![0.1], vec![]]);
}
#[test]
fn a_spin_goes_out_with_who_is_lost_from_sight() {
    // the other team sees him until 1.5 s
    let (r, k) = a_spin(|s| s.champions[0].seen = vec![(0, 1500)]);
    let circles = |view, t| {
        let index = Index::default();
        let o = Options { timings: &k, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        discs(&r, &o, t, 195.)
    };
    assert!(circles(Some(Team::Red), 1400.) > 0 && circles(Some(Team::Blue), 1700.) > 0);
    assert_eq!([1600., 1700., 1810.].map(|t| circles(Some(Team::Red), t)), [0; 3]);
}
/// Champion 0 casts at 1.0 s; what it leaves lies from 2.0 to 6.0 s, and red sees that until 4.0 s. The plain marks of it (their alpha), the streaks and
/// the looks at `t`.
fn orb(e: Option<&Effects>, view: Option<Team>, t: f64) -> (Vec<f32>, usize, usize) {
    let area = Area { kind: Kind::Circle, range: vec![900.], radius: vec![180.], flight: Some(0.6), ..Default::default() };
    let (r, mut timings) = changed(area, Some([0, 800]), None, vec![], |s| {
        let lies = Unit {
            id: 0x4000_2000,
            kind: UnitKind::Other,
            team: Team::Blue,
            name: Some("SyndraSphere".into()),
            owner: Some(0),
            born: 2000,
            gone: Some(6000),
            legs: vec![Leg { t: 2000, speed: 0, path: vec![[0, 800]], dash: false }],
            seen: [vec![], vec![(2000, 4000)]],
            ..s.units[0].clone()
        };
        s.units = vec![lies];
        s.projectiles = vec![Projectile { by: 0, slot: 0, t: 1200, from: [0, 0], to: [0, 800], speed: 1333, end: Some(1800), spell: "SMis".into() }];
    });
    let missile = Area { kind: Kind::Target, flies: true, ..Default::default() };
    timings.characters[0].spells.push(Spell { name: "smis".into(), root: "s".into(), slot: Some(0), area: missile, ..Default::default() });
    let index = Index::default();
    let body = Model { size: ovr_scene::Size { radius: 48., ..Default::default() }, ..Default::default() };
    let model = |n: &str| n.ends_with("syndrasphere").then_some(&body);
    let o = Options { timings: &timings, index: &index, model: &model, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    let mut s = stage(&r, t, &o);
    effects(&r, t, &o, &Looks { file: &|n| e.filter(|_| n == "test_0"), me: None, others: 1. }, &mut s);
    let marks = s.shapes.iter().filter(|d| matches!(d.shape, Shape::Disc { radius, at, .. } if radius == 48. && at == [0., 800.])).map(|d| d.colour[3]);
    (marks.collect(), s.shapes.iter().filter(|d| matches!(d.shape, Shape::Bolt { .. })).count(), s.effects.len())
}
#[test]
fn an_orb_has_a_plain_mark_while_it_is_seen() {
    let mark = |view, t| orb(None, view, t).0;
    let whole = mark(None, 3000.);
    assert_eq!(whole.len(), 2);
    // (nothing tells its end before it comes)
    assert_eq!([mark(None, 1900.), mark(None, 5990.), mark(None, 6000.)], [vec![], whole.clone(), vec![]]);
    assert_eq!([mark(Some(Team::Red), 3990.), mark(Some(Team::Red), 4010.)], [whole, vec![]]);
}
#[test]
fn a_look_takes_the_place_of_the_mark_and_the_streak() {
    let with = |uses: &[(&str, On)]| {
        let mut e = looks();
        e.uses = uses.iter().map(|(what, on)| Use { what: name_hash(what), on: *on, effect: 0, start: 0., goes: false, at: [0.; 3] }).collect();
        e.uses.sort_by_key(|u| (u.what, u.on));
        e
    };
    let n = |e: Option<&Effects>, t| (orb(e, None, t).0.len(), orb(e, None, t).1);
    let (both, late) = (with(&[("s", On::Marks), ("syndrasphere", On::Marks)]), with(&[("s", On::Lands)]));
    assert_eq!([n(None, 1500.), n(None, 3000.)], [(0, 1), (2, 0)]);
    assert_eq!([n(Some(&both), 1500.), n(Some(&both), 3000.)], [(0, 0), (0, 0)]);
    // what is only seen as it lands does not stand for the flight
    assert_eq!([n(Some(&late), 1500.), n(Some(&late), 3000.)], [(0, 1), (2, 0)]);
}
/// He begins at 1.0 s to fire for 1.9 s and turns from north to east at 1.8 s. The first part of the look gives off for half a second.
#[test]
fn what_turns_with_him_goes_on_until_its_area_is_over() {
    let area = |course| Area { kind: Kind::Cone, range: vec![600.], angle: Some(30.), course, lasts: Some(1.9), at_once: true, ..Default::default() };
    let mut e = on_spell(On::Casts);
    e.uses.iter_mut().for_each(|u| u.goes = false);
    e.effects[1].emitters = [0.7, 0.5].map(|lasts| ovr_scene::effects::Emitter { lasts, ..Default::default() }).to_vec();
    (e.effects[1].lasts, e.effects[1].fades) = (0.8, 0.2);
    let made = |course, dead, change: &dyn Fn(&mut Segment)| {
        let turns = |s: &mut Segment| {
            s.champions[0].look = Steps::new([(0, 0), (1800, 900)]);
            change(s);
        };
        fallen(area(course), Some([0, 600]), None, vec![], turns, dead)
    };
    let at = |(r, k): &(Replay, Timings), view, t| ages(r, k, &e, view, t).iter().map(|x| x.1).collect::<Vec<_>>();
    let all = made(Course::Faced, None, &|_| ());
    assert_eq!([1400., 1600., 2850., 3050., 3150.].map(|t| at(&all, None, t)), [vec![0.4], vec![0.6, 0.1], vec![0.35], vec![0.55], vec![]]);
    let once = made(Course::Stays, None, &|_| ());
    assert_eq!([1400., 1600., 2900.].map(|t| at(&once, None, t)), [vec![0.4], vec![0.6], vec![]], "all others");
    // he stops, or falls, at 1.95 s: nobody knows it before, and it fades then
    for end in [made(Course::Faced, None, &|s| s.casts[0].until = Some(1950)), made(Course::Faced, Some(1950), &|_| ())] {
        assert_eq!([1900., 2100., 2300.].map(|t| at(&end, None, t).len()), [at(&all, None, 1900.).len(), 1, 0]);
    }
    // the other team sees him until 1.7 s
    let lost = made(Course::Faced, None, &|s| s.champions[0].seen = vec![(0, 1700)]);
    assert_eq!([1600., 1900.].map(|t| at(&lost, Some(Team::Red), t).len()), [2, 0]);
    // where he looks then, and not where he aimed
    let looks = |t| {
        let index = Index::default();
        let o = Options { timings: &all.1, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let mut s = stage(&all.0, t, &o);
        effects(&all.0, t, &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects[0].ahead.map(f32::round)
    };
    assert_eq!([1700., 1850.].map(looks), [[0., 1.], [1., 0.]]);
}
/// Champion 6 has a shield from champion 5 from 4 to 6 s and one from nobody known; blue does not see them after 5 s, and champion 5 only until 4.2 s.
#[test]
fn a_shield_is_worn_as_long_as_it_lasts_and_only_where_it_is_seen() {
    let lasts = |t, t1, by| ovr_player::format::Effect { t, t1, name: 0, by };
    let mut on = vec![vec![]; 10];
    on[6] = vec![lasts(4000, 6000, Some(5)), lasts(5000, 6000, Some(5))];
    on[7] = vec![lasts(4000, 6000, None)];
    let champion = |i: usize| Champion { places: Places::new(&vec![[i as i16 * 100, 0]; N + 1]), seen: vec![(0, [4200, 5000, 29_000][(i.max(5) - 5).min(2)])], ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
    let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
    let file = write(&meta, &tables, None, None, &[Segment { champions: (0..10).map(champion).collect(), ..Default::default() }]);
    let mut r = Replay::default();
    r.push(&with_lasting(file, &Lasting { names: vec!["shield".into()], on })).unwrap();
    r.finish().unwrap();
    let (mut timings, index, mut e) = (timings(), Index::default(), looks());
    timings.characters.iter_mut().filter(|c| c.name == "test").for_each(|c| c.wide = 240.);
    e.uses = vec![Use { what: name_hash("shield"), on: On::Marks, effect: 0, start: 0., goes: false, at: [0., 50., 0.] }];
    let at = |t: f64, view| {
        let o = Options { timings: &timings, index: &index, colours: Default::default(), model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, bare: &[], lit: &|_, _| false };
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        // (a bond would go from champion 5)
        s.effects.iter().map(|p| (p.at, p.tied[0], p.over.is_some())).collect::<Vec<_>>()
    };
    let there = [600., 50., 0.];
    let worn = |over| vec![(there, 500., over)];
    assert_eq!([3900., 4500., 5500., 6200., 6600.].map(|t| at(t, None)), [vec![], worn(false), worn(false), worn(true), vec![]]);
    // (blue saw who gave it, but not where they are now)
    assert_eq!([4500., 5500.].map(|t| at(t, Some(Team::Blue))), [vec![(there, 600., false)], vec![]]);
    // what belongs to no champion is on both: nobody has to know who gave it
    let o = Options { timings: &timings, index: &index, colours: Default::default(), model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, bare: &[], lit: &|_, _| false };
    let (mut s, none) = (stage(&r, 4500., &o), Effects { uses: vec![], ..e.clone() });
    let file = |n: &str| if n == SHARED { Some(&e) } else { Some(&none) };
    effects(&r, 4500., &o, &Looks { file: &file, me: None, others: 1. }, &mut s);
    assert_eq!(s.effects.iter().map(|p| (p.at[0], p.file.as_str())).collect::<Vec<_>>(), [(600., SHARED), (700., SHARED)]);
    // (for the rings that are larger on somebody large)
    assert_eq!(s.effects.iter().map(|p| p.wide).collect::<Vec<_>>(), [240.; 2]);
    // a ring that a cast of the same name lays on the ground is not worn by whom it hits
    e.uses[0].goes = true;
    let mut s = stage(&r, 4500., &o);
    effects(&r, 4500., &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
    assert!(s.effects.is_empty());
}
/// Champion 6 has an item's look on from 4 to 6 s; blue does not see them after 5 s.
#[test]
fn what_an_item_does_is_worn_and_only_where_it_is_seen() {
    let mut on = vec![vec![]; 10];
    on[6] = vec![Worn { t: 4000, lasts: 2000, name: 0, by: Some(6), counts: vec![] }];
    let champion = |i: usize| Champion { places: Places::new(&vec![[i as i16 * 100, 0]; N + 1]), seen: vec![(0, 5000)], ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
    let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
    let file = write(&meta, &tables, None, None, &[Segment { champions: (0..10).map(champion).collect(), ..Default::default() }]);
    let mut r = Replay::default();
    r.push(&with_gear(file, &Gear { names: vec!["hourglass".into()], on, ..Default::default() })).unwrap();
    r.finish().unwrap();
    let (timings, index, mut e) = (timings(), Index::default(), looks());
    e.uses = vec![Use { what: name_hash("hourglass"), on: On::Marks, effect: 0, start: 0., goes: false, at: [0.; 3] }];
    let at = |t: f64, view| {
        let o = Options { timings: &timings, index: &index, colours: Default::default(), model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, bare: &[], lit: &|_, _| false };
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == SHARED).then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| (p.worn, p.over.is_some())).collect::<Vec<_>>()
    };
    assert_eq!([3900., 4500., 6200., 6600.].map(|t| at(t, None)), [vec![], vec![(Some(6), false)], vec![(Some(6), true)], vec![]]);
    assert_eq!([4500., 5500.].map(|t| at(t, Some(Team::Blue)).len()), [1, 0]);
}
/// Champion 5 hits champion 6 at 4 and 5 s, which a rune counts, and at 6 s it goes off; what it counts on champion 7 runs out at 6 s. Blue sees only 6.
#[test]
fn a_rune_counts_its_hits_and_bursts_only_if_it_goes_off() {
    let mut on = vec![vec![]; 10];
    let hits = |by| Worn { t: 4000, lasts: 2000, name: 0, by: Some(by), counts: vec![(0, 1), (1000, 2)] };
    (on[6], on[7]) = (vec![hits(5)], vec![hits(8)]);
    on[5] = vec![Worn { t: 6010, lasts: 1, name: 1, by: Some(5), counts: vec![] }];
    let champion = |i: usize| Champion { places: Places::new(&vec![[i as i16 * 100, 0]; N + 1]), seen: if i == 6 { vec![(0, 29_000)] } else { vec![] }, ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
    let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
    let file = write(&meta, &tables, None, None, &[Segment { champions: (0..10).map(champion).collect(), ..Default::default() }]);
    let mut r = Replay::default();
    r.push(&with_gear(file, &Gear { names: vec!["presstheattackstack".into(), "presstheattack/goes off".into()], on, ..Default::default() })).unwrap();
    r.finish().unwrap();
    let (timings, index, mut e) = (timings(), Index::default(), looks());
    let look = |what: &str, on, effect| Use { what: name_hash(what), on, effect, start: 0., goes: false, at: [0.; 3] };
    e.effects = vec![e.effects[0].clone(); 3];
    e.uses = vec![look("presstheattackstack", On::Marks, 0), look("presstheattackstack#2", On::Marks, 1), look("presstheattackstack", On::Hits, 2)];
    e.uses.sort_by_key(|u| (u.what, u.on));
    let at = |t: f64, view| {
        let o = Options { timings: &timings, index: &index, colours: Default::default(), model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, bare: &[], lit: &|_, _| false };
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == SHARED).then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().filter(|p| p.over.is_none()).map(|p| (p.worn.unwrap(), p.effect)).collect::<Vec<_>>()
    };
    assert_eq!([4500., 5500., 6100.].map(|t| at(t, None)), [vec![(6, 0), (7, 0)], vec![(6, 1), (7, 1)], vec![(6, 2)]]);
    assert_eq!([4500., 6100.].map(|t| at(t, Some(Team::Blue))), [vec![(6, 0)], vec![(6, 2)]], "whoever has the rune is not seen");
}
/// Champions 6 and 7 carry the blue buff from 4 to 6 s, champion 7 Baron's as well; blue sees champion 6 until 5 s, and champion 7 never.
#[test]
fn the_ring_of_a_buff_lies_there_as_long_as_it_is_carried_and_only_where_that_is_seen() {
    let champion = |i: usize| Champion { places: Places::new(&vec![[i as i16 * 100, 0]; N + 1]), seen: vec![(0, [5000, 0, 29_000][i.clamp(6, 8) - 6])], ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
    let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
    let shown = ovr_player::format::Shown { boons: vec![(4000, 6000, 9000, 6, Boon::Blue), (4000, 6000, 9000, 7, Boon::Blue), (4000, 6000, 9000, 7, Boon::Baron), (4000, 6000, 9000, 6, Boon::Elder)], ..Default::default() };
    let mut r = Replay::default();
    r.push(&write(&meta, &tables, None, Some(&shown), &[Segment { champions: (0..10).map(champion).collect(), ..Default::default() }])).unwrap();
    r.finish().unwrap();
    let (timings, index, mut e) = (timings(), Index::default(), looks());
    e.uses = vec![Use { what: name_hash("buff/blue"), on: On::Marks, effect: 0, start: 0., goes: false, at: [0.; 3] }];
    e.effects[0].lasts = f32::MAX;
    let at = |e: &Effects, t: f64, view| {
        let o = Options { timings: &timings, index: &index, colours: Default::default(), model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, bare: &[], lit: &|_, _| false };
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == SHARED).then_some(e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| (p.at[0], p.age)).collect::<Vec<_>>()
    };
    assert_eq!([3900., 4500., 6100.].map(|t| at(&e, t, None)), [vec![], vec![(600., 0.5), (700., 0.5)], vec![]]);
    assert_eq!([4500., 5500.].map(|t| at(&e, t, Some(Team::Blue))), [vec![(600., 0.5)], vec![]]);
    // (of champion 7 blue sees nothing, so nothing of Baron's either)
    e.uses[0].what = name_hash("buff/baron");
    assert_eq!([None, Some(Team::Blue)].map(|view| at(&e, 4500., view)), [vec![(700., 0.5)], vec![]]);
    // (nor of Elder's once blue has lost sight of champion 6)
    e.uses[0].what = name_hash("buff/elder");
    assert_eq!([4500., 5500.].map(|t| at(&e, t, Some(Team::Blue))), [vec![(600., 0.5)], vec![]]);
}
/// Champion 0 hurts champion 6 with what piles up at 4, 5 and 6 s, and uses it up at 7 s, or lets it run out.
#[test]
fn marks_pile_up_with_every_blow_and_burst_only_with_one() {
    let shown = |blows: &[Ms], view, t| {
        let mut on = vec![vec![]; 10];
        on[6] = vec![ovr_player::format::Effect { t: 4000, t1: 7000, name: 0, by: Some(0) }];
        let champion = |i: usize| Champion {
            dealt: if i == 0 { blows.iter().map(|t| Dealt { t: *t, to: 6, spell: Some("TestW".into()) }).collect() } else { vec![] },
            places: Places::new(&vec![[i as i16 * 100, 0]; N + 1]),
            seen: vec![(0, if i == 6 { 5500 } else { 29_000 })],
            ..Default::default()
        };
        let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        let file = write(&meta, &tables, None, None, &[Segment { champions: (0..10).map(champion).collect(), ..Default::default() }]);
        let mut r = Replay::default();
        r.push(&with_lasting(file, &Lasting { names: vec!["testwdebuff".into()], on })).unwrap();
        r.finish().unwrap();
        let (timings, mut e) = (timings(), looks());
        e.effects = vec![ovr_scene::effects::Effect { lasts: 0.5, ..Default::default() }; 6];
        e.effects[..3].iter_mut().for_each(|x| x.lasts = 100.);
        let of = |i: u32, on| Use { what: name_hash(&format!("testwdebuff#{}", i % 3 + 1)), on, effect: i, start: 0., goes: false, at: [0.; 3] };
        e.uses = (0..3).map(|i| of(i, On::Marks)).chain((3..6).map(|i| of(i, On::Hits))).collect();
        e.uses.sort_by_key(|u| (u.what, u.on));
        which(&r, &timings, &e, view, t)
    };
    let all = [4000, 5000, 6000, 7000];
    assert_eq!([3900., 4500., 5500., 6500., 7100.].map(|t| shown(&all, None, t)), [vec![], vec![0], vec![1], vec![2], vec![5]]);
    assert!(shown(&all[..2], None, 7100.).is_empty(), "it ran out");
    assert!(shown(&[], None, 4500.).is_empty(), "nobody knows how many there are");
    assert_eq!([5400., 6500., 7100.].map(|t| shown(&all, Some(Team::Blue), t)), [vec![1], vec![], vec![]], "blue does not see them after 5.5 s");
}
#[test]
fn what_a_state_gives_is_used_up_blow_by_blow() {
    let shown = |view, t| {
        let mut on = vec![vec![]; 10];
        on[1] = vec![ovr_player::format::Effect { t: 4000, t1: 9000, name: 0, by: Some(0) }];
        // (two hurt at once are one blow, and what the giver does to who wears it is none)
        let hurt = [(5000, 6), (5010, 7), (5500, 1), (6000, 6), (7000, 6)];
        let champion = |i: usize| Champion {
            dealt: if i == 0 { hurt.iter().map(|(t, to)| Dealt { t: *t, to: *to, spell: Some("TestW".into()) }).collect() } else { vec![] },
            places: Places::new(&vec![[i as i16 * 100, 0]; N + 1]),
            // (6 is out of sight from 6.5 s on)
            seen: vec![(0, if i == 6 { 6500 } else { 29_000 })],
            ..Default::default()
        };
        let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        let file = write(&meta, &tables, None, None, &[Segment { champions: (0..10).map(champion).collect(), ..Default::default() }]);
        let mut r = Replay::default();
        r.push(&with_lasting(file, &Lasting { names: vec!["testw".into()], on })).unwrap();
        r.finish().unwrap();
        let (timings, mut e) = (timings(), looks());
        e.effects = vec![ovr_scene::effects::Effect { lasts: 100., ..Default::default() }; 3];
        let names = ["testw", "testw#used1", "testw#used2"];
        e.uses = (0..3).map(|i| Use { what: name_hash(names[i]), on: On::Marks, effect: i as u32, start: 0., goes: false, at: [0.; 3] }).collect();
        e.uses.sort_by_key(|u| (u.what, u.on));
        which(&r, &timings, &e, view, t)
    };
    assert_eq!([4500., 5400., 5700., 6500., 7500.].map(|t| shown(None, t)), [vec![0], vec![1], vec![1], vec![2], vec![]]);
    assert_eq!([6500., 7500.].map(|t| shown(Some(Team::Blue), t)), [vec![2], vec![2]], "a blow in the dark takes none");
}
/// Which effects there are.
fn which(r: &Replay, k: &Timings, e: &Effects, view: Option<Team>, t: f64) -> Vec<u32> {
    let index = Index::default();
    let o = Options { timings: k, index: &index, colours: Default::default(), model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, bare: &[], lit: &|_, _| false };
    let mut s = stage(r, t, &o);
    effects(r, t, &o, &Looks { file: &|n| (n == "test_0").then_some(e), me: None, others: 1. }, &mut s);
    s.effects.iter().map(|p| p.effect).collect()
}
/// Champion 5 has something from champion 0 from 4 to 5 s. It grows for 2 s to all within 650, and whoever is over 600 off after 1.75 s gets away. Of those
/// near, 6 stays and 8 walks away, 7 was too far off as it began, and 9 had it before. 6 gets it at 6 s or not (`gets`).
#[test]
fn what_spreads_grows_to_all_near_and_does_not_tell_whom_it_will_reach() {
    let there = |gets, view, t: f64| {
        let has = |t, t1| vec![ovr_player::format::Effect { t, t1, name: 0, by: Some(0) }];
        let mut on = vec![vec![]; 10];
        (on[5], on[9]) = (has(4000, 5000), has(1500, 3500));
        on[6] = if gets { has(6000, 8000) } else { vec![] };
        let place = |i: usize, k: usize| match i {
            6 => 400,
            7 => -900,
            8 if k as Ms * PLACE_MS >= 5000 => 1200,
            8 => 500,
            9 => 100,
            _ => 0,
        };
        let champion = |i: usize| Champion { places: Places::new(&(0..=N).map(|k| [place(i, k), 0]).collect::<Vec<_>>()), seen: vec![(0, 29_000)], ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        let file = write(&meta, &tables, None, None, &[Segment { champions: (0..10).map(champion).collect(), ..Default::default() }]);
        let mut r = Replay::default();
        r.push(&with_lasting(file, &Lasting { names: vec!["testrroot".into()], on })).unwrap();
        r.finish().unwrap();
        let (k, index, mut e) = (timings(), Index::default(), looks());
        e.effects = vec![ovr_scene::effects::Effect { lasts: 3., fades: 0.1, ..Default::default() }];
        e.uses = vec![Use { what: name_hash("testrroot/next"), on: On::Marks, effect: 0, start: 2., goes: false, at: [650., 600., 1.75] }];
        let o = Options { timings: &k, index: &index, colours: Default::default(), model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, bare: &[], lit: &|_, _| false };
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        assert!(s.effects.iter().all(|p| p.at[0] == 0.), "it grows from whoever has it");
        s.effects.iter().map(|p| (p.tied[0].round(), p.over.is_some())).collect::<Vec<_>>()
    };
    for gets in [true, false] {
        for view in [None, Some(Team::Blue), Some(Team::Red)] {
            let at = |t| there(gets, view, t);
            assert_eq!(at(4500.), [(400., false), (500., false)], "the whole way: its pictures grow along it");
            assert_eq!(at(5700.), [(400., false), (1200., false)], "it follows them, and the first is free already");
            assert_eq!(at(5800.), [(400., false), (1200., true)], "who got away: it ends short of them");
            assert_eq!(at(6050.), [(400., true)], "it is there, whether it held them or not");
            assert!(at(6200.).is_empty());
        }
    }
}
/// What champion 0 began at 1.0 s goes on until 3.0 s and hurts the minion in its area, but not the one far off.
#[test]
fn what_goes_on_shows_each_wound_in_its_area_and_no_other() {
    let area = Area { kind: Kind::Cone, range: vec![600.], angle: Some(40.), lasts: Some(3.), at_once: true, ..Default::default() };
    let shown = |to: Point, wound: Ms, also: Option<Ms>| {
        let (_, k) = at_a_minion(area.clone(), None, None, vec![]);
        let champion = |i: usize| Champion {
            places: Places::new(&vec![[0, 0]; N + 1]),
            seen: vec![(0, 29_000)],
            dealt: if i == 0 { vec![Dealt { t: wound, to: 0x4000_1000, spell: None }] } else { vec![] },
            ..Default::default()
        };
        let one = |t, slot, spell: &str| Cast { by: 0, slot, t, aim: Some([0, 600]), target: None, stopped: false, spell: spell.into(), windup: 0, total: 3000, until: None };
        let casts = [Some(one(1000, 0, "S")), also.map(|t| one(t, 1, "Other"))].into_iter().flatten().collect();
        let units = vec![Unit { id: 0x4000_1000, team: Team::Red, born: 100, legs: vec![Leg { t: 100, speed: 0, path: vec![to], dash: false }], ..minion() }];
        let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        let file = write(&meta, &tables, None, None, &[Segment { champions: (0..10).map(champion).collect(), units, casts, ..Default::default() }]);
        let mut on = vec![vec![]; 10];
        on[0] = vec![ovr_player::format::Effect { t: 1000, t1: 3000, name: 0, by: Some(0) }];
        let mut r = Replay::default();
        r.push(&with_lasting(file, &Lasting { names: vec!["s".into()], on })).unwrap();
        r.finish().unwrap();
        let mut e = looks();
        e.uses = vec![Use { what: name_hash("s/while"), on: On::Hits, effect: 1, start: 0., goes: false, at: [0.; 3] }];
        ages(&r, &k, &e, None, f64::from(wound) + 100.).len()
    };
    assert_eq!((shown([0, 400], 1300, None), shown([0, 400], 2800, None)), (1, 1), "from first to last");
    assert_eq!((shown([0, 900], 2800, None), shown([0, 400], 3300, None)), (0, 0), "outside of it, and after it");
    assert_eq!((shown([0, 400], 2800, Some(2000)), shown([0, 400], 2800, Some(1100))), (0, 1), "it may be the other spell's");
}
/// Champion 0 holds something from 4 to 6 s and has something else on them from 4.5 to 5 s.
#[test]
fn two_states_together_may_have_a_look_of_their_own() {
    let e_of = |t, t1, name| ovr_player::format::Effect { t, t1, name, by: Some(0) };
    let mut on = vec![vec![]; 10];
    on[0] = vec![e_of(4000, 6000, 0), e_of(4500, 5000, 1)];
    let champion = |_| Champion { places: Places::new(&vec![[0, 0]; N + 1]), seen: vec![(0, 29_000)], ..Default::default() };
    let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
    let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
    let file = write(&meta, &tables, None, None, &[Segment { champions: (0..10).map(champion).collect(), ..Default::default() }]);
    let mut r = Replay::default();
    r.push(&with_lasting(file, &Lasting { names: vec!["testq".into(), "testwon".into()], on })).unwrap();
    r.finish().unwrap();
    let mut e = looks();
    e.effects = vec![ovr_scene::effects::Effect { lasts: 9., ..Default::default() }; 2];
    let of = |name: &str, effect| Use { what: name_hash(name), on: On::Marks, effect, start: 0., goes: false, at: [0.; 3] };
    e.uses = vec![of("testq", 0), of("testq/testwon", 1)];
    e.uses.sort_by_key(|u| (u.what, u.on));
    assert_eq!([4200., 4700., 5500.].map(|t| which(&r, &timings(), &e, None, t)), [vec![0], vec![0, 1], vec![0]]);
    // to the other team it may look otherwise
    e.uses = vec![of("testq", 0), of("testq/foe", 1)];
    e.uses.sort_by_key(|u| (u.what, u.on));
    assert_eq!([Team::Blue, Team::Red].map(|v| which(&r, &timings(), &e, Some(v), 4200.)), [vec![0], vec![1]]);
}
/// Champion 0 has a shield from `by` from 1 to 3 s. It has another look on whoever gave it to themselves.
#[test]
fn a_shield_of_their_own_may_look_otherwise_than_one_from_a_teammate() {
    let worn = |by| {
        let mut on = vec![vec![]; 10];
        on[0] = vec![ovr_player::format::Effect { t: 1000, t1: 3000, name: 0, by }];
        let champion = |_| Champion { places: Places::new(&vec![[0, 0]; N + 1]), seen: vec![(0, 29_000)], ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        let file = write(&meta, &tables, None, None, &[Segment { champions: (0..10).map(champion).collect(), ..Default::default() }]);
        let mut r = Replay::default();
        r.push(&with_lasting(file, &Lasting { names: vec!["teste".into()], on })).unwrap();
        r.finish().unwrap();
        let mut e = looks();
        e.effects = vec![ovr_scene::effects::Effect { lasts: 9., ..Default::default() }; 2];
        let of = |name: &str, effect| Use { what: name_hash(name), on: On::Marks, effect, start: 0., goes: false, at: [0.; 3] };
        e.uses = vec![of("teste", 0), of("teste/self", 1)];
        e.uses.sort_by_key(|u| (u.what, u.on));
        which(&r, &timings(), &e, None, 2000.)
    };
    assert_eq!([Some(0), Some(1)].map(worn), [vec![1], vec![0]]);
}
/// Briar's R from 0, 0 north at 1.2 s, 1000 a second, marks champion 5, who stands 500 north, at 1.7 s; blue sees them until `seen`.
#[test]
fn a_shot_that_marks_ends_at_whom_it_marked_if_they_are_seen() {
    let there = |seen, t| {
        let mut on = vec![vec![]; 10];
        on[5] = vec![ovr_player::format::Effect { t: 1700, t1: 2000, name: 0, by: Some(0) }];
        let champion = |i: usize| Champion { places: Places::new(&vec![if i == 5 { [0, 500] } else { [0, 0] }; N + 1]), seen: vec![(0, seen)], ..Default::default() };
        let meta = Meta { end: 30_000, players: vec![Player { champion: "Test".into(), ..Default::default() }; 10], ..Default::default() };
        let tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        let cast = Cast { by: 0, slot: 3, t: 1000, aim: Some([0, 1000]), target: None, stopped: false, spell: "BriarR".into(), windup: 200, total: 400, until: None };
        let file = write(&meta, &tables, None, None, &[Segment { champions: (0..10).map(champion).collect(), casts: vec![cast], ..Default::default() }]);
        let mut r = Replay::default();
        r.push(&with_lasting(file, &Lasting { names: vec!["briarrvictim".into()], on })).unwrap();
        r.finish().unwrap();
        let mut k = timings();
        let area = Area { kind: Kind::Line, half: vec![70.], range: vec![3000.], speed: Some(1000.), flies: true, stops: ovr_scene::Stops::AtChampion, ..Default::default() };
        k.characters[1].spells.push(Spell { name: "briarr".into(), root: "briarr".into(), slot: Some(3), area, ..Default::default() });
        let mut e = on_spell(On::Flies);
        e.uses = vec![Use { what: name_hash("briarr"), on: On::Flies, effect: 0, start: 0., goes: false, at: [0.; 3] }];
        ages(&r, &k, &e, Some(Team::Blue), t).len()
    };
    assert_eq!([1600., 2600.].map(|t| there(29_000, t)), [1, 0]);
    // (seen again later, they do not take it out of the air)
    assert_eq!(there(1500, 2600.), 1, "its end would tell of them");
}
/// His blow lands on champion 5 at 5.3 s, as the second of two hits of a spell with the same look does.
#[test]
fn a_blow_that_is_a_hit_of_a_spell_shows_no_second_look() {
    let there = |hits: &[Ms]| {
        let hurt = hits.iter().map(|t| Dealt { t: *t, to: 5, spell: Some("S".into()) }).collect();
        let (r, k) = changed(Area::default(), None, None, hurt, |s| {
            s.casts[0].t = 5000;
            s.champions[0].attacks[0].target = Some(5);
        });
        ages(&r, &k, &on_spell(On::Hits), None, 5400.).iter().map(|x| x.1).collect::<Vec<_>>()
    };
    assert_eq!([there(&[5200, 5300]), there(&[]), there(&[5200])], [vec![0.2], vec![0.1], vec![0.2, 0.1]]);
}
#[test]
fn a_shot_that_bursts_shows_one_burst_where_it_ended() {
    // champion 5 stands at 9000, 9000 and champion 6 at 0, 0; both are hurt as the shot ends beside one of them
    let shown = |one: f32, to: [i32; 2]| {
        let hurt = [5, 6].map(|to| Dealt { t: 1400, to, spell: Some("S".into()) });
        let shot = Projectile { t: 1100, by: 0, slot: 0, from: [4000, 4000], to: to.map(|x| x as _), end: Some(1400), speed: 20_000, spell: "S".into() };
        let (r, k) = changed(Area::default(), None, None, hurt.to_vec(), |s| s.projectiles = vec![shot.clone()]);
        let mut e = on_spell(On::Hits);
        e.uses.iter_mut().for_each(|u| u.start = one);
        ages(&r, &k, &e, None, 1500.).into_iter().map(|p| p.0[2] as i32).collect::<Vec<_>>()
    };
    assert_eq!((shown(0., [300, 300]).len(), shown(1., [300, 300]), shown(1., [8800, 8800])), (2, vec![0], vec![9000]));
    // (a beam through both goes to the farthest from who shot it, wherever something ended)
    assert_eq!(shown(2., [300, 300]), [9000]);
}
/// Sent 1000 north at 1.2 s, there at 2.2 s: in a bow, or straight on.
#[test]
fn what_flies_in_a_bow_has_its_look_there() {
    let there = |bend| {
        let area = Area { kind: Kind::Line, half: vec![70.], flies: true, bend, ..Default::default() };
        let m = Projectile { by: 0, slot: 0, t: 1200, from: [0, 0], to: [0, 1000], speed: 1000, end: Some(2200), spell: "S".into() };
        let (r, k) = changed(area, Some([0, 1000]), None, vec![], |s| s.projectiles = vec![m.clone()]);
        let v = ages(&r, &k, &on_spell(On::Flies), None, 1700.);
        assert_eq!(v.len(), 1);
        v[0].0.map(f32::round)
    };
    let bow = there(Some(ovr_scene::Bend { side: [1.6, -1.2], apart: [0.; 2] }));
    assert_eq!(there(None), [0., 100., 500.]);
    assert!((340. ..360.).contains(&bow[0]) && (450. ..550.).contains(&bow[2]), "{bow:?}");
}
/// Thrown 600 north at 1.2 s, 1000 a second.
#[test]
fn what_is_thrown_has_its_look_on_the_way_for_who_saw_it_leave() {
    let there = |speed, view, seen: &[(Ms, Ms)], t| {
        let area = Area { kind: Kind::Circle, radius: vec![200.], range: vec![900.], speed, flies: true, ..Default::default() };
        let (r, k) = changed(area, Some([0, 600]), None, vec![], |s| s.champions[0].seen = seen.to_vec());
        ages(&r, &k, &on_spell(On::Flies), view, t).iter().map(|x| x.0[2].round()).collect::<Vec<_>>()
    };
    let fast = Some(1000.);
    assert_eq!([1100., 1500., 2300.].map(|t| there(fast, None, &[], t)), [vec![], vec![300.], vec![]]);
    assert!(there(None, None, &[], 1500.).is_empty(), "nothing says that it flies");
    let red = |seen| there(fast, Some(Team::Red), seen, 1500.);
    assert_eq!([red(&[(0, 9000)]), red(&[(1400, 9000)]), red(&[])], [vec![300.], vec![], vec![]], "they saw it leave, only him later, or nothing");
}
/// Thrown at 1.2 s onto a circle; its record says only for how long it flies.
#[test]
fn what_is_thrown_for_a_set_time_has_its_look_on_the_way() {
    let at = |flight, t| {
        let area = Area { kind: Kind::Circle, range: vec![900.], radius: vec![150.], flight, ..Default::default() };
        let (r, k) = changed(area, Some([0, 600]), None, vec![], |_| ());
        ages(&r, &k, &on_spell(On::Flies), None, t).iter().map(|x| x.0[2].round()).collect::<Vec<_>>()
    };
    assert_eq!([1190., 1400.].map(|t| at(Some(0.4), t)), [vec![], vec![300.]]);
    assert!(at(None, 1400.).is_empty());
}
/// Sent 1000 north at 1.2 s, 2000 a second by its data; the replay has it gone at 3.2 s.
#[test]
fn what_goes_through_all_flies_out_and_stays_there() {
    let at = |stops, t| {
        let area = Area { kind: Kind::Line, half: vec![70.], speed: Some(2000.), flies: true, stops, ..Default::default() };
        let m = Projectile { by: 0, slot: 0, t: 1200, from: [0, 0], to: [0, 1000], speed: 500, end: Some(3200), spell: "S".into() };
        let (r, k) = changed(area, Some([0, 1000]), None, vec![], |s| s.projectiles = vec![m.clone()]);
        ages(&r, &k, &on_spell(On::Flies), None, t)[0].0[2].round()
    };
    assert_eq!([1400., 1700., 3000.].map(|t| at(ovr_scene::Stops::Never, t)), [400., 1000., 1000.]);
    assert_eq!(at(ovr_scene::Stops::Unknown, 1700.), 250.);
}
/// How many of `shots`, all 1000 long, 1000 a second and without an end, are in the air at `t`; they hurt `to`, who stands at `at`, at 1.7 s. Blue sees champion 5
/// until `seen`.
fn in_the_air(stops: ovr_scene::Stops, shots: &[(Ms, Point)], (to, spell): (Who, Option<&str>), at: Point, (view, seen): (Option<Team>, Ms), t: f64) -> usize {
    let area = Area { kind: Kind::Line, half: vec![70.], range: vec![1000.], speed: Some(1000.), flies: true, stops, ..Default::default() };
    let hurt = vec![Dealt { t: 1700, to, spell: spell.map(Into::into) }];
    let (r, k) = changed(area, Some([0, 1000]), None, hurt, |s| {
        s.projectiles = shots.iter().map(|(t, to)| Projectile { by: 0, slot: 0, t: *t, from: [0, 0], to: *to, speed: 1000, end: None, spell: "S".into() }).collect();
        s.champions[5].places = Places::new(&vec![at; N + 1]);
        s.champions[5].seen = vec![(0, seen)];
    });
    ages(&r, &k, &on_spell(On::Flies), view, t).len()
}
#[test]
fn a_shot_without_an_end_is_over_at_the_one_who_stops_it() {
    use ovr_scene::Stops::*;
    let north = [(1200, [0, 1000])];
    let there = |stops, on, at| [1600., 2100.].map(|t| in_the_air(stops, &north, on, at, (None, 0), t));
    let champion = (5, Some("S"));
    assert_eq!([AtChampion, AtFirst, Never, Unknown].map(|s| there(s, champion, [0, 500])), [[1, 0], [1, 0], [1, 1], [1, 1]]);
    assert_eq!(there(AtChampion, champion, [900, 500]), [1, 1], "that was not this shot");
    // (the minion stands 400 north)
    let minion = (0x4000_1000, None);
    assert_eq!([AtChampion, AtFirst].map(|s| there(s, minion, [9000, 9000])), [[1, 1], [1, 0]]);
}
#[test]
fn one_hit_ends_one_shot() {
    let both = [(1200, [0, 1000]), (1350, [0, 1000])];
    assert_eq!(in_the_air(ovr_scene::Stops::AtFirst, &both, (5, Some("S")), [0, 500], (None, 0), 2100.), 1);
}
/// Else its end would tell that somebody stands there in the dark.
#[test]
fn a_shot_flies_on_behind_one_who_is_not_seen() {
    let there = |seen| in_the_air(ovr_scene::Stops::AtChampion, &[(1200, [0, 1000])], (5, Some("S")), [0, 500], (Some(Team::Blue), seen), 2100.);
    assert_eq!([there(29_000), there(1500)], [0, 1]);
}
/// Thresh's chain: the replay has it as a missile that flies on for 1.5 s; it is between him and whom the hook hurt, and gone where that was no champion.
#[test]
fn a_chain_holds_whom_the_hook_hurt() {
    let there = |to: Who, t| {
        let hurt = vec![Dealt { t: 1500, to, spell: Some("S".into()) }];
        let (r, mut k) = changed(Area::default(), None, None, hurt, |s| {
            s.projectiles.push(Projectile { by: 0, slot: 0, t: 1500, from: [0, 0], to: [0, 2000], speed: 1000, end: Some(3000), spell: "ThreshQPullMissile".into() });
        });
        let area = Area { kind: Kind::Line, speed: Some(1000.), half: vec![60.], flies: true, ..Default::default() };
        k.characters[0].spells.push(Spell { name: "threshqpullmissile".into(), root: "s".into(), slot: Some(0), area, ..Default::default() });
        let mut e = on_spell(On::Flies);
        e.uses = vec![Use { what: name_hash("threshqpullmissile"), on: On::Flies, effect: 0, start: 0., goes: false, at: [0.; 3] }];
        ages(&r, &k, &e, None, t).iter().map(|x| [x.0[0], x.0[2]]).collect::<Vec<_>>()
    };
    assert_eq!([1400., 2000., 2900., 3700.].map(|t| there(5, t)), [vec![], vec![[9000., 9000.]], vec![[9000., 9000.]], vec![]]);
    assert!(there(0x4000_1000, 2000.).is_empty());
}
/// Without its look a plain line stands for it, to nobody the team does not see and to nobody who fell.
#[test]
fn a_chain_is_a_line_between_the_two() {
    let lines = |look: bool, view, seen: bool, dead: Option<Ms>, t: f64| {
        let hurt = vec![Dealt { t: 1500, to: 5, spell: Some("S".into()) }];
        let change = |s: &mut Segment| {
            s.champions[5].seen = if seen { vec![(0, 30_000)] } else { vec![] };
            s.projectiles.push(Projectile { by: 0, slot: 0, t: 1500, from: [0, 0], to: [0, 2000], speed: 1000, end: Some(3000), spell: "ThreshQPullMissile".into() });
        };
        let (r, mut k) = fallen(Area::default(), None, None, hurt, change, dead);
        let area = Area { kind: Kind::Line, speed: Some(1000.), half: vec![60.], flies: true, ..Default::default() };
        k.characters[0].spells.push(Spell { name: "threshqpullmissile".into(), root: "s".into(), slot: Some(0), area, ..Default::default() });
        let index = Index::default();
        let o = Options { timings: &k, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let (mut s, mut e) = (stage(&r, t, &o), on_spell(On::Flies));
        e.uses = vec![Use { what: name_hash("threshqpullmissile"), on: On::Flies, effect: 0, start: 0., goes: false, at: [0.; 3] }];
        effects(&r, t, &o, &Looks { file: &|n| (look && n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.shapes.iter().filter(|d| matches!(d.shape, Shape::Band { to, .. } if to == [9000., 9000.])).count()
    };
    let blue = Some(Team::Blue);
    let plain = |seen, dead, t| lines(false, blue, seen, dead, t);
    assert_eq!([plain(true, None, 2000.), plain(false, None, 2000.), plain(true, Some(1800), 2000.), plain(true, None, 3100.)], [1, 0, 0, 0]);
    assert_eq!(lines(true, blue, true, None, 2000.), 0, "the chain itself");
}
/// A part that hurts and has no look, nor has the whole ability: that of what was pressed, as Jhin's R.
#[test]
fn a_hit_has_the_look_of_what_was_pressed() {
    let there = |pressed: &str| {
        let hurt = vec![Dealt { t: 1300, to: 5, spell: Some("SMis".into()) }];
        let (r, mut k) = changed(Area::default(), None, None, hurt, |_| {});
        k.characters[0].spells.iter_mut().filter(|s| s.name == "s").for_each(|s| s.root = "whole".into());
        k.characters[0].spells.push(Spell { name: "smis".into(), root: pressed.into(), slot: Some(0), ..Default::default() });
        let mut e = on_spell(On::Hits);
        e.uses = vec![Use { what: name_hash("s"), goes: false, ..e.uses[0].clone() }];
        ages(&r, &k, &e, None, 1400.).len()
    };
    // (of another ability it is not)
    assert_eq!(["whole", "other"].map(there), [1, 0]);
}
/// Thrown at 1.0 s to where it is at 1.5 s: 750 at 1500 a second.
#[test]
fn what_is_flung_bursts_as_it_comes_down() {
    let area = Area { kind: Kind::Circle, range: vec![950.], radius: vec![225.], ..Default::default() };
    let shown_to = |view, seen: (Ms, Ms), to: Point, t| {
        let (r, mut k) = changed(area.clone(), Some([0, 750]), None, vec![], |s| {
            s.casts[0].spell = "SyndraWCast".into();
            // (the replay has it twice)
            s.casts.push(Cast { t: 1067, ..s.casts[0].clone() });
            s.units[0].seen = [vec![seen], vec![seen]];
            s.units[0].legs = vec![Leg { t: 100, speed: 0, path: vec![[0, 0]], dash: false }, Leg { t: 1000, speed: 1500, path: vec![[0, 0], to], dash: true }];
        });
        k.characters[0].spells.iter_mut().filter(|s| s.name == "s").for_each(|s| s.name = "syndrawcast".into());
        let mut e = on_spell(On::Lands);
        e.uses = vec![Use { what: name_hash("syndrawcast"), goes: false, ..e.uses[0].clone() }];
        ages(&r, &k, &e, view, t).iter().map(|x| x.1).collect::<Vec<_>>()
    };
    let shown = |to, t| shown_to(None, (0, 0), to, t);
    assert_eq!([1450., 1600.].map(|t| shown([0, 750], t)), [vec![], vec![0.1]]);
    // (nothing went there, or something else was knocked close by: nobody knows when)
    assert_eq!(shown([0, 700], 1600.), Vec::<f32>::new());
    assert_eq!([1100., 1300., 1600.].map(|t| shown([600, 0], t)), [const { Vec::<f32>::new() }; 3]);
    // (nor who does not see it all the way)
    assert_eq!([(0, 9000), (0, 1300)].map(|seen| shown_to(Some(Team::Blue), seen, [0, 750], 1600.).len()), [1, 0]);
}
/// What is thrown rises and comes down, and is over the same places at the same times as if it flew flat.
#[test]
fn a_throw_goes_up_and_lands_where_it_did() {
    let (r, flat, index) = (game(), timings(), Index::default());
    let shots = |timings: &Timings, t: f64| {
        let o = Options { timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        crate::effects::shots(&r, t, &o, &|_| true)
    };
    let mut thrown = timings();
    let what: std::collections::BTreeSet<u32> = [1400., 1650., 1900.].iter().flat_map(|t| shots(&flat, *t)).map(|x| name_hash(&x.spell)).collect();
    thrown.characters.iter_mut().for_each(|c| c.pulls = what.iter().map(|w| (*w, 4000.)).collect());
    // it flies from 1.4 to 1.9 s
    for (t, up) in [(1400., 0.), (1525., 93.75), (1650., 125.), (1900., 0.), (2000., 0.)] {
        let (a, b) = (shots(&flat, t), shots(&thrown, t));
        let (a, b) = (a.iter().find(|x| x.start == 1400.).unwrap(), b.iter().find(|x| x.start == 1400.).unwrap());
        assert_eq!((a.start, a.end, a.at[0], a.at[2], a.from), (b.start, b.end, b.at[0], b.at[2], b.from), "{t}");
        assert!((b.at[1] - a.at[1] - up).abs() < 0.1, "{t}: {:?} {:?}", a.at, b.at);
    }
}
/// Only whoever saw it thrown sees its arc, and sees it until it lands: whether its champion is in sight now changes nothing.
#[test]
fn an_arc_is_for_those_who_saw_the_throw() {
    // (thrown at 1.0 s, down at 1.5 s; asked at 1.25 s, where it is highest)
    let high = |sight: (Ms, Ms), view: Option<Team>| {
        let (r, mut timings) = changed(Area::default(), None, None, vec![], |s| {
            (s.casts, s.projectiles) = (vec![], vec![Projectile { by: 0, slot: SLOT_OTHER, t: 1000, from: [0, 0], to: [0, 600], speed: 1200, end: Some(1500), spell: "Lob".into() }]);
            s.champions[0].seen = vec![sight];
        });
        timings.characters[0].pulls = vec![(name_hash("lob"), 4000.)];
        let index = Index::default();
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let there = |w: Who| crate::fog::seen(&r, &o, w, 1250.);
        crate::effects::shots(&r, 1250., &o, &there).iter().find(|x| x.spell == "lob").map(|x| x.at[1].round())
    };
    assert_eq!(high((0, 9000), Some(Team::Red)), Some(225.), "seen all the time");
    assert_eq!(high((1200, 9000), Some(Team::Red)), Some(100.), "thrown from the dark");
    assert_eq!(high((0, 1200), Some(Team::Red)), Some(225.), "gone into the dark since");
    assert_eq!([high((20_000, 21_000), Some(Team::Blue)), high((20_000, 21_000), None)], [Some(225.); 2], "the own team, and everybody's eyes");
}
/// Champion 0 lets go at 5.3 s on 300, 0 and runs to 0, 0, where red sees them from 5.6 s on; it is there at 5.8 s.
#[test]
fn a_shot_out_of_the_dark_begins_where_they_came_into_sight() {
    let (r, timings) = changed(Area::default(), None, None, vec![], |s| {
        let c = &mut s.champions[0];
        c.attacks[0].hit = Some(5800);
        c.places = Places::new(&(0..=N).map(|i| [if i < 55 { 300 } else { 0 }, 0]).collect::<Vec<_>>());
        c.seen = vec![(5600, 9000)];
    });
    let index = Index::default();
    let from = |view, t: f64| {
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        crate::effects::shots(&r, t, &o, &|_| true).iter().find(|x| x.start == 5300.).expect("the shot").from[0]
    };
    assert_eq!([5650., 5790.].map(|t| from(Some(Team::Red), t)), [0.; 2]);
    // their own side saw them all along
    assert_eq!([Some(Team::Blue), None].map(|v| from(v, 5650.)), [300.; 2]);
}
/// Champion 0 stands with a gun before him and casts "S" north at a minion from 1.0 to 1.2 s; its clip is drawn for 0.3 s and shows a flash after 0.15.
#[test]
fn a_spell_leaves_the_gun_and_flashes_with_its_clip_only_where_the_file_says_so() {
    let bone = |name: &str, at| ovr_scene::Bone { name: name.into(), parent: None, rest: ovr_scene::Place { at, ..Default::default() }, inverse: [0.; 12] };
    let armed = Model { skeleton: ovr_scene::Skeleton { bones: vec![bone("Root", [0.; 3]), bone("Gun", [0., 120., 90.])] }, ..Default::default() };
    let index = Index::default();
    let of = |on: On, (bone, said): (bool, bool), view, t: f64| {
        let area = Area { kind: Kind::Cone, flies: true, speed: Some(1000.), ..Default::default() };
        let (r, mut k) = changed(area, None, Some(0x4000_1000), vec![], |_| {});
        k.characters[0].starts = if bone { vec![(name_hash("s"), name_hash("gun"))] } else { vec![] };
        k.characters[0].spells.extend(said.then(|| Spell { name: format!("s{}", Timing::BONE), cast: Some(0.3), ..Default::default() }));
        let mut e = on_spell(on);
        e.uses = vec![Use { what: name_hash("s"), start: if on == On::Casts { 0.15 } else { 0. }, goes: false, ..e.uses[0].clone() }];
        let o = Options { timings: &k, index: &index, model: &|_| Some(&armed), things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let mut s = stage(&r, t, &o);
        effects(&r, t, &o, &Looks { file: &|n| (n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        s.effects.iter().map(|p| (p.from.map(f32::round), (p.age * 1000.).round())).collect::<Vec<_>>()
    };
    let shot = |file| of(On::Flies, file, None, 1250.);
    let chest = [0., crate::spells::CHEST as f32, 0.];
    // (a file from before has the bone of many a spell, and says of none that it is right)
    assert_eq!([(true, true), (true, false), (false, true), (false, false)].map(shot), [[0., 120., 90.], chest, chest, chest].map(|p| vec![(p, 50.)]));
    let flash = |said, t| of(On::Casts, (true, said), None, t).iter().map(|x| x.1).collect::<Vec<_>>();
    assert_eq!([990., 1095., 1110.].map(|t| flash(true, t)), [vec![], vec![], vec![10.]], "the faster clip is there sooner");
    assert_eq!([1110., 1160.].map(|t| flash(false, t)), [vec![], vec![10.]]);
    assert_eq!(of(On::Casts, (true, true), None, 1110.)[0].0, [0., 120., 90.], "where the gun was");
    // the others do not see him
    assert!([On::Flies, On::Casts].iter().all(|on| of(*on, (true, true), Some(Team::Red), 1250.).is_empty()));
}
/// Champion 0 attacks at 5.0 s, lets go at 5.3 s and hits the minion north of him at 5.5 s; of the attack two pellets fly north-east.
#[test]
fn pellets_leave_the_gun_and_nothing_else_flies() {
    let bone = |name: &str, at| ovr_scene::Bone { name: name.into(), parent: None, rest: ovr_scene::Place { at, ..Default::default() }, inverse: [0.; 12] };
    let armed = Model { skeleton: ovr_scene::Skeleton { bones: vec![bone("Root", [0.; 3]), bone("Gun", [0., 120., 90.])] }, ..Default::default() };
    let index = Index::default();
    let at = |half: &[f32], t: f64, look: bool| {
        let (r, mut k) = changed(Area::default(), None, None, vec![], |s| {
            s.champions[0].attacks[0].hit = Some(5500);
            let one = |x| Projectile { by: 0, slot: 0, t: 5300, from: [0, 0], to: [x, 600], speed: 1000, end: Some(5900), spell: "AttackSpread".into() };
            s.projectiles = vec![one(600), one(500)];
        });
        let area = Area { kind: Kind::Line, half: half.to_vec(), flies: true, ..Default::default() };
        k.characters[0].spells.push(Spell { name: "attackspread".into(), root: "attackspread".into(), area, ..Default::default() });
        k.characters[0].starts = vec![(name_hash("attackspread"), name_hash("gun"))];
        let mut e = on_spell(On::Flies);
        e.uses = vec![Use { what: name_hash("attackspread"), ..e.uses[0].clone() }];
        let model = |_: &str| Some(&armed);
        let o = Options {
            timings: &k,
            index: &index,
            model: &model,
            things: &[],
            ground: &|_, _| 0.,
            view: None,
            follow: None,
            colours: Default::default(),
            bare: &[],
            lit: &|_, _| true,
        };
        let mut s = stage(&r, t, &o);
        // (the streak to the minion: straight north, and not where he stands)
        let streak = s.shapes.iter().filter(|d| matches!(d.shape, Shape::Bolt { at, .. } if at[0].abs() < 1. && at[2] > 1.)).count();
        effects(&r, t, &o, &Looks { file: &|n| (look && n == "test_0").then_some(&e), me: None, others: 1. }, &mut s);
        (streak, s.effects.iter().map(|p| (p.from, p.at)).collect::<Vec<_>>())
    };
    assert_eq!((at(&[], 5400., false).0, at(&[20.], 5400., false).0), (1, 0), "a missile without a width is that of the attack");
    // both come out of the gun, and are on their way after a while
    let first = at(&[20.], 5300., true).1;
    assert_eq!(first.len(), 2);
    assert!(first.iter().all(|(from, at)| from == at && (from[1] - 120.).abs() < 0.1 && (from[0].hypot(from[2]) - 90.).abs() < 0.1), "{first:?}");
    let on = at(&[20.], 5700., true).1;
    assert!(on.iter().any(|(_, at)| (at[0] - 282.8).abs() < 1. && (at[2] - 282.8).abs() < 1. && at[1] == 100.), "{on:?}");
}
#[test]
fn what_sits_on_the_ground_does_so_on_a_ward_too() {
    let ground = ovr_scene::name_hash(ovr_scene::GROUND);
    assert_eq!([(None, ground), (None, 0), (Some(130.), ground)].map(|(known, bone)| crate::effects::up_to(known, bone)), [0., 100., 130.]);
}
