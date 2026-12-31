//! Does the page tell a team anything of an enemy it cannot see? In a copy of the game the enemies that are out of sight at a moment do something else
//! since they were seen last: what the page says and draws for that team has to stay the same.
//! cargo run --release -p ovr-motion --example hidden -- TIMINGS.ova GAME.ovr ...   (MOMENTS=40 spread over the game, AIMED=as many where
//! somebody comes into sight or goes out of it, or shoots from out of sight; SHOW=2 of each are written out;
//! TERRAIN=terrain.ova: also shots of champions in sight that begin at something else in the dark, as a shadow or a ball; CONTROL=1 with it: as if all ground were seen, so these have to differ;
//! MODELS=CACHE/champion: the shots of attacks leave from the hand, as on the page; EFFECTS=CACHE/effect: also the looks of the spells; BALLS=1 with it: no team knows which hits took a ball of Nami's, so these have to differ;
//! ENDED=1 with it: the page is told of shots that hit somebody and ended in the dark, so these have to differ, where a look for that is there;
//! FOLLOWED=1: whoever is followed is told what nobody of their team knows, so these have to differ; BUILDINGS=1: every team is told
//! the health of all buildings; BURSTS=1 with EFFECTS: no team knows which hits were something that burst;
//! GEAR=potions, items, runes, zhonyas, used, size, carried, past or all: that is told of everybody, in sight or not, so it has to differ); WORN=names: only where they are, see there
use ovr_player::format::*;
use ovr_player::{Replay, UnitNow};
use ovr_scene::sight::{Cover, Watcher};
use ovr_scene::{Ground, Index, Model, Terrain, Thing, Timings};
use rayon::prelude::*;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

#[path = "lying/mod.rs"]
mod lying;
#[path = "coming/mod.rs"]
mod coming;
#[path = "flashes/mod.rs"]
mod flashes;
#[path = "balls/mod.rs"]
mod balls;
#[path = "edge/mod.rs"]
mod edge;
#[path = "ended/mod.rs"]
mod ended;
#[path = "geared/mod.rs"]
mod geared;
#[path = "followed/mod.rs"]
mod followed;
#[path = "standing/mod.rs"]
mod standing;
#[path = "bursts/mod.rs"]
mod bursts;
#[path = "worn/mod.rs"]
mod worn;

/// Parts of the game before the moment that what is said may look back to.
const BACK: Ms = 5;
/// (first, last] of a span in a part
type Span = (Ms, Ms);

