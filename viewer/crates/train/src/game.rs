//! One round: the player walks with the right mouse button, enemies walk around them and cast. Spells are never faster than in the game: it gets
//! harder with more enemies, less time between their shots, and better aim.
//!
//! Every shot by itself can be walked out of when it is cast, by a player who takes [`REACT`] to see it. Two at once may ask for more.
use crate::aim::{aim, way, Habit, Target, Way};
use crate::book::Shot;
use crate::shot::Live;
use crate::tally::{Seen, Tally, Why};
use crate::{ahead, far, At, Dice, BODY};

/// The round goes on in steps of this many milliseconds.
pub const STEP: u32 = 5;
/// How far from the middle of a lane the player gets.
const ARENA: f64 = 1300.;
pub const LIVES: u32 = 3;
pub const LEVELS: u32 = 10;
/// Until the first shot: the hand comes from the button that began the round.
const LEAD_IN: f64 = 4000.;
/// A level lasts so long.
const LEVEL_MS: f64 = 12_000.;
/// After a hit nothing hits for so long.
const GRACE: f64 = 1000.;
/// A quick player sees a cast and has clicked after this; at the first level there is more time.
pub const REACT: f64 = 260.;
const REACT_FIRST: f64 = 360.;
/// One enemy rests for so long after a cast.
const REST: f64 = 900.;
const FOE_SPEED: f64 = 335.;
/// Who has stood for longer than this waits for the shots instead of walking. Walking takes back half its time of it, so that one step aside from
/// standing is not enough, and no more than this counts.
const IDLE_MS: f64 = 250.;
const STOOD_MOST: f64 = 800.;
/// Out of sight to the side of the player.
const UNSEEN: f64 = 1700.;
/// In the brushes whose middle is so far from the round's there is a ward. Enemies walk 700 out of the arena, and half a brush is up to 500 long.
const WARDED: f64 = ARENA + 1200.;
/// So long after they came they cast.
const COMING: f64 = 700.;
/// What a dodged shot is worth, more for each one before it in a row and when it was close.
const POINTS: u32 = 100;
const FLASH: f64 = 400.;
/// (short: here it is to be practised)
pub const FLASH_AGAIN: f64 = 20_000.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Three lives, and it gets harder.
    Survive,
    /// Without an end, always at this level.
    Practice(u32),
}
#[derive(Clone, Debug)]
pub struct Settings {
    pub mode: Mode,
    /// Units a second.
    pub speed: f64,
    /// Around where on the map.
    pub middle: At,
    /// What the enemies may cast; those of one champion are one enemy's. At most five champions, more are left out.
    /// Who comes first is there from the first level on.
    pub shots: Vec<Shot>,
    pub seed: u64,
}
/// Somebody who walks straight to `to` and stands there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walker {
    pub at: At,
    pub to: At,
    pub speed: f64,
}
impl Walker {
    /// Where they will be in so many milliseconds.
    pub fn after(&self, ms: f64) -> At {
        let way = far(self.at, self.to);
        ahead(self.at, self.to, (self.speed * ms.max(0.) / 1000.).min(way))
    }
    pub fn stands(&self) -> bool {
        far(self.at, self.to) < 1.
    }
    /// Units a second, to the east and north.
    pub fn goes(&self) -> At {
        let p = ahead(self.at, self.to, if self.stands() { 0. } else { self.speed });
        [p[0] - self.at[0], p[1] - self.at[1]]
    }
    /// One step; along a wall where one is in the way.
    pub(crate) fn step(&mut self, ms: f64, open: &dyn Fn(At, At) -> bool) {
        let (from, p) = (self.at, self.after(ms));
        if open(from, p) {
            self.at = p;
            return;
        }
        let long = far(from, p);
        let turn = (p[0] - from[0]).atan2(p[1] - from[1]);
        let aside = [30f64, -30., 60., -60., 80., -80.].map(|a| {
            let (s, c) = (turn + a.to_radians()).sin_cos();
            [from[0] + s * long, from[1] + c * long]
        });
        match aside.into_iter().find(|q| open(from, *q)) {
            Some(q) => self.at = q,
            None => self.to = self.at,
        }
    }
}

