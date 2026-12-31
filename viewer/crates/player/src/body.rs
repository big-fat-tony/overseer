//! What a body needs to be shown moving: places, steps and turns at any moment, attacks and casts around it. For the 3D view.
use crate::replay::{far, held, on_foot, on_legs, place, ChampionRows, Part, UnitRows};
use crate::Replay;
use ovr_format::*;

/// A champion in the piece of the game around a moment.
#[derive(Clone, Copy)]
pub struct ChampionBody<'a> {
    pub player: u8,
    pub c: &'a Champion,
    part: &'a Part,
    r: &'a ChampionRows,
    /// Its deaths in the whole game: (death, back).
    pub dead: &'a [(Ms, Option<Ms>)],
    /// How long its body walks on after a death.
    pub(crate) walks_on: Ms,
    /// It got up again after its last death: from, to.
    pub(crate) risen: Option<(Ms, Ms)>,
}
impl<'a> ChampionBody<'a> {
    fn step(&self, t: f64) -> (usize, f64) {
        let s = ((t - self.part.s.t0 as f64) / PLACE_MS as f64).max(0.);
        let i = (s as usize).min(self.r.places.len().saturating_sub(1));
        (i, (s - i as f64).min(1.))
    }
    /// The most health it got back at once between the two moments, in this part of the game.
    pub fn healed(&self, from: Ms, to: Ms) -> i32 {
        self.r.hp.windows(2).filter(|w| from <= w[1].0 && w[1].0 <= to).map(|w| w[1].1 - w[0].1).max().unwrap_or(0)
    }
    /// Has it lost health between the two moments, in this part of the game?
    pub fn hurt(&self, from: Ms, to: Ms) -> bool {
        self.r.hp.windows(2).any(|w| from <= w[1].0 && w[1].0 <= to && w[1].1 < w[0].1)
    }
    /// Since when its body lies there; None: it does not.
    pub fn fell(&self, t: Ms) -> Option<Ms> {
        let d = self.dead.iter().rev().find(|d| d.0 <= t).filter(|d| d.1.is_none_or(|b| t < b))?.0;
        match self.risen.filter(|r| r.0 >= d) {
            Some((up, _)) if t < up => Some(d),
            Some((_, down)) => (down <= t).then_some(down),
            None => Some(d + self.walks_on).filter(|f| *f <= t),
        }
    }
    /// Dead, but up again and fighting.
    pub fn risen(&self, t: Ms) -> bool {
        self.risen.is_some_and(|r| r.0 <= t && t < r.1)
    }
    pub fn at(&self, t: f64) -> Option<[f64; 2]> {
        place(self.c, &self.r.places, t - self.part.s.t0 as f64).map(|p| p.0)
    }
    /// Units walked since the game began, and units a second now; a jump is not walking.
    pub fn walked(&self, t: f64) -> (f64, f64) {
        let (i, k) = self.step(t);
        let w = &self.r.walked;
        match (w.get(i), w.get(i + 1)) {
            (Some(a), Some(b)) => (a + k * (b - a), (b - a) * 1000. / PLACE_MS as f64),
            (Some(a), None) => (*a, 0.),
            _ => (0., 0.),
        }
    }
    /// Whether it took a step between two times, faster than `speed`; only in this piece of the game.
    pub fn stepped(&self, from: f64, to: f64, speed: f64) -> bool {
        let step = |t: f64| ((t - self.part.s.t0 as f64) / PLACE_MS as f64).max(0.) as usize;
        let (a, z) = (step(from) + 1, (step(to) + 2).min(self.r.walked.len()));
        a < z && self.r.walked[a..z].windows(2).any(|w| (w[1] - w[0]) * 1000. / PLACE_MS as f64 > speed)
    }
    /// Where it turns to: (when, tenths of a degree from north to the east), by time.
    pub fn look(&self) -> &'a [(Ms, i32)] {
        &self.r.look
    }
    /// Attack speed as a multiple of the one it began with.
    pub fn attack_speed(&self, t: Ms) -> Option<f64> {
        held(&self.r.attack_speed, t).map(|x| x as f64 / 100.)
    }
    pub fn casts(&self) -> impl Iterator<Item = &'a Cast> {
        let me = self.player;
        self.part.s.casts.iter().filter(move |c| c.by == me && c.slot < SLOT_PART)
    }
}
/// One blow or shot of a unit or a building, as far as the replay says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    /// None: the replay says nothing of its start. It does for every shot of a turret, but only for the first of several blows of a minion.
    pub start: Option<Ms>,
    /// The shot left; None: struck by hand, not known, or stopped before.
    pub fired: Option<Ms>,
    /// `Attack::slot`
    pub slot: Option<u8>,
    pub target: Who,
    /// None: it did no damage.
    pub hit: Option<Ms>,
}
/// When the shot of a turret or of one of [`by_file`] leaves in pictures of the game: `cast` seconds after its attack began, as its file says, and not only
/// when the replay has it (`fired`). It is drawn to hit as much sooner; the health falls when the replay says. All in milliseconds but `cast`.
pub fn shot_leaves(began: f64, fired: f64, cast: f32) -> f64 {
    fired.min(began + f64::from(cast) * 1000.)
}
/// The units whose shots leave when their file says. Of the others no picture shows it.
pub fn by_file(kind: UnitKind) -> bool {
    kind == UnitKind::Caster
}
/// Longer than this nothing is on its way.
const LATE: Ms = 2500;
/// Starts and hits put together: a start has the first hit on its target after it that no other start has. By time.
pub(crate) fn swings(starts: &[(Ms, Who)], slots: &[u8], windups: &[u16], hits: &[(Ms, Who)]) -> Vec<Swing> {
    let mut taken = vec![false; hits.len()];
    let shoots = windups.iter().any(|w| *w > 0);
    let mut out = Vec::with_capacity(starts.len() + hits.len());
    for (i, (t, target)) in starts.iter().enumerate() {
        let fired = windups.get(i).filter(|w| **w > 0).map(|w| t + *w as Ms);
        // (a shot may still fly when the next one begins; a hit in the first moment is from before)
        let from = hits.partition_point(|h| h.0 <= t + 20);
        // (who shoots, and whose shot never left, hit nobody: it turned to another before)
        let stopped = shoots && fired.is_none();
        let mine = (from..hits.len()).take_while(|k| hits[*k].0 < t + LATE).find(|k| hits[*k].1 == *target && !taken[*k] && !stopped);
        if let Some(k) = mine {
            taken[k] = true;
        }
        out.push(Swing { start: Some(*t), fired, slot: slots.get(i).copied(), target: *target, hit: mine.map(|k| hits[k].0) });
    }
    out.extend(hits.iter().zip(&taken).filter(|h| !h.1).map(|(h, _)| Swing { start: None, fired: None, slot: None, target: h.1, hit: Some(h.0) }));
    out.sort_by_key(|s| s.hit.or(s.start));
    out
}

