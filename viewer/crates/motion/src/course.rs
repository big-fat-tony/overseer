//! Grounds that do not just lie where a spell was cast: with its caster and the way he looks, where he walked, around his ball or his shadows, in a
//! bow, and what he lets go of after holding it.
use crate::champion::{ball_with, has_ball};
use crate::far;
use crate::spells::{ahead, has_shape, way, At, Ground, Of, BACK};
use ovr_player::format::{Cast, Ms, Who, PLACE_MS, PLAYERS, SLOT_OTHER};
use ovr_scene::{Area, Bend, Course, Kind, Spell};

/// No spell is held for longer, in milliseconds.
const HELD: Ms = 9000;
/// A cast that puts something on takes at least so much mana from so many milliseconds before it to so many after it; what grows back meanwhile
/// is less.
const COSTS: i32 = 5;
pub(crate) const PAID: [f64; 2] = [20., 150.];
/// A trail may be seen fading for so long after its time, in milliseconds.
const FADES: f64 = 1000.;
/// Units between two places a tenth of a second apart: more is a blink, and no ground is walked over.
const BLINK: f64 = 250.;
/// Pieces of a bow.
const PIECES: usize = 24;

impl<'a> Of<'a> {
    /// Which way the caster looks, in radians from north to the east.
    pub fn looks(&self, t: f64) -> Option<f64> {
        let b = self.r.champion_body(self.by, t)?;
        b.look().iter().rfind(|l| l.0 as f64 <= t).map(|l| (l.1 as f64 / 10.).to_radians())
    }
    /// When the spell of `c` is cast again, if that is before `t`.
    pub fn again(&self, c: &Cast, t: f64) -> Option<f64> {
        let from = c.t as f64;
        let pieces = (0..=((t - from) / BACK as f64).max(0.) as usize).map(|k| (from + (k + 1) as f64 * BACK as f64).min(t));
        pieces
            .flat_map(|e| self.r.casts(e, BACK))
            .filter(|n| n.by == self.by && n.slot == c.slot && n.t > c.t && !n.stopped)
            .map(|n| n.t as f64)
            .reduce(f64::min)
    }
    /// When a spell that goes with its caster is over: after its time, or when he stops it.
    pub fn over(&self, a: &Area, c: &Cast, go: f64) -> f64 {
        // (one that hits once is over with that)
        let ends = a.lasts.or(a.delay).map_or(go, |l| go + l as f64 * 1000.);
        c.until.map(f64::from).filter(|u| *u > c.t as f64).map_or(ends, |u| u.min(ends))
    }
    /// Does this cast put something on the ground? One without a size, or that only puts out what was on, does not.
    pub fn lays(&self, a: &Area, c: &Cast) -> bool {
        let mana = |t: f64| self.r.champions(t).iter().find(|x| x.player == self.by).and_then(|x| x.mana);
        let paid = || mana(c.t as f64 - PAID[0]).zip(mana(c.t as f64 + PAID[1])).is_none_or(|(a, b)| a - b >= COSTS);
        has_shape(a) && (a.course != Course::Walked || paid())
    }
    /// Can a hit after a later cast of the same ability still be this one's? Not of a shot: that is gone.
    pub fn goes_on(&self, a: &Area, c: &Cast) -> bool {
        self.lays(a, c) && (a.kind != Kind::Line || a.lasts.is_some())
    }
    /// The casts whose trail may still lie there, by time: what the caster has on, and what they put out less than its time ago, however long they had it on.
    pub fn trails(&self, t: f64) -> Vec<&'a Cast> {
        let walked = |s: &&Spell| s.area.course == Course::Walked;
        let mut all = vec![];
        if !self.known.is_some_and(|k| k.spells.iter().any(|s| walked(&s))) {
            return all;
        }
        let lays = |c: &Cast| c.by == self.by && c.slot < SLOT_OTHER && !c.stopped && self.spell(&c.spell).filter(walked).is_some_and(|s| self.lays(&s.area, c));
        let mut before = t;
        while let Some(c) = self.r.last_cast(before, lays) {
            let lasts = self.spell(&c.spell).and_then(|s| s.area.lasts).unwrap_or(0.) as f64 * 1000.;
            if self.again(c, t).is_some_and(|x| x + lasts + FADES < t) {
                break;
            }
            all.push(c);
            if c.t == 0 {
                break;
            }
            before = f64::from(c.t) - 1.;
        }
        all.reverse();
        all
    }
    /// The places a spell around its caster goes off at, each with its sizes by rank.
    pub fn middles<'b>(&self, a: &'b Area, c: &Cast, t: f64) -> Vec<(At, &'b [f32])> {
        let me = self.place(t).map(|p| (p, &a.radius[..]));
        let Some(pet) = &a.pet else { return me.into_iter().collect() };
        let radius = if pet.radius.is_empty() { &a.radius[..] } else { &pet.radius[..] };
        let mine = |b: &ovr_player::UnitBody| {
            let u = b.u;
            u.owner == Some(self.by)
                && u.born as f64 <= t
                && u.gone.is_none_or(|g| g as f64 > t)
                && u.name.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(&pet.name))
        };
        let (mut units, unseen): (Vec<_>, Vec<_>) = self.r.unit_bodies(t).filter(mine).partition(|b| self.sees(b.u.id, t));
        if !pet.alone {
            return me.into_iter().chain(units.iter().map(|b| (b.at(t), radius))).collect();
        }
        let carries = |n: &str| pet.carriers.iter().any(|x| x.eq_ignore_ascii_case(n));
        let flying = self.r.shots(t).filter(|x| x.shot.by == self.by && carries(&x.shot.spell)).max_by_key(|x| x.shot.t).map(|x| {
            let (from, to, k) = way(None, x.shot, t);
            ahead(from, to, far(from, to) * k)
        });
        if pet.carriers.is_empty() {
            return self.thrown(a, c, t).map(|(b, r)| (b.at(t), r)).into_iter().collect();
        }
        // (where it lay before is still there for a moment)
        units.sort_by_key(|b| b.u.born);
        let lies = flying.or_else(|| units.last().map(|b| b.at(t)));
        if lies.is_none() && !unseen.is_empty() {
            return vec![];
        }
        let sends =
            |c: &&Cast| pet.carriers.iter().filter_map(|x| self.spell(x)).any(|x| self.spell(&c.spell).is_some_and(|s| !s.root.is_empty() && s.root == x.root));
        let sent = || self.long_casts(t).into_iter().filter(|c| c.t as f64 <= t && !c.stopped).rfind(sends);
        let ours = |w: &Who| (*w < 5) == (self.by < 5);
        let sent_to = || sent().and_then(|c| c.target.filter(ours).filter(|w| has_ball(self.r, self.view, self.by, *w, c.t, t)));
        let friend = ball_with(self.r, self.by, t).map_or_else(sent_to, |w| w.filter(|w| *w != Who::from(self.by))).filter(|_| lies.is_none());
        if let Some(to) = friend {
            // (out of sight with them: nothing is told, and it is not around the caster)
            return self.r.place_of(to, t).filter(|_| self.sees(to, t)).map(|p| (p, radius)).into_iter().collect();
        }
        lies.or_else(|| self.place(t)).map(|p| (p, radius)).into_iter().collect()
    }
    /// The ground the caster of `c` walked over and that is still there: a piece for every way between two blinks.
    pub fn trail(&self, a: &Area, c: &Cast, t: f64) -> Vec<Ground> {
        let (Some(&half), Some(lasts), Some(body)) = (a.half.first(), a.lasts, self.r.champion_body(self.by, t)) else { return vec![] };
        let lasts = lasts as f64 * 1000.;
        // (it ends with him too)
        let died = body.dead.iter().map(|d| d.0).find(|d| *d >= c.t).map_or(t, f64::from);
        let (from, to) = ((c.t as f64).max(t - lasts), self.again(c, t).unwrap_or(t).min(t).min(died));
        if to <= from || !self.lays(a, c) {
            return vec![];
        }
        // (at the same moments whenever it is asked, or it would tremble)
        let step = PLACE_MS as i64;
        let between = (from as i64 / step + 1..=to as i64 / step).map(|i| (i * step) as f64).filter(|x| *x < to);
        let mut ways: Vec<Vec<(At, f32)>> = vec![vec![]];
        let mut last: Option<At> = None;
        for (x, p) in std::iter::once(from).chain(between).chain([to]).filter_map(|x| Some((x, self.place(x)?))) {
            if last.is_some_and(|l| far(l, p) > BLINK) {
                // (up to where he blinked away, and on from where he came out)
                ways.last_mut().expect("begins with one").extend(last.map(|l| (l, half)));
                ways.push(vec![]);
            }
            last = Some(p);
            // (every other place is enough between two ends)
            let way = ways.last_mut().expect("begins with one");
            if way.is_empty() || x == to || x as i64 % (2 * step) == 0 {
                way.push((p, half));
            }
        }
        let ground = |mut way: Vec<(At, f32)>| {
            way.dedup_by(|b, a| far(a.0, b.0) < 1.);
            // (it reaches as far ahead and back as to its sides)
            if let [a, b, ..] = way[..] {
                way[0].0 = ahead(a.0, b.0, -half as f64);
            }
            if let [.., b, a] = way[..] {
                let last = way.len() - 1;
                way[last].0 = ahead(a.0, b.0, -half as f64);
            }
            match way[..] {
                [] => None,
                // he stands
                [(at, _)] => Some(Ground::Round { at, radius: half }),
                _ => Some(Ground::Strip { way }),
            }
        };
        ways.into_iter().filter_map(ground).collect()
    }
    /// The leap a held spell ends with: (from, to, begins, ends).
    pub fn rush(&self, c: &Cast) -> Option<(At, At, f64, f64)> {
        let last = self.again(c, (c.t + HELD) as f64).unwrap_or((c.t + HELD) as f64);
        let one = |d: &&(Ms, Ms, bool)| !d.2 && d.0 >= c.t && (d.0 as f64) < last;
        let d = [c.t as f64, last].iter().find_map(|t| self.r.champion_body(self.by, *t)?.c.dashes.iter().find(one).copied())?;
        // (another spell's: then this one was not let go)
        let other = self.r.casts(d.0 as f64, 300).any(|n| n.by == self.by && n.t > c.t && n.slot != c.slot && n.slot < 4 && !n.stopped);
        let (t0, t1) = (d.0 as f64, d.1 as f64);
        (!other).then(|| Some((self.place(t0)?, self.place(t1)?, t0, t1)))?
    }
    /// When a held spell around its caster goes off, if that was before `t`: when the holding ends, its missiles leave or somebody is hurt.
    pub fn let_go(&self, a: &Area, c: &Cast, t: f64) -> Option<f64> {
        if a.kind != Kind::Around || !has_shape(a) {
            return None;
        }
        if let Some(u) = c.until {
            return Some(u as f64).filter(|u| *u <= t);
        }
        let (from, last) = (c.t as f64, self.again(c, t).unwrap_or(t).min((c.t + HELD) as f64));
        let root = &self.spell(&c.spell)?.root;
        let mine = |n: &str| !root.is_empty() && self.spell(n).is_some_and(|s| s.root == *root);
        let flies =
            |t: f64| self.r.shots(t).filter(|x| x.shot.by == self.by && x.shot.t > c.t && mine(&x.shot.spell)).map(|x| x.shot.t as f64).reduce(f64::min);
        // (some let go with another cast, which has its own ground)
        let part = |n: &&Cast| n.by == self.by && n.t > c.t && n.t as f64 <= last && !n.stopped && mine(&n.spell);
        let other = |n: &&Cast| self.spell(&n.spell).is_some_and(|s| !s.area.charged && has_shape(&s.area));
        let parts = [last, last - BACK as f64].into_iter().filter(|x| *x >= 0.).flat_map(|x| self.r.cast_parts(x, BACK));
        if let Some(p) = parts.filter(part).filter(other).map(|n| (n.t + n.windup as Ms) as f64).reduce(f64::min) {
            return Some(p).filter(|p| *p <= t);
        }
        let left = (0..=((last - from) / 100.).max(0.) as usize).find_map(|i| flies((from + (i + 1) as f64 * 100.).min(last)));
        let hurt = || self.r.dealt(self.by, from, last).find(|h| h.to < PLAYERS as u32 && h.spell.as_deref().is_some_and(mine)).map(|h| h.t as f64);
        left.or_else(hurt)
    }
}