pub struct Foe {
    pub champion: &'static str,
    pub name: &'static str,
    pub walk: Walker,
    shots: Vec<Shot>,
    /// Stands and casts until then, and does not cast again before.
    busy: f64,
    ready: f64,
    /// When they came to where they are; None: not there yet.
    pub came: Option<u32>,
    /// Around the player: the direction it likes, and when it takes another.
    side: f64,
    turns: f64,
}
impl Foe {
    pub fn shots(&self) -> &[Shot] {
        &self.shots
    }
}
/// What happened in a step, for sounds and words.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// `points`: none for who waited for it.
    Dodged { close: bool, points: u32 },
    Hit { by: String, why: Why },
    Level(u32),
    Over,
}
/// A shot that is still to come or on its way, and what the player did since it began.
pub struct Under {
    pub live: Live,
    /// 0-4
    pub foe: usize,
    pub how: Way,
    /// It would have hit somebody who did nothing.
    pub threat: bool,
    /// The player stood and waited when it began.
    idle: bool,
    seen: Seen,
    /// The least it was off by.
    gap: f64,
}
/// What the film needs of the past.
#[derive(Clone, Debug, PartialEq)]
pub struct Past {
    pub live: Live,
    pub foe: usize,
    /// It hit the player at that moment.
    pub hit: Option<f64>,
}

pub struct Game {
    middle: At,
    open: Box<dyn Fn(At, At) -> bool>,
    mode: Mode,
    /// Milliseconds of the round, always whole steps.
    now: u32,
    left_over: f64,
    pub me: Walker,
    pub foes: Vec<Foe>,
    pub under: Vec<Under>,
    pub past: Vec<Past>,
    pub tally: Tally,
    pub habit: Habit,
    level: u32,
    lives: u32,
    points: u32,
    /// Wards of the player's team: who walks into a brush there is still seen.
    pub wards: Vec<At>,
    /// How long the player has stood of late, in ms.
    stood: f64,
    next: f64,
    safe: f64,
    flash: f64,
    /// Every blink: when, and where to.
    pub blinks: Vec<(u32, At)>,
    dice: Dice,
}
impl Game {
    pub fn new(s: &Settings, open: Box<dyn Fn(At, At) -> bool>) -> Game {
        let mut dice = Dice::new(s.seed);
        let middle = clear(s.middle, &*open);
        let mut foes: Vec<Foe> = vec![];
        let mut names: Vec<&str> = s.shots.iter().map(|x| x.champion).collect();
        names.sort();
        names.dedup();
        let turn = dice.between(0., std::f64::consts::TAU);
        for shot in &s.shots {
            match foes.iter().position(|f| f.champion == shot.champion) {
                Some(i) => foes[i].shots.push(shot.clone()),
                None if foes.len() < 5 => {
                    let side = turn + foes.len() as f64 / names.len().min(5) as f64 * std::f64::consts::TAU;
                    let at = spot(middle, side, 750., (middle, &*open));
                    let walk = Walker { at, to: at, speed: FOE_SPEED };
                    foes.push(Foe { champion: shot.champion, name: shot.name, walk, shots: vec![shot.clone()], busy: 0., ready: 0., came: None, side, turns: 0. })
                }
                None => {}
            }
        }
        let level = if let Mode::Practice(l) = s.mode { l.clamp(1, LEVELS) } else { 1 };
        foes.iter_mut().take(awake(level)).for_each(|f| f.came = Some(0));
        Game {
            middle,
            open,
            mode: s.mode,
            now: 0,
            left_over: 0.,
            me: Walker { at: middle, to: middle, speed: s.speed },
            foes,
            under: vec![],
            past: vec![],
            tally: Tally::default(),
            habit: Habit::default(),
            level,
            lives: LIVES,
            points: 0,
            wards: vec![],
            stood: 0.,
            next: LEAD_IN,
            safe: 0.,
            flash: 0.,
            blinks: vec![],
            dice,
        }
    }
    /// `middles`: of the map's brushes.
    pub fn with_brush(mut self, middles: &[At]) -> Game {
        self.wards = middles.iter().filter(|p| far(self.middle, **p) < WARDED).copied().collect();
        self
    }
    pub fn points(&self) -> u32 {
        self.points
    }
    /// The player stands and waits for the shots: dodging them so is worth nothing, and they come faster.
    pub fn idle(&self) -> bool {
        self.stood > IDLE_MS
    }
    pub fn now(&self) -> f64 {
        self.now.into()
    }
    /// The moment to show: a little after the last whole step, so that everything goes on evenly whatever the screen's pace.
    pub fn shown(&self) -> f64 {
        self.now() + if self.over() { 0. } else { self.left_over }
    }
    /// Where the player is at that moment.
    pub fn me_shown(&self) -> At {
        self.me.after(self.shown() - self.now())
    }
    pub fn level(&self) -> u32 {
        self.level
    }
    /// None: they do not count.
    pub fn lives(&self) -> Option<u32> {
        (self.mode == Mode::Survive).then_some(self.lives)
    }
    pub fn over(&self) -> bool {
        self.lives() == Some(0)
    }
    /// Hit a moment ago: nothing hits now.
    pub fn safe(&self) -> bool {
        self.now() < self.safe
    }
    /// Milliseconds until there is a Flash again.
    pub fn flash_in(&self) -> f64 {
        (self.flash - self.now()).max(0.)
    }
    /// So many enemies cast at this level.
    pub fn awake(&self) -> usize {
        awake(self.level).min(self.foes.len())
    }

