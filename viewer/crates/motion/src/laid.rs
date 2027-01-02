//! Looks that are not over with the cast: laid in pieces over the ground a spell covers, each where it was put and as old as it is, and what is held on
//! its caster for as long as its record says. Both by names of their own in a champion's file: the spell's with [`LAID`] or [`HELD`].
use crate::course::PAID;
use crate::effects::{on, seed, Strong, FOE};
use crate::far;
use crate::fog::seen;
use crate::spells::{cut, rank, side, Of, BACK};
use crate::Options;
use ovr_player::format::{Cast, Ms, Projectile, BODY_MS, PLAYERS, SLOT_OTHER};
use ovr_scene::effects::{Effects, On, Played, Use};
use ovr_scene::stage::Stage;
use ovr_scene::{name_hash, Course, Kind};

/// After the name of a spell: one piece of what it lays. [`Use::start`]: for how many seconds it goes on laying, where its ground does not say it.
pub const LAID: &str = "/laid";
/// After the name of a spell: what its caster wears for [`Use::start`] seconds.
pub const HELD: &str = "/held";
/// After the name of a missile: what stays where it arrived, for [`Use::start`] seconds or until it hurts somebody.
pub const LEFT: &str = "/left";
/// After the name of a missile: what lies where it will set out from, as Thresh's souls before they are picked up. It comes from somebody of the others who fell
/// near there.
pub const LIES: &str = "/lies";
/// After the name of a missile: what comes up around the place its caster set it out from, [`Use::start`] seconds after that. [`Use::at`]: where, with z the
/// way the missile flies.
pub const AROUND: &str = "/around";
/// So far from who is hurt, in units, what hurt them lay at most.
const BESIDE: f64 = 250.;
/// What comes from who fell lies so far from them at most, in units, and nobody picks it up sooner than so many milliseconds after they did (435 of the 441 picked up in 71 games).
const FROM_FALLEN: f64 = 170.;
const LANDS: Ms = 1190;
/// And then it lies there for so long at most.
const STAYS: Ms = 8000;
/// Nothing is held longer, in milliseconds.
const LONGEST: f64 = 30_000.;
/// So many milliseconds between two pieces: of who walks, of who rushes (measured in pictures of the game), and of what falls into a circle.
const WALKS: f64 = 300.;
const RUSHES: f64 = 250.;
const FALLS: f64 = 100.;
/// A piece is gone so many milliseconds after its ground.
const GOES: f64 = 400.;

type At = [f64; 2];
/// A piece: which, where, since when, until when, which way.
type Piece = (u32, At, f64, f64, [f32; 2]);

