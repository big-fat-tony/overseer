//! Skill shots that come at a player: how much of their ground they have taken, and how long until they are there. Those of `format::Dodge` were
//! judged beforehand; any other one is worked out here from the shots in the air, for whoever is followed.
use crate::Replay;
use ovr_format::*;

type At = [f64; 2];

/// So long one stays after it hit or passed, with a word on how it went.
pub const AFTER: f64 = 1000.;
/// Half as wide as a champion.
const BODY: f64 = 65.;
/// The list's places are rounded.
const SAME: f64 = 3.;

/// Those that are to be seen at `t`, by time.
pub fn at(h: &Helpers, t: f64) -> impl Iterator<Item = &Dodge> {
    h.dodge.iter().filter(move |d| d.t as f64 <= t && t < d.t1 as f64 + AFTER)
}
/// The one that arrives next, and in how many milliseconds.
pub fn next(h: &Helpers, t: f64) -> Option<(&Dodge, f64)> {
    at(h, t).map(|d| (d, d.t1 as f64 - t)).filter(|x| x.1 > 0.).min_by(|a, b| a.1.total_cmp(&b.1))
}
/// One of the list, as far as the team it comes at knows of it at a moment.
#[derive(Clone, Debug)]
pub struct Known<'a> {
    pub d: &'a Dodge,
    /// Since when.
    pub since: f64,
    /// What they know of its ground: of a shot out of the dark only from where it flew into sight.
    pub lanes: Vec<Lane>,
    /// All of it: only then can they tell when it is there.
    pub whole: bool,
}
impl Known<'_> {
    /// In how many milliseconds it is there.
    pub fn left(&self, t: f64) -> Option<f64> {
        Some(self.d.t1 as f64 - t).filter(|ms| self.whole && *ms > 0.)
    }
    /// Is it over, and does the word on how it went hold? Whether a step out of it was there was judged from `Dodge::t` on, for that team knew of it later there
    /// is no saying. (That there was none stays true.)
    pub fn over(&self, t: f64) -> bool {
        self.whole && self.d.t1 as f64 <= t && (self.since <= self.d.t as f64 + IN_TIME || !matches!(self.d.way, Way::Walk | Way::Spot))
    }
}
/// So much later than the list says, in milliseconds, is as good as then.
const IN_TIME: f64 = 100.;
/// Those of the list their team knows of at `t`. The list itself goes by how near it was, and knows nothing of brush, walls and wards: whoever draws, says or
/// counts anything of it does so from here. `lit`: with the eyes of the team of `h`.
///
/// They know of it if they see its champion (until it goes off), saw them as it went off, or: of a shot, once it flew over ground they see; of any other,
/// once they see all of its ground, or it hit.
pub fn known<'a>(r: &'a Replay, h: &'a Helpers, t: f64, lit: &Lit) -> Vec<Known<'a>> {
    at(h, t).filter_map(|d| one_known(r, h.me, d, t, lit)).collect()
}
/// The same of one of them; None: nothing.
fn one_known<'a>(r: &'a Replay, me: Option<u8>, d: &'a Dodge, t: f64, lit: &Lit) -> Option<Known<'a>> {
    let all = lanes(r, me, d, t);
    let each: Vec<_> = d.shapes.iter().zip(&all).map(|(s, l)| lane_known(r, me, d, *s, l, t, lit)).collect();
    let whole = each.iter().all(Option::is_some);
    let seen: Vec<_> = each.into_iter().flatten().collect();
    // (whole only since the last of them)
    let since = seen.iter().map(|x| x.0).reduce(f64::max)?;
    Some(Known { d, since, lanes: seen.into_iter().map(|x| x.1).collect(), whole })
}
/// Is this one of the coach's notes on skill shots?
pub(crate) fn is_note(m: &Moment) -> bool {
    ["dodge", "dodge_spots"].contains(&m.tool.as_str())
}
/// The notes on skill shots that do not hold, by their place in `notes`: what the list has of the same moment was not `over` for their team at its end,
/// by the same rule as in the picture. One of which the list has nothing stays.
pub fn not_in_time(r: &Replay, h: &Helpers, notes: &[Moment], lit: &Lit) -> Vec<usize> {
    let holds = |d: &Dodge| one_known(r, h.me, d, d.t1.into(), lit).is_some_and(|k| k.over(d.t1.into()));
    let late = |m: &Moment| h.dodge.iter().filter(|d| (d.t, d.t1) == (m.t, m.t1)).any(|d| !holds(d));
    notes.iter().enumerate().filter(|(_, m)| is_note(m) && late(m)).map(|x| x.0).collect()
}
/// Is this champion in sight of the other team?
fn seen(r: &Replay, by: u8, t: f64) -> bool {
    r.champion_body(by, t).is_some_and(|b| b.c.seen.iter().any(|s| f64::from(s.0) <= t && t < f64::from(s.1)))
}
/// Since when the other team knows of one piece of the ground of `d`, and of how much of it.
fn lane_known(r: &Replay, me: Option<u8>, d: &Dodge, (from, to, half): (Point, Point, u16), lane: &Lane, t: f64, lit: &Lit) -> Option<(f64, Lane)> {
    let start = d.t as f64;
    let flies = carrier(r, d, from, to, t);
    let by = d.by.or(flies.map(|p| p.by));
    // when it goes off
    let off = match flies {
        Some(p) => p.t.into(),
        None => by.zip(d.slot).and_then(|(b, s)| goes_off(r, d, b, s)).unwrap_or(start),
    };
    let from_them = flies.is_none_or(|p| own_start(r, p));
    if from_them && by.is_some_and(|b| seen(r, b, t.min(off))) {
        return Some((start, *lane));
    }
    if t < off {
        return None;
    }
    let looks = |step: usize| std::iter::once(off).chain((off as usize / step + 1..).map(move |x| (x * step) as f64).take_while(move |x| *x < t)).chain([t]);
    // (whom it hit knows of it)
    let hit = (d.way != Way::Dodged && t >= d.t1 as f64).then_some(d.t1 as f64);
    let Some(p) = flies else {
        let ground = ground((from, to, half));
        return looks(GLANCE).find(|x| ground.iter().all(|g| lit(*x, *g))).or(hit).map(|x| (x.max(start), *lane));
    };
    let place = |x: f64| on_the_way(r, me, d, p, half, x);
    // (nor before it is there to be seen: the picture has it where the replay does)
    let there = |x: f64| crate::replay::fly(p, x).is_some_and(|f| lit(x, f));
    let x = looks(LOOK).find(|x| there(*x) && surely_lit(p, place(*x), None, *x, lit)).or(hit)?;
    // (from there on, however far back the list has it)
    let (a, b) = (place(x), to.map(f64::from));
    // (whom it hit stops it there, as in `lanes`)
    let until = if d.way == Way::Dodged { t } else { t.min(d.t1.into()) };
    let now = place(until.min(p.end.map_or(t, f64::from)));
    let come = (apart(a, now) / apart(a, b).max(1.)).clamp(0., 1.);
    Some((x.max(start), Lane { from: a, to: b, half: half.into(), come, flies: true }))
}
/// When the last cast of `d` goes off. (Some hit before the replay says so.)
fn goes_off(r: &Replay, d: &Dodge, by: u8, slot: u8) -> Option<f64> {
    let its = r.casts(d.t1.into(), 3000).filter(|c| (c.by, c.slot) == (by, slot) && !c.stopped).max_by_key(|c| c.t)?;
    Some((f64::from(its.t) + f64::from(its.windup)).min(d.t1.into()))
}
/// Places all over a piece of ground, up to its edge.
fn ground((from, to, half): (Point, Point, u16)) -> Vec<At> {
    let (a, b, half) = (from.map(f64::from), to.map(f64::from), f64::from(half));
    let l = Lane { from: a, to: b, half, come: 0., flies: false };
    let Some((e, long)) = l.way() else {
        let ring = (0..8).map(|i| (f64::from(i) * std::f64::consts::FRAC_PI_4).sin_cos()).map(|(s, c)| [a[0] + s * half, a[1] + c * half]);
        return ring.chain([a]).collect();
    };
    let n = (long / 100.).ceil().max(1.) as usize;
    let along = (0..=n).map(|k| long * k as f64 / n as f64);
    along.flat_map(|x| [-1., 0., 1.].map(|s| [a[0] + x * e[0] + s * half * e[1], a[1] + x * e[1] - s * half * e[0]])).collect()
}
/// What flies along that piece of the ground of `d`: the last that left, for the same champion may have shot the same way just before. Unlike [`shot`] also one
/// the list has only from where it thinks it came near.
fn carrier<'a>(r: &'a Replay, d: &Dodge, from: Point, to: Point, t: f64) -> Option<&'a Projectile> {
    let on = |p: &Projectile| {
        let l = Lane { from: p.from.map(f64::from), to: p.to.map(f64::from), half: NEAR, come: 0., flies: true };
        crate::replay::far(p.to, to) <= NEAR && (crate::replay::far(p.from, from) <= NEAR || l.holds(from.map(f64::from), 0.))
    };
    let all = [t, d.t1 as f64].into_iter().filter_map(|t| r.part(t.max(0.) as Ms)).flat_map(|p| r.projectiles(p));
    all.filter(|p| d.by.is_none_or(|b| b == p.by) && p.t <= d.t1 + 50 && p.t + FLOWN_MS > d.t && on(p)).max_by_key(|p| p.t)
}
/// So far off its way, in units, the list may have the place of a shot.
const NEAR: f64 = 5.;
/// Where `p` is at `t`, so that it is level with whom it came at when the list says it is there.
fn on_the_way(r: &Replay, me: Option<u8>, d: &Dodge, p: &Projectile, half: u16, t: f64) -> At {
    let long = crate::replay::far(p.from, p.to).max(1.);
    let flown = |t: f64| p.speed as f64 * (t - p.t as f64).max(0.) / 1000.;
    let there = flown(d.t1 as f64);
    let stood = me.and_then(|m| r.whereabouts(m as Who, d.t1 as f64)).filter(|_| there > 1.);
    let k = stood.and_then(|s| reach(p.from, p.to, half.into(), s)).map_or(1., |(a, b)| there.clamp(a.max(1.), b.max(1.)) / there);
    let on = (k * flown(t) / long).clamp(0., 1.);
    [0, 1].map(|i| f64::from(p.from[i]) + on * f64::from(i32::from(p.to[i]) - i32::from(p.from[i])))
}
/// Milliseconds from one look at a piece of ground to the next.
const GLANCE: usize = 100;
/// A piece of the ground a spell takes: everything within `half` of the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lane {
    pub from: At,
    pub to: At,
    pub half: f64,
    /// 0-1: so far it has come. What lands all at once fills up until it does.
    pub come: f64,
    /// Something flies along it.
    pub flies: bool,
}
/// `me`: at whom `d` came. What hit them stays there, whatever became of it.
pub fn lanes(r: &Replay, me: Option<u8>, d: &Dodge, t: f64) -> Vec<Lane> {
    let stood = me.and_then(|m| r.whereabouts(m as Who, d.t1 as f64));
    let t = if d.way == Way::Dodged { t } else { t.min(d.t1 as f64) };
    let lane = |&(from, to, half): &(Point, Point, u16)| {
        let shot = shot(r, d, from, to, t);
        let long = crate::replay::far(from, to);
        let come = match shot {
            Some(p) => {
                let flown = |t: f64| p.speed as f64 * (t - p.t as f64).max(0.) / 1000.;
                // some get faster or slower on their way, and the replay has only the speed they start with: at `t1` it is where they stood
                let there = flown(d.t1 as f64);
                let k =
                    stood.filter(|_| there > 1.).and_then(|s| reach(from, to, half as f64, s)).map_or(1., |(a, b)| there.clamp(a.max(1.), b.max(1.)) / there);
                // (gone: as far as it came)
                k * flown(p.end.map_or(t, |e| t.min(e as f64))) / long.max(1.)
            }
            None => (t - d.t as f64) / (d.t1 as f64 - d.t as f64).max(1.),
        };
        Lane { from: from.map(f64::from), to: to.map(f64::from), half: half as f64, come: come.clamp(0., 1.), flies: shot.is_some() }
    };
    d.shapes.iter().map(lane).collect()
}
/// The line around all the ground they take together, in straight pieces: what is inside another one has none.
pub fn outline(lanes: &[Lane]) -> Vec<[At; 2]> {
    let mut out = vec![];
    for (i, l) in lanes.iter().enumerate() {
        // (of two alike the later has none)
        let inside = |p: At| lanes.iter().enumerate().any(|(j, o)| j != i && o.holds(p, if j < i { -1. } else { 1. }));
        for [a, b] in l.edges() {
            let n = (apart(a, b) / PIECE).ceil().max(1.) as usize;
            let at = |k: usize| [0, 1].map(|x| a[x] + (b[x] - a[x]) * k as f64 / n as f64);
            let mut from = None;
            for k in 0..n {
                let (p, q) = (at(k), at(k + 1));
                if inside([(p[0] + q[0]) / 2., (p[1] + q[1]) / 2.]) {
                    out.extend(from.take().map(|f| [f, p]));
                } else {
                    from.get_or_insert(p);
                }
            }
            out.extend(from.map(|f| [f, b]));
        }
    }
    out
}
/// A side is cut into pieces no longer than this to see which are inside another one.
const PIECE: f64 = 20.;
fn apart(a: At, b: At) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
impl Lane {
    /// (along, aside) of the way; None: a circle.
    fn way(&self) -> Option<(At, f64)> {
        let long = apart(self.from, self.to);
        (long >= 1.).then(|| ([(self.to[0] - self.from[0]) / long, (self.to[1] - self.from[1]) / long], long))
    }
    /// By more than `deep` units; less than 0: also just outside.
    fn holds(&self, p: At, deep: f64) -> bool {
        let d = [p[0] - self.from[0], p[1] - self.from[1]];
        match self.way() {
            None => d[0].hypot(d[1]) < self.half - deep,
            Some((e, long)) => (deep..long - deep).contains(&(d[0] * e[0] + d[1] * e[1])) && (d[0] * e[1] - d[1] * e[0]).abs() < self.half - deep,
        }
    }
    fn edges(&self) -> Vec<[At; 2]> {
        let corners: Vec<At> = match self.way() {
            None => (0..48).map(|i| (f64::from(i) * std::f64::consts::TAU / 48.).sin_cos()).map(|(s, c)| [self.from[0] + s * self.half, self.from[1] + c * self.half]).collect(),
            Some((e, _)) => [(self.from, 1.), (self.to, 1.), (self.to, -1.), (self.from, -1.)].map(|(p, s)| [p[0] + s * self.half * e[1], p[1] - s * self.half * e[0]]).to_vec(),
        };
        (0..corners.len()).map(|i| [corners[i], corners[(i + 1) % corners.len()]]).collect()
    }
}
/// How far along its way something that wide first touches somebody at `me`, and is level with them; None: it goes by.
fn reach(from: Point, to: Point, half: f64, me: At) -> Option<(f64, f64)> {
    let long = crate::replay::far(from, to);
    let (a, b) = (from.map(f64::from), to.map(f64::from));
    let (e, d) = ([(b[0] - a[0]) / long, (b[1] - a[1]) / long], [me[0] - a[0], me[1] - a[1]]);
    let (along, aside, wide) = (d[0] * e[0] + d[1] * e[1], (d[0] * e[1] - d[1] * e[0]).abs(), half + BODY);
    let first = along - (wide * wide - aside * aside).sqrt();
    // (NaN: too far aside)
    (first <= long && along + wide >= 0.).then_some((first.max(0.), along.clamp(0., long)))
}
/// What flies along that way of `d`, also before it leaves.
fn shot<'a>(r: &'a Replay, d: &Dodge, from: Point, to: Point, t: f64) -> Option<&'a Projectile> {
    let same = |a: Point, b: Point| crate::replay::far(a, b) <= SAME;
    // (one that leaves just after the border of two segments is only in the later one)
    [t, d.t1 as f64]
        .into_iter()
        .filter_map(|t| r.part(t.max(0.) as Ms))
        .flat_map(|p| r.projectiles(p))
        .find(|p| d.by.is_none_or(|b| b == p.by) && p.t <= d.t1 + 50 && p.t + FLOWN_MS > d.t && same(p.from, from) && same(p.to, to))
}
/// What flies along a piece of the ground of `d`, whom it hit at `me` at `t1`, and its speed from there to them, units a second. None: nothing flies, all
/// of it is taken at `t1`.
pub fn flight<'a>(r: &'a Replay, d: &Dodge, (from, to, half): (Point, Point, u16), me: At) -> Option<(&'a Projectile, f64)> {
    let p = shot(r, d, from, to, d.t1 as f64)?;
    let took = d.t1 as f64 - p.t as f64;
    let usual = p.speed as f64;
    // (some get faster or slower on their way, and some leave only as they hit)
    let speed = reach(from, to, half as f64, me).filter(|_| took > 50.).map_or(usual, |(a, b)| (usual * took / 1000.).clamp(a.max(1.), b.max(1.)) / took * 1000.);
    (speed > 0.).then_some((p, speed))
}
/// Whose spell it is, and on which key: as the list says, else as the shot does.
pub fn whose(r: &Replay, d: &Dodge) -> Option<(u8, u8)> {
    d.by.zip(d.slot).or_else(|| d.shapes.iter().find_map(|s| shot(r, d, s.0, s.1, d.t1 as f64)).map(|p| (p.by, p.slot)))
}