    /// A right click.
    pub fn go(&mut self, to: At) {
        let out = far(self.middle, to);
        let to = if out > ARENA { ahead(self.middle, to, ARENA) } else { to };
        let was = self.me;
        self.me.to = to;
        self.ordered(turned(&was, &self.me));
    }
    pub fn stop(&mut self) {
        let was = self.me;
        self.me.to = self.me.at;
        self.ordered(!was.stands());
    }
    /// Blinks towards that place; false: not ready yet.
    pub fn flash(&mut self, to: At) -> bool {
        if self.flash_in() > 0. || self.over() {
            return false;
        }
        // (over walls, but not into one)
        let long = far(self.me.at, to).min(FLASH);
        let there = (0..=20).map(|i| ahead(self.me.at, to, long * (1. - f64::from(i) / 20.))).find(|p| (self.open)(*p, *p));
        let there = there.unwrap_or(self.me.at);
        (self.me.at, self.me.to) = (there, there);
        self.flash = self.now() + FLASH_AGAIN;
        self.blinks.push((self.now, there));
        self.ordered(true);
        true
    }
    /// The player did something: what does that change for the shots on their way?
    fn ordered(&mut self, changed: bool) {
        let (now, me) = (self.now(), self.me);
        for u in &mut self.under {
            let out = u.live.hits(now, |t| me.after(t - now)).is_none();
            u.seen.order(now, changed, out);
        }
    }