fn steps(s: &mut Steps, (from, to): Span, new: impl Fn(i32) -> i32) {
    let rows = s.rows();
    let Some(was) = rows.iter().rev().find(|r| r.0 <= from).map(|r| r.1) else { return };
    let mut out: Vec<_> = rows.iter().copied().filter(|r| r.0 <= from).collect();
    out.push((from + 1, new(was)));
    out.extend(rows.iter().copied().filter(|r| r.0 > to));
    *s = Steps::new(out);
}
fn foe(team: Team, h: usize) -> bool {
    (h < 5) == (team == Team::Red)
}
fn side(team: Team) -> usize {
    usize::from(team == Team::Red)
}
/// The last moment until `t` in one of these spans.
fn last<'a>(all: impl Iterator<Item = &'a Vec<(Ms, Ms)>>, t: Ms) -> Option<Ms> {
    all.flatten().filter(|s| s.0 <= t).map(|s| s.1.min(t)).max()
}
struct Game {
    meta: Meta,
    tables: Tables,
    shown: Option<Shown>,
    parts: Vec<Segment>,
    purses: Purses,
    more: Vec<Section>,
    aims: Aims,
}
impl Game {
    fn read(b: &[u8]) -> Game {
        let (mut reader, mut g) = (
            Reader::default(),
            Game {
                meta: Meta::default(),
                tables: Tables::default(),
                shown: None,
                parts: vec![],
                purses: Purses::default(),
                more: vec![],
                aims: Aims::default(),
            },
        );
        reader.push(b);
        while let Ok(Some(s)) = reader.next() {
            match s {
                Section::Meta(m) => g.meta = m,
                Section::Tables(t) => g.tables = t,
                Section::Shown(s) => g.shown = Some(s),
                Section::Segment(s) => g.parts.push(s),
                Section::Purses(p) => g.purses = p,
                Section::Aims(x) => g.aims = x,
                s => g.more.push(s),
            }
        }
        g
    }
    /// What the file says of the cameras of the other team, who knew other things: something else for all of the game.
    fn other_aims(&self, team: Team) -> Aims {
        let mut a = self.aims.clone();
        for a in a.of.iter_mut().filter(|a| foe(team, a.player as usize)) {
            (a.x, a.y) = (Steps::new([(0, -300)]), Steps::new([(0, 200)]));
            (a.show, a.hold, a.away) = (vec![], Steps::default(), a.away.iter().map(|x| (x.0, Away::Place([2000, 12_000]))).collect());
        }
        a
    }
    /// `r`: the game as it is, for the parts that are as they were.
    fn open(&self, r: &Replay, tables: &Tables, purses: &Purses, parts: &[Cow<Segment>], aims: &Aims, more: &[Section]) -> Replay {
        let mut new = Replay::default();
        new.take(Section::Meta(self.meta.clone()));
        new.take(Section::Tables(tables.clone()));
        self.shown.iter().for_each(|s| new.take(Section::Shown(s.clone())));
        for p in parts {
            match p {
                Cow::Borrowed(p) => new.share(r, p.t0),
                Cow::Owned(p) => new.take(Section::Segment(p.clone())),
            }
        }
        new.take(Section::Purses(purses.clone()));
        more.iter().for_each(|s| new.take(s.clone()));
        if !aims.of.is_empty() {
            new.take(Section::Aims(aims.clone()));
        }
        new
    }
    fn around(&self, t: Ms) -> Vec<Cow<'_, Segment>> {
        self.parts.iter().filter(|p| p.t0 <= t && p.t0 + BACK * SEGMENT_MS >= t / SEGMENT_MS * SEGMENT_MS).map(Cow::Borrowed).collect()
    }
}
/// The champions `team` does not see at `t` do something else since. Gives how many there are.
/// (`areas`: of whom something lies in the light. They went on from where they cast it only after that, and the team sees it.)
#[allow(clippy::too_many_arguments)]
fn champions(r: &Replay, timings: &Timings, team: Team, t: Ms, areas: &[lying::Area], half: &[lying::Area], tables: &mut Tables, parts: &mut [Cow<Segment>]) -> usize {
    let mut n = 0;
    let eyes = ovr_motion::Eyes::default();
    let lit = |t: f64, at: [f64; 2]| eyes.lit(r, cover(), team, t, at);
    for h in (0..PLAYERS).filter(|h| foe(team, *h)) {
        // (`r` knows besides whom two in the death realm see, and `parts` may reach further back)
        let since = last(parts.iter().map(|p| &p.champions[h].seen), t).max(r.last_sight(h as u8, t)).unwrap_or(parts[0].t0);
        // (just gone: the next place is still that of the last look)
        if since + 2 * PLACE_MS >= t {
            continue;
        }
        let all = (since, t);
        // (the team sees its own wards go out: who sweeps stays where they are)
        // (and who swept a moment ago went on from there only then: shots are followed back to when it still put their wards out)
        let swept = r.lasted(None, h as u8, t, SWEPT_BEFORE).iter().filter(|l| l.0.name == SWEEPER).map(|l| l.1.unwrap_or(t)).max().unwrap_or(0);
        let p = &mut tables.players[h];
        let dead = p.dead.iter().any(|d| d.0 <= t && d.1.is_none_or(|b| t < b));
        n += 1;
        steps(&mut p.level, all, |l| l + 2);
        steps(&mut p.gold, all, |g| g + 1300);
        let between = |x: Ms| since < x && x <= t;
        p.items.retain(|i| !between(i.0));
        let at = p.items.partition_point(|i| i.0 <= t);
        p.items.insert(at, (t, 0, Some(3031), 1));
        p.minions.retain(|m| !between(*m));
        let at = p.minions.partition_point(|m| *m <= t);
        (0..7).for_each(|_| p.minions.insert(at, t));
        p.cooldowns.retain(|c| !between(c.0));
        let at = p.cooldowns.partition_point(|c| c.0 <= t);
        (0..6).for_each(|k| p.cooldowns.insert(at, (t, k, t + 60_000)));
        for s in parts.iter_mut().filter(|s| s.t0 + SEGMENT_MS > since) {
            let part = (since.max(s.t0), t);
            // (what a part begins with is of its first moment)
            let hp = if since < s.t0 { (s.t0, t) } else { all };
            if dead {
                continue;
            }
            let s = s.to_mut();
            let c = &mut s.champions[h];
            for x in [&mut c.hp, &mut c.mana] {
                steps(x, hp, |v| v / 3);
            }
            steps(&mut c.shield, hp, |v| v + 200);
            // (nor would it land in the light if they went off elsewhere: what the team saw begin is aimed elsewhere by `aimed_elsewhere`)
            let cast = areas.iter().chain(half).filter(|a| usize::from(a.by) == h).map(|a| a.went as Ms).max().unwrap_or(0);
            let mut v = c.places.rows();
            for (i, p) in v.iter_mut().enumerate() {
                let at = s.t0 + i as Ms * PLACE_MS;
                if at > since.max(cast).max(swept) + PLACE_MS && at <= t + PLACE_MS {
                    *p = p.map(|x| if x > 7400 { x - 1500 } else { x + 1500 });
                }
            }
            c.places = Places::new(&v);
            let new = |x: Ms| part.0 < x && x <= t;
            c.look = Steps::new(c.look.rows().into_iter().filter(|r| !new(r.0)));
            c.attacks.retain(|a| !new(a.t));
            // (what a ball of Nami's went with is told by the balls, where the team sees them; so is what bursts on somebody; and a shot that ended before their eyes tells whom it hit)
            c.dealt.retain(|a| !new(a.t) || lying::felt(r, areas, h, team, a) || balls::known(r, team, h as u8, a, t) || ended::known(r, team, h as u8, a, t, &lit) || bursts::known(r, timings, team, h as u8, a));
            c.dashes.retain(|a| !new(a.0));
            c.frozen.retain(|a| !new(a.0));
            c.stealth.retain(|a| !new(a.0));
            c.forms.retain(|a| !new(a.0));
            c.control.retain(|a| !new(a.0));
            c.recall.retain(|a| !new(a.0));
            if s.t0 + SEGMENT_MS > t {
                c.recall.push((t - 100, t + 7900, true, false));
                c.control.push((t - 100, t + 900, "stun".into()));
            }
            // (what flies is there for whoever sees that place)
            s.casts.retain(|k| k.by as usize != h || !new(k.t) || lying::is_of(areas, k));
        }
    }
    n
}
/// The way home of the enemies out of sight went otherwise than it did since `team` lost sight of them (broken off instead of finished, and the other way
/// round, and at another time), and everything that lasts on somebody in this game is on them since then instead of what was. Gives how many these are.
fn on_them(r: &Replay, team: Team, t: Ms, parts: &mut [Cow<Segment>], more: &mut [Section]) -> usize {
    let mut n = 0;
    for h in (0..PLAYERS).filter(|h| foe(team, *h) && !r.visible_to(Some(team), *h as Who, f64::from(t))) {
        let since = r.last_sight(h as u8, t).unwrap_or(0);
        if since + 2 * PLACE_MS >= t {
            continue;
        }
        n += 1;
        for s in parts.iter_mut().filter(|s| s.t0 + SEGMENT_MS > since) {
            for i in 0..s.champions[h].recall.len() {
                if (since + 1..=t).contains(&s.champions[h].recall[i].1) {
                    let c = &mut s.to_mut().champions[h].recall[i];
                    (c.1, c.2) = ((c.1 + 700).min(t), !c.2);
                }
            }
        }
        for s in more.iter_mut() {
            let Section::Lasting(l) = s else { continue };
            // (who sweeps for wards stays as it is: the team sees its own wards go out. How long a summoner spell lasts is read from all of them in the game, so
            // these only move and keep their length)
            // (nor who has Orianna's ball: whoever sees her sees whether she has it)
            let still: Vec<bool> = l.names.iter().map(|n| n == ovr_player::format::SWEEPER || n.starts_with("orianaghost")).collect();
            let others = (0..still.len() as u16).filter(|n| !still[usize::from(*n)] && !l.names[usize::from(*n)].starts_with("summoner")).collect::<Vec<_>>();
            let Some(on) = l.on.get_mut(h) else { continue };
            for e in on.iter_mut().filter(|e| e.t1 > since && !still[usize::from(e.name)]) {
                let summoner = l.names[usize::from(e.name)].starts_with("summoner");
                match e.t > since {
                    true => (e.t, e.t1) = (e.t + 2300, e.t1 + 2300),
                    false if !summoner => e.t1 += 2300,
                    false => {}
                }
            }
            on.extend(others.iter().map(|name| ovr_player::format::Effect { t: since + 1, t1: t + 5000, name: *name, by: Some(h as Who) }));
            on.sort_by_key(|e| e.t);
        }
    }
    n
}
/// Shortly after somebody's way home was over where the other team did not see it.
fn homes(r: &Replay, g: &Game) -> Vec<Ms> {
    let of = |(h, c): (usize, &Champion)| {
        let team = if h < 5 { Team::Red } else { Team::Blue };
        let unseen = c.recall.iter().filter(|c| !r.visible_to(Some(team), h as Who, c.1.into()));
        unseen.flat_map(|c| [c.1 + 60, c.1 + 300]).collect::<Vec<_>>()
    };
    g.parts.iter().flat_map(|s| s.champions.iter().enumerate()).flat_map(of).collect()
}
/// So long before a moment nothing is followed back any more (ms).
const SWEPT_BEFORE: Ms = 10_000;
/// Control wards that were put elsewhere, and those that stayed.
static CONTROLS: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
/// What lies in the light of enemies out of sight.
fn areas(r: &Replay, timings: &Timings, team: Team, t: Ms, parts: &[Cow<Segment>]) -> Vec<lying::Area> {
    if cover().side() == 0 {
        return vec![];
    }
    let eyes = ovr_motion::Eyes::default();
    lying::shown(r, timings, &parts.iter().map(|s| &**s).collect::<Vec<_>>(), team, t, &|t, at| eyes.lit(r, cover(), team, t, at))
}
/// What the enemies out of sight at `t` cast while they were, except what lies in the light (`areas`), was never cast. Gives how many casts these are.
fn dark_areas(r: &Replay, team: Team, t: Ms, areas: &[lying::Area], parts: &mut [Cow<Segment>]) -> usize {
    let away = |by: u8, from: Ms| (from..t).step_by(100).chain([t]).all(|x| !r.visible_to(Some(team), by.into(), x.into()));
    let mut n = 0;
    for s in parts {
        let gone = |c: &Cast| foe(team, c.by.into()) && c.t <= t && c.t + lying::LONG > t && !lying::is_of(areas, c) && away(c.by, c.t.saturating_sub(100));
        let some = s.casts.iter().filter(|c| gone(c)).count();
        if some > 0 {
            s.to_mut().casts.retain(|c| !gone(c));
        }
        n += some;
    }
    n
}
/// The units and monsters `team` does not see stand elsewhere with another health since; crystals in the dark are not there.
/// (A minion stays in its lane: everybody knows how many each lane gets, and none of 69,199 in 71 games ever changed it.)
fn units(r: &Replay, team: Team, t: Ms, camps: bool, parts: &mut [Cow<Segment>]) -> usize {
    let ways = r.ways();
    let mut seen = BTreeMap::<Who, Ms>::new();
    for u in parts.iter().flat_map(|p| &p.units).filter(|u| u.team != team) {
        let x = seen.entry(u.id).or_insert(u.born);
        *x = (*x).max(last([&u.seen[side(team)]].into_iter(), t).unwrap_or(0));
    }
    // (the team sees its own wards go out: a control ward that puts one out stays where it is, and any other goes where it puts none out. Not so in the control)
    let stealth = |u: &&Unit| u.team == team && matches!(u.kind, UnitKind::WardTrinket | UnitKind::WardStealth);
    let own: Vec<(Point, Ms, Option<Ms>)> = parts.iter().flat_map(|p| &p.units).filter(stealth).filter_map(|u| Some((*u.legs.last()?.path.last()?, u.born, u.gone))).collect();
    let blinds = |u: &Unit, at: Point| {
        let eye = Watcher { at: at.map(f32::from), range: 900., over_walls: false };
        let then = |w: &(Point, Ms, Option<Ms>)| u.gone.is_none_or(|g| w.1 < g + 1500) && w.2.is_none_or(|g| u.born < g);
        u.kind == UnitKind::WardControl && !control() && own.iter().any(|w| then(w) && (cover().side() == 0 || cover().sees(&eye, w.0.map(f32::from))))
    };
    let mut n = 0;
    // (crystals stand at their turret, and that is no secret; whether they are there is one while the ground there is dark: then they are not)
    let eyes = ovr_motion::Eyes::default();
    let there = |u: &Unit| u.legs.last().and_then(|l| l.path.last()).is_some_and(|p| eyes.lit(r, cover(), team, t.into(), p.map(f64::from)));
    let gone = |u: &Unit| u.crystals() && u.team != team && u.born <= t && u.gone.is_none_or(|g| t < g) && !there(u);
    for s in parts {
        let end = s.t0 + SEGMENT_MS;
        if !camps && s.units.iter().any(gone) {
            let before = s.units.len();
            s.to_mut().units.retain(|u| !gone(u));
            n += if end > t { before - s.units.len() } else { 0 };
        }
        let other = |u: &Unit| u.team != team && !u.crystals() && u.born <= t && u.gone.is_none_or(|g| t < g);
        // (the same questions as below: a part where nothing changes stays as it is)
        if !s.units.iter().any(|u| other(u) && seen[&u.id] + 2 * PLACE_MS < t && end > seen[&u.id]) {
            continue;
        }
        let t0 = s.t0;
        for u in s.to_mut().units.iter_mut().filter(|u| other(u)) {
            let since = seen[&u.id];
            if since + 2 * PLACE_MS >= t || end <= since {
                continue;
            }
            n += usize::from(end > t);
            if camps {
                // killed there, by somebody nobody saw
                if u.team == Team::Neutral {
                    (u.gone, u.killer) = (Some(since + 100), Some(if team == Team::Blue { 6 } else { 1 }));
                }
                continue;
            }
            let hp = if since < t0 { (t0.max(u.born), t) } else { (since, t) };
            steps(&mut u.hp, hp, |v| v / 3);
            let at = u.legs.last().and_then(|l| l.path.last()).copied().unwrap_or([5000; 2]);
            let by = |x: i16, d: i16| if x > 7400 { x - d } else { x + d };
            let lane = |p: Point| ways.as_ref().filter(|_| ovr_player::farm::is_lane_minion(u.kind)).map(|w| w.nearest(p.map(f64::from)));
            let far = [[1500, 1500], [1500, 0], [0, 1500], [-1500, 0], [0, -1500]].map(|d| [by(at[0], d[0]), by(at[1], d[1])]);
            let to = if u.kind == UnitKind::WardControl {
                let to = far.into_iter().find(|p| !blinds(u, *p)).filter(|_| !blinds(u, at));
                CONTROLS[usize::from(to.is_none())].fetch_add(usize::from(end > t), Relaxed);
                to
            } else {
                Some(far.into_iter().find(|p| lane(*p) == lane(at)).unwrap_or(far[0]))
            };
            let Some(to) = to else { continue };
            // (one that has not gone yet stands where its way begins, and stood there as it was seen)
            let stood = u.legs.first().filter(|l| l.t > since && since > u.born).and_then(|l| l.path.first().copied());
            u.legs.retain(|l| l.t <= since);
            u.legs.extend(stood.map(|p| Leg { t: u.born, speed: 0, path: vec![p], dash: false }));
            u.legs.push(Leg { t: since + 1, speed: 0, path: vec![to], dash: false });
            let (from, slots, windups) = (u.starts.rows(), std::mem::take(&mut u.slots), std::mem::take(&mut u.windups));
            let stay: Vec<usize> = (0..from.len()).filter(|i| from[*i].0 <= since).collect();
            u.starts = Marks::new(stay.iter().map(|i| from[*i]));
            u.slots = stay.iter().filter_map(|i| slots.get(*i).copied()).collect();
            u.windups = stay.iter().filter_map(|i| windups.get(*i).copied()).collect();
        }
    }
    n
}