/// Points of a bow from one place to another, and how much wider than its missiles it is there.
fn points(from: At, to: At, b: &Bend) -> Vec<(At, f64)> {
    let l = far(from, to).max(1e-3);
    let e = [(to[0] - from[0]) / l, (to[1] - from[1]) / l];
    let point = |i: usize| {
        let u = i as f64 / PIECES as f64;
        let ((aside, apart), on) = (b.at(u as f32), (3. - 2. * u) * u * u);
        let aside = aside as f64;
        ([from[0] + l * (on * e[0] + aside * e[1]), from[1] + l * (on * e[1] - aside * e[0])], apart as f64 * l)
    };
    (0..=PIECES).map(point).collect()
}
/// All that is hit along a bow by what flies in it, `half` wide to each side.
pub fn bow(from: At, to: At, b: &Bend, half: f32) -> Ground {
    Ground::Strip { way: points(from, to, b).into_iter().map(|(p, more)| (p, half + more as f32)).collect() }
}
/// The place in a bow at `k` of its length.
pub fn on_bow(from: At, to: At, b: &Bend, k: f64) -> At {
    let v = points(from, to, b);
    let mut left = k.clamp(0., 1.) * v.windows(2).map(|w| far(w[0].0, w[1].0)).sum::<f64>();
    for w in v.windows(2) {
        let l = far(w[0].0, w[1].0);
        if left <= l {
            return ahead(w[0].0, w[1].0, left);
        }
        left -= l;
    }
    to
}
