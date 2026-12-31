//! The spells over a champion's health bar: what is ready, and how long the others still take. As the review in the game has them, with the rule of the
//! key spells for enemies: only what the player's side saw, and only what they can know to be learned.
use crate::more::team_of;
use crate::{ChampionNow, Replay};
use ovr_format::Ms;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Above {
    /// Q W E R D F.
    pub slot: u8,
    /// Until it is ready; 0: it is.
    pub left: Ms,
    /// How much of the whole wait that is, 0-1.
    pub part: f64,
    /// False: the number is only about right.
    pub sure: bool,
    /// False: nothing can be said of it. An enemy's that nobody saw used, or one used without a word on how long it takes.
    pub known: bool,
}
/// In a fight there is room for the ultimate and the summoner spells alone.
const FEW: [u8; 3] = [3, 4, 5];
const ALL: [u8; 6] = [0, 1, 2, 3, 4, 5];
/// More than two against two, so close to each other.
const MANY: usize = 5;
const CLOSE: f64 = 1500.;
/// A fight is one for so long after, so that nothing jumps when somebody steps in and out; asked at every `STEP`.
const STAYS: Ms = 4000;
const STEP: Ms = 500;

/// Whether `h` stands in a fight, as the side of `me` sees it: whom it does not see is not told by it, `h` neither: who comes out of the dark would show
/// where they came from. (`calm::busy` is about `me`, who may be dead.)
fn crowded(all: &[ChampionNow], me: u8, h: u8) -> bool {
    let known = |c: &ChampionNow| c.seen_by_enemy || team_of(c.player) == team_of(me);
    let Some(at) = all.iter().find(|c| c.player == h && known(c)).map(|c| c.at) else { return false };
    let there = all.iter().filter(|c| !c.dead && known(c));
    there.filter(|c| (c.at[0] - at[0]).hypot(c.at[1] - at[1]) < CLOSE).count() >= MANY
}

/// Where such a spell stands in the picture: whose it is, which, its middle and half its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Icon {
    pub player: u8,
    pub slot: u8,
    pub at: [f64; 2],
    pub half: f64,
}
/// The pointer is on one up to so far beside it, for they are small and move.
const NEAR: f64 = 8.;
/// A hand that trembles by so much rests.
const RESTS: f64 = 3.;
fn rests(p: [f64; 2], from: [f64; 2]) -> bool {
    (p[0] - from[0]).hypot(p[1] - from[1]) <= RESTS
}
impl Icon {
    /// How far a place is beside it; 0: on it.
    fn beside(&self, p: [f64; 2]) -> f64 {
        let [x, y] = [0, 1].map(|i| ((p[i] - self.at[i]).abs() - self.half).max(0.));
        x.hypot(y)
    }
    fn off_middle(&self, p: [f64; 2]) -> f64 {
        (p[0] - self.at[0]).hypot(p[1] - self.at[1])
    }
    fn is(&self, (player, slot): (u8, u8)) -> bool {
        self.player == player && self.slot == slot
    }
}
/// Which of them the pointer took. While it rests it keeps that one, however far the champion runs; nothing that comes by under a resting pointer is taken.
#[derive(Debug, Default)]
pub struct Hover {
    held: Option<Held>,
    /// Where the pointer was last.
    last: Option<[f64; 2]>,
    /// It was closed with the pointer here, and stays so until that moves.
    shut: Option<[f64; 2]>,
}
#[derive(Debug)]
struct Held {
    who: (u8, u8),
    from: [f64; 2],
    /// The followed team saw the champion since. (Who looks with everybody's eyes can point at one it does not see.)
    seen: bool,
}
impl Hover {
    /// Whose spell, and which.
    pub fn held(&self) -> Option<(u8, u8)> {
        self.held.as_ref().map(|h| h.who)
    }
    /// Whether it may stay for now; `seen`: whether the followed team sees a champion.
    pub fn stays(&self, all: &[Icon], seen: impl Fn(u8) -> bool) -> bool {
        self.held.as_ref().is_none_or(|h| seen(h.who.0) || !h.seen && all.iter().any(|i| i.is(h.who)))
    }
    /// `all`: those of the last picture, the nearer ones to the eye later; `p`: the pointer; None: it is elsewhere, or pulls the map.
    pub fn on(&mut self, all: &[Icon], p: Option<[f64; 2]>, seen: impl Fn(u8) -> bool) -> Option<(u8, u8)> {
        let Some(p) = p else {
            *self = Hover::default();
            return None;
        };
        let moved = self.last.replace(p) != Some(p);
        if self.held.as_ref().is_some_and(|h| rests(p, h.from)) {
            if !self.stays(all, &seen) {
                self.close();
            }
        } else if self.shut.is_none_or(|from| !rests(p, from)) {
            (self.held, self.shut) = (None, None);
            let near = all.iter().rev().filter(|i| moved && i.beside(p) <= NEAR).min_by(|a, b| a.off_middle(p).total_cmp(&b.off_middle(p)));
            self.held = near.map(|i| Held { who: (i.player, i.slot), from: p, seen: false });
        }
        if let Some(h) = &mut self.held {
            h.seen |= seen(h.who.0);
        }
        self.held()
    }
    /// A button or a key ends it. False: there was nothing.
    pub fn close(&mut self) -> bool {
        let was = self.held.take();
        self.shut = was.as_ref().map(|h| h.from).or(self.shut);
        was.is_some()
    }
}