const OUTSIDE: &str = "outside the death realm";
const INSIDE: &str = "inside the death realm";
/// Whom to follow around `t`: nobody, and while two are in the death realm or shortly after also the one of `team` in there, who must not be told what the
/// others do in the dark, and one outside, who must not be told what the one in there sees.
fn follows(r: &Replay, team: Team, t: Ms) -> Vec<Option<(&'static str, u8)>> {
    let now: Vec<u8> = r.realms().into_iter().filter(|x| !foe(team, x.0.into()) && x.2 <= t && t < x.3 + 2000).map(|x| x.0).collect();
    let outside = (0..PLAYERS as u8).find(|h| !foe(team, (*h).into()) && !now.contains(h)).filter(|_| !now.is_empty());
    [None].into_iter().chain(now.first().map(|h| Some((INSIDE, *h)))).chain(outside.map(|h| Some((OUTSIDE, h)))).collect()
}
/// As a control: who is outside sees into the death realm like the one in there.
fn let_in() -> bool {
    static LET_IN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LET_IN.get_or_init(|| std::env::var("LET_IN").is_ok())
}
/// With the eyes of `team`, as the page does it.
fn look(r: &mut Replay, team: Team, follow: Option<(&str, u8)>) {
    r.look_with(Some(team));
    ovr_motion::look_inside(r, cover(), follow.filter(|_| !let_in()).map(|f| f.1));
}
/// As the page before every picture: a shot whose end the team did not see flies on for it. (Planted faults: with ENDS it stops where something stopped it; with
/// GHOST one that would come into the light ends up to a tenth of a second too late, and is there for a moment.)
fn fly_on(r: &mut Replay, timings: &Timings, t: Ms) {
    if std::env::var("GHOST").is_ok() {
        let eyes = ovr_motion::Eyes::default();
        r.fly_on(t.into(), cover().side() as u32, |r, team, p| ovr_motion::flown_on(r, cover(), &eyes, timings, team, p).map(|e| e / 100 * 100 + 99));
    } else if std::env::var("ENDS").is_err() {
        ovr_motion::fly_on(r, cover(), timings, t.into());
    }
}
/// As a shot that flies on in the dark is over for the others: then nothing of it may show.
fn flown(g: &Game, r: &Replay, timings: &Timings) -> Vec<Ms> {
    let (eyes, all) = (ovr_motion::Eyes::default(), g.parts.iter().flat_map(|s| &s.projectiles).filter(|p| p.by < PLAYERS as u8));
    let over = |p: &Projectile| ovr_motion::flown_on(r, cover(), &eyes, timings, if p.by < 5 { Team::Red } else { Team::Blue }, p).filter(|e| Some(*e) != p.end);
    all.filter_map(over).flat_map(|e| [e + 10, e + 40, e + 90]).collect()
}
/// The map, if there is one: which ground is seen.
pub static COVER: std::sync::OnceLock<Cover> = std::sync::OnceLock::new();
fn cover() -> &'static Cover {
    COVER.get_or_init(|| std::env::var("TERRAIN").map_or_else(|_| Cover::default(), |p| read(std::path::Path::new(&p))))
}
pub fn read(terrain: &std::path::Path) -> Cover {
    let all = ovr_scene::from_bytes::<Terrain>(&std::fs::read(terrain).unwrap()).expect("a terrain");
    let cover = Cover::new(&all.ground);
    LAND.get_or_init(|| (all.ground, all.things));
    cover
}
/// What stands on that map, and how high its ground is.
static LAND: std::sync::OnceLock<(Ground, Vec<Thing>)> = std::sync::OnceLock::new();
/// The model of a champion by its file, if their folder is given: MODELS=CACHE/champion. Without them every shot leaves the chest.
fn body(file: &str) -> Option<&'static Model> {
    type Bodies = BTreeMap<String, (std::path::PathBuf, std::sync::OnceLock<Option<Model>>)>;
    static BODIES: std::sync::OnceLock<Bodies> = std::sync::OnceLock::new();
    let all = BODIES.get_or_init(|| {
        let Ok(folder) = std::env::var("MODELS") else { return Bodies::new() };
        // (those of the buildings lie beside them)
        let both = [folder.clone().into(), std::path::Path::new(&folder).with_file_name("unit")].map(|f: std::path::PathBuf| std::fs::read_dir(f));
        let files = both.into_iter().flatten().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "ova"));
        files.filter_map(|p| Some((p.file_stem()?.to_str()?.to_string(), (p, Default::default())))).collect()
    });
    let name = file.strip_prefix("champion/").or(file.strip_prefix("unit/"))?;
    let (path, model) = all.get(name).or_else(|| all.get(&format!("{}_0", name.rsplit_once('_')?.0)))?;
    model.get_or_init(|| ovr_scene::from_bytes(&std::fs::read(path).ok()?).ok()).as_ref()
}
/// The looks of the game, by their files, if their folder is given: EFFECTS=CACHE/effect.
fn looks() -> &'static BTreeMap<String, ovr_scene::effects::Effects> {
    static LOOKS: std::sync::OnceLock<BTreeMap<String, ovr_scene::effects::Effects>> = std::sync::OnceLock::new();
    LOOKS.get_or_init(|| {
        let Ok(folder) = std::env::var("EFFECTS") else { return BTreeMap::new() };
        let files = std::fs::read_dir(folder).expect("the folder of the looks").flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "ova"));
        files.filter_map(|p| Some((p.file_stem()?.to_str()?.to_string(), ovr_scene::from_bytes::<ovr_scene::effects::Effects>(&std::fs::read(&p).ok()?).ok()?))).collect()
    })
}
/// Does this missile stay where it landed, as a mine? Nothing does without the looks.
fn leaves(spell: &str) -> bool {
    let name = ovr_scene::name_hash(&format!("{}/left", spell.to_lowercase()));
    looks().values().any(|e| !e.of(name, ovr_scene::effects::On::Marks).is_empty())
}
/// No mine lies longer, and so far from whom it hurts one may lie, in ms and units.
const LIES: Ms = 15_000;
const BESIDE: f64 = 250.;
/// As a control: as if all ground were seen. Then the shots from the dark have to differ.
fn control() -> bool {
    static CONTROL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CONTROL.get_or_init(|| std::env::var("CONTROL").is_ok())
}
/// A place without what is left over from adding a height to it and taking it off again.
fn even(p: [f32; 3]) -> [f32; 3] {
    [p[0], (p[1] * 100.).round() / 100., p[2]]
}
/// So far to either side on its way a shot may be from where it is said to be, units.
const SPECK: f64 = 2.;
/// Whoever let it go was out of sight from then until `t`.
fn unseen(r: &Replay, team: Team, p: &Projectile, t: Ms) -> bool {
    (p.t.min(t)..t).step_by(25).chain([t]).all(|x| !r.visible_to(Some(team), p.by.into(), x.into()))
}
/// Did something stop `p` on its way where `team` saw no ground, and does it stay unseen if that was at `x` instead? Dark all around where the replay and the
/// data have it.
fn unseen_end(r: &Replay, timings: &Timings, team: Team, p: &Projectile) -> impl Fn(Ms) -> bool {
    let (eyes, index) = (ovr_motion::Eyes::default(), Index::default());
    let lit = |t: f64, at: [f64; 2]| eyes.lit(r, cover(), team, t, at);
    let o = options(timings, &index, team, &lit);
    let (from, to, v) = (p.from.map(f64::from), p.to.map(f64::from), f64::from(p.speed));
    let long = (to[0] - from[0]).hypot(to[1] - from[1]).max(1.);
    let on = |x: f64| [0, 1].map(|i| from[i] + (to[i] - from[i]) * (x / long).clamp(0., 1.));
    let foes = foe(team, p.by.into()) && v > 0.;
    let dark = |x: Ms| {
        let t = f64::from(x);
        let flown = v * (t - f64::from(p.t)) / 1000.;
        let all = [Some(on(flown)), ovr_motion::missile_at(r, &o, p, t), ovr_motion::straight(r, timings, p).map(|s| s.at(p, t))];
        all.into_iter().flatten().all(|a| [-150., -75., 0., 75., 150.].iter().all(|d| !lit(t, on((a[0] - from[0]).hypot(a[1] - from[1]) + d))))
    };
    let early = p.end.is_some_and(|e| v * f64::from(e.saturating_sub(p.t)) / 1000. < 0.9 * long);
    // (looked at around the end once, so that nothing of `r` has to be kept)
    let e = p.end.unwrap_or(p.t);
    let all: Vec<(Ms, bool)> = if foes && early { [e, e + 40, e.saturating_sub(40).max(p.t + 1)].map(|x| (x, dark(x))).to_vec() } else { vec![] };
    move |x| all.contains(&(x, true))
}
/// The shots of the others that something stopped on their way where `team` saw no ground: they are gone a bit later or earlier there. Whoever saw
/// them leave knows how far such a shot goes, but not what became of it in the dark.
fn stopped(r: &Replay, timings: &Timings, team: Team, t: Ms, areas: &[lying::Area], parts: &mut [Cow<Segment>]) -> usize {
    let (eyes, mut n) = (ovr_motion::Eyes::default(), 0);
    if cover().side() == 0 {
        return 0;
    }
    for s in parts {
        for i in 0..s.projectiles.len() {
            let p = s.projectiles[i].clone();
            let Some(e) = p.end.filter(|e| *e <= t && foe(team, p.by.into())) else { continue };
            let dark = unseen_end(r, timings, team, &p);
            // (in turn a bit later or earlier. The same in both parts, if it is in two)
            let other = if p.t % 2 == 0 { e + 40 } else { e.saturating_sub(40).max(p.t + 1) };
            // (Thresh's chain is there only as long as both it ties are in sight: they see it go)
            if p.spell.eq_ignore_ascii_case("threshqpullmissile") || lying::brought(areas, &p) || !dark(e) || !dark(other) {
                continue;
            }
            s.to_mut().projectiles[i].end = Some(other);
            n += 1;
        }
        // (the same of those the replay has no record of: they end with what they do to somebody)
        for h in (0..PLAYERS.min(s.champions.len())).filter(|h| foe(team, *h)) {
            let hid = |d: &Dealt| {
                let around = [[0., 0.], [150., 0.], [-150., 0.], [0., 150.], [0., -150.]];
                let dark = |x: f64| r.place_of(d.to, x).is_some_and(|p| around.iter().all(|a| !eyes.lit(r, cover(), team, x, [p[0] + a[0], p[1] + a[1]])));
                [0, 40].iter().all(|x| !r.visible_to(Some(team), d.to, f64::from(d.t + x)) && dark(f64::from(d.t + x)))
            };
            for i in 0..s.champions[h].dealt.len() {
                let d = s.champions[h].dealt[i].clone();
                if d.t + 40 <= t && hid(&d) {
                    s.to_mut().champions[h].dealt[i].t = d.t + 40;
                    n += 1;
                }
            }
        }
    }
    n
}
/// Just after each of them, and a while later.
fn stops(g: &Game, r: &Replay, timings: &Timings) -> Vec<Ms> {
    let all: Vec<&Projectile> = g.parts.iter().flat_map(|s| &s.projectiles).filter(|p| p.by < PLAYERS as u8).collect();
    let after = |p: &&Projectile| {
        let e = p.end.filter(|e| unseen_end(r, timings, if p.by < 5 { Team::Red } else { Team::Blue }, p)(*e))?;
        Some([e + 60, e + 300])
    };
    all.par_iter().filter_map(after).flatten_iter().collect()
}
/// The shots of the others who are out of sight at `t`: those over dark ground then are not there at all (`gone`), and those over ground that `team` sees
/// meet somebody later than they did. One that they saw being cast and let go is there, for no such cast goes without it: it ends at another time. (`areas`: a cast nobody saw goes with its shot, else it would be one that let nothing go, which there is not; but
/// what lies in the light stays.)
fn theirs(r: &Replay, timings: &Timings, team: Team, t: Ms, gone: bool, areas: &[lying::Area], parts: &mut [Cow<Segment>]) -> usize {
    let (eyes, index, mut n) = (ovr_motion::Eyes::default(), Index::default(), 0);
    if cover().side() == 0 {
        return 0;
    }
    let lit = |t: f64, at: [f64; 2]| eyes.lit(r, cover(), team, t, at);
    let o = options(timings, &index, team, &lit);
    let at = f64::from(t);
    let of = |p: &Projectile| foe(team, p.by.into()) && p.t <= t && !r.visible_to(Some(team), p.by.into(), at);
    // (one that is over stays where it ended, and was seen there then or never)
    let long = |p: &Projectile| f64::from(p.to[0] - p.from[0]).hypot(f64::from(p.to[1] - p.from[1]));
    let over = |p: &Projectile| at.min(p.end.map_or(f64::from(p.t) + long(p) / f64::from(p.speed).max(1.) * 1000., f64::from));
    let places = |p: &Projectile| [ovr_motion::missile_at(r, &o, p, over(p)), ovr_motion::straight(r, timings, p).map(|s| s.at(p, over(p)))].into_iter().flatten();
    // (dark if it is where the data has it, or where the replay has it)
    // (its place is known to a unit or two: one speck of dark ground in the light, no wider than that, hides nothing)
    let near = |p: &Projectile, t: f64, x: [f64; 2]| {
        let way = [0, 1].map(|i| f64::from(p.to[i] - p.from[i]) / long(p).max(1.));
        [0., -SPECK, SPECK].iter().any(|d| lit(t, [0, 1].map(|i| x[i] + d * way[i])))
    };
    // (one that ended in the light at somebody they saw hurt was seen there, and what they saw may finish in the dark)
    let ended = |p: &Projectile| places(p).all(|x| near(p, over(p), x)) && ended::hit(r, team, p, t);
    let seen = |p: &Projectile| places(p).all(|x| near(p, over(p), x) && near(p, at, x)) || ended(p);
    // (one that arrives is where it is by when it arrives)
    let met = |p: &Projectile| p.end.filter(|e| *e > t).is_some_and(|e| f64::from(p.speed) * f64::from(e - p.t) / 1000. < 0.9 * long(p));
    let mut alone: Vec<Cast> = vec![];
    if gone {
        let shots: Vec<&Projectile> = parts.iter().flat_map(|s| &s.projectiles).filter(|p| of(p)).collect();
        for c in parts.iter().flat_map(|s| &s.casts).filter(|c| foe(team, c.by.into()) && c.t <= t && !areas.iter().any(|a| (a.by, a.cast) == (c.by, c.t))) {
            let name = c.spell.to_lowercase();
            let its = |p: &&&Projectile| p.by == c.by && p.t >= c.t && p.t <= c.t + Ms::from(c.windup) + 1000 && p.spell.to_lowercase().starts_with(&name);
            let mut its = shots.iter().filter(its).peekable();
            let hidden = || (c.t..t).step_by(100).chain([t]).all(|x| !r.visible_to(Some(team), c.by.into(), x.into()));
            if its.peek().is_some() && its.all(|p| !seen(p)) && hidden() {
                alone.push(c.clone());
            }
        }
    }
    // (a mine in the dark that hurt somebody they see goes off before their eyes, and those beside it lie there still: the nearest to each hit. All others
    // in the dark they know nothing of.)
    let mines: Vec<&Projectile> = parts.iter().flat_map(|s| &s.projectiles).filter(|p| foe(team, p.by.into()) && p.end.is_some_and(|e| e <= t) && leaves(&p.spell)).collect();
    let hits = parts.iter().flat_map(|s| s.champions.iter().enumerate()).filter(|(h, _)| foe(team, *h)).flat_map(|(h, c)| c.dealt.iter().map(move |d| (h, d)));
    let mut hits: Vec<_> = hits.filter(|(_, d)| d.t <= t && r.visible_to(Some(team), d.to, d.t.into())).collect();
    hits.sort_by_key(|x| x.1.t);
    let mut went_off: Vec<(u8, Ms, [i16; 2])> = vec![];
    let mut gone_by_then: Vec<(u8, Ms, [i16; 2])> = vec![];
    for (h, d) in hits {
        let (Some(at), Some(name)) = (r.place_of(d.to, d.t.into()), d.spell.as_ref().map(|s| s.to_lowercase())) else { continue };
        let which = |p: &Projectile| (p.by, p.t, p.to);
        let away = |p: &&&Projectile| (f64::from(p.to[0]) - at[0]).hypot(f64::from(p.to[1]) - at[1]);
        let its = |p: &&&Projectile| usize::from(p.by) == h && p.end.is_some_and(|e| e <= d.t && d.t < e + LIES) && p.spell.to_lowercase().starts_with(&name);
        let near = mines.iter().filter(its).filter(|p| away(p) <= BESIDE && !gone_by_then.contains(&which(p)));
        if let Some(p) = near.min_by(|a, b| away(a).total_cmp(&away(b))) {
            went_off.push(which(p));
            // (one that lay in the light then is gone with it)
            gone_by_then.extend(lit(d.t.into(), p.to.map(f64::from)).then(|| which(p)));
        }
    }
    let casts: Vec<(u8, Ms, Ms, String)> = if gone { parts.iter().flat_map(|s| &s.casts).map(|c| (c.by, c.t, c.t + Ms::from(c.windup) + 1000, c.spell.to_lowercase())).collect() } else { vec![] };
    let there = |by: u8, x: Ms| r.visible_to(Some(team), by.into(), x.into());
    let let_go = |p: &Projectile| there(p.by, p.t) && casts.iter().any(|c| c.0 == p.by && (c.1..=c.2).contains(&p.t) && p.spell.to_lowercase().starts_with(&c.3) && there(c.0, c.1));
    for s in parts {
        if s.casts.iter().any(|c| alone.contains(c)) {
            s.to_mut().casts.retain(|c| !alone.contains(c));
        }
        let change: Vec<usize> = (0..s.projectiles.len()).filter(|i| Some(&s.projectiles[*i]).is_some_and(|p| of(p) && if gone { !seen(p) } else { seen(p) && met(p) })).collect();
        if change.is_empty() {
            continue;
        }
        n += change.len();
        let all = &mut s.to_mut().projectiles;
        for i in change.into_iter().rev() {
            if gone && (lying::brought(areas, &all[i]) || went_off.contains(&(all[i].by, all[i].t, all[i].to))) {
                continue;
            } else if gone && let_go(&all[i]) {
                let dark = unseen_end(r, timings, team, &all[i]);
                all[i].end = all[i].end.map(|e| if e > t || dark(e) && dark(e + 40) { e + 40 } else { e });
            } else if gone {
                all.remove(i);
            } else {
                all[i].end = all[i].end.map(|e| e + 40);
            }
        }
    }
    n
}
fn options<'a>(timings: &'a Timings, index: &'a Index, team: Team, lit: &'a dyn Fn(f64, [f64; 2]) -> bool) -> ovr_motion::Options<'a> {
    ovr_motion::Options { timings, index, model: &|f| body(f), things: LAND.get().map_or(&[], |l| &l.1), ground: &|x, z| LAND.get().map_or(0., |l| l.0.at(x, z)), view: Some(team), follow: None, colours: Default::default(), bare: &[], lit }
}
/// The shots of the others that begin away from them in the dark, or were let go by somebody out of sight all the time since, and have flown only in the
/// dark until `t`, fly somewhere else in the dark. (Where to stays, if the team saw it cast there.)
fn starts(r: &Replay, timings: &Timings, team: Team, t: Ms, areas: &[lying::Area], parts: &mut [Cow<Segment>]) -> usize {
    let (eyes, mut n) = (ovr_motion::Eyes::default(), 0);
    if cover().side() == 0 {
        return 0;
    }
    let lit = |t: f64, at: [f64; 2]| eyes.lit(r, cover(), team, t, at);
    let away = |p: &Projectile, from: [f64; 2]| {
        let near = |i: i32| r.place_of(p.by.into(), (f64::from(p.t) + f64::from(i) * 100.).max(0.)).is_some_and(|a| (a[0] - from[0]).hypot(a[1] - from[1]) < 400.);
        !(-5..=5).any(near) && !p.spell.eq_ignore_ascii_case("threshemissile1")
    };
    let dark = |p: &Projectile, by: [f64; 2], on: f64| {
        let (from, to) = ([0, 1].map(|i| f64::from(p.from[i]) + by[i]), [0, 1].map(|i| f64::from(p.to[i]) + by[i] * on));
        let long = (to[0] - from[0]).hypot(to[1] - from[1]).max(1.);
        // (up to twice as far as its first speed says, and a bit further; all of its way if it gets faster or slower)
        let known = r.meta().and_then(|m| timings.of(&m.players.get(p.by as usize)?.champion.to_lowercase())).and_then(|k| k.spell(&p.spell));
        // (or as far as the game's own speed: the one in the replay is that of all its way, too low for one that stops there and stays, like Yunara's W)
        let own = |x: f64| known.and_then(|s| s.area.flown(x as f32 / 1000.)).map_or(0., f64::from);
        let far = |x: f64| (x * f64::from(p.speed) / 1000. * 2.).max(own(x)) + 100.;
        let at = |x: f64| if known.is_some_and(|s| s.area.gains.is_some()) { 1. } else { (far(x) / long).min(1.) };
        let whole = |x: f64, k: f64| (0..=(k * long / 10.) as usize).map(|i| i as f64 * 10. / long).chain([k]).all(|k| !lit(x, [0, 1].map(|a| from[a] + (to[a] - from[a]) * k)));
        (away(p, from) || unseen(r, team, p, t)) && [from, to].iter().flatten().all(|v| (0. ..15_000.).contains(v)) && if p.t >= t { whole(f64::from(t), 0.) } else {
            (p.t..t).step_by(25).chain([t]).all(|x| whole(f64::from(x), at(f64::from(x - p.t))))
        }
    };
    let sent: Vec<Cast> = parts.iter().flat_map(|s| &s.casts).filter(|c| c.t <= t && r.visible_to(Some(team), c.by.into(), c.t.into())).cloned().collect();
    // (a shot and the ground it comes down on are one: without it that would lie there at another time)
    let casts = parts.iter().flat_map(|s| &s.casts).filter(|c| foe(team, c.by.into()) && c.t <= t);
    let aimed: Vec<lying::Area> = casts.filter_map(|c| lying::Area::of(r, timings, c)).collect();
    // (where they aimed at, as far as whole units go)
    let there = |p: &Projectile| {
        let near = |a: Point| (0..2).all(|i| (i32::from(a[i]) - i32::from(p.to[i])).abs() <= 2);
        // (or as far that way as it reaches)
        lying::flies_to(&aimed, p) || sent.iter().any(|c| c.by == p.by && c.t <= p.t + 20 && p.t <= c.t + 3000 && c.aim.is_some_and(near))
    };
    for s in parts {
        for i in 0..s.projectiles.len() {
            let p = s.projectiles[i].clone();
            let on = f64::from(u8::from(!there(&p)));
            if lying::brought(areas, &p) || !foe(team, p.by as usize) || p.t > t + 1000 || p.end.is_some_and(|e| e + 3000 < t) || !dark(&p, [0.; 2], on) {
                continue;
            }
            let Some(by) = [[0., 300.], [300., 0.], [0., -300.], [-300., 0.], [0., 90.], [90., 0.], [0., -90.], [-90., 0.]].into_iter().find(|by| dark(&p, *by, on)) else { continue };
            let new = &mut s.to_mut().projectiles[i];
            (new.from, new.to) = ([0, 1].map(|i| p.from[i] + by[i] as i16), [0, 1].map(|i| p.to[i] + (by[i] * on) as i16));
            n += 1;
        }
    }
    n
}