/// A unit in the piece of the game around a moment, alive or not longer than BODY_MS dead.
#[derive(Clone, Copy)]
pub struct UnitBody<'a> {
    pub u: &'a Unit,
    r: &'a UnitRows,
}
impl<'a> UnitBody<'a> {
    fn leg(&self, t: f64) -> usize {
        self.u.legs.partition_point(|l| l.t as f64 <= t).saturating_sub(1)
    }
    pub fn at(&self, t: f64) -> [f64; 2] {
        on_legs(&self.u.legs, t)
    }
    /// Units walked since it was born, and units a second now.
    pub fn walked(&self, t: f64) -> (f64, f64) {
        let i = self.leg(t);
        let Some(l) = self.u.legs.get(i).filter(|l| !l.dash) else { return (0., 0.) };
        let (a, b) = (on_foot(l, t), on_foot(l, t + 10.));
        (self.r.walked[i] + a, if b > a { l.speed as f64 } else { 0. })
    }
    /// Whether it was told where to go between two times.
    pub fn turned(&self, from: f64, to: f64) -> bool {
        self.leg(from) != self.leg(to)
    }
    /// The way it goes, or went last, as (east, north), and when that was; None: it never took a step here.
    pub fn way(&self, t: f64) -> Option<([f64; 2], f64)> {
        self.u.legs[..=self.leg(t)].iter().rev().find_map(|l| {
            let mut left = on_foot(l, t);
            let mut last = None;
            for w in l.path.windows(2) {
                let n = far(w[0], w[1]);
                if n > 0. {
                    last = Some([(w[1][0] - w[0][0]) as f64 / n, (w[1][1] - w[0][1]) as f64 / n]);
                }
                if left <= n && last.is_some() {
                    break;
                }
                left -= n;
            }
            let long: f64 = l.path.windows(2).map(|w| far(w[0], w[1])).sum();
            let there = l.t as f64 + if l.speed > 0 { long / l.speed as f64 * 1000. } else { 0. };
            last.map(|d| (d, there.min(t)))
        })
    }
    /// Its blows: when each did its damage, and to whom.
    pub fn strikes(&self) -> &'a [(Ms, Who)] {
        &self.r.strikes
    }
    /// The same with their starts, and those that did no damage.
    pub fn swings(&self) -> &'a [Swing] {
        &self.r.swings
    }
}
/// How far a recall or teleport is, 0 to 1. One that is broken off would have taken 8 seconds.
pub fn recalled(&(from, to, done, _): &(Ms, Ms, bool, bool), t: f64) -> f64 {
    let long = (to - from).max(1);
    let whole = if done { long } else { long.max(8000) };
    ((t - from as f64) / whole as f64).clamp(0., 1.)
}
/// For how many milliseconds a champion's body walks on after its death, until it bursts.
fn walks_on(champion: &str) -> Ms {
    if champion.eq_ignore_ascii_case("kogmaw") {
        4000
    } else {
        0
    }
}
/// The form of one who got up again after his death, and the most milliseconds he lies before.
const RISEN: (&str, Ms) = ("sionpassivezombie", 3000);