/// A shot that flies straight on and hits what is in its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Straight {
    /// Half its width.
    pub half: f64,
    /// Units a second it leaves with, by the game's data. (That in the replay is of all its way where it came to its end: nobody knows that yet)
    pub speed: f64,
    /// Units a second it gains each second, and the speed it ends up with.
    pub gains: Option<(f64, f64)>,
}
impl Straight {
    /// The seconds in which it changes its speed, the units it has flown by then, and the speed from then on.
    fn turns(&self) -> Option<(f64, f64, f64)> {
        let (a, top) = self.gains.filter(|g| g.0 != 0. && g.1 > 0.)?;
        let until = ((top - self.speed) / a).max(0.);
        Some((until, self.speed * until + a / 2. * until * until, top))
    }
    /// Where `p` is at `t`, if nothing stopped it. Not where it is drawn, for the same reason.
    pub fn at(&self, p: &Projectile, t: f64) -> At {
        let s = ((t - p.t as f64) / 1000.).max(0.);
        let far = match (self.turns(), self.gains) {
            (Some((until, there, top)), _) if s > until => there + top * (s - until),
            (Some(_), Some((a, _))) => self.speed * s + a / 2. * s * s,
            _ => self.speed * s,
        };
        let k = (far / crate::replay::far(p.from, p.to).max(1.)).min(1.);
        [0, 1].map(|i| f64::from(p.from[i]) + k * f64::from(i32::from(p.to[i]) - i32::from(p.from[i])))
    }
}
/// Milliseconds until `p` touches somebody who stays at `me`; None: it goes by, or has.
pub fn touches(p: &Projectile, s: Straight, me: At, t: f64) -> Option<f64> {
    if p.speed == 0 || p.from == p.to {
        return None;
    }
    let (first, v) = (reach(p.from, p.to, s.half, me)?.0, s.speed);
    let takes = match (s.turns(), s.gains) {
        (Some((until, there, top)), _) if first >= there => until + (first - there) / top,
        (Some(_), Some((a, _))) => ((v * v + 2. * a * first).max(0.).sqrt() - v) / a,
        _ => first / v,
    };
    Some(takes * 1000. - (t - p.t as f64)).filter(|left| *left > 0.)
}
/// Does the way of that shot alone tell whom it hits and when? The file lists those of which it was measured; others bend, stop, or are only for show.
pub fn sound(h: &Helpers, spell: &str) -> bool {
    h.sound.binary_search(&spell.to_lowercase()).is_ok()
}
/// Does the team whose eyes count see the ground at this place then?
pub type Lit<'a> = dyn Fn(f64, At) -> bool + 'a;
/// A shot that begins further than this from who shot it begins at something else: a shadow, a ball, the end of its way there.
const AWAY: f64 = 250.;
/// The one that always begins behind its champion and comes through them: their own wind-up shows it.
const BEHIND: &str = "threshemissile1";
/// Milliseconds from one look to the next along the way of a shot.
const LOOK: usize = 25;
/// Does a shot begin at who shot it? They may just have blinked, or be about to be there.
fn own_start(r: &Replay, p: &Projectile) -> bool {
    let from = p.from.map(f64::from);
    let near = |i: i32| r.place_of(p.by.into(), (f64::from(p.t) + f64::from(i) * 100.).max(0.)).is_some_and(|a| apart(a, from) <= AWAY);
    p.spell.eq_ignore_ascii_case(BEHIND) || (-3..=3).any(near)
}
/// The same before the eyes of the other team. (Who was in the dark then is not known to have stood there, though they are in sight by now.)
fn seen_start(r: &Replay, p: &Projectile) -> bool {
    seen(r, p.by, p.t.into()) && own_start(r, p)
}
/// When and where the other team first sees a shot whose champion it sees: as it leaves, if that is at the champion, else where it first flies over ground
/// they see. None: not until `t`. `at`: where it is at a time.
pub fn enters(r: &Replay, p: &Projectile, at: &dyn Fn(f64) -> At, t: f64, lit: &Lit) -> Option<(f64, At)> {
    let start = (f64::from(p.t), p.from.map(f64::from));
    if seen_start(r, p) {
        return Some(start);
    }
    if t <= start.0 {
        return lit(t, start.1).then_some(start);
    }
    // (at the same times whenever it left)
    let looks = (p.t as usize / LOOK + 1..).map(|x| (x * LOOK) as f64).take_while(|x| *x < t);
    let looks = std::iter::once(start.0).chain(looks).chain([t]);
    looks.map(|x| (x, at(x))).find(|x| lit(x.0, x.1))
}
/// The same while it is over ground they see at `t`: what is drawn of it.
pub fn seen_from(r: &Replay, p: &Projectile, at: &dyn Fn(f64) -> At, t: f64, lit: &Lit) -> Option<(f64, At)> {
    if t > f64::from(p.t) && !seen_start(r, p) && !lit(t, at(t)) {
        return None;
    }
    enters(r, p, at, t, lit)
}
/// So far apart, in units, the place of a shot by the game's data and by the replay may be: further, and nobody knows where it is.
pub const UNSURE: f64 = 100.;
/// Is a shot that is at `at` over ground they see at `t`, wherever within [`UNSURE`] of that on its way it really is? `other`: where the replay has it.
/// (Not whether the ground is seen just there: the replay's place goes by when it arrives, and must not say when it comes into sight.)
pub fn surely_lit(p: &Projectile, at: At, other: Option<At>, t: f64, lit: &Lit) -> bool {
    let (from, to) = (p.from.map(f64::from), p.to.map(f64::from));
    let (long, on) = (apart(from, to).max(1.), apart(from, at));
    let place = |i: i32| ((on + f64::from(i) * UNSURE / 2.) / long).clamp(0., 1.);
    other.is_none_or(|o| apart(o, at) <= UNSURE) && (-2..=2).map(place).all(|k| lit(t, [0, 1].map(|i| from[i] + k * (to[i] - from[i]))))
}
/// Can a shot be seen by a team that saw the caster as it left and still does, or surely sees the ground under it now? `at`: where it is at a time; `other`: as above.
pub fn in_sight(r: &Replay, p: &Projectile, at: &dyn Fn(f64) -> At, other: Option<At>, t: f64, lit: &Lit) -> bool {
    // (just then: who saw them a moment before knows of the wind-up, but not whether and where to it flies. And still: in the dark nobody knows whether it
    // is stopped on its way, as in the picture, which does not have it there either)
    let sees = |t: f64| r.champion_body(p.by, t).is_some_and(|b| b.c.seen.iter().any(|s| f64::from(s.0) <= t && t < f64::from(s.1)));
    if sees(p.t.into()) && sees(t) { enters(r, p, at, t, lit).is_some() } else { surely_lit(p, at(t), other, t, lit) }
}
/// Any other enemy shot that is about to touch `me`, and in how many milliseconds if they stay where they are. `list`: what was judged beforehand
/// for `me`, left out here. `straight`: None for whatever is not one. `lit`: with the eyes of the team of `me`.
pub fn loose<'a>(r: &'a Replay, list: Option<&Helpers>, me: u8, t: f64, straight: &dyn Fn(&Projectile) -> Option<Straight>, lit: &Lit) -> Option<(&'a Projectile, f64)> {
    let my = r.champions(t).into_iter().find(|c| c.player == me && !c.dead)?;
    let listed = |p: &Projectile| list.is_some_and(|h| at(h, t).any(|d| whose(r, d) == Some((p.by, p.slot))));
    r.shots(t)
        .filter(|x| (x.shot.by < 5) != (me < 5) && !listed(x.shot))
        .filter_map(|x| {
            let s = straight(x.shot)?;
            in_sight(r, x.shot, &|t| s.at(x.shot, t), s.gains.is_none().then_some(x.at), t, lit).then_some((x.shot, touches(x.shot, s, my.at, t)?))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Whose spells the list shows at `t`, and on which key: the drawing of spells leaves their ground to it.
pub fn taken(r: &Replay, h: &Helpers, t: f64, lit: &Lit) -> Vec<(u8, u8)> {
    known(r, h, t, lit).iter().filter_map(|k| whose(r, k.d)).collect()
}
/// Was this of the coach's drawings made from the same list? Then the helper shows it instead.
pub(crate) fn drawn_twice(d: &Draw) -> bool {
    match d.shape {
        Shape::Line { half, .. } => half > 0 && d.tone == Tone::Danger,
        Shape::Ring { .. } => d.text == "stand here",
        Shape::Say => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOOK: Projectile = Projectile { by: 7, slot: 0, t: 1000, from: [0, 0], to: [1000, 0], speed: 1000, end: Some(1900), spell: String::new() };
    fn dodge(t: Ms, t1: Ms, to: Point) -> Dodge {
        Dodge { t, t1, by: Some(7), slot: Some(0), way: Way::Walk, from: [700, 0], to: Some([700, 150]), shapes: vec![([0, 0], to, 70)], detail: String::new() }
    }
    fn game(list: Vec<Dodge>) -> Replay {
        let stands = |at: Point| Champion { places: Places::new(&[at; 301]), ..Default::default() };
        let champions = (0..10).map(|i| stands(if i == 2 { [700, 0] } else { [9000, 9000] })).collect();
        let s = Segment { t0: 0, champions, projectiles: vec![HOOK], ..Default::default() };
        let meta = Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        let line = |half| Draw { t: 0, t1: 9000, shape: Shape::Line { from: [0, 0], to: [9, 9], half }, tone: Tone::Danger, text: String::new() };
        let coach = Coach { draws: vec![line(0), line(70)], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables::default(), Some(&coach), None, &[s])).unwrap();
        assert_eq!(r.draws(None, 5).count(), 2, "without the list the coach's own drawing stays");
        r.push(&with_helpers(
            write(&meta, &Tables::default(), Some(&coach), None, &[])[6..].to_vec(),
            &Helpers { me: Some(2), dodge: list, ..Default::default() },
        ))
        .unwrap();
        r
    }

    #[test]
    fn one_line_around_all_of_them() {
        let lane = |from: At, to: At| Lane { from, to, half: 50., come: 0., flies: false };
        let long = |v: &[Lane]| outline(v).iter().map(|x| apart(x[0], x[1])).sum::<f64>();
        let one = lane([0., 0.], [1000., 0.]);
        assert_eq!((outline(&[one]).len(), long(&[one])), (4, 2200.));
        // the same twice is one; a cross has no line where they meet: 100 of each side of both is gone
        assert_eq!(long(&[one, one]), 2200.);
        let across = lane([500., -500.], [500., 500.]);
        assert!((long(&[one, across]) - (4400. - 400.)).abs() < 1.);
        // a circle, and one inside a lane
        let round = |x: f64, half: f64| Lane { half, ..lane([x, 0.], [x, 0.]) };
        assert!((long(&[round(0., 100.)]) - std::f64::consts::TAU * 100.).abs() < 1.);
        assert_eq!(long(&[one, round(500., 40.)]), 2200.);
    }
    #[test]
    fn a_shot_takes_its_way_as_it_flies() {
        let r = game(vec![dodge(800, 1565, [1000, 0])]);
        let h = r.helpers().unwrap();
        let l = |t: f64| lanes(&r, h.me, &h.dodge[0], t)[0];
        assert!(l(900.).flies && l(900.).come == 0. && l(1500.).come == 0.5 && l(2500.).come == 0.565);
        assert_eq!((at(h, 799.).count(), at(h, 2564.).count(), at(h, 2565.).count()), (0, 1, 0));
        assert_eq!((next(h, 1000.).unwrap().1, next(h, 1565.).is_none()), (565., true));
        assert_eq!((taken(&r, h, 1100., &|_, _| true), taken(&r, h, 5000., &|_, _| true)), (vec![(7, 0)], vec![]));
        assert_eq!(r.draws(None, 5).count(), 1);
    }
    #[test]
    fn one_that_slows_down_is_there_in_time() {
        // 1000 a second would be level with them at 1700; it was at 2000
        let r = game(vec![dodge(800, 2000, [1000, 0])]);
        assert!((lanes(&r, Some(2), &r.helpers().unwrap().dodge[0], 1500.)[0].come - 0.35).abs() < 1e-6);
    }
    #[test]
    fn what_lands_at_once_fills_up() {
        let r = game(vec![dodge(1000, 2000, [0, 0])]);
        let l = lanes(&r, Some(2), &r.helpers().unwrap().dodge[0], 1250.)[0];
        assert_eq!((l.flies, l.come), (false, 0.25));
    }
    #[test]
    fn when_it_touches() {
        let left = |me: At, t: f64| touches(&HOOK, Straight { half: 70., speed: 1000., gains: None }, me, t);
        // 135 before their middle
        assert!((left([700., 0.], 1100.).unwrap() - 465.).abs() < 0.01);
        // slows from 1000 to 400 at 600 a second squared: 565 units take 0.722 s
        let slow = touches(&HOOK, Straight { half: 70., speed: 1000., gains: Some((-600., 400.)) }, [700., 0.], 1000.);
        assert!((slow.unwrap() - 721.9).abs() < 1., "{slow:?}");
        assert_eq!([left([700., 136.], 1100.), left([700., 0.], 1600.), left([1200., 0.], 1100.), left([-200., 0.], 1000.)], [None; 4]);
    }
    #[test]
    fn where_it_is_by_its_own_speed() {
        let at = |gains, t: f64| Straight { half: 70., speed: 1000., gains }.at(&HOOK, t)[0].round();
        assert_eq!([900., 1000., 1500., 2500.].map(|t| at(None, t)), [0., 0., 500., 1000.]);
        // slows down for a second, to 400
        assert_eq!([1500., 2000., 2500.].map(|t| at(Some((-600., 400.)), t)), [425., 700., 900.]);
    }
    #[test]
    fn a_shot_that_is_not_in_the_list() {
        let h = Helpers { sound: vec!["a".into(), "hook".into()], ..Default::default() };
        assert!(sound(&h, "Hook") && !sound(&h, "Smoke"));
        let half = |_: &Projectile| Some(Straight { half: 70., speed: 1000., gains: None });
        let left = |r: &Replay, me: u8, t: f64| loose(r, r.helpers().filter(|h| h.me == Some(me)), me, t, &half, &|_, _| true).map(|x| x.1.round());
        let r = game(vec![]);
        assert_eq!((left(&r, 2, 1100.), left(&r, 3, 1100.), left(&r, 7, 1100.)), (Some(465.), None, None));
        assert!(loose(&r, None, 2, 1100., &|_| None, &|_, _| true).is_none());
        assert!(loose(&r, None, 2, 1100., &half, &|_, _| false).is_none(), "nobody saw who shot it, and it is in the dark");
        assert_eq!(left(&game(vec![dodge(800, 1565, [1000, 0])]), 2, 1100.), None, "the list shows it");
    }
    /// What is known of the hook, or of a circle of 100 around who it comes at, that hits at 1565: since when, from where on, all of it.
    fn told(seen: (Ms, Ms), round: bool, way: Way, t: f64, lit: &Lit) -> Option<(f64, f64, bool)> {
        let mut d = Dodge { way, ..dodge(800, 1565, [1000, 0]) };
        if round {
            (d.shapes, d.slot) = (vec![([700, 0], [700, 0], 100)], Some(1));
        }
        let (r, h) = shoots(d, seen);
        let k = known(&r, &h, t, lit);
        k.first().map(|k| (k.since, k.lanes[0].from[0], k.over(t)))
    }
    /// The hook, whose champion is seen in this span, and the list with `d` alone.
    fn shoots(d: Dodge, seen: (Ms, Ms)) -> (Replay, Helpers) {
        let stands = |i: u8| Champion {
            places: Places::new(&[if i == 7 { [0, 0] } else if i == 2 { [700, 0] } else { [9000, 9000] }; 301]),
            seen: if i == 7 { vec![seen] } else { vec![] },
            ..Default::default()
        };
        let s = Segment { champions: (0..10).map(stands).collect(), projectiles: vec![HOOK], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() }, &Tables::default(), None, None, &[s])).unwrap();
        (r, Helpers { me: Some(2), dodge: vec![d], ..Default::default() })
    }
    #[test]
    fn the_list_is_known_of_whom_they_see_or_saw_shoot() {
        let hook = |seen, t| told(seen, false, Way::Walk, t, &|_, _| false);
        assert_eq!(hook((0, 900), 850.), Some((800., 0., false)), "they wind up");
        assert_eq!([hook((0, 900), 950.), hook((0, 900), 1500.)], [None; 2], "gone before it leaves");
        assert_eq!(hook((900, 1001), 1500.), Some((800., 0., false)), "seen as it left");
        assert_eq!([hook((0, 0), 900.), hook((0, 0), 1500.)], [None; 2]);
        assert_eq!(hook((0, 1001), 1600.), Some((800., 0., true)), "over: a word on it");
        // (whom it hit knows that much)
        let hit = |way| told((0, 0), false, way, 1600., &|_, _| false).map(|k| (k.0, k.2));
        assert_eq!([hit(Way::No), hit(Way::Walk), hit(Way::Dodged)], [Some((1565., true)), Some((1565., false)), None]);
    }
    /// Which of three notes stand, all on one shot: could walk out, no way out, and one of another tool; the list has the shot as `way`.
    fn stand(seen: (Ms, Ms), way: Way, t1: Ms, light: f64) -> [bool; 3] {
        let note = |tool: &str| Moment { t: 800, t1, name: String::new(), detail: String::new(), ask: None, mark: Mark::Bad, tool: tool.into() };
        let notes = ["dodge", "dodge_spots", "review"].map(note);
        let (r, h) = shoots(Dodge { way, ..dodge(800, 1565, [1000, 0]) }, seen);
        let late = not_in_time(&r, &h, &notes, &|_, at| at[0] > light);
        [0, 1, 2].map(|i| !late.contains(&i))
    }
    #[test]
    fn a_note_stands_only_on_a_shot_they_knew_of_in_time() {
        assert_eq!(stand((0, 1001), Way::Walk, 1565, 9000.), [true; 3], "they saw who shot it");
        assert_eq!(stand((0, 0), Way::Walk, 1565, 200.), [false, false, true], "it flew into sight, but later than the list says");
        assert_eq!(stand((0, 0), Way::No, 1565, 200.), [true; 3], "that there was no way out stays true");
        assert_eq!([Way::Walk, Way::Dodged].map(|w| stand((0, 0), w, 1565, 9000.)), [[false, false, true]; 2], "nobody ever saw it");
        assert_eq!(stand((0, 0), Way::No, 1565, 9000.), [true; 3], "but it hit, and there was no way out");
        assert_eq!(stand((0, 0), Way::Walk, 1600, 9000.), [true; 3], "the list has nothing of that moment");
    }
    #[test]
    fn a_shot_out_of_the_dark_is_known_from_where_it_flies_into_sight() {
        let light = |_: f64, at: [f64; 2]| at[0] > 200.;
        let hook = |way, t| told((0, 0), false, way, t, &light);
        assert_eq!(hook(Way::Walk, 1200.), None);
        // all within 100 units of it is in the light from 1325 on, for it flies 1000 units a second
        let (since, from, _) = hook(Way::Walk, 1500.).unwrap();
        assert!((1300. ..1330.).contains(&since) && (from - (since - 1000.)).abs() < 1., "{since} {from}");
        assert!(!hook(Way::Walk, 1600.).unwrap().2, "the list thought they knew earlier: nothing on a step");
        assert!(hook(Way::No, 1600.).unwrap().2 && hook(Way::Dodged, 1600.).unwrap().2);
    }
    #[test]
    fn a_circle_out_of_the_dark_is_known_when_all_of_it_is_seen_or_it_hit() {
        let round = |way, t, x: f64| told((0, 0), true, way, t, &move |_, at| at[0] < x).map(|k| k.0);
        assert_eq!(round(Way::Walk, 1500., 900.), Some(800.));
        assert_eq!(round(Way::Walk, 1500., 750.), None, "a part of it is dark");
        assert_eq!((round(Way::Walk, 1600., 750.), round(Way::Dodged, 1600., 750.)), (Some(1565.), None));
    }
    /// The one who shoots at 1000 is seen in this span, and all ground is dark.
    #[test]
    fn a_shot_in_the_dark_is_known_only_of_somebody_seen_as_it_left_and_now() {
        let told = |seen: (Ms, Ms), light: bool| {
            let mut s = Segment { projectiles: vec![HOOK], champions: vec![Champion { places: Places::new(&[[0, 0]; 301]), ..Default::default() }; 10], ..Default::default() };
            s.champions[7].seen = vec![seen];
            let mut r = Replay::default();
            r.push(&write(&Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() }, &Tables::default(), None, None, &[s])).unwrap();
            in_sight(&r, &HOOK, &|t| [t - 1000., 0.], None, 1500., &|_, _| light)
        };
        assert_eq!([(0, 1501), (1000, 9000)].map(|s| told(s, false)), [true; 2]);
        assert_eq!([(0, 1000), (0, 960), (1100, 9000)].map(|s| told(s, false)), [false; 3], "gone just before, or seen only later");
        assert_eq!([(0, 1001), (900, 1500)].map(|s| told(s, false)), [false; 2], "seen to leave, but gone since");
        assert_eq!([(0, 960), (0, 1001)].map(|s| told(s, true)), [true; 2], "over ground they see");
    }
}
