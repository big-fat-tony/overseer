//! The automatic camera: follows a champion as a good player would hold the view, from what `format::Aims` says there is to show. The whole way is
//! worked out once for a player and a screen and then asked for by time alone, so that a jump shows what playing shows, at any speed and backwards.
use crate::more::team_of;
use crate::replay::STEPS;
use crate::Replay;
use ovr_format::*;
use std::collections::BTreeMap;

type P = [f64; 2];
/// The way has a place for every step of this, as the champions have.
const STEP: f64 = PLACE_MS as f64;
/// The game's camera: how steep it looks down and how high its picture is, in radians, and how far away it is.
const PITCH: f64 = 0.977_384;
const FOV: f64 = 0.698_132;
const DISTANCE: f64 = 2100.;
const WIDE: f64 = 16. / 9.;
/// So far from the middle of the view the champion may be: beside, above, below. On a picture 16 to 9, as everything here.
const OWN: [f64; 3] = [750., 750., 430.];
/// Somebody else is well on screen so far from the middle, and still on screen so much farther out.
const OTHERS: [f64; 3] = [1000., 1050., 620.];
const EDGE: f64 = 300.;
/// A move ends this near to the wanted view.
const CLOSE: f64 = 40.;
/// How quickly it follows, and how quickly it stops, 1/s.
const PULL: f64 = 4.;
const BRAKE: f64 = 16.;
/// With the other team's eyes: whom of its own the view moves for, and how far off it rests, as in lane.
const AROUND: f64 = 2200.;
const REST: f64 = 170.;
/// Nobody walks so far in a step: a jump, and the camera cuts.
const JUMP: f64 = 1200.;

/// While dead: no second jump so soon after one, in steps. Whoever watches has to see where they are first.
const LOOK: usize = 25;

/// What of the picture there is to use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// Width over height.
    pub wide: f64,
    /// The part of the height that something fixed covers at the bottom, over the champion's place.
    pub covered: f64,
}
impl Default for Screen {
    fn default() -> Self {
        Screen { wide: WIDE, covered: 0. }
    }
}
/// How far south of the middle the ground is that is seen at this height of the picture: 0 the middle, 1 the lower edge.
fn south(down: f64) -> f64 {
    let u = down * (FOV / 2.).tan();
    DISTANCE * u / (PITCH.sin() + u * PITCH.cos())
}
struct Limits {
    own: [f64; 3],
    others: [f64; 3],
    edge: f64,
    /// Of the wished offset to the side.
    narrow: f64,
}
impl Limits {
    fn of(s: &Screen) -> Limits {
        let wide = (s.wide / WIDE).max(0.1);
        let narrow = wide.min(1.);
        // (with some room between the champion's feet and what covers the lower edge)
        let free = |room: f64| south((1. - 2. * s.covered - room).max(0.));
        // On a wider picture the champion does not go farther out: there is more to see on both sides, and the eyes stay where they are.
        Limits {
            own: [OWN[0] * narrow, OWN[1], OWN[2].min(free(0.12))],
            others: [OTHERS[0] * wide, OTHERS[1], OTHERS[2].min(free(0.04))],
            edge: EDGE * wide,
            narrow,
        }
    }
    /// The middle of the view, moved so that the champion stays on screen.
    fn keep(&self, at: P, me: P) -> P {
        let [side, above, below] = self.own;
        [at[0].clamp(me[0] - side, me[0] + side), at[1].clamp(me[1] - above, me[1] + below)]
    }
    /// The view nearest to `at` that still shows the champion and, as far as they fit, these: the first ones count most.
    fn show(&self, at: P, me: P, who: impl Iterator<Item = P>) -> P {
        let ([side, above, below], [out, over, under]) = (self.own, self.others);
        let (mut x, mut y) = ((me[0] - side, me[0] + side), (me[1] - above, me[1] + below));
        // no room for a good view of them: as far as it goes, if that still gets them on screen
        let part = |now: (f64, f64), new: (f64, f64), most: f64| match new.0 - new.1 {
            d if d <= 0. => Some(new),
            d if d <= most => Some(if new.0 > now.1 { (now.1, now.1) } else { (now.0, now.0) }),
            _ => None,
        };
        for p in who {
            let a = (x.0.max(p[0] - out), x.1.min(p[0] + out));
            let b = (y.0.max(p[1] - over), y.1.min(p[1] + under));
            if let (Some(a), Some(b)) = (part(x, a, self.edge), part(y, b, EDGE / 2.)) {
                (x, y) = (a, b);
            }
        }
        [at[0].clamp(x.0, x.1), at[1].clamp(y.0, y.1)]
    }
}
fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
/// Toward `to`, `most` at most.
fn toward(from: P, to: P, most: f64) -> P {
    let k = (most / far(from, to).max(1.)).min(1.);
    [from[0] + k * (to[0] - from[0]), from[1] + k * (to[1] - from[1])]
}