/// The look of `name` to one of `ours` or of the others.
fn of<'a>(e: &'a Effects, name: &str, ours: bool) -> &'a [Use] {
    let foe = if ours { &[][..] } else { e.of(name_hash(&format!("{name}{FOE}")), On::Marks) };
    if foe.is_empty() {
        e.of(name_hash(name), On::Marks)
    } else {
        foe
    }
}
/// A number from 0 to 1 that is always the same for the same piece.
fn chance(seed: u32) -> f64 {
    let x = (seed ^ seed >> 15).wrapping_mul(0x2c1b_3c6d);
    let x = (x ^ x >> 12).wrapping_mul(0x297a_2d39);
    (x ^ x >> 15) as f64 / u32::MAX as f64
}
impl<'a> Of<'a> {
    /// The pieces of the ground of `c` that are there at `t`. `goes_on`: seconds.
    fn pieces(&self, o: &Options, c: &Cast, t: f64, goes_on: f32) -> Vec<Piece> {
        let Some(a) = self.spell(&c.spell).map(|s| self.form(s, c)) else { return vec![] };
        let on_way = |from: f64, to: f64, step: f64, lasts: f64| {
            let first = ((t - lasts - GOES - from) / step).ceil().max(0.) as u32;
            let last = ((to.min(t) - from) / step).floor();
            let all = if last < 0. { 0..0 } else { first..last as u32 + 1 };
            let one = |i: u32| {
                let x = from + i as f64 * step;
                let sees = |x: f64| seen(self.r, o, self.by.into(), x);
                // (which way he goes there; the last one before he is out of sight: which way he came)
                let after = (x + 100.).min(t.max(x));
                let (from, to) = if sees(after) { (x, after) } else { (x - 100., x) };
                let (p, a, b) = (self.place(x)?, self.place(from)?, self.place(to)?);
                let way = if far(a, b) > 1. { [(b[0] - a[0]) as f32, (b[1] - a[1]) as f32] } else { [0., 1.] };
                sees(x).then_some((i, p, x, x + lasts, way))
            };
            all.filter_map(one).collect::<Vec<_>>()
        };
        match (a.course, a.kind, a.lasts) {
            (Course::Walked, _, Some(lasts)) if self.lays(a, c) => {
                let from = c.t as f64;
                let dead = self.r.champion_body(self.by, t).and_then(|b| b.dead.iter().map(|d| d.0).find(|d| *d >= c.t)).map_or(t, f64::from);
                let mut all = on_way(from, self.again(c, t).unwrap_or(t).min(dead), WALKS, lasts as f64 * 1000.);
                // (whether this cast puts it on or out, the replay tells by the mana a moment later: who does not see them then is not told)
                if !seen(self.r, o, self.by.into(), t.min(from + PAID[1])) {
                    all.retain(|p| p.2 >= from + PAID[1]);
                }
                all
            }
            (_, Kind::Dash, Some(lasts)) => self.rush(c).map_or(vec![], |(.., from, to)| on_way(from, to, RUSHES, lasts as f64 * 1000.)),
            (_, Kind::Circle, _) => {
                let Some(l) = self.landed(o, c, t).filter(|l| l.hits <= t) else { return vec![] };
                let radius = *a.radius.get(rank(self, c, t) - 1).or(a.radius.last()).unwrap_or(&0.) as f64;
                let one = |i: u32| {
                    let s = seed(self.by.into(), c.t.into(), i.wrapping_mul(0x9e37_79b1));
                    // (as many on each piece of the ground)
                    let (turn, out) = (chance(s) * std::f64::consts::TAU, chance(s ^ 0x5bd1_e995).sqrt() * radius);
                    let x = l.hits + i as f64 * FALLS;
                    (i, [l.at[0] + turn.sin() * out, l.at[1] + turn.cos() * out], x, f64::MAX, l.way.map(|v| v as f32))
                };
                (0..(goes_on as f64 * 1000. / FALLS) as u32).map(one).filter(|p| p.2 <= t).collect()
            }
            _ => vec![],
        }
    }
}
/// `ours`: is the caster one of the team that is looked at from?
pub(crate) fn laid(f: &Of, t: f64, o: &Options, (file, e): (&str, &Effects), ours: bool, strength: Strong, s: &mut Stage) {
    let casts = f.long_casts(t);
    let trails: Vec<_> = f.trails(t).into_iter().filter(|c| casts.iter().all(|x| (x.t, x.slot) != (c.t, c.slot))).collect();
    for c in trails.into_iter().chain(casts).filter(|c| c.t as f64 <= t && !c.stopped) {
        let uses = of(e, &format!("{}{LAID}", c.spell.to_lowercase()), ours);
        let Some(goes_on) = uses.iter().map(|u| u.start).reduce(f32::max) else { continue };
        for (i, p, since, until, ahead) in f.pieces(o, c, t, goes_on) {
            for u in uses {
                let (x, age) = (&e.effects[u.effect as usize], ((t - since) / 1000.) as f32);
                let left = 1. - ((t - until) / GOES).max(0.) as f32;
                if age >= x.lasts || left <= 0. {
                    continue;
                }
                let at = on(o, p, u.at[1] as f64);
                s.effects.push(Played {
                    file: file.into(),
                    effect: u.effect,
                    seed: seed(f.by.into(), c.t.into(), u.effect ^ i.wrapping_mul(0x9e37_79b1)),
                    age,
                    over: None,
                    from: at,
                    at,
                    ahead,
                    pull: 0.,
                    flies: false,
                    tied: at,
                    strength: strength.0 * left,
                    mine: strength.1,
                    scale: 1.,
                    wide: 0.,
                    lit: cut(o, f.by).into(),
                    of: Some((f.by, c.slot)),
                    worn: None,
                    bone: 0,
                    up: 0.,
                });
            }
        }
    }
}
/// What comes up around where a missile set out, piece by piece, as the rings of Nautilus' E: the replay has one missile for all of them. Those of the
/// others are there only over ground the team sees, and only while it sees who they belong to: they lie in rings around that one.
pub(crate) fn around(f: &Of, t: f64, o: &Options, (file, e): (&str, &Effects), ours: bool, strength: Strong, s: &mut Stage) {
    for m in f.r.recent_shots(t, LONGEST as Ms / 2).into_iter().filter(|m| m.by == f.by) {
        let uses = of(e, &format!("{}{AROUND}", m.spell.to_lowercase()), ours);
        let Some(mid) = f.place(f64::from(m.t)).filter(|_| !uses.is_empty()) else { continue };
        let (from, to) = (m.from.map(f64::from), m.to.map(f64::from));
        let long = far(from, to).max(1.);
        let ahead = [(to[0] - from[0]) / long, (to[1] - from[1]) / long];
        let shown = [m.t.into(), t].iter().all(|x| f.r.visible_to(o.view, f.by.into(), *x));
        for (i, u) in uses.iter().enumerate() {
            let since = f64::from(m.t) + f64::from(u.start) * 1000.;
            let age = ((t - since) / 1000.) as f32;
            let (x, z) = (f64::from(u.at[0]), f64::from(u.at[2]));
            let at = [mid[0] + ahead[1] * x + ahead[0] * z, mid[1] - ahead[0] * x + ahead[1] * z];
            let sees = o.view.is_none() || o.view == Some(side(f.by)) || shown && (o.lit)(t, at);
            if age < 0. || age >= e.effects[u.effect as usize].lasts || m.end.is_some_and(|x| f64::from(x) < since) || !sees {
                continue;
            }
            let at = on(o, at, f64::from(u.at[1]));
            s.effects.push(Played {
                file: file.into(),
                effect: u.effect,
                seed: seed(f.by.into(), m.t.into(), u.effect ^ (i as u32).wrapping_mul(0x9e37_79b1)),
                age,
                over: None,
                from: at,
                at,
                ahead: ahead.map(|v| v as f32),
                pull: 0.,
                flies: false,
                tied: at,
                strength: strength.0,
                mine: strength.1,
                scale: 1.,
                wide: 0.,
                lit: cut(o, f.by).into(),
                of: Some((f.by, m.slot)),
                worn: None,
                bone: 0,
                up: 0.,
            });
        }
    }
}
/// What lies where a missile arrived, as Ziggs' mines: only places that the replay has. One of them is gone with each damage of its spell that the team saw
/// beside it, on ground they see: the nearest. That somebody they do not see has set one off, the picture does not tell. Those of the others are there
/// only over ground the team sees.
pub(crate) fn left(f: &Of, t: f64, o: &Options, (file, e): (&str, &Effects), ours: bool, strength: Strong, s: &mut Stage) {
    let look = |m: &Projectile| of(e, &format!("{}{LEFT}", m.spell.to_lowercase()), ours);
    let lit = |x: f64, at: At| o.view.is_none() || (o.lit)(x, at);
    let lie: Vec<_> =
        f.r.recent_shots(t, LONGEST as Ms / 2)
            .into_iter()
            .filter(|m| m.by == f.by && !look(m).is_empty())
            .filter_map(|m| Some((m, f64::from(m.end?))))
            .collect();
    let Some(first) = lie.iter().map(|x| x.1).reduce(f64::min) else { return };
    let root = |n: &str| f.spell(n).map(|s| s.root.as_str()).filter(|r| !r.is_empty());
    let stays = |m: &Projectile| look(m).iter().map(|u| f64::from(u.start) * 1000.).fold(0., f64::max);
    let mut gone = vec![false; lie.len()];
    // (the replay is asked in pieces: it has the damage of a few seconds at a time)
    let pieces = (0..=((t - first).max(0.) / f64::from(BACK)) as u32).rev().map(|k| t - f64::from(k * BACK));
    for (d, name) in pieces.flat_map(|x| f.r.dealt(f.by, x - f64::from(BACK) + 1., x)).filter_map(|d| Some((d, d.spell.as_deref()?))) {
        let x = f64::from(d.t);
        let Some(at) = Some(d.to).filter(|w| seen(f.r, o, *w, x)).and_then(|w| f.r.place_of(w, x)) else { continue };
        let there = |i: &usize| !gone[*i] && lie[*i].1 <= x && x < lie[*i].1 + stays(lie[*i].0) && root(&lie[*i].0.spell) == root(name) && root(name).is_some();
        let near = |i: &usize| far(lie[*i].0.to.map(f64::from), at);
        let nearest = (0..lie.len()).filter(there).filter(|i| near(i) <= BESIDE).min_by(|a, b| near(a).total_cmp(&near(b)));
        if let Some(i) = nearest.filter(|i| lit(x, lie[*i].0.to.map(f64::from))) {
            gone[i] = true;
        }
    }
    for ((m, since), _) in
        lie.iter().zip(&gone).filter(|((m, since), gone)| !**gone && *since <= t && (o.view == Some(side(f.by)) || lit(t, m.to.map(f64::from))))
    {
        for u in look(m) {
            let (x, age) = (&e.effects[u.effect as usize], ((t - since) / 1000.) as f32);
            let left = 1. - ((t - since - f64::from(u.start) * 1000.) / GOES).max(0.) as f32;
            if age >= x.lasts || left <= 0. {
                continue;
            }
            let at = on(o, m.to.map(f64::from), u.at[1] as f64);
            s.effects.push(Played {
                file: file.into(),
                effect: u.effect,
                seed: seed(f.by.into(), m.t.into(), u.effect ^ (m.to[0] as u32).wrapping_mul(0x9e37_79b1) ^ m.to[1] as u32),
                age,
                over: None,
                from: at,
                at,
                ahead: [0., 1.],
                pull: 0.,
                flies: false,
                tied: at,
                strength: strength.0 * left,
                mine: strength.1,
                scale: 1.,
                wide: 0.,
                lit: cut(o, f.by).into(),
                of: Some((f.by, m.slot)),
                worn: None,
                bone: 0,
                up: 0.,
            });
        }
    }
}
/// When the last of the others fell from whom what lies at `at` can have come, if it is picked up at `taken`.
fn fell_by(f: &Of, at: At, taken: Ms) -> Option<Ms> {
    let (from, to) = (taken.saturating_sub(LANDS + STAYS), taken.checked_sub(LANDS)?);
    let near = |p: At| far(p, at) <= FROM_FALLEN;
    let units = (from..=to).step_by(BODY_MS as usize / 2).chain([to]).flat_map(|x| f.r.unit_bodies(x.into()));
    let units = units.filter(|b| b.u.team != side(f.by)).filter_map(|b| Some((b.u.gone.filter(|z| (from..=to).contains(z) && b.u.killer.is_some())?, b)));
    let units = units.filter(|(z, b)| near(b.at(f64::from(*z)))).map(|x| x.0);
    let fell = |h: u8| f.r.champion_body(h, taken.into()).into_iter().flat_map(|b| b.dead).map(|d| d.0).filter(move |z| (from..=to).contains(z)).map(move |z| (h, z));
    let champions = (0..PLAYERS as u8).filter(|h| side(*h) != side(f.by)).flat_map(fell);
    let champions = champions.filter(|(h, z)| f.r.place_of(u32::from(*h), f64::from(*z)).is_some_and(near)).map(|x| x.1);
    units.chain(champions).max()
}
/// What lies where a missile will set out from: see [`LIES`]. Where several fell it is there from when it is certain, after the last of them. What nobody picks up the
/// replay does not have. Only over ground the watching team sees, whoever it is for.
/// And because only what is picked up is known, it would tell the others that somebody comes for it, even while they see who does: only the own team has it, and who watches without the eyes of one.
pub(crate) fn lies(f: &Of, t: f64, o: &Options, (file, e): (&str, &Effects), ours: bool, strength: Strong, s: &mut Stage) {
    if o.view.is_some_and(|v| v != side(f.by)) {
        return;
    }
    for m in f.r.recent_shots(t + f64::from(STAYS), STAYS).into_iter().filter(|m| m.by == f.by && f64::from(m.t) > t) {
        let at = m.from.map(f64::from);
        let uses = of(e, &format!("{}{LIES}", m.spell.to_lowercase()), ours);
        if uses.is_empty() || o.view.is_some() && !(o.lit)(t, at) {
            continue;
        }
        let Some(since) = fell_by(f, at, m.t).map(|z| f64::from(z + LANDS)).filter(|x| *x <= t) else { continue };
        for u in uses {
            let at = on(o, at, u.at[1] as f64);
            s.effects.push(Played {
                file: file.into(),
                effect: u.effect,
                seed: seed(f.by.into(), m.t.into(), u.effect),
                age: ((t - since) / 1000.) as f32,
                over: None,
                from: at,
                at,
                ahead: [0., 1.],
                pull: 0.,
                flies: false,
                tied: at,
                strength: strength.0,
                mine: strength.1,
                scale: 1.,
                wide: 0.,
                lit: cut(o, f.by).into(),
                of: Some((f.by, m.slot)),
                worn: None,
                bone: 0,
                up: 0.,
            });
        }
    }
}
/// What the caster wears since a cast, as long as its record says or until they fall.
pub(crate) fn held(f: &Of, t: f64, o: &Options, (file, e): (&str, &Effects), ours: bool, strength: Strong, s: &mut Stage) {
    let Some(a) = s.actors.iter().find(|a| a.id == f.by as u32) else { return };
    let (sin, cos) = a.turn.sin_cos();
    let floor = a.height.unwrap_or_else(|| (o.ground)(a.at[0], a.at[1]));
    let mut new = vec![];
    let pieces = (0..=(LONGEST / BACK as f64) as u32).map(|k| t - (k * BACK) as f64).filter(|x| *x >= 0.);
    // (the last one of each: a new one takes the place of the one before)
    let mut had = 0u8;
    for c in pieces.flat_map(|x| {
        let mut v: Vec<_> = f.r.casts(x, BACK).filter(|c| c.by == f.by && c.slot < SLOT_OTHER.min(8) && !c.stopped).collect();
        v.reverse();
        v
    }) {
        let go = (c.t + c.windup as Ms) as f64;
        let uses = of(e, &format!("{}{HELD}", c.spell.to_lowercase()), ours);
        if uses.is_empty() || go > t || had & 1 << c.slot != 0 {
            continue;
        }
        had |= 1 << c.slot;
        let fell = f.r.champion_body(f.by, t).and_then(|b| b.fell(t as Ms)).map_or(f64::MAX, f64::from);
        for u in uses {
            let x = &e.effects[u.effect as usize];
            let until = go + u.start as f64 * 1000.;
            let until = if fell >= go { until.min(fell) } else { until };
            let (age, over) = (((t - go) / 1000.) as f32, (t >= until).then_some(((t - until) / 1000.) as f32));
            if age >= x.lasts || over.is_some_and(|o| o >= x.fades) {
                continue;
            }
            let at = [a.at[0] + cos * u.at[0] + sin * u.at[2], floor + u.at[1], a.at[1] - sin * u.at[0] + cos * u.at[2]];
            new.push(Played {
                file: file.into(),
                effect: u.effect,
                seed: seed(f.by.into(), c.t.into(), u.effect),
                age,
                over,
                from: at,
                at,
                ahead: [sin, cos],
                pull: 0.,
                flies: false,
                tied: at,
                strength: strength.0,
                mine: strength.1,
                scale: 1.,
                wide: 0.,
                lit: 0.,
                of: Some((f.by, c.slot)),
                worn: Some(a.id),
                bone: 0,
                up: 0.,
            });
        }
    }
    s.effects.extend(new);
}
