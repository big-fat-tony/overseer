//! How high somebody is who is thrown into the air: as the replay says, or for one from before it said so, by what is known to throw. It follows from the game and the time alone, so a jump to a moment shows what playing up to it does.
use crate::{Options, FALL};
use ovr_player::format::{Ms, PLACE_MS, PLAYERS};
use ovr_player::{Lasts, Replay};
use ovr_scene::{name_and, name_hash, By, Throw};

/// What throws somebody is on them from so long before they move until so long after.
const BEFORE: Ms = 100;
const AFTER: Ms = 30;
/// The damage of the throw comes so close to it.
const WITH: Ms = 60;
/// A move that ends so close to the next one was ended by it.
const MEETS: Ms = 1;
/// So many throws before this one may still have a part in how high they are.
const CHAIN: u8 = 4;
/// Something that stands on the map throws whom it reaches: they begin so close to it, in units.
const REACH: f64 = 330.;
/// And they are in the air for as long as it says, but for this, in seconds.
const ABOUT: f32 = 0.09;
/// A shot that left so long before may still throw somebody.
const FLEW: Ms = 4000;
type Dash = (Ms, Ms, bool);

/// How far champion `h` is above the ground at `t`. 0: on it, or nobody can tell what throws them, or how high.
///
/// Who sees them is not asked here: it is only for somebody who is drawn. Who dies in the air comes down as they would have; a body falls too.
pub(crate) fn lift(r: &Replay, t: f64, o: &Options, h: u8) -> f32 {
    if !known(r, o) {
        return 0.;
    }
    let now = dashes(r, h, t).filter(|d| f64::from(d.0) <= t && t < f64::from(d.1)).max_by_key(|d| d.0);
    now.map_or(0., |d| height(r, o, h, d, t, CHAIN) as f32)
}
/// Can anybody be in the air here? Without a word on it in the replay and without what throws nobody is.
pub(crate) fn known(r: &Replay, o: &Options) -> bool {
    r.tells_heights() || !o.timings.throws.is_empty()
}
fn dashes<'a>(r: &'a Replay, h: u8, t: f64) -> impl Iterator<Item = Dash> + 'a {
    r.champion_body(h, t).into_iter().flat_map(|b| b.c.dashes.iter().copied())
}
/// An arc that begins on the ground and ends there when the move does. Who is thrown again in the air keeps the height they have then, and it is gone
/// bit by bit until they would land; so it is with a move of which nothing is known.
fn height(r: &Replay, o: &Options, h: u8, d: Dash, t: f64, chain: u8) -> f64 {
    let (began, ended) = (f64::from(d.0), f64::from(d.1));
    let before = dashes(r, h, began).filter(|p| p.0 < d.0 && p.1.abs_diff(d.0) <= MEETS).max_by_key(|p| p.0);
    let from = before.filter(|_| chain > 0).map_or(0., |p| height(r, o, h, p, began, chain - 1));
    let (pull, long) = if r.tells_heights() {
        match (r.height_of(h, d.0), before) {
            // (who leaps has a clip for that)
            (Some(x), _) => (if d.2 { f64::from(x.pull) / 100. } else { 0. }, f64::from(x.whole) / 1000.),
            // nothing is said of it: they come down as they would have without it. Its own end must not be asked, it would tell beforehand when they land
            (None, Some(p)) if chain > 0 => return height(r, o, h, p, t, chain - 1),
            (None, _) => return 0.,
        }
    } else {
        thrown(r, o, h, d).unwrap_or((0., (ended - began) / 1000.))
    };
    let u = (t - began) / 1000.;
    (from * (1. - u / long) + FALL * pull * u * (long - u) / 2.).max(0.)
}
/// How strongly this move pulls them down again, and how many seconds all of it takes, in a replay that does not say it itself. None: not a throw, or not known, or what is known does not agree.
fn thrown(r: &Replay, o: &Options, h: u8, d: Dash) -> Option<(f64, f64)> {
    if !d.2 {
        return None;
    }
    // (the next one may be in the next piece of the replay)
    let next = dashes(r, h, d.1.into()).find(|n| n.0 > d.0 && n.0.abs_diff(d.1) <= MEETS);
    let all = r.lasted(None, h, d.0 + AFTER, BEFORE + AFTER);
    let on = all.iter().map(|x| &x.0).filter(|on| on.since + BEFORE >= d.0);
    let (mut named, mut found) = (false, vec![]);
    for on in on {
        let name = name_hash(on.name);
        let of = o.timings.throw(name);
        let hurt = || hurts(r, h, d.0).find_map(|spell| o.timings.throw(name_and(name_and(name, "/"), spell)));
        named |= of.is_some();
        let Some(k) = of.filter(|k| !k.pulls.is_empty()).or_else(hurt) else { continue };
        named = true;
        // (a moment that the real throw follows, which the same name stands for)
        if next.is_some_and(|n| n.0 < d.0 + BEFORE && on.since + BEFORE >= n.0) {
            continue;
        }
        // it may have come with the move before this one
        let old = dashes(r, h, d.0.into()).chain(dashes(r, h, on.since.into())).any(|p| p.2 && p.0 < d.0 && p.0 + AFTER >= on.since);
        found.push((old, strength(r, h, d, next.is_some(), k, on)));
    }
    if found.iter().any(|f| !f.0) {
        found.retain(|f| !f.0);
    }
    let Some((_, first)) = found.first().copied() else { return beside(r, o, h, d).filter(|_| !named && next.is_none()) };
    let first = first?;
    found.iter().all(|f| f.1.is_some_and(|g| (first.0 - g.0).abs() <= 0.05 * first.0.max(g.0) + 0.1)).then_some(first)
}
/// The same by one thing that is known to throw.
fn strength(r: &Replay, h: u8, d: Dash, cut: bool, k: &Throw, on: &Lasts) -> Option<(f64, f64)> {
    let t = f64::from(d.0);
    let long = (d.1 - d.0) as f32 / 1000.;
    let whole = |long: f32, by: f32| (long > 0.).then_some((f64::from(k.pull(by)?), f64::from(long)));
    let by = match k.by {
        // (one that is shorter than it ever is was cut short, too)
        By::Time if cut => k.usual,
        By::Time => return whole(long, long).or_else(|| whole(k.usual, k.usual).filter(|_| long < k.usual)),
        By::Apart => {
            // (the last place that is written down before the throw has them on their way)
            let t = f64::from(d.0 / PLACE_MS * PLACE_MS);
            let at = |w: u8| r.champion_body(w, t)?.at(t);
            let (a, b) = (at(h)?, at(u8::try_from(on.by?).ok()?)?);
            (a[0] - b[0]).hypot(a[1] - b[1]) as f32
        }
        By::Flown(shot) => {
            let by = u8::try_from(on.by?).ok()?;
            let x = r.recent_shots(t, FLEW).into_iter().filter(|x| x.by == by && name_hash(&x.spell) == shot).max_by_key(|x| x.t)?;
            let all = (f64::from(x.to[0]) - f64::from(x.from[0])).hypot(f64::from(x.to[1]) - f64::from(x.from[1]));
            (f64::from(x.end?.checked_sub(x.t)?) * f64::from(x.speed) / 1000.).min(all) as f32
        }
    };
    let long = if cut { k.usual } else { long };
    whole(long, by)
}
/// The same of a throw that leaves no name on them, where something stands beside them that throws for just so long.
fn beside(r: &Replay, o: &Options, h: u8, d: Dash) -> Option<(f64, f64)> {
    let (t, long) = (f64::from(d.0), (d.1 - d.0) as f32 / 1000.);
    // (a replay that has no names at all could not say that it was something else)
    if r.lasting_names().is_empty() {
        return None;
    }
    let at = r.champion_body(h, t)?.at(t)?;
    let near = r.units(t).filter(|u| (u.at[0] - at[0]).hypot(u.at[1] - at[1]) < REACH);
    let pull = near.filter_map(|u| o.timings.throw(name_hash(u.unit.name.as_deref()?))).find(|k| (k.usual - long).abs() < ABOUT)?.pull(long)?;
    Some((pull.into(), long.into()))
}
/// The spells that hurt them at that moment.
fn hurts(r: &Replay, h: u8, at: Ms) -> impl Iterator<Item = &str> {
    let by = (0..PLAYERS as u8).filter_map(move |w| r.champion_body(w, at.into()));
    by.flat_map(move |b| b.c.dealt.iter().filter(move |x| x.to == u32::from(h) && x.t.abs_diff(at) <= WITH)).filter_map(|x| x.spell.as_deref())
}
