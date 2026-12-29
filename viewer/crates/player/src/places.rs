//! Where words over the picture go, and that they stay there. A word gets its place when it appears and keeps it relative to what it belongs to; only
//! when a health bar, a panel or something more important comes to lie on it does it glide to another. It is all decided at fixed moments of the game
//! (`Places::steps`), so that after a jump everything stands where it would if it had been played until there.
use crate::calm::Rank;
use crate::room::{meet, Room};
use std::collections::HashMap;

/// Words, or a small box, that somebody wants over the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    /// The same from picture to picture for the same thing, and only for that.
    pub id: u64,
    pub rank: Rank,
    /// Its middle, in pixels of the page.
    pub at: [f64; 2],
    pub size: [f64; 2],
    /// So far up or down it may go to find room; without room it is left out.
    pub far: f64,
    /// So far up it will still go by itself; None: it is no number that rises and goes.
    pub rise: Option<f64>,
    /// Of two as important the older one is placed first: when it came, in the game's time. What just stands there needs none.
    pub born: f64,
}
/// Free space around words.
const GAP: f64 = 2.;
/// A place is looked for with this much air, and left only when something covers more than so much of it: what moves a little moves no word.
const AIR: f64 = 4.;
const TOUCH: f64 = 1.;
/// So many notes that are not of the first ranks: in a quiet moment, in a big fight.
const MOST: [f64; 2] = [10., 6.];
/// And so many numbers over the heads, which count for themselves.
const NUMBERS: usize = 8;
/// Words fainter than this are left out: they are read or they are not there.
const READ: f64 = 0.5;
/// Milliseconds of the game: to glide to another place; before one without room is tried again; how long one that is gone is remembered.
const GLIDE: f64 = 150.;
const WAIT: f64 = 300.;
const GONE: f64 = 500.;
/// A step in time longer than this is a jump.
const JUMP: f64 = 1000.;
/// So often it is decided where words stand, by the game's clock; and so often words that do not rise forget where they were and are placed anew. If no
/// number is in the air at such a moment, nothing before it matters: there a jump begins.
const STEP: f64 = 100.;
const ANEW: f64 = 500.;
/// So many of those moments it looks back for one without numbers. In a long fight there may be none: then numbers may still stand differently.
const BACK: i32 = 12;

