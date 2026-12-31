//! Grounds that something else than the cast sets off: his attacks, a missile where it comes down, a thing of his that lies there; and spells whose
//! parts say how they hit.
use crate::spells::{ahead, wide, At, Ground, Of, FLASH, LATE, NEAR};
use ovr_player::format::{Cast, Ms, Projectile, PLAYERS, SEGMENT_MS};
use ovr_player::UnitBody;
use ovr_scene::{ranked, Area, Course, Kind, Spell};

/// A part cast up to so many milliseconds after the spell goes off belongs to it, and says its form.
const WITH: f64 = 60.;
/// So much sooner or later than it usually does may he come down who hangs in the air first.
pub const HANGS: f64 = 300.;
/// A unit that goes fewer units than this is not sent anywhere.
const STANDS: f64 = 30.;
/// The blow of an attack comes at most so long after the first damage since it began.
const SWINGS: f64 = 250.;
/// Leaps that follow each other within so many milliseconds are one: up, and then down.
const ONE: Ms = 40;
/// Such a leap begins at most so long after its cast, and is over at most so long after that.
const RISES: Ms = 1600;
const FALLS: Ms = 1600;
/// So long before and after a leap or a shot ends may what comes of its end hurt somebody.
const AT_END: f64 = 150.;
/// Two pieces of a leap go the same way: the cosine of what is between them.
const STRAIGHT: f64 = 0.95;
/// (its middle, how large, when it began to come down, when it hits, slot)
pub type Fallen = (At, f32, f64, f64, u8);