    /// So many milliseconds later.
    pub fn go_on(&mut self, ms: f64) -> Vec<Event> {
        let mut events = vec![];
        self.left_over += ms.max(0.);
        while self.left_over >= f64::from(STEP) && !self.over() {
            self.left_over -= f64::from(STEP);
            self.step(&mut events);
        }
        events
    }
    fn step(&mut self, events: &mut Vec<Event>) {
        let was = self.now();
        self.now += STEP;
        let now = self.now();
        self.me.step(f64::from(STEP), &*self.open);
        let more = if !self.me.stands() { -f64::from(STEP) / 2. } else if now > LEAD_IN { f64::from(STEP) } else { 0. };
        self.stood = (self.stood + more).clamp(0., STOOD_MOST);
        self.foes_come();
        self.foes_walk(now);
        self.shots_fly(was, now, events);
        if self.over() {
            events.push(Event::Over);
            return;
        }
        if self.mode == Mode::Survive {
            let level = (1 + (now / LEVEL_MS) as u32).min(LEVELS);
            if level > self.level {
                self.level = level;
                events.push(Event::Level(level));
            }
        }
        if now >= self.next {
            let pause = pause(self.level);
            // (nobody can shoot yet: soon again)
            let pause = if self.idle() { pause * WAITED } else { pause };
            self.next = now + if self.cast(now) { pause * self.dice.between(0.75, 1.25) } else { 60. };
        }
    }
    /// Whoever is new at this level comes from beside the picture.
    fn foes_come(&mut self) {
        let (me, now) = (self.me.at, self.now);
        for i in 0..self.awake() {
            if self.foes[i].came.is_some() {
                continue;
            }
            let at = spot(me, self.foes[i].side, UNSEEN, (self.middle, &*self.open));
            let f = &mut self.foes[i];
            f.walk = Walker { at, to: at, ..f.walk };
            f.side = (at[0] - me[0]).atan2(at[1] - me[1]);
            (f.came, f.turns, f.ready) = (Some(now), 0., f64::from(now) + COMING);
        }
    }
    fn foes_walk(&mut self, now: f64) {
        for f in self.foes.iter_mut().filter(|f| f.came.is_some()) {
            if now < f.busy {
                continue;
            }
            let reach = f.shots.iter().map(Shot::range).fold(f64::MAX, f64::min);
            let off = (reach * 0.72).clamp(500., 800.);
            let d = far(f.walk.at, self.me.at);
            if now >= f.turns || d < off * 0.6 || d > off * 1.5 {
                f.turns = now + self.dice.between(900., 2200.);
                f.side += self.dice.between(-0.7, 0.7);
                f.walk.to = spot(self.me.at, f.side, off, (self.middle, &*self.open));
            }
            f.walk.step(f64::from(STEP), &*self.open);
        }
    }
    /// One enemy begins a cast, if one can that the player has a chance against.
    fn cast(&mut self, now: f64) -> bool {
        let (me, idle) = (self.me, self.idle());
        let can: Vec<usize> = (0..self.awake()).filter(|i| now >= self.foes[*i].ready).collect();
        if can.is_empty() {
            return false;
        }
        let i = can[self.dice.pick(can.len())];
        let how = way(self.level, &self.habit, &mut self.dice);
        let f = &mut self.foes[i];
        let shot = f.shots[self.dice.pick(f.shots.len())].clone();
        if far(f.walk.at, me.at) > shot.range() * 0.95 {
            return false;
        }
        let from = f.walk.at;
        let Some(Aimed { live, latest, on, threat }) = thrown(&shot, now, from, &me, (self.level, how), &self.habit, &mut self.dice, &*self.open) else { return false };
        f.walk.to = f.walk.at;
        f.busy = live.goes.max(now + 250.);
        f.ready = f.busy + REST;
        let seen = Seen { began: now, latest, stood: me.at, out: !on, was_out: !on, first: None };
        self.under.push(Under { live, foe: i, how, threat, idle, seen, gap: f64::MAX });
        true
    }
    fn shots_fly(&mut self, was: f64, now: f64, events: &mut Vec<Event>) {
        let mut i = 0;
        while i < self.under.len() {
            let u = &mut self.under[i];
            let gap = u.live.gap_between(was, now, self.me.at);
            u.gap = u.gap.min(gap.unwrap_or(f64::MAX));
            let hits = gap.is_some_and(|g| g < 0.);
            if hits && now >= self.safe {
                let u = self.under.remove(i);
                let why = u.seen.why(u.threat);
                self.tally.hit(&u.live.shot, &u.seen, why);
                self.safe = now + GRACE;
                self.lives = if self.mode == Mode::Survive { self.lives - 1 } else { self.lives };
                events.push(Event::Hit { by: u.live.shot.title(), why });
                self.past.push(Past { live: u.live, foe: u.foe, hit: Some(now) });
                if self.over() {
                    return;
                }
                continue;
            }
            // (one that has gone by does not come back)
            let gone_by = u.live.at(now).is_some_and(|p| far(u.live.from, p) - u.live.beside(self.me.at).1 > u.live.shot.size() + BODY);
            if now < u.live.ends && !gone_by {
                i += 1;
                continue;
            }
            let u = self.under.remove(i);
            // (what flew through a player whom nothing hits right now says nothing)
            if u.threat && u.gap >= 0. {
                let aside = u.live.beside(self.me.at).0 - u.live.beside(u.seen.stood).0;
                self.habit.left += u32::from(aside < -30.);
                self.habit.right += u32::from(aside > 30.);
                let close = u.gap < CLOSE;
                self.tally.dodged(&u.live.shot, &u.seen, close);
                let points = if u.idle { 0 } else { POINTS + 10 * (self.tally.row - 1).min(10) + if close { POINTS / 2 } else { 0 } };
                self.points += points;
                events.push(Event::Dodged { close, points });
            }
            self.past.push(Past { live: u.live, foe: u.foe, hit: None });
        }
        self.past.retain(|p| p.live.ends + KEPT > now);
    }
}
/// Units.
pub(crate) const CLOSE: f64 = 35.;
/// The past is kept for so long after a shot is over.
const KEPT: f64 = 8000.;

