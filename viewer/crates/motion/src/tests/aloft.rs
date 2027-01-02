//! Who is thrown into the air: how high, and who gets to see it.
use super::*;
use ovr_player::format::{with_heights, with_lasting, Effect, Height, Heights, Lasting};
use ovr_scene::{By, Throw};

/// Champion 0 of two stands at 100 200: what lasts on him (name, from), his moves (from, to, against his will), and what 1 hurts him with at 2.0 s.
#[derive(Clone, Copy)]
struct Thrown<'a> {
    on: &'a [(&'a str, Ms)],
    moves: &'a [(Ms, Ms, bool)],
    hurt: Option<&'a str>,
    falls: Option<Ms>,
    seen: &'a [(Ms, Ms)],
    /// Where something stands that throws by itself, and until when.
    plant: Option<(Point, Ms)>,
    /// When the shot of 1 that left at 1.0 s was gone, 1000 units a second.
    shot: Option<Ms>,
    /// When an attack of 1 that left at 2.2 s hits them.
    hit: Option<Ms>,
    /// So far he goes from one stored place to the next.
    goes: i16,
    /// On the way home from 1.0 s, until the throw at 2.0 s breaks it off.
    home: bool,
    /// What the replay itself says of his moves: (begins, all of it, pull). None: it is from before there was that.
    told: Option<&'a [(Ms, Ms, u32)]>,
}
const ONCE: Thrown = Thrown { on: &[("up", 1950)], moves: &[(2000, 3000, true)], hurt: None, falls: None, seen: &[(0, 60_000)], plant: None, shot: None, hit: None, goes: 0, home: false, told: None };
impl Thrown<'_> {
    fn game(&self) -> Replay {
        let segment = |k: Ms| {
            let (t0, t1) = (k * SEGMENT_MS, (k + 1) * SEGMENT_MS);
            let near = |t: Ms, until: Ms| t < t1 && until > t0;
            let still = |at: Point| Champion { places: Places::new(&vec![at; N + 1]), ..Default::default() };
            let him = Champion { dashes: self.moves.iter().filter(|d| near(d.0, d.1)).copied().collect(), seen: self.seen.to_vec(), recall: if self.home && k == 0 { vec![(1000, 2000, false, false)] } else { vec![] }, places: Places::new(&(0..=N as i16).map(|i| [100 + i * self.goes, 200]).collect::<Vec<_>>()), ..Default::default() };
            let dealt = self.hurt.iter().filter(|_| k == 0).map(|s| Dealt { t: 2000, to: 0, spell: Some((*s).into()) }).collect();
            let plant = |(at, gone): (Point, Ms)| Unit {
                id: 0x4000_3000, kind: UnitKind::Other, team: Team::Blue, name: Some("Plant".into()), owner: None, born: 100, gone: Some(gone), killer: None,
                legs: vec![Leg { t: 100, speed: 0, path: vec![at], dash: false }], hp: Steps::default(), hp_max: Steps::default(), strikes: Marks::default(),
                starts: Marks::default(), slots: vec![], windups: vec![], walked: 0, seen: [vec![], vec![]],
            };
            let units = self.plant.into_iter().filter(|_| k == 0).map(plant).collect();
            let hit = |hit| Attack { t: 2000, target: Some(0), fired: Some(2200), hit: Some(hit), stopped: None, slot: None, spell: None };
            let attacks = self.hit.into_iter().filter(|_| k == 0).map(hit).collect();
            let shot = |end| Projectile { by: 1, slot: 0, t: 1000, from: [0, 0], to: [0, 2000], speed: 1000, end: Some(end), spell: "Fish".into() };
            let projectiles = self.shot.into_iter().filter(|_| k == 0).map(shot).collect();
            Segment { t0, projectiles, champions: vec![him, Champion { dealt, attacks, ..still([900, 900]) }], units, ..Default::default() }
        };
        let player = || Player { champion: "a".into(), ..Default::default() };
        let dead = self.falls.map(|t| (t, None)).into_iter().collect();
        let tables = Tables { players: vec![PlayerTable { dead, ..Default::default() }, PlayerTable::default()], ..Default::default() };
        let file = write(&Meta { end: 60_000, players: vec![player(), player()], ..Default::default() }, &tables, None, None, &[segment(0), segment(1)]);
        let names: Vec<String> = self.on.iter().map(|x| x.0.into()).collect();
        let on = self.on.iter().enumerate().map(|(i, x)| Effect { t: x.1, t1: x.1 + 1200, name: i as u16, by: Some(1) }).collect();
        let mut r = Replay::default();
        let mut file = with_lasting(file, &Lasting { names, on: vec![on, vec![]] });
        if let Some(told) = self.told {
            file = with_heights(file, &Heights { of: vec![told.iter().map(|x| Height { t: x.0, whole: x.1, pull: x.2 }).collect(), vec![]] });
        }
        r.push(&file).unwrap();
        r
    }
    /// How high he is drawn at each of these times for this team; None: he is not.
    fn heights(&self, view: Option<Team>, at: &[f64]) -> Vec<Option<f32>> {
        with(view, |o| {
            let r = self.game();
            at.iter().map(|t| {
                let of = |s: Stage| s.actors.iter().find(|a| a.id == 0).map(|a| (a.lift, a.height, a.at));
                let (all, few) = (of(stage(&r, *t, o)), of(bodies(&r, *t, o, &|_| true)));
                assert_eq!(all, few, "the bars go by the other");
                all.map(|a| {
                    assert_eq!((a.1, a.2), (None, [100., 200.]), "where he stands is told as ever");
                    a.0
                })
            }).collect()
        })
    }
    fn high(&self, at: &[f64]) -> Vec<f32> {
        self.heights(None, at).into_iter().map(|h| h.unwrap().round()).collect()
    }
}
fn with<T>(view: Option<Team>, f: impl FnOnce(&Options) -> T) -> T {
    let throw = |what: &str, pulls: &[(f32, f32)], usual| Throw { what: name_hash(what), pulls: pulls.to_vec(), usual, ..Default::default() };
    let mut throws = vec![throw("up", &[(0., 20.)], 1.), throw("higher", &[(0., 40.)], 0.), throw("held", &[(0.5, 60.), (0.9, 30.)], 0.), throw("two/hard", &[(0., 30.)], 0.), throw("plant", &[(0., 50.)], 0.8), throw("whole", &[(0.9, 20.), (1.2, 20.)], 0.), throw("fixed", &[(0.9, 20.), (1.2, 20.)], 1.), throw("nobody", &[], 0.)];
    throws.push(Throw { by: By::Apart, ..throw("hook", &[(0., 120.), (2126., 0.)], 0.) });
    throws.push(Throw { by: By::Flown(name_hash("fish")), ..throw("eaten", &[(0., 20.), (400., 20.), (401., -1.), (600., -1.), (601., 40.), (900., 40.)], 0.) });
    throws.sort_by_key(|t| t.what);
    let shoots = Strike { spell: "aattack".into(), clip: "Attack1".into(), cast: 0.25, total: 1.25, missile: Some(1000.) };
    let characters = vec![Timing { name: "a".into(), attacks: vec![shoots], ..Default::default() }];
    let (timings, index) = (Timings { throws, characters, ..Default::default() }, Index::default());
    f(&Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true })
}
/// The top of a whole second in the air.
const TOP: f32 = (FALL * 20. / 8.) as f32;