impl<'a> Of<'a> {
    /// The area of `c`: for a spell of several forms that of the part he cast along with it.
    pub fn form(&self, s: &'a Spell, c: &Cast) -> &'a Area {
        self.formed(s, c).map_or(&s.area, |x| &x.area)
    }
    /// That part, if it has several forms.
    pub fn formed(&self, s: &'a Spell, c: &Cast) -> Option<&'a Spell> {
        if s.area.forms.is_empty() {
            return None;
        }
        let (from, to) = (c.t as f64, (c.t + c.windup as Ms) as f64 + WITH);
        let mine = |x: &&Cast| x.by == self.by && x.t as f64 >= from && x.t as f64 <= to && !x.stopped;
        // (two: they may be on two sides of the border of two segments)
        let parts = [from + WITH, to].into_iter().flat_map(|t| self.r.cast_parts(t, c.windup as Ms + 2 * WITH as Ms)).filter(mine);
        let of = |x: &Cast| s.area.forms.iter().any(|f| f.eq_ignore_ascii_case(&x.spell)).then(|| self.spell(&x.spell)).flatten();
        parts.filter_map(of).next()
    }
    /// How large it is where the missile `x` ends: its own number, or that of the spell.
    pub fn bursts<'b>(&self, a: &'b Area, x: &Projectile) -> &'b [f32]
    where
        'a: 'b,
    {
        self.spell(&x.spell).map(|s| &s.area.radius).filter(|r| !r.is_empty()).unwrap_or(&a.radius)
    }
    /// Is it only there when something of his lies on the ground?
    pub fn waits(&self, a: &Area) -> bool {
        a.kind == Kind::Around && a.pet.as_ref().is_some_and(|p| p.alone && p.carriers.is_empty())
    }
    /// What he threw with `c` and that lies there, with its sizes by rank.
    pub fn thrown<'b>(&self, a: &'b Area, c: &Cast, t: f64) -> Option<(UnitBody<'a>, &'b [f32])> {
        let pet = a.pet.as_ref().filter(|_| self.waits(a))?;
        let mine = |b: &UnitBody| {
            let u = b.u;
            u.owner == Some(self.by)
                && u.born >= c.t
                && u.gone.is_none_or(|g| t < g as f64 + FLASH)
                && u.name.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(&pet.name))
        };
        let there = |b: &UnitBody| b.u.gone.is_some_and(|g| g as f64 <= t) || self.sees(b.u.id, t);
        let b = self.r.unit_bodies(t).filter(mine).filter(there).min_by_key(|b| b.u.born)?;
        let far = crate::far(self.place((c.t + c.windup as Ms) as f64)?, b.at(b.u.born as f64));
        let size = pet.sizes.iter().find(|s| far <= s.0 as f64).or(pet.sizes.last()).map_or(&a.radius, |s| &s.1);
        Some((b, size))
    }
    /// A leap that the replay tells in pieces, straight on: from where to where, and when.
    pub fn leaps_on(&self, from: At, mut to: At, t0: f64, mut t1: f64) -> (At, At, f64, f64) {
        let Some(b) = self.r.champion_body(self.by, t1) else { return (from, to, t0, t1) };
        for d in b.c.dashes.iter().filter(|d| !d.2) {
            let (up, down) = (d.0 as f64, d.1 as f64);
            if up <= t0 || down <= t1 || (up - t1).abs() > ONE as f64 {
                continue;
            }
            let Some(next) = self.place(down) else { break };
            let (a, b) = ([to[0] - from[0], to[1] - from[1]], [next[0] - to[0], next[1] - to[1]]);
            if a[0] * b[0] + a[1] * b[1] < STRAIGHT * crate::far(from, to) * crate::far(to, next) {
                break;
            }
            (to, t1) = (next, down);
        }
        (from, to, t0, t1)
    }
    /// The leap that ends in the area of `c`: when it begins, when he is down, and when it hits. None: he does not leap, or uses it again before.
    pub fn comes(&self, a: &Area, c: &Cast) -> Option<(f64, f64, f64)> {
        let first = c.t.saturating_sub(LATE as Ms);
        // (one over the border of two segments may be only in the later one)
        let of = |t: Ms| self.r.champion_body(self.by, t as f64).map_or(&[][..], |b| &b.c.dashes);
        let mut all: Vec<_> = [first, first + RISES + FALLS].into_iter().flat_map(of).filter(|d| !d.2 && d.0 >= first).map(|d| (d.0, d.1)).collect();
        all.sort_unstable();
        let (from, mut down) = *all.first().filter(|d| a.kind == Kind::Around && a.course == Course::Comes && d.0 <= first + RISES)?;
        for d in &all {
            if d.0 <= down + ONE {
                down = down.max(d.1);
            }
        }
        let hits = down as f64 + a.delay.unwrap_or(0.) as f64 * 1000.;
        self.again(c, hits).is_none().then_some((from as f64, down as f64, hits))
    }
    /// The area of [`Of::comes`] at `t`: where he comes down; and with him while he is still in the air after that.
    pub fn below(&self, a: &Area, x: (f64, f64, f64), rank: usize, t: f64) -> Option<Ground> {
        let (from, down, hits) = x;
        let at = if a.delay.is_some() { t.clamp(down, hits + HANGS) } else { self.settled(down, down) };
        (t >= from).then(|| Some(Ground::Round { at: self.place(at)?, radius: ranked(&a.radius, rank)? }))?
    }
    /// The ways of the units that `c` sends off: from where to where, and until when.
    pub fn sent(&self, a: &Area, c: &Cast, t: f64) -> Vec<(At, At, f64)> {
        let (from, ends) = (c.t as f64, c.t as f64 + a.lasts.unwrap_or(0.) as f64 * 1000.);
        let Some(pet) = a.pet.as_ref().filter(|_| a.course == Course::Sent) else { return vec![] };
        let mine = |b: &UnitBody| b.u.owner == Some(self.by) && b.u.name.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(&pet.name));
        let way = |b: UnitBody| {
            let (p, q) = (b.at(from), b.at(ends));
            let there = (0..=((ends - from) / 50.) as usize).map(|i| from + i as f64 * 50.).find(|t| crate::far(b.at(*t), q) < 1.);
            (crate::far(p, q) > STANDS).then_some((p, q, there.unwrap_or(ends)))
        };
        self.r.unit_bodies(from).filter(mine).filter(|b| self.sees(b.u.id, t)).filter_map(way).collect()
    }
    /// The one of his things that came with `c`, where it stood then: to those who do not see it, where he stood himself as he left it there.
    pub fn stood(&self, a: &Area, c: &Cast) -> Option<At> {
        let pet = a.pet.as_ref()?;
        let mine = |b: &UnitBody| {
            b.u.owner == Some(self.by) && b.u.born.abs_diff(c.t) <= NEAR as Ms && b.u.name.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(&pet.name))
        };
        let b = self.r.unit_bodies(c.t as f64 + NEAR).find(mine)?;
        if self.sees(b.u.id, c.t as f64 + NEAR) { Some(b.at(b.u.born as f64)) } else { self.place(c.t as f64) }
    }
    /// When the first attack hits that he strikes from `from` until `ends`.
    fn strikes(&self, from: f64, ends: f64) -> Option<f64> {
        let hit = |x: &ovr_player::format::Attack| x.hit.map(f64::from).filter(|h| x.stopped.is_none() && x.target.is_some() && *h >= from && *h <= ends);
        [from, ends].iter().filter_map(|t| self.r.champion_body(self.by, *t)).flat_map(|b| b.c.attacks.iter().filter_map(hit)).reduce(f64::min)
    }
    /// The attacks that bear the area of `c`, around `t`: its ground, when the arm goes up, and when it hits.
    pub fn blows(&self, a: &Area, c: &Cast, rank: usize, t: f64) -> Vec<(Ground, f64, f64)> {
        let (from, ends) = (c.t as f64, c.t as f64 + a.lasts.unwrap_or(0.) as f64 * 1000.);
        let Some(size) = ranked(if matches!(a.kind, Kind::Cone | Kind::Line) { &a.range } else { &a.radius }, rank) else { return vec![] };
        let slice = |me: At, turn: f32, angle: f32| Ground::Slice { at: me, radius: size, turn, angle: angle.to_radians() };
        let mut all: Vec<(Ground, f64, f64)> = vec![];
        let root = self.spell(&c.spell).map_or("", |s| &s.root);
        let mine = |n: &str| !root.is_empty() && self.spell(n).is_some_and(|s| s.root == root);
        // the cast is itself the first of them, where he looks; its damage may come a tick before the time the cast tells
        let go = from + c.windup as f64;
        let first = |h: &&ovr_player::format::Dealt| h.to < PLAYERS as u32 && h.spell.as_deref().is_some_and(mine) && self.sees(h.to, h.t as f64);
        let go = self.r.dealt(self.by, (go - 2. * LATE).max(from), go).find(first).map_or(go, |h| h.t as f64);
        if let Some(angle) = a.angle.filter(|_| a.kind == Kind::Cone && c.windup > 0 && !c.stopped && t >= from && t < go + FLASH) {
            let at = t.min(go);
            all.extend(self.place(at).zip(self.looks(at)).map(|(me, look)| (slice(me, look as f32, angle), from, go)));
        }
        let only = if a.course == Course::Strikes { self.strikes(from, ends) } else { None };
        // (the replay's hit of an attack is the first damage of any kind after it began: a burn may come before the blow itself)
        let real = |who, up: f64, hit: f64| {
            let of = |h: &&ovr_player::format::Dealt| h.to == who && h.t as f64 >= up && h.spell.as_deref().is_some_and(mine) && self.sees(who, h.t as f64);
            self.r.dealt(self.by, up, hit + SWINGS).find(of).map_or(hit, |h| h.t as f64)
        };
        // (one over the border of two segments may be only in the earlier one)
        for at in [t, t - FLASH].into_iter().filter(|x| *x >= 0.) {
            let Some(b) = self.r.champion_body(self.by, at) else { continue };
            for x in b.c.attacks.iter().filter(|x| x.stopped.is_none()) {
                let (Some(who), Some(hit), up) = (x.target, x.hit.map(f64::from), x.t as f64) else { continue };
                if hit < from || hit > ends || only.is_some_and(|o| o != hit) {
                    continue;
                }
                let hit = real(who, up, hit);
                if t < up - NEAR || t >= hit + FLASH || all.iter().any(|y| y.1 == up) {
                    continue;
                }
                let (Some(me), Some(it)) = (self.place(t.min(hit)), self.whom(who, t.min(hit - 1.))) else { continue };
                let g = match (a.kind, a.angle, ranked(&a.half, rank)) {
                    (Kind::Cone, Some(angle), _) => slice(me, (it[0] - me[0]).atan2(it[1] - me[1]) as f32, angle),
                    (Kind::Line, _, Some(half)) => Ground::Lane { from: me, to: ahead(me, it, size as f64), half },
                    _ => Ground::Round { at: it, radius: size },
                };
                all.push((g, up, hit));
            }
        }
        all
    }
    /// Some ends hit only when something else is so: he runs into a wall, or a thing of his that lands there strikes with him. The replay does not say
    /// that, only the damage does: when `c` hurt a champion within `radius` of `at`, from the beginning of `when` to its end, whom its way `way` does
    /// not reach. (He stops at whom he runs into, wherever he was going.)
    pub fn proven(&self, c: &Cast, way: Option<&Ground>, at: impl Fn(f64) -> Option<At>, radius: f32, when: (f64, f64)) -> Option<(Ground, f64)> {
        let root = self.spell(&c.spell).map(|s| s.root.as_str()).filter(|r| !r.is_empty())?;
        let mine = |h: &&ovr_player::format::Dealt| h.to < PLAYERS as u32 && h.spell.as_deref().and_then(|n| self.spell(n)).is_some_and(|s| s.root == root);
        self.r.dealt(self.by, (when.0 - AT_END).max(c.t as f64), when.1 + AT_END).filter(mine).find_map(|h| {
            let (t, g) = (h.t as f64, Ground::Round { at: at(h.t as f64)?, radius });
            let it = self.r.place_of(h.to, t).filter(|_| self.sees(h.to, t))?;
            (g.outside(it) <= wide(h.to) && way.is_none_or(|w| w.outside(it) > wide(h.to))).then_some((g, t))
        })
    }
    /// Where the missile came down that he sent off after `c`, and when, if that was before `t`.
    pub fn fell(&self, a: &Area, c: &Cast, t: f64) -> Option<(At, f64)> {
        let pet = a.pet.as_ref().filter(|_| a.course == Course::Fell)?;
        let is = |n: &str| pet.carriers.iter().any(|x| x.eq_ignore_ascii_case(n));
        let root = pet.carriers.iter().find_map(|x| self.spell(x)).map(|s| s.root.as_str()).filter(|r| !r.is_empty())?;
        let sends = |n: &&'a Cast| n.t >= c.t && n.t as f64 <= t && !n.stopped && self.spell(&n.spell).is_some_and(|s| s.root == root);
        let casts = self.long_casts(t);
        let m = casts.into_iter().filter(sends).find_map(|n| self.launched(n, root).into_iter().find(|x| is(&x.0.spell)))?.0;
        let end = m.end.map(f64::from).filter(|e| *e <= t + NEAR)?;
        Some((crate::spells::burst_at(m), end))
    }
    /// What hits around the place where it comes down or lies, around `t`: his missiles of that kind, and his traps that somebody set off.
    pub fn fallen(&self, t: f64, of: impl Fn(&Spell) -> bool) -> Vec<Fallen> {
        let mut v = vec![];
        for s in self.spells().iter().filter(|s| matches!(s.area.course, Course::Lands | Course::Trap) && of(s)) {
            let rank = |slot: u8| self.r.rank(self.by, slot, t as Ms).map_or(1, |n| n as usize);
            if s.area.course == Course::Lands {
                // (gone from the replay the moment it is there)
                for x in [t, t - FLASH].into_iter().filter(|x| *x >= 0.).flat_map(|t| self.r.shots(t)).map(|x| x.shot) {
                    let seen = || self.comes_from(x, t).is_some();
                    let hits = x.end.map(f64::from).filter(|e| t < e + FLASH && x.by == self.by && x.t as f64 <= t && x.spell.eq_ignore_ascii_case(&s.name) && seen());
                    let slot = s.slot.unwrap_or(x.slot);
                    if let (Some(hits), Some(radius)) = (hits, ranked(&s.area.radius, rank(slot))) {
                        let new: Fallen = (x.to.map(f64::from), radius, x.t as f64, hits, slot);
                        if !v.contains(&new) {
                            v.push(new);
                        }
                    }
                }
                continue;
            }
            let Some(pet) = &s.area.pet else { continue };
            let slot = s.slot.unwrap_or(0);
            let gone = |b: &UnitBody| {
                let u = b.u;
                let g = u.gone.map(f64::from).filter(|g| *g <= t + NEAR && t < g + FLASH);
                g.filter(|_| u.owner == Some(self.by) && u.name.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(&pet.name)))
            };
            for (b, g) in self.r.unit_bodies(t).filter_map(|b| gone(&b).map(|g| (b, g))) {
                let Some(radius) = ranked(&pet.radius, rank(slot)) else { continue };
                let at = b.at(g - 1.);
                // (it may also have run out, or been cleared: then nobody is hurt)
                let hurt = |h: &ovr_player::format::Dealt| {
                    h.to < PLAYERS as u32
                        && h.spell.as_deref().and_then(|n| self.spell(n)).is_some_and(|x| x.root == s.root)
                        && self.sees(h.to, h.t as f64)
                        && self.r.place_of(h.to, h.t as f64).is_some_and(|p| crate::far(p, at) <= radius as f64 + 2. * NEAR)
                };
                if self.r.dealt(self.by, g - NEAR, g + 2. * NEAR).any(hurt) {
                    v.push((at, radius, g, g, slot));
                }
            }
        }
        v
    }
    /// For what goes off around him as the cast begins: if he blinks just then, the time he is there, or `t` if that is later. (A jump is told at the first of
    /// his places after it, and they are a tenth of a second apart.)
    pub fn settled(&self, go: f64, t: f64) -> f64 {
        if t >= go + NEAR {
            return t;
        }
        let there = [go, go + NEAR].iter().find_map(|x| {
            let began = (*x as Ms / SEGMENT_MS * SEGMENT_MS) as f64;
            self.r.champion_body(self.by, *x)?.c.jumps.iter().map(|j| began + *j as f64 * 100.).find(|j| (go..=go + NEAR).contains(j))
        });
        there.map_or(t, |j| j.max(t))
    }
}