impl Replay {
    /// Who stands in a fight, or did a moment ago. By the moment alone, so that a jump shows what playing shows.
    pub fn in_fights(&self, me: u8, t: Ms) -> [bool; 10] {
        let last = t - t % STEP;
        let mut out = [false; 10];
        for at in (0..=STAYS / STEP).filter_map(|i| last.checked_sub(i * STEP)) {
            let all = self.champions(f64::from(at));
            (0..10).for_each(|h| out[usize::from(h)] |= crowded(&all, me, h));
        }
        out
    }
    /// Over the bar of `h` as the side of `me` knows it. `fight`: see `in_fights`. What nobody has learned yet is not in it.
    pub fn above(&self, me: u8, h: u8, t: Ms, fight: bool) -> Vec<Above> {
        let foe = team_of(h) != team_of(me);
        let ready = if foe { [None; 6] } else { self.score(h, t).ready_at };
        let one = |slot: u8| {
            let at = if foe { self.cast_seen(h, slot, t) } else { ready[usize::from(slot)] };
            let learned = slot > 3 || if foe { self.key_left(h, slot, t).is_some() } else { at.is_some() || self.rank(h, slot, t) != Some(0) };
            let left = at.map_or(0, |a| a.saturating_sub(t));
            let part = self.waiting(Some(team_of(me)), h, slot, t).map_or(0., |(from, to)| f64::from(to - t) / f64::from(to - from));
            learned.then(|| Above { slot, left, part, sure: !self.doubtful(h, slot, t, foe), known: self.known_wait(h, slot, t, foe) })
        };
        let slots = if fight { &FEW[..] } else { &ALL[..] };
        slots.iter().filter_map(|s| one(*s)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_format::*;

    /// Four spells of 5 beside each other, the first with its middle at `x`.
    fn row(x: f64) -> Vec<Icon> {
        (0..4).map(|slot| Icon { player: 5, slot, at: [x + 21. * f64::from(slot), 50.], half: 9.5 }).collect()
    }
    const ALWAYS: fn(u8) -> bool = |_| true;
    #[test]
    fn the_nearest_around_the_pointer() {
        let on = |p| Hover::default().on(&row(100.), Some(p), ALWAYS);
        assert_eq!(on([100., 50.]), Some((5, 0)));
        assert_eq!(on([83., 50.]), Some((5, 0)), "beside it");
        assert_eq!(on([112., 67.]), Some((5, 1)), "below, between two");
        assert_eq!((on([80., 50.]), on([100., 69.])), (None, None), "too far");
        assert_eq!(Hover::default().on(&[], Some([100., 50.]), ALWAYS), None);
    }
    #[test]
    fn while_the_mouse_rests_it_stays_however_far_they_run() {
        let mut h = Hover::default();
        let p = Some([100., 50.]);
        assert_eq!(h.on(&row(100.), p, ALWAYS), Some((5, 0)));
        assert_eq!(h.on(&row(79.), Some([102., 51.]), ALWAYS), Some((5, 0)), "another one is under it now");
        assert_eq!(h.on(&row(900.), p, ALWAYS), Some((5, 0)));
        assert_eq!(h.on(&[], p, ALWAYS), Some((5, 0)), "out of the picture, but not out of sight");
        assert_eq!(h.on(&row(79.), Some([104., 50.]), ALWAYS), Some((5, 1)), "the mouse moves");
        assert_eq!(h.on(&row(900.), Some([110., 50.]), ALWAYS), None);
        assert_eq!(h.on(&row(110.), Some([110., 50.]), ALWAYS), None, "who runs under a resting mouse opens nothing");
    }
    #[test]
    fn it_goes_when_the_team_loses_sight() {
        let (mut h, all, p) = (Hover::default(), row(100.), Some([100., 50.]));
        assert_eq!(h.on(&all, p, ALWAYS), Some((5, 0)));
        assert!(h.stays(&[], ALWAYS) && !h.stays(&all, |_| false));
        assert_eq!(h.on(&all, p, |_| false), None);
        assert_eq!(h.on(&all, p, ALWAYS), None, "until the mouse moves");
        // with everybody's eyes one can point at whom the team does not see
        assert_eq!(h.on(&all, Some([106., 50.]), |_| false), Some((5, 0)));
        assert!(h.stays(&all, |_| false) && !h.stays(&[], |_| false));
    }
    #[test]
    fn a_button_a_key_or_a_pull_closes_it() {
        let (mut h, all, p) = (Hover::default(), row(100.), Some([100., 50.]));
        assert!(!h.close(), "nothing is open");
        assert_eq!(h.on(&all, p, ALWAYS), Some((5, 0)));
        assert!(h.close());
        assert_eq!(h.on(&all, Some([101., 50.]), ALWAYS), None, "it does not come back by itself");
        assert_eq!(h.on(&all, Some([106., 50.]), ALWAYS), Some((5, 0)));
        assert_eq!(h.on(&all, None, ALWAYS), None, "the map is pulled");
        assert_eq!(h.held(), None);
    }
    /// Blue's 0 and 1, red's 5 at level 6, seen for the first 5 s. Everybody used Q at 4 s, the ultimate at 9 s and Flash at 4 s.
    /// `n` of blue's stand together with red's, the others far off.
    fn game(n: usize) -> Replay {
        game_at(n, Steps::new([(0, 6)]))
    }
    fn game_at(n: usize, level: Steps) -> Replay {
        let casts = vec![(4000, 0, 14_000), (4000, 4, 304_000), (9000, 3, 89_000)];
        let pressed = (0..10).flat_map(|h| crate::waits::presses(h, &casts)).collect();
        let table = PlayerTable { level, cooldowns: casts, ..Default::default() };
        let mut champions = vec![Champion { places: Places::new(&[[500, 500]; 301]), ..Default::default() }; 10];
        champions[5].seen = vec![(0, 5000)];
        champions[n..5].iter_mut().for_each(|c| c.places = Places::new(&[[9000, 9000]; 301]));
        let meta = Meta { end: 30_000, players: vec![Player::default(); 10], ..Default::default() };
        let ranks = vec![vec![(0, 0, 1), (0, 3, 1)]; 10];
        let f = write(
            &meta,
            &Tables { players: vec![table; 10], ..Default::default() },
            None,
            Some(&Shown { ranks, ..Default::default() }),
            &[Segment { champions, casts: pressed, ..Default::default() }],
        );
        let mut r = Replay::default();
        r.push(&f).unwrap();
        r
    }
    fn says(r: &Replay, h: u8) -> Vec<(u8, Ms)> {
        r.above(0, h, 10_000, false).iter().map(|a| (a.slot, a.left)).collect()
    }
    #[test]
    fn a_friend_is_known_well() {
        // (W and E are not learned)
        assert_eq!(says(&game(5), 1), [(0, 4000), (3, 79_000), (4, 294_000), (5, 0)]);
    }
    #[test]
    fn of_an_enemy_only_what_was_seen() {
        let r = game(5);
        let all = says(&r, 5);
        assert_eq!(all, [(0, 4000), (1, 0), (2, 0), (3, 0), (4, 294_000), (5, 0)], "nobody saw the ultimate");
        let board = r.score_for(Some(Team::Blue), 5, 10_000).ready_at;
        assert!(all.iter().all(|a| a.1 == board[usize::from(a.0)].map_or(0, |x| x - 10_000)), "as the scoreboard");
    }
    #[test]
    fn what_nobody_saw_used_is_not_ready_but_unknown() {
        let known = |h| game(5).above(0, h, 10_000, false).iter().map(|a| a.known).collect::<Vec<_>>();
        assert_eq!(known(5), [true, false, false, false, true, false]);
        assert_eq!(known(1), [true; 4], "of one's own side all is known");
    }
    #[test]
    fn a_level_nobody_saw_tells_nothing() {
        // level 1 at the last look, 6 since
        let r = game_at(5, Steps::new([(0, 1), (6000, 6)]));
        assert_eq!(r.above(0, 5, 10_000, false).iter().map(|a| a.slot).collect::<Vec<_>>(), [0, 4, 5]);
    }
    #[test]
    fn a_fight_has_room_for_few() {
        assert_eq!(game(5).above(0, 5, 10_000, true).iter().map(|a| a.slot).collect::<Vec<_>>(), [3, 4, 5]);
        assert!(game(5).in_fights(0, 10_000)[1]);
        assert!(!game(2).in_fights(0, 20_000)[1], "red's five are there too, but out of sight: that must not show");
    }
    /// Red's 5 stands among all five of blue's, who see them until 5 s.
    #[test]
    fn who_was_out_of_sight_was_in_no_fight() {
        assert_eq!([4900, 10_000].map(|t| game(5).in_fights(0, t)[5]), [true, false]);
        assert!(game(5).in_fights(5, 10_000)[5], "their own side knows it");
    }
    /// Red's 5 is seen until 5 s and makes it five with four of blue's.
    #[test]
    fn a_fight_stays_one_for_a_while() {
        assert_eq!([4900, 8000, 9900].map(|t| game(4).in_fights(0, t)[0]), [true, true, false]);
    }
    #[test]
    fn how_much_is_left() {
        let part: Vec<_> = game(5).above(0, 1, 10_000, false).iter().map(|a| (a.part * 100.).round()).collect();
        assert_eq!(part, [40., 99., 98., 0.]);
    }
}