#[test]
fn up_and_down_again_as_long_as_the_move_lasts() {
    assert_eq!(ONCE.high(&[1999., 2000., 2250., 2500., 2750., 3000.]), [0., 0., (TOP * 0.75).round(), TOP, (TOP * 0.75).round(), 0.]);
}
#[test]
fn nobody_rises_of_whom_it_is_not_sure() {
    let top = |t: Thrown| t.high(&[2500.])[0];
    assert_eq!(top(Thrown { on: &[("other", 1950)], ..ONCE }), 0., "not known");
    assert_eq!(top(Thrown { on: &[("up", 1800)], ..ONCE }), 0., "it was there before");
    assert_eq!(top(Thrown { moves: &[(2000, 3000, false)], ..ONCE }), 0., "he jumps himself");
    assert_eq!(top(Thrown { on: &[("up", 1950), ("higher", 1960)], ..ONCE }), 0., "one of two, and they don't agree");
    assert_eq!(top(Thrown { on: &[("up", 1950), ("other", 1960)], ..ONCE }), TOP);
    assert_eq!(top(Thrown { on: &[("held", 1950)], ..ONCE }), 0., "nobody knows of one that is held for so long");
    assert!(top(Thrown { on: &[("held", 1950)], moves: &[(2000, 2700, true)], ..ONCE }) > 100.);
}
#[test]
fn the_damage_tells_two_throws_of_one_name_apart() {
    let top = |hurt| Thrown { on: &[("two", 1950)], hurt, ..ONCE }.high(&[2500.])[0];
    assert_eq!([top(Some("Hard")), top(Some("soft")), top(None)], [(TOP * 1.5).round(), 0., 0.]);
}
#[test]
fn what_stands_beside_them_throws_them_if_nothing_else_did() {
    let blown = Thrown { on: &[("slow", 100)], moves: &[(2000, 2800, true)], plant: Some(([100, 400], 20_000)), ..ONCE };
    let top = |t: Thrown| t.high(&[2400.])[0];
    assert_eq!(top(blown), TOP * 2.5 * 0.64);
    assert_eq!(top(Thrown { plant: Some(([100, 600], 20_000)), ..blown }), 0., "too far");
    assert_eq!(top(Thrown { plant: Some(([100, 400], 1900)), ..blown }), 0., "gone");
    assert_eq!(top(Thrown { moves: &[(2000, 3000, true)], ..blown }), 0., "it never takes that long");
    assert_eq!(top(Thrown { on: &[("up", 1950)], ..blown }), TOP * 0.64, "something else did");
    assert_eq!(top(Thrown { on: &[("nobody", 1950)], ..blown }), 0., "something else did, though nobody can tell how strongly");
    assert_eq!(top(Thrown { on: &[], ..blown }), 0., "a replay without names can't tell");
}
#[test]
fn thrown_again_in_the_air_goes_on_from_there() {
    let twice = Thrown { on: &[("up", 1950), ("up", 2470)], moves: &[(2000, 2500, true), (2500, 3500, true)], ..ONCE };
    assert_eq!(twice.high(&[2499.9, 2500., 3000., 3499.9, 3500.]), [TOP, TOP, TOP * 1.5, 0., 0.].map(f32::round));
    // and with what nobody knows they come down until it ends
    let pulled = Thrown { on: &[("up", 1950)], ..twice };
    assert_eq!(pulled.high(&[2500., 3000., 3500.]), [TOP, TOP / 2., 0.].map(f32::round));
    // the first one ends with the second, and how long it would have been is not known
    let higher = Thrown { on: &[("higher", 1950), ("up", 2470)], ..twice };
    assert_eq!(higher.high(&[2400., 2500., 3000.]), [0., 0., TOP]);
}
#[test]
fn a_new_piece_of_the_replay_changes_nothing() {
    let over = Thrown { on: &[("up", 29_450), ("up", 30_170)], moves: &[(29_500, 30_200, true), (30_200, 31_200, true)], ..ONCE };
    let h = over.heights(None, &[29_999., 30_000., 30_199.9, 30_200.]);
    let h: Vec<f32> = h.into_iter().flatten().collect();
    assert!(h[0] > 300. && (h[0] - h[1]).abs() < 3. && (h[2] - h[3]).abs() < 1., "{h:?}");
}
#[test]
fn who_dies_in_the_air_comes_down() {
    assert_eq!(Thrown { falls: Some(2500), ..ONCE }.high(&[2500., 2750., 3000., 4000.]), [TOP, (TOP * 0.75).round(), 0., 0.]);
}
#[test]
fn what_the_replay_says_goes_before_what_is_known_to_throw() {
    let at = [2250., 2500., 2750.];
    let all = |t: Thrown| t.heights(None, &at).into_iter().map(|h| h.unwrap().round()).collect::<Vec<_>>();
    let arc = |pull: f64| at.map(|t| (150. * pull * (t / 1000. - 2.) * (3. - t / 1000.) / 2.).round() as f32).to_vec();
    assert_eq!(all(Thrown { told: Some(&[(2000, 1000, 3000)]), ..ONCE }), arc(30.));
    assert_eq!(all(Thrown { told: Some(&[(2000, 1000, 3000)]), on: &[], ..ONCE }), arc(30.), "also where no name is on them");
    assert_eq!(all(Thrown { told: Some(&[]), ..ONCE }), [0.; 3], "they slide over the ground, whatever is on them");
    assert_eq!(all(Thrown { told: Some(&[(2000, 1000, 3000)]), moves: &[(2000, 3000, false)], ..ONCE }), [0.; 3], "who leaps has a clip for that");
}
/// Nothing may show beforehand that a throw will be cut short.
#[test]
fn a_throw_that_is_cut_short_looks_the_same_until_then() {
    let whole = Thrown { told: Some(&[(2000, 1000, 2000)]), ..ONCE };
    let cut = Thrown { told: Some(&[(2000, 1000, 2000), (2400, 300, 1000)]), moves: &[(2000, 2400, true), (2400, 2700, true)], ..ONCE };
    let before: Vec<f64> = (0..=40).map(|i| 2000. + 10. * f64::from(i) - f64::from(i / 40)).collect();
    assert_eq!(whole.heights(None, &before), cut.heights(None, &before));
    let [a, b] = [&whole, &cut].map(|x| x.heights(None, &[2400., 2690., 2710.]).into_iter().map(Option::unwrap).collect::<Vec<_>>());
    assert!((a[0] - b[0]).abs() < 1., "and it goes on from where they are: {a:?} {b:?}");
    assert!(b[1] > 0. && b[1] < a[1] && b[2] == 0., "{a:?} {b:?}");
}
/// The same of a second move that does not lift them itself: a slide, a leap of their own, or one of which the replay says nothing.
#[test]
fn what_follows_a_throw_looks_the_same_however_soon_it_ends() {
    let at: Vec<f64> = (0..10).map(|i| 2400. + 10. * f64::from(i) - f64::from(i / 9)).collect();
    for forced in [true, false] {
        for told in [&[(2000, 1000, 2000), (2400, 500, 0)][..], &[(2000, 1000, 2000), (2400, 500, 700)], &[(2000, 1000, 2000)]] {
            let until = |end| Thrown { told: Some(told), moves: &[(2000, 2400, true), (2400, end, forced)], ..ONCE }.heights(None, &at);
            let (soon, late) = (until(2490), until(2900));
            assert_eq!(soon, late, "{forced} {told:?}");
            assert!(soon.iter().all(|h| h.unwrap() > 50.), "still in the air: {soon:?}");
        }
    }
}
#[test]
fn only_who_sees_them_sees_them_rise() {
    let hides = Thrown { seen: &[(0, 2200), (2600, 2900)], ..ONCE };
    let at = [2100., 2200., 2500., 2600., 2899., 2900., 2950.];
    let (theirs, all) = (hides.heights(Some(Team::Red), &at), hides.heights(None, &at));
    assert_eq!(theirs.iter().map(Option::is_some).collect::<Vec<_>>(), [true, false, false, true, true, false, false]);
    assert!(theirs.iter().zip(&all).all(|(t, a)| t.is_none() || t == a), "as high as they are, from the first moment on");
    assert_eq!(hides.heights(Some(Team::Blue), &at), all);
}
#[test]
fn what_hangs_on_them_rises_and_what_lies_beside_them_does_not() {
    use ovr_scene::effects::Played;
    let look = |worn, age, from: [f32; 3], at: [f32; 3], tied: [f32; 3]| Played {
        file: String::new(), effect: 0, seed: 0, age, over: None, from, at, pull: 0., ahead: [0., 1.], flies: false, tied, strength: 1., mine: false, scale: 1., wide: 0., lit: 0., of: None, worn, bone: 0,
        up: 0.,
    };
    let (chest, other) = ([100., 90., 200.], [900., 90., 900.]);
    let show = |t: f64| {
        with(None, |o| {
            let r = ONCE.game();
            let mut s = stage(&r, t, o);
            s.effects = vec![look(Some(0), 0.25, chest, chest, chest), look(Some(0), 0.25, [90., 90., 200.], chest, other), look(Some(1), 0.25, other, other, chest), look(None, 0.25, chest, chest, other)];
            crate::effects::rise(&r, t, o, &mut s);
            s.effects.iter().map(|p| [p.from[1], p.at[1], p.tied[1]].map(|y| (y - 90.).round())).collect::<Vec<_>>()
        })
    };
    let then = (TOP * 0.75).round();
    assert_eq!(show(2500.), [[TOP; 3], [then, TOP, 0.], [0., 0., TOP], [0.; 3]], "the second began where he was then, and the third is a bond to him");
    let late = (TOP * 4. * 0.85 * 0.15).round();
    assert_eq!(show(3100.), [[0.; 3], [late, 0., 0.], [0.; 3], [0.; 3]], "they are down, and the second still began where he was then");
    assert_eq!(show(3300.), [[0.; 3]; 4]);
}
#[test]
fn a_name_goes_with_the_move_it_came_with() {
    // the throw right after another one: both names are there, and the older one is not asked
    let both = Thrown { on: &[("higher", 1930), ("up", 2000)], moves: &[(1933, 2000, true), (2000, 3000, true)], ..ONCE };
    assert_eq!(both.high(&[1990., 2500.]), [0., TOP]);
    // one name, and a moment of their own way before the throw: it is the throw's
    let one = Thrown { on: &[("up", 1933)], ..both };
    assert_eq!(one.high(&[1990., 2500.]), [0., TOP]);
}
#[test]
fn a_throw_shorter_than_it_ever_is_was_cut_short() {
    let cut = |name| Thrown { on: &[(name, 1950)], moves: &[(2000, 2500, true)], ..ONCE }.high(&[2499.])[0];
    assert_eq!([cut("whole"), cut("fixed")], [0., TOP], "it flies as it would have, if that is known");
}
#[test]
fn how_far_away_the_thrower_is_and_how_far_the_shot_flew_say_it() {
    let top = |name, shot| Thrown { on: &[(name, 1950)], shot, ..ONCE }.high(&[2500.])[0];
    // (1063 units: half of the way)
    assert!((top("hook", None) - TOP * 3.).abs() < 1.);
    assert_eq!([Some(1300), Some(1500), Some(1800), None].map(|end| top("eaten", end)), [TOP, 0., TOP * 2., 0.]);
}
#[test]
fn a_shot_does_not_tell_that_somebody_unseen_is_thrown() {
    let end = |view, moves, seen, t: f64| {
        let r = Thrown { on: &[("up", 2450)], moves, seen, ..ONCE }.game();
        with(view, |o| crate::effects::sinks(&r, t, o, 0, (50., 1.)))
    };
    let (thrown, hidden): (&[_], &[_]) = (&[(2500, 3500, true)], &[(0, 2200)]);
    let red = Some(Team::Red);
    assert!(end(red, thrown, &[(0, 60_000)], 3000.) > end(red, &[], &[(0, 60_000)], 3000.) + 300., "it follows them up");
    for t in [2600., 3000., 3400.] {
        assert_eq!(end(red, thrown, hidden, t), end(red, &[], hidden, t), "at {t}");
    }
    // out of sight in the air: as high as they were seen last
    assert_eq!(end(red, thrown, &[(0, 3001)], 3300.), end(red, thrown, &[(0, 60_000)], 3000.));
}
#[test]
fn a_hit_in_the_air_is_as_high_as_who_is_hit() {
    use ovr_scene::effects::{Effect, Effects, On, Use};
    let hit = Use { what: name_hash("aattack"), on: On::Hits, effect: 0, start: 0., goes: false, at: [0.; 3] };
    let looks = Effects { effects: vec![Effect { emitters: vec![], lasts: 1., fades: 1., faint: true }], uses: vec![hit], ..Default::default() };
    let drawn = |moves, t: f64, goes| {
        let r = Thrown { moves, hit: Some(2500), goes, ..ONCE }.game();
        let timings = with(None, |o| o.timings.clone());
        let index = Index::default();
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let mut s = stage(&r, t, &o);
        crate::effects::effects(&r, t, &o, &crate::effects::Looks { file: &|n| (n == "a_0").then_some(&looks), me: None, others: 1. }, &mut s);
        let hits: Vec<_> = s.effects.iter().filter(|p| p.worn == Some(0)).map(|p| [p.from[1], p.at[1], p.up]).collect();
        assert_eq!(hits.len(), 1, "{:?}", s.effects);
        hits[0]
    };
    let (up, down) = (drawn(&[(2000, 3000, true)], 2600., 0), drawn(&[], 2600., 0));
    let now = ONCE.heights(None, &[2600.])[0].unwrap();
    let rises: [f32; 3] = std::array::from_fn(|i| (up[i] - down[i]).round());
    assert_eq!(rises, [now.round(); 3], "once: it stays on who stands still");
    // (one who moves is hit at 2500 and down again at 3000, while the hit is still seen)
    let goes = |moves, t| drawn(moves, t, 9);
    let then = ONCE.heights(None, &[2500.])[0].unwrap();
    for t in [2990., 3010., 3300.] {
        let (up, down) = (goes(&[(2000, 3000, true)], t), goes(&[], t));
        assert!((up[0] - down[0] - then).abs() < 1., "{t}: it began where they were, also once they are down: {up:?} {down:?}");
        assert!(t < 3000. || up[1] == down[1], "{t}: {up:?} {down:?}");
    }
}
#[test]
fn a_throw_out_of_the_way_home_takes_along_only_what_is_on_the_body() {
    use ovr_scene::effects::{Effect, Effects, On, Use};
    let looks = |what| Effects {
        effects: vec![Effect { emitters: vec![], lasts: 5., fades: 0.5, faint: true }],
        uses: vec![Use { what: name_hash(what), on: On::Casts, effect: 0, start: 0., goes: false, at: [0.; 3] }],
        ..Default::default()
    };
    let (ring, own) = (looks("recall/way"), looks("home/part"));
    let high = |moves, t: f64| {
        let r = Thrown { moves, home: true, ..ONCE }.game();
        let (timings, index) = (with(None, |o| o.timings.clone()), Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| true };
        let mut s = stage(&r, t, &o);
        let file = |n: &str| [(crate::effects::SHARED, &ring), ("a_0", &own)].into_iter().find(|x| x.0 == n).map(|x| x.1);
        crate::effects::effects(&r, t, &o, &crate::effects::Looks { file: &file, me: None, others: 1. }, &mut s);
        [crate::effects::SHARED, "a_0"].map(|f| s.effects.iter().filter(|p| p.file == f).map(|p| [p.at[1], p.up]).collect::<Vec<_>>())
    };
    let up = ONCE.heights(None, &[2300.])[0].unwrap();
    assert!(up > 100.);
    let [[ring, own], [ring_before, own_before]] = [high(&[(2000, 3000, true)], 2300.), high(&[], 2300.)];
    assert_eq!((ring.len(), own.len()), (1, 1));
    assert_eq!(ring, ring_before, "the ring stays on the ground");
    assert_eq!(own, [[own_before[0][0] + up, up]]);
}