/// From when to when a player was dead; no end: until the end of the game.
type Deaths = [(Ms, Option<Ms>)];
fn lies(dead: &Deaths, t: Ms) -> bool {
    dead.iter().any(|d| d.0 <= t && d.1.is_none_or(|b| t < b))
}
impl Replay {
    fn dead(&self, player: u8) -> &Deaths {
        self.tables().and_then(|t| t.players.get(player as usize)).map_or(&[][..], |p| &p.dead)
    }
}
/// How many steps a way has.
fn steps(r: &Replay) -> usize {
    (r.loaded() / PLACE_MS) as usize + 1
}
/// The place of somebody back alive follows up to so many steps late: until then it is still that of the body.
const LATE: usize = 3;
impl Replay {
    /// Dead at step `i`, or back but not yet moved from where the body was.
    fn down(&self, player: u8, i: usize) -> bool {
        let (dead, t) = (self.dead(player), i as Ms * PLACE_MS);
        lies(dead, t)
            || dead.iter().filter_map(|d| d.1).map(|b| b.div_ceil(PLACE_MS) as usize).any(|b| {
                let place = |i: usize| self.step(player, i).map(|p| p.map(f64::from));
                (b.max(1)..b + LATE).contains(&i) && place(b - 1).zip(place(i)).is_some_and(|(body, now)| far(body, now) < JUMP)
            })
    }
}
impl Replay {
    /// `down` for all steps before `n`.
    fn downs(&self, player: u8, n: usize) -> Vec<bool> {
        let mut out = vec![false; n];
        let step = |t: Ms| (t.div_ceil(PLACE_MS) as usize).min(n);
        for d in self.dead(player) {
            let (from, to) = (step(d.0), d.1.map_or(n, step));
            out[from..to.max(from)].fill(true);
        }
        for b in self.dead(player).iter().filter_map(|d| d.1) {
            (step(b)..(step(b) + LATE).min(n)).for_each(|i| out[i] = self.down(player, i));
        }
        out
    }
}
/// The places of a champion, asked for step by step.
struct Walked<'a> {
    r: &'a Replay,
    h: u8,
    part: usize,
    places: &'a [Point],
}
impl<'a> Walked<'a> {
    fn of(r: &'a Replay, h: u8) -> Walked<'a> {
        Walked { r, h, part: usize::MAX, places: &[] }
    }
    /// What `Replay::step` says.
    fn step(&mut self, i: usize) -> Option<P> {
        if i / STEPS != self.part {
            self.part = i / STEPS;
            self.places = self.r.places(self.h, self.part);
        }
        self.places.get(i % STEPS).map(|p| p.map(f64::from))
    }
}
/// Rows asked for by time, never backwards.
struct Onward {
    rows: Vec<(Ms, i32)>,
    next: usize,
}
impl Onward {
    fn of(s: &Steps) -> Onward {
        Onward { rows: s.rows(), next: 0 }
    }
    /// What `held` says.
    fn at(&mut self, t: Ms) -> Option<i32> {
        while self.rows.get(self.next).is_some_and(|r| r.0 <= t) {
            self.next += 1;
        }
        Some(self.rows[self.next.checked_sub(1)?].1)
    }
}
/// What there is to show at one step.
enum Sample {
    There {
        at: P,
        /// From the champion to the middle of the view; None: as it was.
        off: Option<P>,
        show: Vec<P>,
        hold: bool,
        rest: f64,
    },
    Body,
    /// Out of sight of the team that watches.
    Unseen,
}

/// The middle of the view for every step of a game.
#[derive(Clone, Debug, Default)]
pub struct Path {
    at: Vec<P>,
    /// It jumps to this step instead of gliding.
    cut: Vec<bool>,
}
impl Path {
    /// `eyes`: the team the game is shown with. What the file says is from what the player's own team saw; the other one gets a way made of nothing
    /// but what it sees itself. None: the file does not say what to show of this player.
    pub fn of(r: &Replay, player: u8, eyes: Option<Team>, screen: &Screen) -> Option<Path> {
        if let Some(team) = eyes.filter(|t| *t != team_of(player)) {
            return r.has_aims().then(|| Path::watched(r, player, team, screen));
        }
        let mut out = Path::alive(r, player, screen)?;
        out.while_dead(r, player, screen);
        Some(out)
    }
    /// Where the aims say to look while the player is dead, in place of the body.
    fn while_dead(&mut self, r: &Replay, player: u8, screen: &Screen) {
        let Some(aim) = r.aims.of.iter().find(|a| a.player == player).filter(|a| !a.away.is_empty()) else { return };
        let dead = r.dead(player);
        let mut others: BTreeMap<u8, Option<Path>> = BTreeMap::new();
        for d in dead {
            let first = d.0.div_ceil(PLACE_MS) as usize;
            let back = d.1.map_or(self.at.len(), |b| b.div_ceil(PLACE_MS) as usize);
            let last = (back..back + LATE).find(|i| !r.down(player, *i)).unwrap_or(back + LATE).min(self.at.len());
            // how far it still is from where it goes, and how fast that shrinks
            let (mut left, mut v, mut look, mut jumped) = ([0.; 2], [0.; 2], Some(Away::Body), None);
            for i in first..last {
                let t = i as Ms * PLACE_MS;
                let new = aim.away[..aim.away.partition_point(|a| a.0 <= t)].last().filter(|a| a.0 + PLACE_MS > d.0).map_or(Away::Body, |a| a.1);
                let (to, cut) = match new {
                    Away::Body => continue,
                    Away::Place(p) => (p.map(f64::from), false),
                    Away::With(p) => {
                        let Some(way) = others.entry(p).or_insert_with(|| Path::alive(r, p, screen)) else { continue };
                        (way.at[i], way.cut[i])
                    }
                };
                let was = self.at[i.max(1) - 1];
                let changed = Some(new) != look;
                self.cut[i] = if changed { far(was, to) > JUMP } else { cut };
                if self.cut[i] {
                    if jumped.is_some_and(|j| i < j + LOOK) || i + LOOK > back {
                        // (the jump back to the champion counts too) it stays where it is, and then goes to what there is to see by then
                        (self.at[i], self.cut[i], look) = (was, false, None);
                        continue;
                    }
                    (left, v, jumped) = ([0.; 2], [0.; 2], Some(i));
                } else if changed {
                    (left, v) = ([was[0] - to[0], was[1] - to[1]], [0.; 2]);
                }
                look = Some(new);
                for k in 0..2 {
                    for _ in 0..4 {
                        v[k] += (-left[k] * PULL * PULL - 2. * PULL * v[k]) * STEP / 4000.;
                        left[k] += v[k] * STEP / 4000.;
                    }
                }
                self.at[i] = [to[0] + left[0], to[1] + left[1]];
            }
        }
    }
    /// The same with the camera on the body while the player is dead.
    fn alive(r: &Replay, player: u8, screen: &Screen) -> Option<Path> {
        let aim = r.aims.of.iter().find(|a| a.player == player)?;
        let [mut x, mut y, mut as_was, mut hold, mut rest] = [&aim.x, &aim.y, &aim.as_was, &aim.hold, &aim.rest].map(Onward::of);
        let mut all: [Walked; PLAYERS] = std::array::from_fn(|h| Walked::of(r, h as u8));
        let downs = r.downs(player, steps(r));
        let mut shown = 0;
        Some(Path::walk(r, screen, |i, t| {
            let Some(at) = all.get_mut(usize::from(player)).and_then(|w| w.step(i)).filter(|_| !downs[i]) else { return Sample::Body };
            // (the picture is on its way here since the step before: what the team learns in between moves it from here on)
            let before = t.saturating_sub(PLACE_MS);
            while aim.show.get(shown).is_some_and(|s| s.0 <= before) {
                shown += 1;
            }
            let list = shown.checked_sub(1).map_or(&[][..], |k| &aim.show[k].1);
            let place = |(p, most): &(u8, Option<u16>)| {
                // (the file goes on showing an enemy for a moment who is out of sight: where they were seen last)
                let known = [before, t].map(|x| r.known_at(Some(team_of(player)), *p, x));
                let known = if known[0] < before { known[0] } else { known[1] };
                let p = if known < t { r.step(*p, (known / PLACE_MS) as usize)?.map(f64::from) } else { all.get_mut(usize::from(*p))?.step(i)? };
                Some(most.map_or(p, |m| toward(at, p, f64::from(m))))
            };
            let wish = x.at(before).zip(y.at(before)).filter(|_| as_was.at(before) != Some(1));
            Sample::There {
                at,
                off: wish.map(|(x, y)| [f64::from(x), f64::from(y)]),
                show: if wish.is_some() { list.iter().filter_map(place).collect() } else { vec![] },
                hold: hold.at(before) == Some(1),
                rest: rest.at(before).map_or(0., f64::from),
            }
        }))
    }
    /// An enemy with the eyes of `team`: in the middle, moved for the own champions around, and it stays at the last look while nobody sees them.
    fn watched(r: &Replay, player: u8, team: Team, screen: &Screen) -> Path {
        let n = steps(r);
        // (dead alone: a mate who is back counts from where the file has it)
        let dead = |p: u8| (0..n).map(|i| lies(r.dead(p), i as Ms * PLACE_MS)).collect::<Vec<_>>();
        let mut mates: Vec<(Walked, Vec<bool>)> = (0..PLAYERS as u8).filter(|p| team_of(*p) == team).map(|p| (Walked::of(r, p), dead(p))).collect();
        let (mut own, downs) = (Walked::of(r, player), r.downs(player, n));
        Path::walk(r, screen, |i, t| {
            if r.known_at(Some(team), player, t) < t {
                return Sample::Unseen;
            }
            let Some(at) = own.step(i).filter(|_| !downs[i]) else { return Sample::Body };
            let mut near: Vec<P> = mates.iter_mut().filter(|m| !m.1[i]).filter_map(|m| m.0.step(i)).filter(|p| far(*p, at) < AROUND).collect();
            near.sort_by(|a, b| far(*a, at).total_cmp(&far(*b, at)));
            Sample::There { at, off: Some([0.; 2]), show: near, hold: false, rest: REST }
        })
    }
    fn walk(r: &Replay, screen: &Screen, mut sample: impl FnMut(usize, Ms) -> Sample) -> Path {
        let limits = Limits::of(screen);
        let mut out = Path::default();
        // where it is and how fast it moves; the offset from the champion it holds, and whether it is on its way there
        let (mut at, mut v): (Option<P>, P) = (None, [0.; 2]);
        let (mut goal, mut moving) = ([0.; 2], false);
        let (mut before, mut lost): (Option<P>, bool) = (None, false);
        for i in 0..steps(r) {
            let new = sample(i, i as Ms * PLACE_MS);
            let Sample::There { at: here, off, show, hold: busy, rest } = new else {
                // stays where the champion died, or was seen last
                v = [0.; 2];
                match new {
                    Sample::Unseen => lost = true,
                    _ => before = None,
                }
                out.at.push(at.unwrap_or_default());
                out.cut.push(at.is_none());
                continue;
            };
            let want = off.map_or(goal, |o| {
                let to = limits.show([here[0] + o[0] * limits.narrow, here[1] + o[1]], here, show.into_iter());
                [to[0] - here[0], to[1] - here[1]]
            });
            let wanted = limits.keep([here[0] + want[0], here[1] + want[1]], here);
            let want = [wanted[0] - here[0], wanted[1] - here[1]];
            // (seen again out of the picture it stayed at: a jump as well)
            let jumped = before.is_none_or(|b| far(b, here) > JUMP) || std::mem::take(&mut lost) && at.is_some_and(|a| limits.keep(a, here) != a);
            (before, lost) = (Some(here), false);
            let Some(a) = at.filter(|_| !jumped) else {
                (goal, moving, v, at) = (want, false, [0.; 2], Some(wanted));
                out.at.push(wanted);
                out.cut.push(true);
                continue;
            };
            // it rests in the world, not on the champion: small steps back and forth do not move it
            let off = far(wanted, a);
            if off > rest {
                moving = moving || !busy;
            } else if off < CLOSE {
                moving = false;
            }
            if moving && !busy {
                goal = want;
            }
            let to = if moving && !busy { [here[0] + goal[0], here[1] + goal[1]] } else { a };
            let mut p = a;
            for _ in 0..4 {
                let h = STEP / 4000.;
                for k in 0..2 {
                    let pull = if busy { -BRAKE * v[k] } else { (to[k] - p[k]) * PULL * PULL - 2. * PULL * v[k] };
                    v[k] += pull * h;
                    p[k] += v[k] * h;
                }
            }
            let kept = limits.keep(p, here);
            if kept != p {
                v = toward([0.; 2], [0, 1].map(|k| (kept[k] - a[k]) * 1000. / STEP), 1000.);
            }
            at = Some(kept);
            out.at.push(kept);
            out.cut.push(false);
        }
        out
    }
    /// Straight between two steps, as the champions walk; a jump happens at its step.
    pub fn at(&self, t: f64) -> P {
        let s = (t / STEP).max(0.);
        let i = (s as usize).min(self.at.len().saturating_sub(1));
        let Some(a) = self.at.get(i).copied() else { return [0.; 2] };
        let k = s - i as f64;
        self.at.get(i + 1).filter(|_| !self.cut[i + 1]).map_or(a, |b| [a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])])
    }
    /// Whether it jumped at some time in (from, to].
    pub fn cuts(&self, from: f64, to: f64) -> bool {
        let step = |t: f64| ((t / STEP).max(0.) as usize + 1).min(self.cut.len());
        self.cut[step(from)..step(to).max(step(from))].contains(&true)
    }
}
/// The same view from another distance, 1 the game's own: nearer, and the champion comes to the middle by as much, so that it stays on screen.
pub fn from_distance(at: P, me: P, distance: f64) -> P {
    let k = distance.clamp(0., 1.);
    [me[0] + k * (at[0] - me[0]), me[1] + k * (at[1] - me[1])]
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: usize = 600;
    /// Two minutes. The first player and the first enemy walk as said, the others are not there.
    fn game(me: impl Fn(f64) -> Point, foe: impl Fn(f64) -> Point, aim: Aim, dead: Vec<(Ms, Option<Ms>)>) -> Replay {
        let parts: Vec<Segment> = (0..4)
            .map(|k| {
                let of = |f: &dyn Fn(f64) -> Point| {
                    let p: Vec<Point> = (0..=300).map(|i| f(f64::from(k * 300 + i) / 10.)).collect();
                    Champion { places: Places::new(&p), ..Default::default() }
                };
                let champions = (0..10)
                    .map(|h| {
                        if h == 0 {
                            of(&me)
                        } else if h == 5 {
                            Champion { seen: vec![(k * SEGMENT_MS, (k + 1) * SEGMENT_MS)], ..of(&foe) }
                        } else {
                            Champion::default()
                        }
                    })
                    .collect();
                Segment { t0: k * SEGMENT_MS, champions, ..Default::default() }
            })
            .collect();
        let mut tables = Tables { players: vec![PlayerTable::default(); 10], ..Default::default() };
        tables.players[0].dead = dead;
        let mut r = Replay::default();
        r.push(&with_aims(write(&Meta { end: 120_000, ..Default::default() }, &tables, None, None, &parts), &Aims { of: vec![aim] })).unwrap();
        r
    }
    fn wish(x: i32, y: i32) -> Aim {
        Aim { x: Steps::new([(0, x)]), y: Steps::new([(0, y)]), rest: Steps::new([(0, 170)]), ..Default::default() }
    }
    fn away(_: f64) -> Point {
        [0, 0]
    }
    fn way(r: &Replay) -> Path {
        Path::of(r, 0, None, &Screen::default()).unwrap()
    }

    #[test]
    fn the_picture_is_the_games() {
        assert!((south(1.) - 740.).abs() < 2. && (south(-1.) + 1222.).abs() < 2., "{} {}", south(1.), south(-1.));
    }
    #[test]
    fn rests_while_the_champion_steps_back_and_forth() {
        let r = game(|t| [(8000. + 60. * (t * 3.).sin()) as i16, 8000], away, wish(620, 400), vec![]);
        let p = way(&r);
        assert_eq!(p.at(40_000.), p.at(60_000.));
        assert_eq!(p.at(40_000.), [8620., 8400.]);
    }
    #[test]
    fn a_jump_and_a_death_are_cuts() {
        let r = game(|t| if t < 50. { [(2000. + 100. * t) as i16, 5000] } else { [400, 400] }, away, wish(450, 0), vec![(70_000, Some(90_000))]);
        let p = way(&r);
        assert!(p.at(49_950.)[0] > 6900. && p.at(50_000.) == [850., 400.], "{:?} {:?}", p.at(49_950.), p.at(50_000.));
        assert!(p.cuts(49_900., 50_000.) && !p.cuts(50_000., 69_000.) && p.cuts(90_200., 90_300.), "back where the body was: a moment later");
        assert_eq!((p.at(70_000.), p.at(89_990.)), (p.at(69_000.), p.at(69_000.)), "stays with the body");
    }
    #[test]
    fn while_dead_it_goes_with_a_teammate_and_to_a_place_and_comes_back() {
        let mut aim = wish(0, 0);
        aim.away = vec![(40_000, Away::Body), (43_000, Away::With(5)), (60_000, Away::Place([9000, 3000])), (70_000, Away::Place([9500, 3000]))];
        let mut r = game(|_| [2000, 2000], |t| [(8000. + 10. * t) as i16, 3000], aim, vec![(40_000, Some(80_000))]);
        r.aims.of.push(Aim { player: 5, ..wish(100, 0) });
        let (p, other) = (way(&r), Path::of(&r, 5, None, &Screen::default()).unwrap());
        assert_eq!((p.at(39_000.), p.at(42_900.)), ([2000., 2000.], [2000., 2000.]), "a moment on the body");
        assert!(p.cuts(42_900., 43_000.) && !p.cuts(43_000., 60_000.) && p.at(50_000.) == other.at(50_000.));
        assert!(
            (p.at(65_000.)[0] - 9000.).abs() < 1. && (9000. ..9250.).contains(&p.at(70_200.)[0]) && (p.at(75_000.)[0] - 9500.).abs() < 1.,
            "near by it glides"
        );
        assert_eq!(p.at(80_300.), [2000., 2000.], "back with the champion");
        assert!(p.cuts(80_200., 80_300.));
    }
    #[test]
    fn back_alive_it_jumps_once() {
        // (the place follows 0.2 s late, as it does in every other death)
        let mut aim = wish(0, 0);
        aim.away = vec![(63_000, Away::Place([9000, 9000])), (79_000, Away::Place([3000, 9000]))];
        let p = way(&game(|t| if t < 80.15 { [6000, 2000] } else { [400, 400] }, away, aim, vec![(60_000, Some(80_000))]));
        let jumps: Vec<i32> = (600..900).filter(|i| p.cuts(f64::from(i - 1) * STEP, f64::from(*i) * STEP)).collect();
        assert_eq!(jumps, [630, 802], "there and back, nothing new just before");
        assert_eq!([p.at(80_100.), p.at(80_200.)], [[9000., 9000.], [400., 400.]]);
    }
    #[test]
    fn step_by_step_it_is_what_is_said_of_one_moment() {
        let walk = |t: f64| if t < 80.15 { [(60. * t) as i16, 2000] } else { [400, 400] };
        let dead = vec![(20_050, Some(20_050)), (30_000, Some(30_100)), (60_010, Some(80_000)), (110_000, None)];
        let r = game(walk, away, wish(0, 0), dead);
        let (n, mut w) = (steps(&r) + 400, Walked::of(&r, 0));
        assert_eq!(r.downs(0, n), (0..n).map(|i| r.down(0, i)).collect::<Vec<_>>());
        assert!((0..n).all(|i| w.step(i) == r.step(0, i).map(|p| p.map(f64::from))));
        let s = Steps::new([(100, 5), (250, 7), (300, 5), (30_000, 9)]);
        let (rows, mut o) = (s.rows(), Onward::of(&s));
        assert!((0..400).map(|i| i * 100).all(|t| o.at(t) == crate::replay::held(&rows, t)));
    }
    #[test]
    fn while_dead_it_does_not_jump_twice_at_once() {
        let mut aim = wish(0, 0);
        aim.away = vec![(43_000, Away::Place([9000, 3000])), (43_500, Away::Place([3000, 9000])), (44_000, Away::Place([12_000, 12_000]))];
        let p = way(&game(|_| [2000, 2000], away, aim, vec![(40_000, Some(80_000))]));
        assert_eq!([43_000., 43_600., 45_400., 45_500.].map(|t| p.at(t)[0]), [9000., 9000., 9000., 12_000.]);
        assert!(p.cuts(45_400., 45_500.) && !p.cuts(43_000., 45_400.));
    }
    #[test]
    fn shows_an_enemy_as_far_as_the_screen_needs_it() {
        let foe = |_: f64| [6100, 8000];
        let aim = Aim { show: vec![(0, vec![(5, None)])], ..wish(620, 0) };
        let r = game(|_| [8000, 8000], foe, aim, vec![]);
        let x = |wide: f64| Path::of(&r, 0, None, &Screen { wide, covered: 0. }).unwrap().at(60_000.)[0];
        assert_eq!(x(WIDE), 7250., "as far as the champion may go: the enemy is still on screen");
        assert_eq!(x(32. / 9.), 8100., "nearly nothing to do on a wide one");
        assert!((7400. ..7600.).contains(&x(4. / 3.)) || x(4. / 3.) == 8000. + 620. * 0.75, "{}", x(4. / 3.));
    }
    #[test]
    fn an_enemy_out_of_sight_moves_no_camera() {
        // (the list still has them; they are gone from sight at 50 s)
        let from = |gone: Ms, north: f64| {
            let mut aim = wish(0, 0);
            aim.show = vec![(0, vec![(5, None)])];
            let mut r = game(|_| [8000, 8000], |t| [9100, (8000. + north * (t - 50.).max(0.)) as i16], aim, vec![]);
            for (k, p) in r.parts.iter_mut().filter_map(|(k, p)| Some((k, std::sync::Arc::get_mut(p)?))) {
                let s = k * SEGMENT_MS;
                p.s.champions[5].seen = Some((s, gone.min(s + SEGMENT_MS))).filter(|x| x.0 < x.1).into_iter().collect();
            }
            [49_900., 50_500., 53_000., 60_000.].map(|t| way(&r).at(t))
        };
        assert_eq!(from(50_000, 200.), from(50_000, -200.));
        assert_ne!(from(120_000, 200.), from(120_000, -200.), "in sight it goes along");
    }
    #[test]
    fn an_enemy_who_comes_into_sight_moves_no_camera_before() {
        // (seen from 50.05 s on: the file shows them, and wishes something else, from 50.1 s on)
        let until = |x: i32, show: Show| {
            let mut aim = wish(0, 0);
            aim.x = Steps::new([(0, 0), (50_100, x)]);
            aim.show = vec![(50_100, show)];
            let mut r = game(|_| [8000, 8000], |_| [9900, 8000], aim, vec![]);
            for (k, p) in r.parts.iter_mut().filter_map(|(k, p)| Some((k, std::sync::Arc::get_mut(p)?))) {
                let s = k * SEGMENT_MS;
                p.s.champions[5].seen = Some((s.max(50_050), s + SEGMENT_MS)).filter(|x| x.0 < x.1).into_iter().collect();
            }
            let p = way(&r);
            [50_040., 50_099., 51_000.].map(|t| p.at(t))
        };
        let (seen, wished, none) = (until(0, vec![(5, None)]), until(600, vec![]), until(0, vec![]));
        assert!(seen[..2] == none[..2] && wished[..2] == none[..2], "{seen:?} {wished:?}");
        assert!(seen[2] != none[2] && wished[2] != none[2], "a moment later it goes: {seen:?} {wished:?}");
    }
    #[test]
    fn the_champion_stays_above_what_covers_the_lower_edge() {
        let r = game(|_| [8000, 8000], away, wish(0, 430), vec![]);
        let y = |covered: f64| Path::of(&r, 0, None, &Screen { wide: WIDE, covered }).unwrap().at(1000.)[1] - 8000.;
        assert_eq!(y(0.1), 430., "a usual screen");
        assert!(y(0.25) < 330. && y(0.25) > 100., "{}", y(0.25));
        assert_eq!(y(0.9), 0.);
    }
    #[test]
    fn a_shot_starts_no_move_and_stops_one() {
        let aim = Aim { x: Steps::new([(0, 0), (30_000, 500)]), hold: Steps::new([(0, 0), (29_900, 1), (31_000, 0), (31_300, 1), (32_000, 0)]), ..wish(0, 0) };
        let p = way(&game(|_| [8000, 8000], away, aim, vec![]));
        assert_eq!(p.at(30_900.), [8000., 8000.]);
        let (a, b, c) = (p.at(31_500.)[0], p.at(31_900.)[0], p.at(40_000.)[0]);
        assert!(a > 8050. && a < 8450. && (b - a).abs() < 8. && c > 8450., "{a} {b} {c}");
    }
    #[test]
    fn never_lets_go_of_the_champion() {
        // (runs, dashes and turns)
        let r = game(|t| [(7000. + 3000. * (t * 0.7).sin()) as i16, (7000. + 2500. * (t * 0.9).cos()) as i16], away, wish(-620, -620), vec![]);
        let p = way(&r);
        for i in 0..2 * MIN {
            let (at, me) = (p.at(i as f64 * STEP), r.step(0, i).unwrap());
            assert!((at[0] - f64::from(me[0])).abs() <= 750. && f64::from(me[1]) - at[1] <= 750. && at[1] - f64::from(me[1]) <= 430.);
        }
    }
    #[test]
    fn as_it_was_goes_along() {
        let aim = Aim { as_was: Steps::new([(0, 0), (30_000, 1)]), ..wish(400, 0) };
        let p = way(&game(|t| [(5000. + 50. * t) as i16, 5000], away, aim, vec![]));
        assert!((p.at(100_000.)[0] - 10_400.).abs() < 200., "{:?}", p.at(100_000.));
    }
    #[test]
    fn from_nearer_the_champion_is_in_the_middle() {
        assert_eq!([0.5, 1., 3.].map(|k| from_distance([1600., 400.], [1000., 400.], k)[0]), [1300., 1600., 1600.]);
    }
    /// The red player walks east along the blue one, out of sight from 40 to 60 s.
    fn hides(back: i16, wish_x: i32, dead: bool) -> Path {
        let foe = move |t: f64| if t > 40. && t < 60. { [9000 + back, 9000 - back] } else { [(5000. + 50. * t) as i16, 5000] };
        let mut r = game(|_| [6500, 5000], foe, wish(0, 0), vec![]);
        r.aims.of.push(Aim { player: 5, away: vec![(80_000, Away::With(0))], ..wish(wish_x, 300) });
        let t = r.tables.as_mut().unwrap();
        if dead {
            t.t.players[5].dead = vec![(80_000, Some(90_000))];
        }
        for (k, p) in r.parts.iter_mut().filter_map(|(k, p)| Some((k, std::sync::Arc::get_mut(p)?))) {
            let s = k * SEGMENT_MS;
            p.s.champions[5].seen =
                [(0, 40_000), (60_000, 120_000)].into_iter().map(|x: (Ms, Ms)| (x.0.max(s), x.1.min(s + SEGMENT_MS))).filter(|x| x.0 < x.1).collect();
        }
        Path::of(&r, 5, Some(Team::Blue), &Screen::default()).unwrap()
    }
    #[test]
    fn the_other_team_learns_nothing_from_the_camera() {
        let (a, b) = (hides(0, 600, true), hides(1500, -600, true));
        for t in (0..1200).map(|i| f64::from(i) * 100.) {
            assert_eq!(a.at(t), b.at(t), "{t}: neither where they were out of sight nor what their own team knew");
        }
        assert_eq!(a.at(41_000.), a.at(59_000.), "it stays at the last look");
        assert!(a.cuts(59_900., 60_000.) && (a.at(60_000.)[0] - 8000.).abs() < 760., "{:?}", a.at(60_000.));
        assert_eq!(a.at(81_000.), a.at(89_000.), "on the body, not with whom their team would look at");
    }
    #[test]
    fn a_file_without_wishes_has_no_way() {
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 1, ..Default::default() }, &Tables::default(), None, None, &[])).unwrap();
        assert!(Path::of(&r, 0, None, &Screen::default()).is_none());
    }
}