/// Units by which an aim is moved at a time.
const ASIDE: f64 = 20.;
/// So far to the right of the way from `from` to `to`.
pub(crate) fn aside(from: At, to: At, by: f64) -> At {
    let l = far(from, to).max(1.);
    [to[0] + (to[1] - from[1]) / l * by, to[1] - (to[0] - from[0]) / l * by]
}
/// `shot` from `from` at the player, as an enemy of that level throws it; None: it would leave no way out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn thrown(shot: &Shot, now: f64, from: At, me: &Walker, (level, how): (u32, Way), habit: &Habit, dice: &mut Dice, open: &dyn Fn(At, At) -> bool) -> Option<Aimed> {
    let who = Target { at: me.at, goes: me.goes(), speed: me.speed };
    thrown_at(shot, now, (from, aim(shot, from, &who, how, habit)), me, react(level), dice, open)
}
/// The same aimed at a place, by somebody who leaves the player so many ms before they have to do something.
pub(crate) fn thrown_at(shot: &Shot, now: f64, (from, to): (At, At), me: &Walker, react: f64, dice: &mut Dice, open: &dyn Fn(At, At) -> bool) -> Option<Aimed> {
    // Where it would leave no way out it goes a little beside: to one side or the other, no farther than needed. It is as large and as fast as ever.
    let side = if dice.roll() < 0.5 { 1. } else { -1. };
    let most = shot.size() + BODY;
    let beside = (0..).map(|i| f64::from(i) * ASIDE).take_while(|d| *d < most).flat_map(|d| [side * d, -side * d]);
    let aimed = |d| Aimed::new(shot, now, from, aside(from, to, d), me, open);
    // (moved, it still has to be one to get out of)
    let fits = |(d, a): &(f64, Aimed)| a.fair(now + react) && (*d == 0. || a.threat);
    beside.map(|d| (d, aimed(d))).find(fits).map(|x| x.1)
}
/// What an aim would lead to.
pub(crate) struct Aimed {
    pub live: Live,
    /// See [`Live::latest`].
    pub latest: Option<f64>,
    /// It hits somebody who goes on as they do.
    pub on: bool,
    /// That, or somebody who stops.
    pub threat: bool,
}
impl Aimed {
    fn new(shot: &Shot, now: f64, from: At, to: At, me: &Walker, open: &dyn Fn(At, At) -> bool) -> Aimed {
        let live = Live::new(shot.clone(), now, from, to);
        let (goes, stands) = (|t: f64| me.after(t - now), |_: f64| me.at);
        let (on, still) = (live.hits(now, goes), live.hits(now, stands));
        let latest = match (on, still) {
            (Some(hit), _) => live.latest(now, hit, goes, me.speed, open),
            (None, Some(hit)) => live.latest(now, hit, stands, me.speed, open),
            (None, None) => None,
        };
        Aimed { live, latest, on: on.is_some(), threat: on.is_some() || still.is_some() }
    }
    fn fair(&self, until: f64) -> bool {
        !self.threat || self.latest.is_some_and(|l| l >= until)
    }
}
pub(crate) fn react(level: u32) -> f64 {
    let k = f64::from(level.clamp(1, LEVELS) - 1) / f64::from(LEVELS - 1);
    REACT_FIRST + (REACT - REACT_FIRST) * k
}
fn awake(level: u32) -> usize {
    level.clamp(1, 5) as usize
}
/// Between two shots at who waits for them there is so much of the usual pause.
const WAITED: f64 = 0.7;
/// Milliseconds between two shots.
fn pause(level: u32) -> f64 {
    (2000. * 0.85f64.powi(level as i32 - 1)).max(450.)
}
/// Another way than before?
pub(crate) fn turned(was: &Walker, is: &Walker) -> bool {
    if was.stands() || is.stands() {
        return was.stands() != is.stands();
    }
    let (a, b) = (was.goes(), is.goes());
    a[0] * b[0] + a[1] * b[1] < 0.94 * was.speed * is.speed
}
/// That place, or the nearest one around it that is no wall.
pub(crate) fn clear(at: At, open: &dyn Fn(At, At) -> bool) -> At {
    let around = (0..20).flat_map(|i| (0..16).map(move |a| (f64::from(i) * 50., f64::from(a) * std::f64::consts::TAU / 16.)));
    around.map(|(r, a)| [at[0] + a.sin() * r, at[1] + a.cos() * r]).find(|p| open(*p, *p)).unwrap_or(at)
}
/// Open ground so far from `at`, as near as can be to that side of it, and not too far from the middle.
fn spot(at: At, side: f64, off: f64, (middle, open): (At, &dyn Fn(At, At) -> bool)) -> At {
    let there = |a: f64| [at[0] + a.sin() * off, at[1] + a.cos() * off];
    let tries = (0..18).map(|i| there(side + f64::from(if i % 2 == 0 { i / 2 } else { -(i + 1) / 2 }) * 0.35));
    let near: Vec<At> = tries.filter(|p| open(*p, *p) && far(middle, *p) < ARENA + 700.).collect();
    // (rather not behind a wall)
    near.iter().find(|p| open(at, **p)).or(near.first()).copied().unwrap_or(there(side))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::lane::MIDDLE;
    use crate::shot::tests::named;

    pub fn round(mode: Mode, shots: &[&str], seed: u64) -> Game {
        let s = Settings { mode, speed: 350., middle: MIDDLE, shots: shots.iter().map(|t| named(t)).collect(), seed };
        Game::new(&s, Box::new(|_, _| true))
    }
    /// Nobody shoots.
    pub fn quiet(mut g: Game) -> Game {
        g.next = f64::MAX;
        g
    }
    const FIVE: [&str; 6] = ["ball", "slow", "bolt", "dart", "blast", "hook"];
    /// Plays a player that dodges by `play`, called at each frame.
    fn play(g: &mut Game, seconds: u32, mut play: impl FnMut(&mut Game)) -> Vec<Event> {
        let mut v = vec![];
        for _ in 0..seconds * 50 {
            play(g);
            v.extend(g.go_on(20.));
        }
        v
    }
    /// Steps aside `slow` milliseconds after each cast.
    fn sidesteps(slow: f64) -> impl FnMut(&mut Game) {
        let mut done = 0.;
        move |g| {
            let (now, me) = (g.now(), g.me);
            let one = g.under.iter().find(|u| u.live.begins > done && now >= u.live.begins + slow).map(|u| (u.live.begins, u.live.clone()));
            if let Some((t, l)) = one {
                done = t;
                let (s, c) = l.turn().sin_cos();
                let k = if l.beside(me.at).0 >= 0. { 400. } else { -400. };
                g.go([me.at[0] + c * k, me.at[1] - s * k]);
            }
        }
    }

    #[test]
    fn who_stands_still_is_hit_three_times() {
        let mut g = round(Mode::Survive, &FIVE, 1);
        let v = play(&mut g, 60, |_| ());
        assert_eq!(v.iter().filter(|e| matches!(e, Event::Hit { .. })).count(), 3);
        assert_eq!((v.last(), g.over(), g.lives()), (Some(&Event::Over), true, Some(0)));
        assert!(matches!(&v[0], Event::Hit { why: Why::Stayed { .. }, .. }), "{:?}", v[0]);
        let t = g.now();
        assert!(g.go_on(1000.).is_empty() && g.now() == t, "it is over");
    }
    #[test]
    fn who_steps_aside_in_time_is_rarely_hit_at_the_first_level() {
        let (mut dodged, mut hit) = (0, 0);
        for seed in 0..6 {
            let mut g = round(Mode::Practice(1), &FIVE, seed);
            play(&mut g, 30, sidesteps(200.));
            (dodged, hit) = (dodged + g.tally.dodged, hit + g.tally.hit);
        }
        assert!(dodged > 40 && hit * 8 < dodged, "{dodged} dodged, {hit} hit");
    }
    #[test]
    fn slow_ones_are_told_that_they_were_late() {
        let mut g = round(Mode::Practice(1), &["ball", "hook", "bolt"], 4);
        let v = play(&mut g, 60, sidesteps(700.));
        let late = v.iter().filter(|e| matches!(e, Event::Hit { why: Why::Late { by }, .. } if *by > 0.)).count();
        assert!(late > 3, "{late} {v:?}");
    }
    #[test]
    fn practice_has_no_end() {
        let mut g = round(Mode::Practice(6), &FIVE, 2);
        play(&mut g, 60, |_| ());
        assert!(!g.over() && g.lives().is_none() && g.level() == 6 && g.tally.hit > 10);
    }
    #[test]
    fn it_gets_harder() {
        assert!((1..LEVELS).all(|l| pause(l + 1) < pause(l) && awake(l + 1) >= awake(l)));
        assert_eq!((awake(1), awake(LEVELS)), (1, 5));
        let mut g = quiet(round(Mode::Survive, &FIVE, 1));
        let v = g.go_on(LEVEL_MS * 2. + 100.);
        assert_eq!((v, g.level()), (vec![Event::Level(2), Event::Level(3)], 3));
    }
    #[test]
    fn every_level_brings_one_more() {
        let mut g = quiet(round(Mode::Survive, &FIVE, 1));
        let here = |g: &Game| g.foes.iter().filter(|f| f.came.is_some()).count();
        assert_eq!(here(&g), 1);
        for level in 2..=5 {
            g.go_on(LEVEL_MS * f64::from(level - 1) + 5. - g.now());
            assert_eq!((g.level(), here(&g)), (level, level as usize));
            let new = &g.foes[level as usize - 1];
            assert_eq!(new.came, Some(g.now() as u32));
            assert!((far(new.walk.at, g.me.at) - UNSEEN).abs() < 10., "from beside the picture");
        }
        g.go_on(4000.);
        assert!(g.foes.iter().all(|f| far(f.walk.at, g.me.at) < 1300.), "they come near");
        assert_eq!(here(&round(Mode::Practice(3), &FIVE, 1)), 3);
    }
    #[test]
    fn who_waits_for_the_shots_gets_less_than_half_for_them() {
        let run = |seed: u64, walks: bool| {
            let (mut g, mut aside) = (round(Mode::Practice(2), &FIVE, seed), sidesteps(200.));
            let mut away = 0.;
            play(&mut g, 60, |g| {
                aside(g);
                // on the way back and forth between two places
                if walks && g.me.stands() {
                    away = 300. - away;
                    g.go([MIDDLE[0] + away, MIDDLE[1]]);
                }
            });
            (g.points(), g.tally.dodged + g.tally.hit)
        };
        // (of several rounds: a single one may be lucky)
        let all = |walks: bool| (1..=5).map(|seed| run(seed, walks)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        let (still, walking) = (all(false), all(true));
        assert!(walking.0 > 10_000 && still.0 * walking.1 * 2 < walking.0 * still.1, "{still:?} {walking:?}");
        assert!(still.1 > walking.1, "and they come faster: {still:?} {walking:?}");
    }
    #[test]
    fn nobody_is_idle_before_the_first_shot() {
        let mut g = round(Mode::Practice(1), &[], 1);
        g.go_on(LEAD_IN - 100.);
        assert!(!g.idle());
        g.go_on(1000.);
        assert!(g.idle());
        g.go([MIDDLE[0] + 100., MIDDLE[1]]);
        g.go_on(100.);
        assert!(g.idle(), "one step is not enough");
        g.go([MIDDLE[0] + 1000., MIDDLE[1]]);
        g.go_on(1200.);
        assert!(!g.idle());
    }
    #[test]
    fn every_shot_comes_at_who_stands_still() {
        // (also the widest that is taken, thrown from near and quick to land)
        let mut wide = named("blast");
        (wide.area.radius, wide.area.delay, wide.area.range) = (vec![350.], Some(0.4), vec![800.]);
        let mut fast = named("hook");
        (fast.area.half, fast.area.speed, fast.area.range) = (vec![180.], Some(2800.), vec![800.]);
        let all = ["ball", "flash", "slow", "bolt", "dart", "hook", "snipe", "beam", "blast"].map(named).into_iter().chain([wide, fast]);
        for (i, shot) in all.enumerate() {
            for (speed, level) in [(330., 1), (380., LEVELS)] {
                let s = Settings { mode: Mode::Practice(level), speed, middle: MIDDLE, shots: vec![shot.clone()], seed: i as u64 };
                let mut g = Game::new(&s, Box::new(|_, _| true));
                g.go_on(9_000.);
                assert!(g.tally.hit >= 2, "{} at level {level}: {}", s.shots[0].name, g.tally.hit);
            }
        }
    }
    #[test]
    fn an_aim_moves_no_farther_than_needed() {
        let s = named("ball");
        let me = Walker { at: [0., 800.], to: [0., 800.], speed: 350. };
        let at = |d| Aimed::new(&s, 0., [0., 0.], aside([0., 0.], me.at, d), &me, &|_, _| true);
        assert!(at(0.).fair(400.) && at(0.).threat && !at(200.).threat);
        assert!(at(100.).latest > at(0.).latest, "beside leaves more time");
        assert_eq!(aside([0., 0.], [0., 800.], 30.), [30., 800.], "to the right");
    }
    #[test]
    fn every_shot_can_be_walked_out_of() {
        let mut g = round(Mode::Practice(8), &FIVE, 5);
        let mut n = 0;
        play(&mut g, 60, |g| {
            for u in g.under.iter().filter(|u| u.threat && u.live.begins == g.now()) {
                n += 1;
                assert!(u.seen.latest.unwrap() >= g.now() + REACT);
            }
        });
        assert!(n > 15, "{n}");
    }
    #[test]
    fn walks_as_fast_as_said_and_stops_there() {
        let mut g = round(Mode::Practice(1), &[], 1);
        g.go([MIDDLE[0] + 350., MIDDLE[1]]);
        g.go_on(500.);
        assert!((g.me.at[0] - MIDDLE[0] - 175.).abs() < 0.01);
        g.go_on(1000.);
        assert!(g.me.stands() && (g.me.at[0] - MIDDLE[0] - 350.).abs() < 0.01);
        g.go([MIDDLE[0] + 9000., MIDDLE[1]]);
        assert_eq!(g.me.to, [MIDDLE[0] + ARENA, MIDDLE[1]], "no farther than the arena");
        g.stop();
        assert!(g.me.stands());
    }
    #[test]
    fn slides_along_a_wall() {
        let wall = |_: At, b: At| b[1] < 100.;
        let mut w = Walker { at: [0., 90.], to: [300., 300.], speed: 350. };
        (0..100).for_each(|_| w.step(5., &wall));
        assert!(w.at[0] > 100. && w.at[1] < 100., "{:?}", w.at);
        let mut stuck = Walker { at: [0., 0.], to: [300., 300.], speed: 350. };
        stuck.step(5., &|_, _| false);
        assert!(stuck.stands() && stuck.at == [0., 0.]);
    }
    #[test]
    fn flash_goes_400_far_and_takes_its_time() {
        let mut g = round(Mode::Practice(1), &[], 1);
        g.go_on(10.);
        assert!(g.flash([MIDDLE[0], MIDDLE[1] + 900.]));
        assert_eq!((g.me.at, g.me.stands()), ([MIDDLE[0], MIDDLE[1] + 400.], true));
        assert!(!g.flash(MIDDLE) && g.flash_in() == FLASH_AGAIN);
        assert_eq!(g.blinks, [(10, [MIDDLE[0], MIDDLE[1] + 400.])]);
    }
    #[test]
    fn flash_does_not_end_in_a_wall() {
        let s = Settings { mode: Mode::Practice(1), speed: 350., middle: MIDDLE, shots: vec![], seed: 1 };
        let mut g = Game::new(&s, Box::new(|_, b| b[1] < MIDDLE[1] + 300.));
        g.flash([MIDDLE[0], MIDDLE[1] + 900.]);
        assert!((g.me.at[1] - MIDDLE[1] - 280.).abs() < 1.);
    }
    #[test]
    fn the_same_seed_is_the_same_round() {
        let run = || play(&mut round(Mode::Survive, &FIVE, 9), 40, sidesteps(300.));
        assert_eq!(run(), run());
    }
    #[test]
    fn long_and_short_frames_are_the_same_round() {
        let (mut a, mut b) = (round(Mode::Survive, &FIVE, 9), round(Mode::Survive, &FIVE, 9));
        let x = a.go_on(20_000.);
        let mut y: Vec<Event> = (0..2857).flat_map(|_| b.go_on(7.)).collect();
        y.extend(b.go_on(1.));
        assert_eq!((x, a.now()), (y, b.now()));
    }
    #[test]
    fn nobody_goes_behind_a_wall() {
        // (a thin one to the east of the player)
        let open = |a: At, b: At| (a[0] < MIDDLE[0] + 300.) == (b[0] < MIDDLE[0] + 300.);
        for i in 0..20 {
            assert!(spot(MIDDLE, f64::from(i), 800., (MIDDLE, &open))[0] < MIDDLE[0] + 300.);
        }
    }
    #[test]
    fn near_brushes_are_warded() {
        // (one whose edge they just reach, and one they don't)
        let [near, edge, out] = [1500., 2400., 2600.].map(|d| [MIDDLE[0] + d, MIDDLE[1]]);
        assert_eq!(round(Mode::Survive, &FIVE, 1).with_brush(&[near, edge, out]).wards, [near, edge]);
    }
    #[test]
    fn nobody_starts_in_a_wall() {
        assert_eq!(clear(MIDDLE, &|_, _| true), MIDDLE);
        let p = clear(MIDDLE, &|_, b| b[0] > MIDDLE[0] + 220.);
        assert!(p[0] > MIDDLE[0] + 220. && far(MIDDLE, p) < 260., "{p:?}");
        assert_eq!(clear(MIDDLE, &|_, _| false), MIDDLE);
    }
    #[test]
    fn an_enemy_has_all_of_their_shots() {
        let mut g = round(Mode::Practice(1), &["ball", "flash", "dart"], 1);
        g.go_on(5.);
        assert_eq!(g.foes.iter().map(|f| f.shots.len()).collect::<Vec<_>>(), [2, 1]);
    }
}