#[derive(Clone, Copy, Debug)]
struct Kept {
    seen: f64,
    /// How far below its wish it is; None: left out, since `since`.
    off: Option<f64>,
    /// It glides from here since then.
    from: f64,
    since: f64,
}
impl Kept {
    fn now(&self, t: f64) -> Option<f64> {
        let s = ((t - self.since) / GLIDE).clamp(0., 1.);
        self.off.map(|o| self.from + (o - self.from) * s * s * (3. - 2. * s))
    }
}
/// The places of the last picture.
#[derive(Clone, Debug, Default)]
pub struct Places {
    t: f64,
    /// Of the last picture.
    drawn: f64,
    page: [f64; 2],
    all: HashMap<u64, Kept>,
    /// Something was settled since the last jump.
    begun: bool,
    /// What lies fixed over the picture.
    panels: Vec<Room>,
    /// Time stands: nothing stops halfway to its place.
    pub paused: bool,
}
impl Places {
    /// Another game, a jump in time, somebody else followed: as if nothing had been written before.
    pub fn clear(&mut self) {
        self.all.clear();
        self.begun = false;
    }
    /// Files still arrive, and with them bodies and bars get their size. While time stands the words must not keep places that were right before.
    pub fn arriving(&mut self, t: f64) {
        if t == self.drawn {
            self.clear();
        }
    }
    /// What lies fixed over the picture just now. Folded or unfolded while time stands, the words are placed anew, as if it had always been so.
    /// (After a step in time they may be others too: that is as while it plays.)
    pub fn panels(&mut self, t: f64, panels: &[Room]) {
        if self.panels != panels {
            self.panels = panels.to_vec();
            if self.paused && t == self.drawn {
                self.clear();
            }
        }
    }
    /// The moments up to `t` that have to be `settle`d first: the next ones while it plays; after a jump it begins anew. `quiet`: is no number that rises
    /// in the air then? What is drawn at `t` is settled on a copy (`shown`), so that it doesn't matter how often pictures are made.
    pub fn steps(&mut self, t: f64, page: [f64; 2], quiet: impl Fn(f64) -> bool) -> Vec<f64> {
        let last = (t / STEP).floor();
        let from = if self.begun && t >= self.t && t - self.t <= JUMP + STEP && page == self.page {
            (self.t / STEP).round() + 1.
        } else {
            self.clear();
            let mark = (t / ANEW).floor() * ANEW;
            let marks = || (0..BACK).map(|i| mark - f64::from(i) * ANEW).take_while(|m| *m >= 0.);
            marks().find(|m| quiet(*m)).or(marks().last()).map_or(last, |m| m / STEP)
        };
        self.begun = true;
        (0..=(last - from) as i64).filter(|_| last >= from).map(|i| (from + i as f64) * STEP).collect()
    }
    /// What the picture at `t` shows, without changing what comes after. `paused`: nothing stops halfway to its place, and it does not go back when it plays on.
    pub fn shown(&mut self, t: f64, notes: &[Note], taken: &[Room], page: [f64; 2], busy: f64) -> Vec<Option<[f64; 2]>> {
        if self.paused {
            self.all.values_mut().for_each(|k| k.from = k.off.unwrap_or(k.from));
        }
        self.drawn = t;
        self.clone().step(t, notes, taken, page, busy)
    }
    /// `settle` at one of `steps`. (What has to go somewhere else began to go at the step before, whenever pictures are made.)
    pub fn step(&mut self, t: f64, notes: &[Note], taken: &[Room], page: [f64; 2], busy: f64) -> Vec<Option<[f64; 2]>> {
        let since = if t >= self.t && t - self.t <= STEP { self.t } else { t };
        self.at(t, since, notes, taken, page, busy)
    }
    /// Where the middle of each goes at `t`; None: left out. `taken`: health bars and panels. The same moment again gives the same.
    pub fn settle(&mut self, t: f64, notes: &[Note], taken: &[Room], page: [f64; 2], busy: f64) -> Vec<Option<[f64; 2]>> {
        self.drawn = t;
        self.at(t, t, notes, taken, page, busy)
    }
    fn at(&mut self, t: f64, since: f64, notes: &[Note], taken: &[Room], page: [f64; 2], busy: f64) -> Vec<Option<[f64; 2]>> {
        if t < self.t || t - self.t > JUMP || page != self.page {
            self.all.clear();
        }
        let anew = (t / ANEW).floor() > (self.t / ANEW).floor();
        (self.t, self.page) = (t, page);
        self.all.retain(|_, k| t - k.seen < GONE);
        // (never by where they are: two that pass each other would change places)
        let mut order: Vec<(Rank, f64, u64, usize)> =
            notes.iter().enumerate().map(|(i, n)| (n.rank, n.born, n.id, i)).collect();
        order.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)).then(a.3.cmp(&b.3)));
        // (a number that rises too goes by its place at the end as well)
        let mut taken: Vec<(Room, Option<f64>)> = taken.iter().map(|r| (*r, None)).collect();
        let mut left = (MOST[0] + (MOST[1] - MOST[0]) * busy.clamp(0., 1.)).round() as usize;
        let mut numbers = NUMBERS;
        let mut out = vec![None; notes.len()];
        for (_, _, id, i) in order {
            let n = &notes[i];
            let left = if n.rank == Rank::Number { &mut numbers } else { &mut left };
            let on_page = (0. ..page[0]).contains(&n.at[0]) && (0. ..page[1]).contains(&n.at[1]);
            let k = self.all.entry(id).or_insert(Kept { seen: t, off: None, from: 0., since: t - WAIT });
            k.seen = t;
            let was = k.now(t);
            if anew && n.rise.is_none() {
                (k.off, k.since) = (None, t - WAIT);
            }
            if !on_page || !n.rank.first() && (*left == 0 || n.rank.left(busy) < READ) {
                if k.off.take().is_some() {
                    k.since = t;
                }
                continue;
            }
            let half = n.size.map(|s| s / 2.);
            // (words at the edge are pushed in, not cut)
            let x = n.at[0].min(page[0] - half[0] - GAP).max(half[0] + GAP);
            let y = |off: f64| (n.at[1] + off).min(page[1] - half[1]).max(half[1]);
            let room = |y: f64| [x - half[0] - GAP, y - half[1], x + half[0] + GAP, y + half[1]];
            let free = |off: f64| {
                let r = room(y(off));
                let r = [r[0] + GAP + TOUCH, r[1] + TOUCH, r[2] - GAP - TOUCH, r[3] - TOUCH];
                !taken.iter().any(|t| meet(&r, &t.0))
            };
            let new = match k.off {
                // (a number that has risen most of its way is gone before a glide is worth it; a word that stands there would stay covered)
                Some(o) if n.rise.is_some_and(|r| r < 0.8 * n.size[1]) || free(o) => Some(o),
                None if t - k.since < WAIT => None,
                // near to where it was; first where it can stay for as long as it rises
                was => nearest(n, was.unwrap_or(0.), true, &room, &taken, page).or_else(|| nearest(n, was.unwrap_or(0.), false, &room, &taken, page)),
            };
            if new != k.off {
                k.from = was.or(new).unwrap_or(0.);
                (k.off, k.since) = (new, since);
            }
            if let (true, Some(o)) = (self.paused, k.off) {
                k.from = o;
            }
            if let (Some(o), Some(now)) = (k.off, k.now(t)) {
                taken.push((room(y(o)), n.rise.filter(|r| *r > 0.)));
                *left -= (!n.rank.first()) as usize;
                out[i] = Some([x, y(now)]);
            }
        }
        out
    }
}
/// The free place nearest to `was`, up or down. `whole`: free for all of its way up, not only now.
fn nearest(n: &Note, was: f64, whole: bool, room: &impl Fn(f64) -> Room, taken: &[(Room, Option<f64>)], page: [f64; 2]) -> Option<f64> {
    let (half, rise) = (n.size[1] / 2., n.rise.unwrap_or(0.));
    let start = (n.at[1] + was).min(page[1] - half).max(half);
    let sides = room(0.);
    // from where to where its middle can't be
    let mut shut: Vec<[f64; 2]> = vec![];
    for (t, rises) in taken.iter().filter(|(t, _)| sides[0] < t[2] && t[0] < sides[2]) {
        let now = [t[1] - half - AIR, t[3] + half + AIR];
        match rises {
            None => shut.push([now[0], now[1] + if whole { rise } else { 0. }]),
            Some(r) => shut.extend([now, now.map(|y| y - r + rise)]),
        }
    }
    let slide = |down: bool| {
        let mut y = start;
        let next = |y: f64| {
            let there = shut.iter().filter(|s| s[0] < y && y < s[1]);
            if down {
                there.map(|s| s[1]).reduce(f64::max)
            } else {
                there.map(|s| s[0]).reduce(f64::min)
            }
        };
        while let Some(edge) = next(y) {
            y = edge;
            if (y - n.at[1]).abs() > n.far {
                return None;
            }
        }
        (y - half >= 0. && y + half <= page[1]).then_some(y)
    };
    let y = match (slide(true), slide(false)) {
        (Some(a), Some(b)) => Some(if (b - start).abs() < (a - start).abs() { b } else { a }),
        (a, b) => a.or(b),
    };
    y.map(|y| y - n.at[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: [f64; 2] = [1000., 600.];
    fn note(id: u64, rank: Rank, x: f64, y: f64) -> Note {
        Note { id, rank, at: [x, y], size: [80., 16.], far: 60., rise: None, born: 0. }
    }
    fn settle(notes: &[Note], taken: &[Room], busy: f64) -> Vec<Option<[f64; 2]>> {
        Places::default().settle(0., notes, taken, PAGE, busy)
    }

    #[test]
    fn the_important_one_stays() {
        let got = settle(&[note(0, Rank::Fight, 500., 300.), note(1, Rank::Dodge, 500., 304.)], &[], 0.);
        assert_eq!(got, [Some([500., 284.]), Some([500., 304.])], "the other above it, the shorter way");
    }
    #[test]
    fn nothing_covers_anything() {
        let bars: Vec<Room> = (0..12).map(|i| [440. + 9. * i as f64, 250. + 11. * i as f64, 504. + 9. * i as f64, 256. + 11. * i as f64]).collect();
        let ranks = [Rank::Past, Rank::Number, Rank::Danger, Rank::LastHit];
        let notes: Vec<Note> = (0..16).map(|i| note(i, ranks[i as usize % 4], 450. + 7. * i as f64, 260. + 6. * i as f64)).collect();
        let got = settle(&notes, &bars, 0.);
        let rooms: Vec<Room> = got.iter().flatten().map(|p| [p[0] - 40., p[1] - 8., p[0] + 40., p[1] + 8.]).collect();
        assert!(rooms.len() > 2, "{}", rooms.len());
        assert_eq!(crate::room::pairs(&rooms), 0);
        assert!(rooms.iter().all(|r| bars.iter().all(|b| !meet(r, b))));
        assert!(got.iter().zip(&notes).all(|(g, n)| g.is_none_or(|g| (g[1] - n.at[1]).abs() <= n.far)));
    }
    #[test]
    fn at_the_edge() {
        let got = settle(&[note(0, Rank::Fight, 990., 300.), note(1, Rank::Fight, 1010., 300.), note(2, Rank::Fight, 500., 2.)], &[], 0.);
        assert_eq!(got, [Some([958., 300.]), None, Some([500., 8.])], "pushed in, left out, pushed in");
        assert_eq!(settle(&[note(0, Rank::Dodge, 500., 300.)], &[[0., 200., 1000., 400.]], 0.), [None], "no room within reach");
    }
    #[test]
    fn ends_with_any_numbers() {
        // (edges that do not add up exactly must not keep it going for ever)
        for i in 0..3000 {
            let v = |k: usize| ((i * 7919 + k * 104_729) % 100_003) as f64 / 100_003.;
            let bars: Vec<Room> = (0..8).map(|b| [300., 200. + 90. * v(b), 700., 206. + 90. * v(b) + v(b + 9)]).collect();
            let n = Note { size: [80. * v(21), 13. * v(22) + 5.], far: 200., rise: Some(40. * v(23)), ..note(0, Rank::Fight, 500., 240. + 20. * v(20)) };
            settle(&[n], &bars, 0.);
        }
    }
    #[test]
    fn less_in_a_big_fight() {
        let notes: Vec<Note> =
            (0..20).map(|i| note(i, if i < 14 { Rank::Fight } else { Rank::LastHit }, 100. + 85. * (i % 10) as f64, 200. + 200. * (i / 10) as f64)).collect();
        let shown = |busy: f64| settle(&notes, &[], busy).iter().flatten().count();
        assert_eq!((shown(0.), shown(1.)), (16, 12), "the last hits always, of the others ten and six");
        let past = [note(0, Rank::Past, 300., 300.)];
        assert_eq!((settle(&past, &[], 0.)[0].is_some(), settle(&past, &[], 1.)[0]), (true, None));
    }
    #[test]
    fn keeps_its_place() {
        let mut p = Places::default();
        let bar = |y: f64| [450., y, 550., y + 6.];
        let mut at = |t: f64, y: f64, b: f64| p.settle(t, &[note(7, Rank::Fight, 500., y)], &[bar(b)], PAGE, 0.)[0].unwrap()[1];
        // over the bar, and there it stays when the bar goes, relative to what it belongs to
        assert_eq!(at(0., 300., 302.), 290.);
        assert_eq!((at(30., 300., 400.), at(60., 310., 400.)), (290., 300.));
        // a bar comes: it glides away from it, and the same moment again shows the same
        assert_eq!(at(100., 310., 296.), 300.);
        let half = at(175., 310., 296.);
        assert!(half > 300. && half < 314. && half == at(175., 310., 296.), "{half}");
        assert_eq!(at(260., 310., 296.), 314.);
        // back in time: as if it were new
        assert_eq!(at(200., 310., 400.), 310.);
    }
    #[test]
    fn the_same_after_a_jump() {
        let (wish, far, near) = (note(7, Rank::Fight, 500., 300.), [450., 400., 550., 406.], [450., 302., 550., 308.]);
        let new = settle(&[wish], &[far], 0.);
        let mut p = Places::default();
        // pushed aside by a bar that then goes: it stays aside, until somebody jumps to this moment
        p.settle(100., &[wish], &[near], PAGE, 0.);
        assert_ne!(p.settle(100., &[wish], &[far], PAGE, 0.), new);
        p.clear();
        assert_eq!(p.settle(100., &[wish], &[far], PAGE, 0.), new);
        // the same while files arrive and time stands, but not while it plays
        p.settle(200., &[wish], &[near], PAGE, 0.);
        p.arriving(230.);
        let kept = p.settle(490., &[wish], &[far], PAGE, 0.);
        assert_ne!(kept, new);
        p.arriving(490.);
        assert_eq!(p.settle(490., &[wish], &[far], PAGE, 0.), new);
        // and twice a second it goes back to where it belongs by itself
        p.settle(490., &[wish], &[near], PAGE, 0.);
        p.settle(510., &[wish], &[far], PAGE, 0.);
        assert_eq!(p.settle(700., &[wish], &[far], PAGE, 0.), new);
    }
    #[test]
    fn played_and_jumped_to_it_may_be_on_other_sides() {
        // a wide bar with room over it and under it, nearly as far: the one that was there stays over it, a new one goes under it
        let (wish, bar) = (note(7, Rank::Number, 500., 300.), |y: f64| [[400., y, 600., y + 40.]]);
        let mut p = Places::default();
        p.settle(0., &[wish], &bar(281.), PAGE, 0.);
        let y = [p.settle(200., &[wish], &bar(279.), PAGE, 0.), settle(&[wish], &bar(279.), 0.)].map(|x| x[0].unwrap()[1] - 300.);
        assert_eq!(y, [-31., 31.], "each within reach, and the two further apart than one may go");
        assert!(y.iter().all(|y| y.abs() <= wish.far) && y[1] - y[0] > wish.far);
    }
    /// Numbers over three heads that pass each other, words beside them, and bars that move: all by the time alone.
    fn fight(t: f64) -> (Vec<Note>, Vec<Room>) {
        let head = |i: usize| [500. + 60. * (t / 700. + i as f64 * 2.).sin(), 300. + 25. * (t / 900. + i as f64).cos()];
        let mut notes = vec![];
        for n in 0..260 {
            // (about five a second, and now and then nobody hits for a while)
            let v = |k: usize| ((n * 7919 + k * 104_729) % 10_007) as f64 / 10_007.;
            let born = 200. * n as f64 + 170. * v(1) + 2500. * (n / 40) as f64;
            let age = (t - born) / 900.;
            if (0. ..1.).contains(&age) {
                let (up, [x, y]) = (44. * (1. - (1. - age).powi(2)), head(n % 3));
                notes.push(Note { rise: Some(44. - up), born, size: [30. + 10. * v(2), 16.], ..note(1000 + n as u64 * 31 % 977, Rank::Number, x + 26. * (n % 5) as f64 - 52., y - 20. - up) });
            }
        }
        (0..3).for_each(|i| notes.push(note(i as u64, [Rank::Dodge, Rank::Danger, Rank::Past][i], head(i)[0], head(i)[1] - 30.)));
        (notes, (0..3).map(head).map(|[x, y]| [x - 50., y - 8., x + 50., y + 8.]).collect())
    }
    fn until(p: &mut Places, t: f64) -> Vec<Option<[f64; 2]>> {
        for s in p.steps(t, PAGE, |t| fight(t).0.iter().all(|n| n.rise.is_none())) {
            let (n, bars) = fight(s);
            p.step(s, &n, &bars, PAGE, 0.);
        }
        let (n, bars) = fight(t);
        p.shown(t, &n, &bars, PAGE, 0.)
    }
    #[test]
    fn a_jump_shows_what_playing_shows() {
        // at whatever pace: pictures of 60 a second, and at sixteen times the speed on a slow computer
        let (mut other, mut words) = (0, 0);
        for pace in [1000. / 60., 70., 331.] {
            let mut played = Places::default();
            for i in 1.. {
                let t = f64::from(i) * pace;
                if t > 60_000. {
                    break;
                }
                until(&mut played, t);
                if i % 7 == 0 {
                    // (paused, as whoever looks closely does)
                    let (mut a, mut b) = (played.clone(), Places::default());
                    (a.paused, b.paused) = (true, true);
                    let (a, b) = (until(&mut a, t), until(&mut b, t));
                    words += a.len();
                    assert_eq!(a, b, "{t}");
                    other += fight(t).0.iter().zip(settle(&fight(t).0, &fight(t).1, 0.)).zip(&a).filter(|((_, new), a)| new != *a).count();
                }
            }
        }
        assert!(words > 3000 && other > words / 50, "without that they would differ: {other} of {words}");
    }
    #[test]
    fn a_panel_folded_and_unfolded_leaves_all_as_it_was() {
        let panel = [[400., 230., 700., 300.]];
        let at = |p: &mut Places, t: f64, panels: &[Room]| {
            p.panels(t, panels);
            let with = |t: f64| (fight(t).0, [&fight(t).1, panels].concat());
            for s in p.steps(t, PAGE, |t| fight(t).0.iter().all(|n| n.rise.is_none())) {
                p.step(s, &with(s).0, &with(s).1, PAGE, 0.);
            }
            p.shown(t, &with(t).0, &with(t).1, PAGE, 0.)
        };
        let mut other = 0;
        for i in 1..200 {
            let t = 137. * f64::from(i);
            let mut p = Places { paused: true, ..Default::default() };
            let [open, folded, again] = [&panel[..], &[], &panel].map(|x| at(&mut p, t, x));
            assert_eq!(open, again, "{t}");
            other += (open != folded) as u32;
        }
        assert!(other > 20, "{other}");
    }
    #[test]
    fn a_second_further_is_only_that_second() {
        let mut p = Places { paused: true, ..Default::default() };
        let mut go = |t: f64, panels: &[Room]| {
            p.panels(t, panels);
            let steps = p.steps(t, PAGE, |_| false);
            steps.iter().for_each(|s| drop(p.step(*s, &[], &[], PAGE, 0.)));
            p.shown(t, &[], &[], PAGE, 0.);
            steps.len()
        };
        go(20_099., &[]);
        assert_eq!((go(21_099., &[]), go(22_098., &[[0., 0., 9., 9.]])), (10, 10));
        // the same moment with another panel, and further than that: anew
        assert!(go(22_098., &[]) > 20 && go(30_000., &[]) > 20);
    }
    #[test]
    fn it_looks_back_only_so_far() {
        let mut p = Places::default();
        let all = p.steps(60_042., PAGE, |_| false);
        assert_eq!((all[0], all.len(), *all.last().unwrap()), (54_500., 56, 60_000.));
        p.step(60_000., &[], &[], PAGE, 0.);
        assert!(p.steps(60_099., PAGE, |_| false).is_empty());
        assert_eq!(p.steps(60_260., PAGE, |_| false), [60_100., 60_200.]);
        p.clear();
        assert_eq!(p.steps(60_142., PAGE, |t| t < 60_000.)[0], 59_500.);
        assert_eq!(Places::default().steps(42., PAGE, |_| false), [0.]);
    }
    #[test]
    fn a_word_under_a_panel_is_left_out_played_or_jumped_to() {
        // the word of a ping comes to lie under the champion's bar, which is too high to go round
        let (ping, bar) = (|y: f64| note(7, Rank::Number, 500., y), [[300., 480., 700., 600.]]);
        let mut p = Places::default();
        assert!(p.settle(0., &[ping(460.)], &bar, PAGE, 0.)[0].is_some());
        assert_eq!((p.settle(30., &[ping(570.)], &bar, PAGE, 0.), settle(&[ping(570.)], &bar, 0.)), (vec![None], vec![None]));
        // a number at the end of its way stays the moment it still has
        let end = |y: f64| Note { rise: Some(0.), ..ping(y) };
        p.clear();
        p.settle(0., &[end(460.)], &bar, PAGE, 0.);
        assert!(p.settle(30., &[end(570.)], &bar, PAGE, 0.)[0].is_some());
    }
    #[test]
    fn a_pause_ends_a_glide() {
        let mut p = Places::default();
        let mut at = |t: f64, b: f64, paused: bool| {
            p.paused = paused;
            p.settle(t, &[note(7, Rank::Fight, 500., 300.)], &[[450., b, 550., b + 6.]], PAGE, 0.)[0].unwrap()[1]
        };
        assert_eq!(at(0., 400., false), 300.);
        at(100., 302., false);
        let half = at(175., 302., false);
        assert!(half < 300. && half > 290., "{half}");
        assert_eq!((at(175., 302., true), at(180., 302., false)), (290., 290.), "all the way, and it does not go back when it plays on");
    }
    #[test]
    fn who_was_there_first() {
        let mut p = Places::default();
        let (a, b) = (note(9, Rank::Number, 500., 300.), Note { born: 20., ..note(3, Rank::Number, 500., 300.) });
        p.settle(0., &[a], &[], PAGE, 0.);
        let got = p.settle(20., &[b, a], &[], PAGE, 0.);
        assert_eq!(got[1], Some([500., 300.]), "the older one stays, whatever the order they come in");
        assert!(got[0].is_some_and(|g| (g[1] - 300.).abs() >= 16.));
    }
    #[test]
    fn numbers_do_not_catch_up() {
        // the older one is nearly up, the younger one rises after it: apart now and at the end
        let mut p = Places::default();
        let n = |id: u64, up: f64| Note { rise: Some(44. - up), ..note(id, Rank::Number, 500., 300. - up) };
        let mut was = None;
        for s in 0..20 {
            let up = |age: f64| 44. * (1. - (1. - age).powi(2));
            let got = p.settle(30. * s as f64, &[n(1, up(0.4 + 0.03 * s as f64)), n(2, up(0.03 * s as f64))], &[], PAGE, 0.);
            let y = [got[0].unwrap()[1], got[1].unwrap()[1]];
            assert!((y[0] - y[1]).abs() >= 16., "{y:?}");
            let off = y[1] - (300. - up(0.03 * s as f64));
            assert!(was.is_none_or(|w: f64| (w - off).abs() < 1e-9), "never moved aside");
            was = Some(off);
        }
    }
    #[test]
    fn room_for_all_of_the_way_up() {
        let n = Note { rise: Some(40.), ..note(0, Rank::Number, 500., 300.) };
        // a bar 25 above: it would run into it, so it begins over it or low enough
        let y = settle(&[n], &[[450., 262., 550., 268.]], 0.)[0].unwrap()[1];
        assert!(y + 8. <= 262. || y - 8. - 40. >= 268., "{y}");
    }
}