/// Whose an effect on somebody of `team` is, if they were out of sight as it began: not known. Gives on whom each of these is, and since when.
fn givers(r: &Replay, team: Team, more: &mut [Section]) -> Vec<(u8, Ms)> {
    let mut found = vec![];
    let mut ask = |on: u8, from: Ms, by: &mut Option<Who>| {
        if !foe(team, on.into()) && by.is_some_and(|w| !r.visible_to(Some(team), w, from.into())) {
            *by = None;
            found.push((on, from));
        }
    };
    for s in more {
        match s {
            Section::Own(o) => o.on.iter_mut().for_each(|e| ask(o.player, e.t, &mut e.by)),
            Section::Lasting(l) => (0..).zip(&mut l.on).for_each(|(h, v)| v.iter_mut().for_each(|e| ask(h, e.t, &mut e.by))),
            _ => {}
        }
    }
    found
}
/// At the beginning of each effect whose giver was out of sight: does the bar say whose it is? With that team's eyes, and with everything in sight.
fn unnamed(g: &Game, r: &Replay, name: &str, all: &mut Sum) {
    for team in [Team::Blue, Team::Red] {
        let mut more = g.more.clone();
        let found = givers(r, team, &mut more);
        let whole: Vec<_> = g.parts.iter().map(Cow::Borrowed).collect();
        let then = g.open(r, &g.tables, &g.purses, &whole, &g.aims, &more);
        for (h, t) in found {
            let says = |r: &Replay| [Some(team), None].map(|eyes| format!("{:?} {:?}", r.own(eyes, h, t), r.on_bar(eyes, h, t))).join("\n");
            all.put("whose an effect is", "givers", &says(r), &says(&then), || format!("{team:?}, player {h} at {t} in {name}"));
        }
    }
}
/// The shots of somebody out of sight that meet somebody on their way are few: they are asked for while each of them flies, not only at the moments of `one`.
fn meets(g: &Game, r: &Replay, timings: &Timings, name: &str, all: &mut Sum) {
    for team in [Team::Blue, Team::Red] {
        let shots = g.parts.iter().flat_map(|s| &s.projectiles).filter(|p| foe(team, p.by.into())).filter_map(|p| Some((p, p.end.filter(|e| *e > p.t)?)));
        let times = shots.flat_map(|(p, end)| [1, 2, 3].map(|k| (p.by, p.t + (end - p.t) * k / 4)));
        let mut when: Vec<Ms> = times.filter(|(by, t)| !r.visible_to(Some(team), (*by).into(), f64::from(*t))).map(|x| x.1).collect();
        when.sort_unstable();
        when.dedup();
        let ask = |t: Ms| {
            let (mut sum, parts) = (Sum::default(), g.around(t));
            let mut other = parts.clone();
            let mut whole = g.open(r, &g.tables, &g.purses, &parts, &g.aims, &g.more);
            look(&mut whole, team, None);
            fly_on(&mut whole, timings, t);
            if theirs(&whole, timings, team, t, false, &[], &mut other) > 0 {
                let mut new = g.open(r, &g.tables, &g.purses, &other, &g.aims, &g.more);
                new.look_with(Some(team));
                new.sees_besides_as(&whole);
                fly_on(&mut new, timings, t);
                let me = followed::whom(team, t);
                for ((what, a), (_, b)) in said(&whole, timings, team, me, t, false).iter().zip(&said(&new, timings, team, me, t, false)) {
                    sum.put(what, "whom shots meet", a, b, || format!("{team:?} at {t} in {name}"));
                }
            }
            sum
        };
        when.into_par_iter().map(ask).collect::<Vec<_>>().into_iter().for_each(|s| all.add(s));
    }
}
/// The bar of a player of the other team says something else for all of the game.
fn their_bar(team: Team, more: &mut [Section]) -> usize {
    let mut n = 0;
    for s in more {
        if let Section::Own(o) = s {
            if foe(team, o.player.into()) {
                n += 1;
                o.kinds.iter_mut().for_each(|k| (k.name, k.good) = (format!("{} of another", k.name), !k.good));
                o.on.iter_mut().for_each(|e| e.said = vec![Said { t: e.t, until: Some(e.t1 + 7000), count: 9 }]);
                o.xp = Steps::new(o.xp.rows().into_iter().map(|x| (x.0, x.1 + 77)));
            }
        }
    }
    n
}
/// Whose bar is in the file, and whose may be there: only that of the player it is about.
fn whose(g: &Game) -> [String; 2] {
    let there: Vec<u8> = g.more.iter().filter_map(|s| if let Section::Own(o) = s { Some(o.player) } else { None }).collect();
    let may: Vec<u8> = g.meta.pov.into_iter().filter(|_| !there.is_empty()).collect();
    [format!("{may:?}"), format!("{there:?}")]
}