impl Replay {
    pub fn champion_body(&self, h: u8, t: f64) -> Option<ChampionBody<'_>> {
        let part = self.part(t.max(0.) as Ms)?;
        let (c, r) = (part.s.champions.get(h as usize)?, &part.champions[h as usize]);
        let dead = self.tables.as_ref().and_then(|x| x.t.players.get(h as usize)).map_or(&[][..], |p| &p.dead);
        let walks_on = self.meta().and_then(|m| m.players.get(h as usize)).map_or(0, |p| walks_on(&p.champion));
        let risen = dead.iter().rev().find(|d| d.0 as f64 <= t).and_then(|d| self.risen(h, d.0));
        (!r.places.is_empty()).then_some(ChampionBody { player: h, c, part, r, dead, walks_on, risen })
    }
    fn risen(&self, h: u8, death: Ms) -> Option<(Ms, Ms)> {
        let of = |t: Ms| self.champion_part(h, t)?.forms.iter().find(|f| f.2 == RISEN.0 && (death..death + RISEN.1).contains(&f.0)).map(|f| (f.0, f.1));
        of(death).or_else(|| of(death + RISEN.1))
    }
    /// How fast a champion walked in the tenth of a second number `n` of the game; None: not loaded.
    pub fn step_speed(&self, h: u8, n: u32) -> Option<f64> {
        let part = self.part(n * PLACE_MS)?;
        let w = &part.champions.get(h as usize)?.walked;
        let i = (n - part.s.t0 / PLACE_MS) as usize;
        Some((w.get(i + 1)? - w.get(i)?) * 1000. / PLACE_MS as f64)
    }
    pub fn unit_bodies(&self, t: f64) -> impl Iterator<Item = UnitBody<'_>> {
        let ms = t.max(0.) as Ms;
        let there = move |u: &Unit| u.born <= ms && u.gone.is_none_or(|g| ms < g + BODY_MS);
        self.part(ms).into_iter().flat_map(move |p| p.s.units.iter().zip(&p.bodies).filter(move |x| there(x.0)).map(|(u, r)| UnitBody { u, r }))
    }
    pub fn unit_body(&self, id: Who, t: f64) -> Option<UnitBody<'_>> {
        let p = self.part(t.max(0.) as Ms)?;
        let i = *p.unit.get(&id)?;
        Some(UnitBody { u: &p.s.units[i], r: &p.bodies[i] })
    }
    /// Where a champion, a unit or a building is.
    pub fn place_of(&self, who: Who, t: f64) -> Option<[f64; 2]> {
        if who < PLAYERS as Who {
            return self.champion_body(who as u8, t)?.at(t);
        }
        if let Some(u) = self.unit_body(who, t) {
            return Some(u.at(t));
        }
        let b = self.tables()?.buildings.iter().find(|b| b.id == who)?;
        Some(b.at.map(f64::from))
    }
    /// A building's shots: when each hit, and whom. `i`: its number in `Tables::buildings`.
    pub fn building_strikes(&self, i: usize) -> &[(Ms, Who)] {
        self.tables.as_ref().and_then(|t| t.strikes.get(i)).map_or(&[], |s| s)
    }
    pub fn building_swings(&self, i: usize) -> &[Swing] {
        self.tables.as_ref().and_then(|t| t.swings.get(i)).map_or(&[], |s| s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starts_find_their_hits() {
        // two shots in the air at once, a third at one who is gone, and a blow whose start nobody told
        let v = swings(&[(1000, 7), (1800, 7), (5000, 8)], &[64, 65, 64], &[267, 300, 0], &[(1010, 7), (2000, 7), (2700, 7)]);
        let s = |start, slot, target, hit| Swing {
            start,
            fired: start.and_then(|s| Some(s + *[(1000, 267), (1800, 300)].iter().find(|x| x.0 == s).map(|x| &x.1)?)),
            slot,
            target,
            hit,
        };
        assert_eq!(
            v,
            [s(None, None, 7, Some(1010)), s(Some(1000), Some(64), 7, Some(2000)), s(Some(1800), Some(65), 7, Some(2700)), s(Some(5000), Some(64), 8, None)]
        );
    }
}
