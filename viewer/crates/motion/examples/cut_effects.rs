//! Do the effects show anything from later, or from the fog? Each moment is made again from the game cut off there, and, for each team, from the
//! game with everybody whom that team does not see put somewhere else and doing nothing: the effects have to be the same.
//! cargo run --release -p ovr-motion --example cut_effects -- CACHE GAME.ovr ...
use ovr_motion::alone::Needed;
use ovr_motion::effects::{effects, files, shots, Looks, SHARED};
use ovr_motion::{stage, Options};
use ovr_player::format::*;
use ovr_player::Replay;
use ovr_scene::effects::{Effects, Played};
use ovr_scene::stage::{Shape, Stage};
use ovr_scene::{from_bytes, Index, Timings, TIMINGS};
use std::collections::{BTreeMap, HashMap};

#[allow(dead_code)]
#[path = "../../player/examples/cut.rs"]
pub mod cut;

const MOMENTS: u32 = 60;
pub const UNITS: [&str; 7] = [SHARED, "sru_orderminionranged", "sru_chaosminionranged", "turret", "turret_3", "sru_orderminionsiege", "sru_chaosminionsiege"];

pub fn open(b: &[u8]) -> Replay {
    let mut r = Replay::default();
    r.push(b).unwrap();
    r
}
pub fn read<T>(cache: &str, name: &str, from: fn(&[u8]) -> Result<T, String>) -> Option<T> {
    from(&std::fs::read(format!("{cache}/{name}.ova")).ok()?).ok()
}
/// Where nobody is.
const AWAY: Point = [100, 14_000];
/// Everybody whom `view` does not see at `t` does nothing, and is away from when it was seen last.
pub fn hide(whole: &Replay, all: &[Section], t: Ms, view: Team) -> Vec<Section> {
    hide_but(whole, all, t, view, &|_| false, &|_| false)
}
/// The same, but what of theirs flies over ground that `view` sees at `t` (`seen`) flies on, and what lies on such ground (`lies`) stays, with where they cast
/// it from.
pub fn hide_but(whole: &Replay, all: &[Section], t: Ms, view: Team, seen: &dyn Fn(&Projectile) -> bool, lies: &dyn Fn(&Cast) -> bool) -> Vec<Section> {
    let last = |seen: &[(Ms, Ms)]| if seen.iter().any(|s| s.0 <= t && t < s.1) { None } else { Some(seen.iter().filter(|s| s.1 <= t).map(|s| s.1).max()) };
    let mut all = all.to_vec();
    for s in all.iter_mut().filter_map(|s| if let Section::Segment(s) = s { Some(s) } else { None }).filter(|s| (s.t0..s.t0 + SEGMENT_MS).contains(&t)) {
        for (h, c) in s.champions.iter_mut().enumerate().filter(|(h, _)| !whole.visible_to(Some(view), *h as u32, t.into())) {
            let Some(until) = last(&c.seen) else { continue };
            let mut places = c.places.rows();
            // (what a part has of the time before it: the part itself does not say who was seen then)
            let saw = |x: Ms| until.is_some_and(|u| x <= u) || x < s.t0 && whole.visible_to(Some(view), h as u32, x.into());
            // (the last place is between two samples)
            let cast = s.casts.iter().filter(|x| x.by == h as u8 && x.t >= s.t0 && x.t <= t && lies(x)).map(|x| x.t + Ms::from(x.windup)).max();
            let from = until.max(cast).map_or(0, |u| ((u - s.t0) / PLACE_MS) as usize + 2).min(places.len());
            places[from..].fill(AWAY);
            c.places = Places::new(&places);
            c.attacks.clear();
            c.dashes.retain(|d| saw(d.0));
            // (what the team saw them cast it knows)
            s.casts.retain(|x| x.by != h as u8 || saw(x.t) || lies(x));
            s.projectiles.retain(|x| x.by != h as u8 || seen(x));
        }
        for u in s.units.iter_mut().filter(|u| u.team != view) {
            let Some(until) = last(&u.seen[usize::from(view == Team::Red)]) else { continue };
            // (what was destroyed in sight is known to lie there)
            if u.gone.is_some_and(|g| g <= t && until.is_some_and(|x| x >= g)) {
                continue;
            }
            let t = until.unwrap_or(0);
            u.legs.retain(|l| l.t <= t);
            u.legs.push(Leg { t: t + 1, speed: 0, path: vec![AWAY], dash: true });
            (u.strikes, u.starts, u.slots, u.windups) = Default::default();
        }
    }
    all
}
pub fn key(p: &Played) -> (String, u32, u32, bool) {
    (p.file.clone(), p.effect, p.seed, p.flies)
}
/// What is not the same of an effect in both.
fn differs(a: &Played, b: &Played) -> Option<&'static str> {
    let far = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).hypot(a[2] - b[2]) > 1.;
    match () {
        _ if far(a.at, b.at) => Some("where it is"),
        _ if far(a.from, b.from) => Some("where from"),
        _ if far(a.tied, b.tied) => Some("who sent it"),
        _ if (0..2).any(|i| (a.ahead[i] - b.ahead[i]).abs() > 1.) => Some("its way"),
        _ if (a.age - b.age).abs() > 1e-3 || a.over != b.over => Some("its age"),
        _ if a.strength != b.strength => Some("how strong"),
        _ => None,
    }
}
fn main() {
    let mut args = std::env::args().skip(1);
    let cache = args.next().expect("a pack");
    let (index, timings): (Index, Timings) = (read(&cache, "index", from_bytes).expect("an index"), read(&cache, TIMINGS, from_bytes).expect("timings"));
    let mut looks: HashMap<String, Option<Effects>> = HashMap::new();
    let mut count = BTreeMap::<(&str, &str), BTreeMap<String, usize>>::new();
    for file in args {
        let bytes = std::fs::read(&file).unwrap();
        let (mut reader, mut all) = (Reader::default(), vec![]);
        reader.push(&bytes);
        while let Ok(Some(s)) = reader.next() {
            all.push(s);
        }
        let whole = open(&bytes);
        for f in (0..10).filter_map(|h| files(&whole, h)).flatten().chain(UNITS.into_iter().chain(Needed::of(&whole)).map(String::from)) {
            looks.entry(f.clone()).or_insert_with(|| read(&cache, &format!("effect/{f}"), from_bytes));
        }
        let find = |n: &str| looks.get(n).and_then(|f| f.as_ref());
        let at = |r: &Replay, t: Ms, view, looks: bool| -> Stage {
            let o = Options {
                timings: &timings,
                index: &index,
                model: &|_| None,
                things: &[],
                ground: &|_, _| 0.,
                view,
                follow: None,
                colours: Default::default(),
                bare: &[],
                lit: &|_, _| false,
            };
            let mut s = stage(r, t.into(), &o);
            if looks {
                effects(r, t.into(), &o, &Looks { file: &find, me: Some(0), others: 0.5 }, &mut s);
            }
            s
        };
        let bolts = |s: &Stage| s.shapes.iter().filter(|d| matches!(d.shape, Shape::Bolt { .. })).count();
        for i in 0..MOMENTS {
            let t = (90_000 + (whole.end() - 90_000) / MOMENTS * i) / PLACE_MS * PLACE_MS;
            let cases = [
                ("later", None, open(&cut::until(&all, t))),
                ("fog, blue", Some(Team::Blue), open(&cut::until(&hide(&whole, &all, t, Team::Blue), whole.end()))),
                ("fog, red", Some(Team::Red), open(&cut::until(&hide(&whole, &all, t, Team::Red), whole.end()))),
            ];
            for (what, view, other) in &cases {
                let (a, b) = (at(&whole, t, *view, true), at(other, t, *view, true));
                // (one effect can be at two hands at once)
                let mut there: HashMap<_, Vec<&Played>> = HashMap::new();
                b.effects.iter().for_each(|p| there.entry(key(p)).or_default().push(p));
                let mut add = |kind: &'static str, how: String| *count.entry((what, kind)).or_default().entry(how).or_default() += 1;
                for p in &a.effects {
                    let kind = match (p.flies, p.over) {
                        (true, None) => "in the air",
                        (true, _) => "what is left of a shot",
                        _ => "hits and casts",
                    };
                    let how = there.get(&key(p)).map_or(Some("only in the whole game"), |all| all.iter().map(|q| differs(p, q)).min().flatten());
                    // (whether the plain streak, with the looks off, tells the same of later)
                    if how.is_some() && p.flies && p.over.is_none() {
                        let streak = |r: &Replay| {
                            at(r, t, *view, false)
                                .shapes
                                .iter()
                                .any(|d| matches!(d.shape, Shape::Bolt { at, .. } if (at[0] - p.at[0]).hypot(at[2] - p.at[2]) < 30.))
                        };
                        let o = Options {
                            timings: &timings,
                            index: &index,
                            model: &|_| None,
                            things: &[],
                            ground: &|_, _| 0.,
                            view: *view,
                            follow: None,
                            colours: Default::default(),
                            bare: &[],
                            lit: &|_, _| false,
                        };
                        let all = shots(&whole, t.into(), &o, &|_| true);
                        let sent = all.iter().find(|x| (x.at[0] - p.at[0]).hypot(x.at[2] - p.at[2]) < 1.);
                        let name = sent.map_or("?".into(), |x| format!("{} ({})", x.spell, if x.hits.is_some() { "an attack" } else { "a spell" }));
                        add("with the looks off", format!("{name}: {} streak in the whole game, {} in the other", streak(&whole), streak(other)));
                    }
                    if let Some(how) = how.filter(|_| std::env::var("SAY").is_ok()) {
                        println!("{what} {t} {how}\n  {p:?}\n  {:?}", there.get(&key(p)));
                    }
                    add(kind, how.unwrap_or("the same").into());
                }
                let had: std::collections::HashSet<_> = a.effects.iter().map(key).collect();
                for p in b.effects.iter().filter(|p| !had.contains(&key(p))) {
                    if std::env::var("SAY").is_ok() {
                        println!("{what} {t} only in the other\n  {p:?}");
                    }
                    add("hits and casts", "only in the other".into());
                }
                if view.is_some() && bolts(&a) != bolts(&b) && std::env::var("SAY").is_ok() {
                    let all = |s: &Stage| s.shapes.iter().filter(|d| matches!(d.shape, Shape::Bolt { .. })).map(|d| format!("{d:?}")).collect::<Vec<_>>();
                    let (x, y) = (all(&a), all(&b));
                    println!(
                        "{what} {t} streaks\n  {:?}\n  {:?}",
                        x.iter().filter(|s| !y.contains(s)).collect::<Vec<_>>(),
                        y.iter().filter(|s| !x.contains(s)).collect::<Vec<_>>()
                    );
                    let ms = t as f64;
                    whole.recent_shots(ms, 3000).into_iter().filter(|p| p.end.is_none_or(|e| e >= t)).for_each(|p| println!("  {p:?}"));
                }
                add("plain streaks", if bolts(&a) == bolts(&b) { "as many" } else { "not as many" }.into());
            }
        }
    }
    count.iter().for_each(|((what, kind), n)| println!("{what}: {kind}: {n:?}"));
}