/// Where shots of the others are that `team` sees only since they came over ground in its sight.
fn come_out(r: &Replay, timings: &Timings, team: Team, t: Ms) -> Vec<[f32; 2]> {
    let (at, index, sees) = (f64::from(t), Index::default(), ovr_motion::Eyes::default());
    let lit = |t: f64, at: [f64; 2]| control() || sees.lit(r, cover(), team, t, at);
    let o = options(timings, &index, team, &lit);
    let s = ovr_motion::stage(r, at, &o);
    let shots = ovr_motion::effects::shots(r, at, &o, &|id: Who| s.actors.iter().any(|a| a.id == id));
    // (or that began on such ground: a blow in the brush, say)
    let begins = |x: &ovr_motion::effects::Shot| !x.as_it_left || !r.visible_to(Some(team), x.by, x.start) && lit(x.start, [x.from[0].into(), x.from[2].into()]);
    shots.iter().filter(|x| begins(x) && x.by < PLAYERS as Who && foe(team, x.by as usize)).map(|x| [x.at[0], x.at[2]]).collect()
}

/// What the page has of a moment with this team's eyes, and what more once `followed` of it is followed. "all: ...": the same without them, where the page asks for everything by intention.
/// `buildings`: with their health. It takes long, back to the start of the game, and hangs on nothing but them and the light: "darkness" asks for that.
fn said(r: &Replay, timings: &Timings, team: Team, followed: u8, t: Ms, buildings: bool) -> Vec<(&'static str, String)> {
    let at = f64::from(t);
    let eyes = Some(team);
    let all = r.champions(at);
    let mine: Vec<u8> = (0..PLAYERS as u8).filter(|h| !foe(team, *h as usize)).collect();
    let theirs = || (0..PLAYERS as u8).filter(|h| foe(team, *h as usize));
    let each = |f: &dyn Fn(u8) -> String| mine.iter().map(|h| f(*h)).collect::<Vec<_>>().join("\n");
    let lanes = ovr_player::wave::Lanes::of(r);
    let index = Index::default();
    let sees = ovr_motion::Eyes::default();
    let light = |t: f64, at: [f64; 2]| control() || sees.lit(r, cover(), team, t, at);
    // (the planted fault: grounds that met nobody are told of)
    let untold = lying::untold(r, timings, team, t, &light);
    // (the planted fault: shots that hit somebody and ended in the dark are told of)
    let ends = ended::dark(r, team, t, &light);
    let lit = |t: f64, at: [f64; 2]| light(t, at) || untold.iter().any(|a| (a.at[0] - at[0]).hypot(a.at[1] - at[1]) <= a.reach + 1.) || ended::there(&ends, t, at);
    let o = options(timings, &index, team, &lit);
    let mut s = ovr_motion::stage(r, at, &o);
    let stands = if buildings { standing::stand(r, timings, team, t, &mut s) } else { String::new() };
    let there = |id: Who| s.actors.iter().any(|a| a.id == id);
    let units: Vec<UnitNow> = r.units(at).filter(|u| u.seen[side(team)]).collect();
    let numbers = |known: bool| {
        let v = r.hits(at, 1100).iter().filter(|h| [h.by, h.to].iter().any(|w| mine.iter().any(|m| Who::from(*m) == *w)));
        v.filter(|h| !known || there(h.to)).map(|h| (h.t, r.whereabouts(h.to, at))).collect::<Vec<_>>()
    };
    let lines = |known: bool| {
        r.buildings(t)
            .filter_map(|b| b.target)
            .filter_map(|w| all.iter().find(|c| Who::from(c.player) == w))
            .filter(|c| !known || r.seen_by(eyes, c, t))
            .map(|c| c.at)
            .collect::<Vec<_>>()
    };
    // all the page asks for about one player, but for the words the coach wrote before (`Replay::coach`)
    let about = |me: u8| {
        let drawn = (r.own_circle(&all, me, t), r.more_circles(&all, me, t), r.circles(&all, me, t, true), r.circles(&all, me, t, false), r.duel(&all, me, t));
        let words = (
            r.steady_fight(Some(me), t),
            r.stretches_until(me, t),
            r.ultimate(me, t),
            lanes.wave(me, at),
            r.hooks(me, at, &|c| ovr_motion::throws::throws(timings, c), &|_, _| false),
        );
        format!("{drawn:?} {words:?} {:?} {:?} {:?}", r.takes(me, at), r.all_lost(me, t), r.camp_counts(me, t))
    };
    let (mut looked, its) = (s.clone(), ovr_motion::effects::Looks { file: &|n| looks().get(n), me: None, others: 1. });
    ovr_motion::effects::effects(r, at, &o, &its, &mut looked);
    ovr_motion::breaks::breaks(r, at, &o, &its, &|n| standing::broke(r, team, t, n), &mut looked);
    let straight = |p: &Projectile| ovr_motion::straight(r, timings, p).filter(|_| r.helpers().is_some_and(|h| ovr_player::dodge::sound(h, &p.spell)));
    let mut more = followed::said(r, followed, t, &o, &s);
    more.extend(geared::said(r, team, t, &s));
    let all = vec![
        ("figures", s.actors.iter().map(|a| format!("{a:?}")).collect::<Vec<_>>().join("\n")),
        (
            "shots with their looks",
            // (when it ends is drawn only once it is over: before that it is what comes later, and whom it meets may be in sight by then)
            ovr_motion::effects::shots(r, at, &o, &there).iter().map(|x| format!("{:?}", (x.by, &x.spell, x.start, Some(x.end).filter(|e| *e <= at), x.from, x.at, x.hits))).collect::<Vec<_>>().join("\n"),
        ),
        (
            "shots of attacks",
            ovr_motion::effects::shots(r, at, &o, &there).iter().filter(|x| x.by < PLAYERS as Who && x.slot == SLOT_OTHER).map(|x| format!("{:?}", (x.by, &x.spell, x.start, even(x.from), even(x.at), x.hits))).collect::<Vec<_>>().join("\n"),
        ),
        ("spells and shots", s.shapes.iter().map(|a| format!("{a:?}")).collect::<Vec<_>>().join("\n")),
        ("small map, bars", format!("{:?}", all.iter().filter(|c| r.seen_by(eyes, c, t)).map(|c| (c.at, c.hp, c.mana, c.dead, c.recall)).collect::<Vec<_>>())),
        ("bodies nobody saw fall (before)", format!("{:?}", all.iter().filter(|c| c.dead && !r.seen_by(eyes, c, t)).map(|c| c.at).collect::<Vec<_>>())),
        ("looks of spells", looked.effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>().join("\n")),
        ("units", format!("{units:?}")),
        ("health and platings of buildings", stands),
        ("darkness", format!("{:?}", ovr_motion::watchers(r, cover(), team, at))),
        ("side panel", theirs().map(|h| format!("{:?}", r.score_for(eyes, h, t))).collect::<Vec<_>>().join("\n")),
        ("side panel (before)", theirs().map(|h| format!("{:?}", r.score(h, t))).collect::<Vec<_>>().join("\n")),
        (
            "tip of a champion (before)",
            theirs().map(|h| format!("{:?}", all.iter().find(|c| c.player == h).map(|c| (c.hp, c.mana, &c.control, c.recall)))).collect::<Vec<_>>().join("\n"),
        ),
        ("one of the others is followed", theirs().filter_map(|h| r.helped(Some(h))).map(about).collect::<Vec<_>>().join("\n")),
        ("one of the others is followed (before)", theirs().map(about).collect::<Vec<_>>().join("\n")),
        ("damage numbers", format!("{:?}", numbers(true))),
        ("damage numbers (before)", format!("{:?}", numbers(false))),
        ("whom a turret shoots at", format!("{:?}", lines(true))),
        ("whom a turret shoots at (before)", format!("{:?}", lines(false))),
        ("bounce", each(&|me| format!("{:?}", (r.bounce(me, at), r.bounced(me, at), r.bounce_word(me, at))))),
        ("wave", each(&|me| format!("{:?}", lanes.wave(me, at)))),
        ("hook", each(&|me| format!("{:?}", r.hooks(me, at, &|c| ovr_motion::throws::throws(timings, c), &|_, _| false)))),
        ("last seen", format!("{:?}", r.all_lost(mine[0], t))),
        (
            "key spells",
            all.iter()
                .filter(|c| foe(team, c.player as usize) && !c.dead && c.seen_by_enemy)
                .map(|c| format!("{:?}", r.keys(c.player, t)))
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        ("cooldowns over the bars", theirs().map(|h| format!("{:?}", r.above(mine[0], h, t, false))).collect::<Vec<_>>().join("\n")),
        (
            "sweeps, too little mana",
            theirs().flat_map(|h| (0..6).map(move |s| (h, s))).map(|(h, s)| format!("{:?}", (r.waiting(eyes, h, s, t), r.too_little(eyes, h, s, t, 1e6)))).collect::<Vec<_>>().join("\n"),
        ),
        ("camps", format!("{:?}", r.camp_counts(mine[0], t))),
        ("own circles", each(&|me| format!("{:?}", (r.own_circle(&all, me, t), r.more_circles(&all, me, t), r.circles(&all, me, t, true))))),
        ("enemy circles", each(&|me| format!("{:?}", r.circles(&all, me, t, false)))),
        ("turret circles", each(&|me| format!("{:?}", r.turret_circles(&all, me, t)))),
        ("free hits", each(&|me| format!("{:?}", r.duel(&all, me, t)))),
        ("fight card", each(&|me| format!("{:?}", r.steady_fight(Some(me), t)))),
        ("go in, back off", each(&|me| format!("{:?}", r.stretches_until(me, t)))),
        ("ultimate", each(&|me| format!("{:?}", r.ultimate(me, t)))),
        ("last hits", each(&|me| format!("{:?}", r.takes(me, at)))),
        ("where to step", each(&|me| format!("{:?}", ovr_motion::step(r, timings, me, at, &|_, _| true, &lit)))),
        ("own bar", (0..PLAYERS as u8).map(|h| format!("{:?} {:?}", r.own(eyes, h, t), r.on_bar(eyes, h, t))).collect::<Vec<_>>().join("\n")),
        ("clock of a shot", each(&|me| format!("{:?}", ovr_player::dodge::loose(r, r.made(me), me, at, &straight, &lit).map(|x| x.1)))),
        ("skill shots of the list", each(&|me| coming::told(r, me, at, &lit))),
    ];
    all.into_iter().chain(more).collect()
}
/// The skill shots that were judged beforehand, at every one whose champion was out of sight: with a list that has something else wherever the team cannot know.
fn listed(g: &Game, r: &Replay, timings: &Timings, name: &str, all: &mut Sum) {
    // (thousands of moments: only what is asked for is copied for each)
    let lists: Vec<Section> = g.more.iter().filter(|s| matches!(s, Section::Helpers(_) | Section::Followed(_))).cloned().collect();
    let one = |(me, t): &(u8, Ms)| {
        let mut sum = Sum::default();
        let team = ovr_player::more::team_of(*me);
        let parts = g.around(*t);
        let (purses, aims) = (Purses::default(), Aims::default());
        let mut whole = g.open(r, &g.tables, &purses, &parts, &aims, &lists);
        look(&mut whole, team, None);
        fly_on(&mut whole, timings, *t);
        let sees = ovr_motion::Eyes::default();
        let lit = |t: f64, at: [f64; 2]| control() || sees.lit(&whole, cover(), team, t, at);
        let mut more = lists.clone();
        let n = coming::others(&whole, team, *t, &lit, &mut more);
        LISTED[0].fetch_add(1, Relaxed);
        LISTED[1].fetch_add(n, Relaxed);
        if n > 0 {
            let mut new = g.open(r, &g.tables, &purses, &parts, &aims, &more);
            look(&mut new, team, None);
            new.sees_besides_as(&whole);
            fly_on(&mut new, timings, *t);
            let [a, b] = [&whole, &new].map(|r| coming::told(r, *me, f64::from(*t), &lit));
            sum.put("skill shots of the list", "the list", &a, &b, || format!("P{me} at {t} in {name}"));
        }
        sum
    };
    coming::moments(r).par_iter().map(one).collect::<Vec<_>>().into_iter().for_each(|s| all.add(s));
}
/// Moments with a skill shot of the list from out of sight, and how many of them were put otherwise.
static LISTED: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
/// How many shots in the picture at `t` are of somebody `team` does not see: none in many games means that nobody looked.
fn from_unseen(r: &Replay, timings: &Timings, team: Team, t: Ms) -> usize {
    let (index, sees, at) = (Index::default(), ovr_motion::Eyes::default(), f64::from(t));
    let lit = |t: f64, at: [f64; 2]| control() || sees.lit(r, cover(), team, t, at);
    let there = |who: Who| r.visible_to(Some(team), who, at);
    ovr_motion::effects::shots(r, at, &options(timings, &index, team, &lit), &there).iter().filter(|x| foe(team, x.by as usize) && x.by < PLAYERS as Who && !there(x.by)).count()
}
/// Where the smart camera stands. It is worked out from the start of the game on, so it needs all parts until then.
fn cameras(r: &Replay, team: Team, t: Ms) -> Vec<(&'static str, String)> {
    let at = |h: u8| ovr_player::aim::Path::of(r, h, Some(team), &Default::default()).map(|p| p.at(r.looked_at(Some(team), h, f64::from(t))));
    let of = |theirs: bool| (0..PLAYERS as u8).filter(|h| foe(team, *h as usize) == theirs).map(|h| format!("{:?}", at(h))).collect::<Vec<_>>().join("\n");
    vec![("camera", of(false)), ("camera on an enemy", of(true))]
}
/// What came of one game, or of some.
#[derive(Default)]
pub struct Sum {
    /// what: (kind: differ, looked at, with something)
    count: BTreeMap<&'static str, BTreeMap<&'static str, [usize; 3]>>,
    /// The first ones that differ, and which one of its kind it is.
    first: Vec<(&'static str, &'static str, usize, String)>,
    /// Shots in the picture of somebody out of sight.
    from_unseen: usize,
}
/// So many of each are written out.
fn show() -> usize {
    static SHOW: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *SHOW.get_or_init(|| number("SHOW", 2))
}
fn number(name: &str, usual: usize) -> usize {
    std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}
impl Sum {
    fn put(&mut self, what: &'static str, kind: &'static str, a: &str, b: &str, at: impl Fn() -> String) {
        let c = self.count.entry(what).or_default().entry(kind).or_default();
        c[1] += 1;
        c[2] += usize::from(!["", "None", "[]"].contains(&a));
        if a == b {
            return;
        }
        c[0] += 1;
        if c[0] <= show() {
            let (x, y) = a.lines().zip(b.lines()).find(|(x, y)| x != y).unwrap_or((a, b));
            // (from shortly before the first difference on)
            let from = x.bytes().zip(y.bytes()).take_while(|(p, q)| p == q).count().saturating_sub(60);
            let cut = |s: &str| s.chars().skip(from).take(260).collect::<String>();
            let lines = [a, b].map(|s| s.lines().count());
            if std::env::var("AT").is_ok() && !what.contains("(before)") {
                let only = |a: &str, b: &str| a.lines().filter(|l| !b.lines().any(|m| m == *l)).map(|l| format!("    {l}\n")).collect::<String>();
                println!("{what} / {kind}, {}\n  only true:\n{}  only other:\n{}", at(), only(a, b), only(b, a));
            }
            let text = format!("{what} / {kind}, {} ({} and {} lines)\n  true:  {}\n  other: {}\n", at(), lines[0], lines[1], cut(x), cut(y));
            self.first.push((what, kind, c[0], text));
        }
    }
    /// `o` comes after this one.
    pub fn add(&mut self, o: Sum) {
        self.from_unseen += o.from_unseen;
        for (what, kind, n, text) in o.first {
            let n = n + self.count.get(what).and_then(|k| k.get(kind)).map_or(0, |c| c[0]);
            if n <= show() {
                self.first.push((what, kind, n, text));
            }
        }
        for (what, kinds) in o.count {
            for (kind, n) in kinds {
                let c = self.count.entry(what).or_default().entry(kind).or_default();
                (0..3).for_each(|i| c[i] += n[i]);
            }
        }
    }
    /// The words, and whether nothing differs that should not: "(before)" asks what the page told before it was mended.
    pub fn tell(&self) -> (String, bool) {
        let mut s: String = self.first.iter().map(|x| x.3.as_str()).collect();
        for (what, kinds) in &self.count {
            let kinds = kinds.iter().map(|(k, [off, n, some])| format!("{k} {off} of {n} ({some} with something)")).collect::<Vec<_>>().join(", ");
            s += &format!("{what}: {kinds}\n");
        }
        s += &format!("shots in the picture of somebody out of sight: {}\n", self.from_unseen);
        (s, self.count.iter().filter(|(what, _)| !what.contains("(before)")).all(|(_, k)| k.values().all(|c| c[0] == 0)))
    }
}
/// So long after somebody came into sight or went out of it (ms), one after the other.
const AFTER: [Ms; 5] = [100, 200, 300, 400, 500];
/// At most `most` moments where it is easiest to tell too much, half of each kind: shortly after an enemy of a team came into its sight or went out of it, and
/// while a shot flies whose shooter the team does not see. Evenly over all there are.
fn aimed(g: &Game, r: &Replay, timings: &Timings, end: Ms, most: usize) -> Vec<Ms> {
    let mut borders: Vec<Ms> = vec![];
    for h in 0..PLAYERS {
        let mut spans: Vec<(Ms, Ms)> = g.parts.iter().filter_map(|p| p.champions.get(h)).flat_map(|c| c.seen.iter().copied()).collect();
        spans.sort_unstable();
        // (where two parts of the game meet nobody goes)
        let all: Vec<Ms> = spans.iter().flat_map(|s| [s.0, s.1]).collect();
        borders.extend(all.iter().filter(|t| all.iter().filter(|x| x == t).count() == 1));
    }
    borders.sort_unstable();
    let borders: Vec<Ms> = borders.iter().zip(AFTER.iter().cycle()).map(|(t, a)| t + a).collect();
    let unseen = |p: &Projectile, t: Ms| p.by < PLAYERS as u8 && !r.visible_to(Some(if p.by < 5 { Team::Red } else { Team::Blue }), p.by.into(), t.into());
    let flight = |p: &Projectile| {
        let long = f64::from(p.to[0] - p.from[0]).hypot(f64::from(p.to[1] - p.from[1]));
        p.end.unwrap_or(p.t + (long / f64::from(p.speed).max(1.) * 1000.).min(3000.) as Ms).max(p.t) - p.t
    };
    let mut shots: Vec<Ms> = g.parts.iter().flat_map(|s| &s.projectiles).zip([1, 2, 3].iter().cycle()).map(|(p, k)| (p, p.t + flight(p) * k / 4)).filter(|(p, t)| unseen(p, *t)).map(|x| x.1).collect();
    shots.sort_unstable();
    shots.dedup();
    let some = |all: Vec<Ms>, n: usize| -> Vec<Ms> {
        let all: Vec<Ms> = all.into_iter().map(|t| t / PLACE_MS * PLACE_MS + 37).filter(|t| *t > 1000 && *t < end).collect();
        (0..n.min(all.len())).map(|i| all[i * all.len() / n.min(all.len())]).collect()
    };
    let mut all = some(borders, most / 2);
    // (and while two are in the death realm: there are few of them)
    let mut inside: Vec<Ms> = r.realms().iter().flat_map(|x| [1, 2, 3].map(|k| x.2 + (x.3 - x.2) * k / 4)).collect();
    inside.sort_unstable();
    inside.dedup();
    all.extend(some(inside, if most > 0 { 12 } else { 0 }));
    all.extend(some(shots, most - most / 2));
    // (and after each Flash with an end in the dark: there are few of them)
    all.extend(some(flashes::moments(r, &g.parts), if most > 0 { usize::MAX } else { 0 }));
    // (and while one of the grounds lies there that may show without who cast it)
    all.extend(some(lying::moments(r, timings, &g.parts), if most > 0 || lying::planted().is_some() { usize::MAX } else { 0 }));
    // (and after each hit with a ball of Nami's that somebody does not see)
    all.extend(some(balls::moments(r, &g.parts), if most > 0 { usize::MAX } else { 0 }));
    // (and while the shots of attacks fly at the edge of sight)
    all.extend(some(edge::moments(r, &g.parts), most));
    // (and after somebody comes into sight who pressed a spell out of it)
    all.extend(some(edge::presses(r, &g.parts), most / 2));
    // (and after shots that hit somebody and ended in the dark, or whose end or victim is in the dark by then)
    let eyes = [ovr_motion::Eyes::default(), ovr_motion::Eyes::default()];
    let lit = |team: Team, t: f64, at: [f64; 2]| eyes[usize::from(team == Team::Red)].lit(r, cover(), team, t, at);
    if most > 0 && cover().side() > 0 {
        all.extend(some(ended::moments(r, &g.parts, &lit), if ended::planted() { usize::MAX } else { most / 2 }));
    }
    all.sort_unstable();
    all.dedup();
    all
}
/// One game, at so many moments spread over it, and at those of `aimed`.
pub fn one(name: &str, file: &[u8], r: &Replay, timings: &Timings, moments: usize) -> Sum {
    let g = Game::read(file);
    let end = g.meta.end.min(1_800_000);
    // (not on a whole second or the border of two parts)
    let mut all: Vec<Ms> = (0..moments as Ms).map(|i| (60_000 + (end - 60_000) / moments as Ms * i) / PLACE_MS * PLACE_MS + 37).collect();
    all.extend(aimed(&g, r, timings, end, number("AIMED", moments)));
    // (and after shots that something stopped in the dark, and the way home of somebody there)
    if cover().side() > 0 && number("AIMED", moments) > 0 {
        for mut after in [stops(&g, r, timings), flown(&g, r, timings), homes(r, &g)] {
            after.sort_unstable();
            after.dedup();
            let n = number("STOPS", 2 * number("AIMED", moments)).min(after.len());
            all.extend((0..n).map(|i| after[i * after.len() / n]).filter(|t| *t < end));
        }
    }
    // (and for what items and runes do: each by itself, for some are rare)
    let gear = geared::moments(r, g.shown.as_ref(), &g.more).into_values().flat_map(|v| {
        let n = number("AIMED", moments).div_ceil(7).min(v.len());
        (0..n).map(|i| v[i * v.len() / n]).filter(|t| *t > 1000 && *t < end).collect::<Vec<_>>()
    });
    if std::env::var("ONLY").is_ok_and(|x| x == geared::KIND) {
        all.clear();
    }
    all.extend(gear);
    if let Some(worn) = worn::moments(r, &g.parts, &g.more, number("AIMED", moments)) {
        all = worn.into_iter().filter(|t| *t < end).collect();
    }
    // (one moment alone, to look at it)
    if let Some(t) = std::env::var("AT").ok().and_then(|t| t.parse().ok()) {
        all = vec![t];
    }
    let moment = |(i, t): (usize, Ms)| {
        let mut sum = Sum::default();
        let parts = g.around(t);
        let until: Vec<Cow<Segment>> = g.parts.iter().filter(|p| p.t0 <= t).map(Cow::Borrowed).collect();
        let mut whole = g.open(r, &g.tables, &g.purses, &parts, &g.aims, &g.more);
        let both = [Team::Blue, Team::Red].into_iter().flat_map(|team| follows(&whole, team, t).into_iter().map(move |f| (team, f))).collect::<Vec<_>>();
        for (team, follow) in both {
            let others = g.other_aims(team);
            look(&mut whole, team, follow);
            fly_on(&mut whole, timings, t);
            // (who follows somebody outside knows of those in there what the recording says, whatever the replay has)
            let plain = follow.filter(|f| f.0 == OUTSIDE).map(|_| g.open(r, &g.tables, &g.purses, &parts, &g.aims, &g.more));
            let known = plain.as_ref().unwrap_or(&whole);
            let me = follow.map_or(followed::whom(team, t), |f| f.1);
            let truth = said(&whole, timings, team, me, t, false);
            sum.from_unseen += from_unseen(known, timings, team, t);
            let areas = areas(known, timings, team, t, &parts);
            let half = lying::half_seen(known, timings, team, t, &areas, &parts.iter().map(|s| &**s).collect::<Vec<_>>());
            for kind in ["champions", "units", "camps", "cameras", "starts", "what is on them", "ends in the dark", "shots in the dark", "whom shots meet", "areas in the dark", "ends of a Flash", "balls of Nami", "attacks from the dark", "their bar", "buildings", geared::KIND, "spells from the dark"] {
                // (one kind alone, to look at it: that is no check)
                if std::env::var("ONLY").is_ok_and(|x| x != kind) {
                    continue;
                }
                let camera = kind == "cameras";
                if camera && i % 4 != 0 {
                    continue;
                }
                let (mut tables, mut purses, mut other) = (g.tables.clone(), g.purses.clone(), if camera { until.clone() } else { parts.clone() });
                let mut more = Cow::Borrowed(&g.more);
                let mut shown = g.shown.clone().filter(|_| kind == geared::KIND);
                let n = match kind {
                    "champions" | "cameras" => champions(known, timings, team, t, &areas, &half, &mut tables, &mut other),
                    "areas in the dark" => dark_areas(known, team, t, &areas, &mut other) + lying::aimed_elsewhere(known, t, &half, &mut other),
                    "starts" => starts(known, timings, team, t, &areas, &mut other),
                    "shots in the dark" | "whom shots meet" => theirs(known, timings, team, t, kind == "shots in the dark", &areas, &mut other),
                    "what is on them" => on_them(known, team, t, &mut other, more.to_mut()),
                    "ends in the dark" => stopped(known, timings, team, t, &areas, &mut other),
                    "ends of a Flash" => flashes::elsewhere(known, team, t, &mut other),
                    "balls of Nami" => balls::unknown(known, team, t, &mut other),
                    "attacks from the dark" | "spells from the dark" => {
                        let lit = |h: u8| areas.iter().chain(&half).any(|a| a.by == h);
                        edge::stood(known, team, t, kind == "spells from the dark", &lit, &mut other)
                    },
                    "buildings" => standing::hurt(known, team, t, &mut tables),
                    "their bar" => their_bar(team, more.to_mut()),
                    geared::KIND => {
                        let boons = shown.as_mut().map_or(0, |s| geared::others_carried(known, team, t, s));
                        geared::elsewhere(known, team, t, more.to_mut()) + boons
                    }
                    _ => units(known, team, t, kind == "camps", &mut other),
                };
                if camera || kind == "champions" {
                    let theirs = purses.of.iter_mut().enumerate().filter(|(h, _)| foe(team, *h));
                    theirs.for_each(|(_, p)| *p = Steps::new(p.rows().into_iter().map(|r| (r.0, r.1 + 700))));
                }
                if n == 0 {
                    continue;
                }
                let mut new = g.open(r, &tables, &purses, &other, &others, &more);
                shown.into_iter().for_each(|s| new.take(Section::Shown(s)));
                new.look_with(Some(team));
                // (they see at the same times: only what cannot be known is other)
                new.sees_besides_as(&whole);
                fly_on(&mut new, timings, t);
                // (the shot of a cast that they see over their ground is known, and from elsewhere it would fly elsewhere: only what is seen of it before is asked)
                let flown = if kind == "spells from the dark" {
                    let [a, b] = [&whole, &new].map(|r| come_out(r, timings, team, t));
                    let only = |a: &[[f32; 2]], b: &[[f32; 2]]| a.iter().filter(|x| !b.contains(x)).copied().collect::<Vec<_>>();
                    [only(&a, &b), only(&b, &a)].concat()
                } else {
                    vec![]
                };
                let views;
                let (truth, new) = if camera {
                    let mut all = g.open(r, &g.tables, &g.purses, &until, &g.aims, &g.more);
                    all.look_with(Some(team));
                    all.sees_besides_as(&whole);
                    views = cameras(&all, team, t);
                    (&views, cameras(&new, team, t))
                } else if kind == "buildings" {
                    views = said(&whole, timings, team, me, t, true);
                    (&views, said(&new, timings, team, me, t, true))
                } else {
                    (&truth, said(&new, timings, team, me, t, false))
                };
                // (the list goes by the shots and casts it was made from: in a world where they are elsewhere it is, too)
                let listed = {
                    let sees = ovr_motion::Eyes::default();
                    let lit = |t: f64, at: [f64; 2]| control() || sees.lit(&whole, cover(), team, t, at);
                    let (mut fits, mut its) = (other.clone(), more.into_owned());
                    let mut changed = coming::fit(&whole, team, t, &parts, &mut fits, &mut its);
                    if kind == "shots in the dark" {
                        changed += coming::others(&whole, team, t, &lit, &mut its);
                    }
                    (!camera && changed > 0).then(|| {
                        let mut new = g.open(r, &tables, &purses, &fits, &others, &its);
                        new.look_with(Some(team));
                        new.sees_besides_as(&whole);
                        fly_on(&mut new, timings, t);
                        (0..PLAYERS as u8).filter(|h| !foe(team, usize::from(*h))).map(|me| coming::told(&new, me, f64::from(t), &lit)).collect::<Vec<_>>().join("\n")
                    })
                };
                // (that hits of its own are not there is only asked of the balls: the team knows of them otherwise)
                for ((what, a), (_, b)) in truth.iter().zip(&new).filter(|x| match kind {
                    "balls of Nami" => x.0 .0 == "looks of spells",
                    // (nor of how they walked out of the dark)
                    "attacks from the dark" => x.0 .0 == "shots of attacks",
                    "spells from the dark" => x.0 .0 == "looks of spells",
                    _ => true,
                }) {
                    let b = listed.as_ref().filter(|_| *what == "skill shots of the list").unwrap_or(b);
                    let flash = (kind == "ends of a Flash" && *what == "figures").then(|| [a, b].map(|x| flashes::without_steps(x)));
                    let [a, b] = flash.as_ref().map_or([a, b], |[a, b]| [a, b]);
                    let plain = (kind == "spells from the dark").then(|| [a, b].map(|x| edge::without_hits(x, team)));
                    let plain = plain.map(|[x, y]| {
                        let sees = ovr_motion::Eyes::default();
                        let lit = |at: [f64; 2]| control() || sees.lit(&whole, cover(), team, f64::from(t), at);
                        [edge::without_those_at(&x, &y, &flown, &lit), edge::without_those_at(&y, &x, &flown, &lit)]
                    });
                    let [a, b] = plain.as_ref().map_or([a, b], |[a, b]| [a, b]);
                    sum.put(what, follow.map_or(kind, |f| f.0), a, b, || format!("{kind}, {team:?} at {t}, {:?} followed, in {name}", follow.map(|f| f.1)));
                }
            }
        }
        sum
    };
    let mut sum = Sum::default();
    let [may, there] = whose(&g);
    sum.put("whose bar is in the file", "file", &may, &there, || name.into());
    unnamed(&g, r, name, &mut sum);
    if std::env::var("ONLY").is_err() {
        meets(&g, r, timings, name, &mut sum);
        listed(&g, r, timings, name, &mut sum);
    }
    all.into_iter().enumerate().collect::<Vec<_>>().into_par_iter().map(moment).collect::<Vec<_>>().into_iter().for_each(|s| sum.add(s));
    sum
}
/// Games that are through.
static DONE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[allow(dead_code)] // (this file is also a module of others)
fn main() {
    let moments = number("MOMENTS", 40);
    let mut args = std::env::args().skip(1);
    let timings: Timings = ovr_scene::from_bytes(&std::fs::read(args.next().expect("the timings")).unwrap()).unwrap();
    let files: Vec<String> = args.collect();
    let sums = files.par_iter().map(|path| {
        let (file, mut r) = (std::fs::read(path).unwrap(), Replay::default());
        r.push(&file).unwrap();
        let sum = one(path.rsplit('/').next().unwrap_or(""), &file, &r, &timings, moments);
        // (it runs for long: what is through, and what was found there, so that one that is broken off tells as much as it did)
        let (words, good) = sum.tell();
        let found = if good { "" } else { words.split("\nbodies nobody saw fall").next().unwrap_or("") };
        eprintln!("game {} of {}: {}{found}", DONE.fetch_add(1, Relaxed) + 1, files.len(), if good { "nothing" } else { "FOUND\n" });
        sum
    });
    let mut all = Sum::default();
    sums.collect::<Vec<_>>().into_iter().for_each(|s| all.add(s));
    let (words, good) = all.tell();
    print!("{words}");
    let [moved, stay] = [0, 1].map(|i| CONTROLS[i].load(Relaxed));
    println!("control wards out of sight: {moved} put elsewhere, {stay} left where they put a ward out");
    let [asked, other] = [0, 1].map(|i| LISTED[i].load(Relaxed));
    println!("skill shots of the list from out of sight: {asked} moments, {other} put otherwise");
    // (as many games have some; in the control they go where they put wards out, and the ground has to tell of it)
    let told = all.count.get("darkness").and_then(|k| k.get("units")).map_or(0, |c| c[0]);
    if files.len() >= 20 && cover().side() > 0 && (moved == 0 || control() && told == 0) {
        eprintln!("no control ward out of sight was moved, or the control does not find it in the ground");
        std::process::exit(1);
    }
    if files.len() >= 20 && cover().side() > 0 && !control() && other == 0 {
        eprintln!("no skill shot of the list was from out of sight: nothing was looked at");
        std::process::exit(1);
    }
    // (in so many games somebody out of sight shoots into sight)
    if files.len() >= 20 && cover().side() > 0 && all.from_unseen == 0 {
        eprintln!("no shot of anybody out of sight was in the picture: nothing was looked at");
        std::process::exit(1);
    }
    // (as if all ground were seen, or as if those outside saw into the death realm, something has to differ)
    if good == (control() || let_in() || balls::control() || followed::planted() || standing::planted() || bursts::control() || ended::planted() || geared::planted() || lying::planted().is_some() || ["LISTED", "ENDS", "GHOST"].iter().any(|x| std::env::var(x).is_ok())) {
        eprintln!("{}", if good { "the control finds nothing" } else { "a team is told something of somebody it does not see" });
        std::process::exit(1);
    }
}
