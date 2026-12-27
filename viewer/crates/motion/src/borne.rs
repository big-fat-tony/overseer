//! Grounds that something else than the cast sets off: his attacks, a missile where it comes down, a thing of his that lies there; and spells whose
//! parts say how they hit.
use crate::spells::{At, Ground, Of, FLASH, NEAR};
use ovr_player::format::{Cast, Ms, Projectile, PLAYERS, SEGMENT_MS};
use ovr_player::UnitBody;
use ovr_scene::{ranked, Area, Course, Kind, Spell};

/// A part cast up to so many milliseconds after the spell goes off belongs to it, and says its form.
const WITH: f64 = 60.;
/// (its middle, how large, when it began to come down, when it hits, slot)
pub type Fallen = (At, f32, f64, f64, u8);

impl<'a> Of<'a> {
    /// The area of `c`: for a spell of several forms that of the part he cast along with it.
    pub fn form(&self, s: &'a Spell, c: &Cast) -> &'a Area {
        if s.area.forms.is_empty() {
            return &s.area;
        }
        let (from, to) = (c.t as f64, (c.t + c.windup as Ms) as f64 + WITH);
        let mine = |x: &&Cast| x.by == self.by && x.t as f64 >= from && x.t as f64 <= to && !x.stopped;
        // (two: they may be on two sides of the border of two segments)
        let parts = [from + WITH, to].into_iter().flat_map(|t| self.r.cast_parts(t, c.windup as Ms + 2 * WITH as Ms)).filter(mine);
        let of = |x: &Cast| s.area.forms.iter().any(|f| f.eq_ignore_ascii_case(&x.spell)).then(|| self.spell(&x.spell)).flatten();
        parts.filter_map(of).next().map_or(&s.area, |x| &x.area)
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
        let b = self.r.unit_bodies(t).filter(mine).min_by_key(|b| b.u.born)?;
        let far = crate::far(self.place((c.t + c.windup as Ms) as f64)?, b.at(b.u.born as f64));
        let size = pet.sizes.iter().find(|s| far <= s.0 as f64).or(pet.sizes.last()).map_or(&a.radius, |s| &s.1);
        Some((b, size))
    }
    /// The attacks that bear the area of `c`, around `t`: its ground, when the arm goes up, and when it hits.
    pub fn blows(&self, a: &Area, c: &Cast, rank: usize, t: f64) -> Vec<(Ground, f64, f64)> {
        let (from, ends) = (c.t as f64, c.t as f64 + a.lasts.unwrap_or(0.) as f64 * 1000.);
        let Some(size) = ranked(if a.kind == Kind::Cone { &a.range } else { &a.radius }, rank) else { return vec![] };
        let slice = |me: At, turn: f32, angle: f32| Ground::Slice { at: me, radius: size, turn, angle: angle.to_radians() };
        let mut all: Vec<(Ground, f64, f64)> = vec![];
        // the cast is itself the first of them, where he looks
        let go = from + c.windup as f64;
        if let Some(angle) = a.angle.filter(|_| a.kind == Kind::Cone && c.windup > 0 && !c.stopped && t >= from && t < go + FLASH) {
            let at = t.min(go);
            all.extend(self.place(at).zip(self.looks(at)).map(|(me, look)| (slice(me, look as f32, angle), from, go)));
        }
        // (one over the border of two segments may be only in the earlier one)
        for at in [t, t - FLASH].into_iter().filter(|x| *x >= 0.) {
            let Some(b) = self.r.champion_body(self.by, at) else { continue };
            for x in b.c.attacks.iter().filter(|x| x.stopped.is_none()) {
                let (Some(who), Some(hit), up) = (x.target, x.hit.map(f64::from), x.t as f64) else { continue };
                if hit < from || hit > ends || t < up - NEAR || t >= hit + FLASH || all.iter().any(|y| y.1 == up) {
                    continue;
                }
                let (Some(me), Some(it)) = (self.place(t.min(hit)), self.r.place_of(who, t.min(hit - 1.))) else { continue };
                let g = match a.angle.filter(|_| a.kind == Kind::Cone) {
                    Some(angle) => slice(me, (it[0] - me[0]).atan2(it[1] - me[1]) as f32, angle),
                    None => Ground::Round { at: it, radius: size },
                };
                all.push((g, up, hit));
            }
        }
        all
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
                    let hits = x.end.map(f64::from).filter(|e| t < e + FLASH && x.by == self.by && x.t as f64 <= t && x.spell.eq_ignore_ascii_case(&s.name));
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
