//! From "it plays Attack1 for 0.3 seconds" to where every bone is and which parts show. Nothing here is random or remembered: the same
//! actor gives the same picture, whatever was drawn before.
use crate::stage::{Act, Actor};
use crate::{name_hash, Clip, Model, Place, Play, Skeleton};

/// Three rows of a matrix, as [`Skeleton::skin`] gives them.
pub type Matrix = [f32; 12];
/// Clips may point at each other; a circle ends here.
const DEEPEST: u32 = 12;
/// Champions run about this fast; taken where a clip asks for the speed and the actor doesn't say.
const USUAL_SPEED: f32 = 345.;
/// What stands in for a clip the model lacks, best first.
const IDLE: [&str; 4] = ["Idle1", "Idle_Base", "Idle", "Idle1_Base"];

/// A moment of an actor.
#[derive(Clone, Debug, Default)]
pub struct Posed {
    /// Against the parent, one per bone.
    pub pose: Vec<Place>,
    /// One per part of the model.
    pub shown: Vec<bool>,
}
struct Wish {
    seed: u32,
    speed: Option<f32>,
}

impl Model {
    pub fn clip(&self, id: u32) -> Option<u32> {
        // (the first, if two have the same)
        let search = || self.clips.iter().position(|c| c.id == id).map(|i| i as u32);
        let found = self.found.0.get_or_init(|| {
            let mut v: Vec<(u32, u32)> = self.clips.iter().enumerate().map(|(i, c)| (c.id, i as u32)).collect();
            v.sort_unstable();
            v
        });
        // (clips that came or went since then)
        if found.len() != self.clips.len() {
            return search();
        }
        let i = found.get(found.partition_point(|f| f.0 < id)).filter(|f| f.0 == id)?.1;
        if self.clips[i as usize].id == id {
            Some(i)
        } else {
            search()
        }
    }
    /// The first of these it has; else its idle, and then `true`: it is only standing in.
    pub fn choose(&self, names: &[u32]) -> Option<(u32, bool)> {
        let one = names.iter().find_map(|&n| self.clip(n)).map(|c| (c, false));
        one.or_else(|| IDLE.iter().find_map(|n| self.clip(name_hash(n))).map(|c| (c, true)))
    }
    /// How the actor stands and what shows of it.
    pub fn pose(&self, who: &Actor) -> Posed {
        let wish = Wish { seed: who.id, speed: who.speed };
        let one = |act: &Act| {
            let mut p = Posed { pose: self.skeleton.rest(), shown: self.parts.iter().map(|p| !p.hidden).collect() };
            if let Some((clip, instead)) = self.choose(&act.clips) {
                let own = self.seconds(clip, &wish, 0);
                let t = match act.last {
                    Some(last) if last > 0. && own > 0. && !instead => act.t * own / last,
                    _ => act.t,
                };
                let under = act.under.as_ref().filter(|_| self.partial(clip, &wish, 0));
                if let Some((u, (clip, instead))) = under.and_then(|u| Some((u, self.choose(&u.clips)?))) {
                    self.play(clip, u.t, u.loops || instead, &wish, &mut p, 0);
                }
                self.play(clip, t, act.loops || instead, &wish, &mut p, 0);
            }
            p
        };
        let mut now = one(&who.now);
        // (what has taken over wholly leaves nothing of what was before)
        let left = &who.before[who.before.iter().rposition(|b| b.1 >= 1.).map_or(0, |i| i + 1)..];
        if let Some(first) = left.first() {
            let mut p = one(&first.0).pose;
            for (i, (_, k)) in left.iter().enumerate() {
                let next = left.get(i + 1).map(|n| one(&n.0).pose);
                p.iter_mut().zip(next.as_ref().unwrap_or(&now.pose)).for_each(|(p, n)| *p = p.towards(n, k.max(0.)));
            }
            now.pose = p;
        }
        for (i, p) in self.parts.iter().enumerate() {
            let id = if who.parts.is_empty() { 0 } else { name_hash(&p.name) };
            if let Some((_, on)) = who.parts.iter().find(|(h, _)| *h == id) {
                now.shown[i] = *on;
            }
        }
        if who.parts.iter().any(|p| !p.1) {
            for (b, p) in self.skeleton.bones.iter().zip(&mut now.pose) {
                if who.parts.contains(&(name_hash(&b.name), false)) {
                    p.scale = [0.; 3];
                }
            }
        }
        now
    }
    /// Which of the clips it chooses from `clip` is at a speed, and whether the speed and the round had a say in it.
    /// `round`: where none of several clips goes on by itself, it chooses again after each.
    pub fn settled(&self, clip: u32, seed: u32, round: u32, speed: f32) -> (u32, bool, bool) {
        let (mut at, mut by_speed, mut by_round) = (clip, false, false);
        for _ in 0..DEEPEST {
            let Some(c) = self.clips.get(at as usize).filter(|c| c.parts.is_empty()) else { break };
            let next = match &c.play {
                Play::ByValue { what, steps, clips } => {
                    by_speed |= what == "MoveSpeed";
                    by_value(what, *steps, clips, Some(speed))
                }
                Play::Choice(v) => {
                    let anew = !self.goes_on(v);
                    by_round |= anew;
                    choice(v, seed ^ c.id ^ if anew { round.wrapping_mul(0x9e37_79b9) } else { 0 })
                }
                Play::Sequence(v) if v.len() == 1 => Some(v[0]),
                _ => None,
            };
            let Some(next) = next else { break };
            at = next;
        }
        (at, by_speed, by_round)
    }
    /// A camp that sleeps while nobody is near: the clip it takes with the nearest enemy this far away. None: it does not look at that.
    pub fn woken(&self, clip: u32, enemy: f32) -> Option<u32> {
        let mut at = clip;
        for _ in 0..DEEPEST {
            at = match &self.clips.get(at as usize)?.play {
                Play::ByValue { what, steps, clips } if what == "EnemyDistance" => return by_value("", *steps, clips, Some(enemy)),
                Play::Sequence(v) if v.len() == 1 => v[0],
                Play::Choice(v) if v.len() == 1 => v[0].0,
                _ => return None,
            };
        }
        None
    }
    fn goes_on(&self, v: &[(u32, f32)]) -> bool {
        v.iter().any(|x| self.clips.get(x.0 as usize).is_some_and(|c| c.loops))
    }
    /// Does it choose again after each round?
    pub fn chooses(&self, clip: u32) -> bool {
        self.clips.get(clip as usize).is_some_and(|c| matches!(&c.play, Play::Choice(v) if v.len() > 1 && !self.goes_on(v)))
    }
    /// Does a clip leave a part of the body to whatever else the body does?
    pub fn leaves_some(&self, clip: u32, who: &Actor) -> bool {
        self.partial(clip, &Wish { seed: who.id, speed: who.speed }, 0)
    }
    /// How long a clip is once through.
    pub fn clip_seconds(&self, clip: u32, who: &Actor) -> f32 {
        self.seconds(clip, &Wish { seed: who.id, speed: who.speed }, 0)
    }

    /// Which clips with an animation of their own play in `act`, and at which second of them: for checks.
    pub fn plays(&self, act: &Act, who: &Actor) -> Vec<(u32, f32)> {
        let w = Wish { seed: who.id, speed: who.speed };
        let mut v = vec![];
        if let Some((c, instead)) = self.choose(&act.clips) {
            self.leaves(c, act.t, act.loops || instead, &w, &mut v, 0);
        }
        v
    }
    fn leaves(&self, clip: u32, t: f32, loops: bool, w: &Wish, v: &mut Vec<(u32, f32)>, deep: u32) {
        let Some(c) = self.clips.get(clip as usize).filter(|_| deep < DEEPEST) else { return };
        let loops = loops || c.loops;
        let mut sub = |s: u32, t: f32, loops: bool| self.leaves(s, t, loops, w, v, deep + 1);
        match &c.play {
            Play::One { .. } => {
                let long = self.seconds(clip, w, deep);
                v.push((clip, if loops { around(t, long) } else { t.min(long) }));
            }
            Play::Sequence(l) => {
                let mut left = t;
                for (i, &s) in l.iter().enumerate() {
                    let long = self.seconds(s, w, deep + 1);
                    if i + 1 == l.len() || left < long {
                        return sub(s, left, loops && i + 1 == l.len());
                    }
                    left -= long;
                }
            }
            Play::Choice(l) => _ = choice(l, w.seed ^ c.id).map(|s| sub(s, t, loops)),
            Play::ByValue { what, steps, clips } => _ = by_value(what, *steps, clips, w.speed).map(|s| sub(s, t, loops)),
            Play::Together(l) => l.iter().for_each(|&s| sub(s, t, loops)),
        }
    }

    fn seconds(&self, clip: u32, w: &Wish, deep: u32) -> f32 {
        let Some(c) = self.clips.get(clip as usize).filter(|_| deep < DEEPEST) else { return 0. };
        let sub = |c: u32| self.seconds(c, w, deep + 1);
        match &c.play {
            Play::One { animation, .. } => self.animations.get(*animation as usize).map_or(0., |a| a.seconds()),
            Play::Sequence(v) => v.iter().map(|&c| sub(c)).sum(),
            Play::Choice(v) => choice(v, w.seed ^ c.id).map_or(0., sub),
            Play::ByValue { what, steps, clips } => by_value(what, *steps, clips, w.speed).map_or(0., sub),
            Play::Together(v) => v.iter().map(|&c| sub(c)).fold(0., f32::max),
        }
    }
    /// Does it leave a part of the body to whatever else the body does? Some old ones say nothing about half of the bones.
    fn partial(&self, clip: u32, w: &Wish, deep: u32) -> bool {
        let Some(c) = self.clips.get(clip as usize).filter(|_| deep < DEEPEST) else { return false };
        let sub = |c: u32| self.partial(c, w, deep + 1);
        match &c.play {
            Play::One { animation, mask } => {
                !mask.is_empty() || self.animations.get(*animation as usize).is_some_and(|a| a.adds || a.moves() * 4 < self.skeleton.bones.len() * 3)
            }
            Play::Sequence(v) => v.iter().any(|&c| sub(c)),
            Play::Choice(v) => choice(v, w.seed ^ c.id).is_some_and(sub),
            Play::ByValue { what, steps, clips } => by_value(what, *steps, clips, w.speed).is_some_and(sub),
            Play::Together(v) => v.iter().all(|&c| sub(c)),
        }
    }
    fn play(&self, clip: u32, t: f32, loops: bool, w: &Wish, out: &mut Posed, deep: u32) {
        let Some(c) = self.clips.get(clip as usize).filter(|_| deep < DEEPEST) else { return };
        let loops = loops || c.loops;
        self.show(c, if loops { around(t, self.seconds(clip, w, deep)) } else { t }, &mut out.shown);
        match &c.play {
            Play::One { animation, mask } => {
                let Some(a) = self.animations.get(*animation as usize) else { return };
                if mask.is_empty() {
                    return a.pose(t, loops, &mut out.pose);
                }
                let mut full = out.pose.clone();
                a.pose(t, loops, &mut full);
                for ((to, from), k) in out.pose.iter_mut().zip(&full).zip(mask) {
                    if *k > 0. {
                        *to = to.towards(from, k.min(1.));
                    }
                }
            }
            Play::Sequence(v) => {
                let mut left = t;
                for (i, &sub) in v.iter().enumerate() {
                    let long = self.seconds(sub, w, deep + 1);
                    if i + 1 == v.len() || left < long {
                        return self.play(sub, left, loops && i + 1 == v.len(), w, out, deep + 1);
                    }
                    left -= long;
                }
            }
            Play::Choice(v) => {
                if let Some(sub) = choice(v, w.seed ^ c.id) {
                    self.play(sub, t, loops, w, out, deep + 1);
                }
            }
            Play::ByValue { what, steps, clips } => {
                if let Some(sub) = by_value(what, *steps, clips, w.speed) {
                    self.play(sub, t, loops, w, out, deep + 1);
                }
            }
            Play::Together(v) => v.iter().for_each(|&sub| self.play(sub, t, loops, w, out, deep + 1)),
        }
    }
    fn show(&self, c: &Clip, t: f32, shown: &mut [bool]) {
        for (_, _, part, on) in c.parts.iter().filter(|(from, to, ..)| *from <= t && t < *to) {
            if let Some(s) = shown.get_mut(*part as usize) {
                *s = *on;
            }
        }
    }
}
fn around(t: f32, long: f32) -> f32 {
    if long > 0. {
        t.max(0.) % long
    } else {
        t
    }
}
/// One of them by its weight; the same seed always takes the same.
fn choice(v: &[(u32, f32)], seed: u32) -> Option<u32> {
    let h = (seed.wrapping_mul(0x9e37_79b9) ^ (seed >> 15)).wrapping_mul(0x85eb_ca6b);
    let all: f32 = v.iter().map(|x| x.1.max(0.)).sum();
    let mut left = (h >> 8) as f32 / (1 << 24) as f32 * all;
    for (c, weight) in v {
        left -= weight.max(0.);
        if left < 0. {
            return Some(*c);
        }
    }
    v.first().map(|x| x.0)
}
/// Only the speed is known here; the others (is a spell on, how far does it turn) count as 0: no, straight ahead.
fn by_value(what: &str, steps: bool, v: &[(u32, f32)], speed: Option<f32>) -> Option<u32> {
    let x = match what {
        "EnemyDistance" => f32::MAX,
        "" | "MoveSpeed" => speed.unwrap_or(USUAL_SPEED),
        // straight ahead, a spell that is not on
        _ => 0.,
    };
    if steps {
        return v.iter().rev().find(|c| c.1 <= x).or(v.first()).map(|c| c.0);
    }
    v.iter().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())).map(|x| x.0)
}

/// From the model to the map. `ground`: height under it, taken if the actor has none.
pub fn placed(m: &Model, who: &Actor, ground: f32) -> Matrix {
    let s = who.scale * if m.scale > 0. { m.scale } else { 1. };
    let (sin, cos) = who.turn.sin_cos();
    let [x, z] = who.at;
    [cos * s, 0., sin * s, x, 0., s, 0., who.height.unwrap_or(ground) + who.lift, -sin * s, 0., cos * s, z]
}
/// Where a bone is on the map; None: the model has no bone of this name (any case).
pub fn bone_at(m: &Model, who: &Actor, ground: f32, bone: &str) -> Option<[f32; 3]> {
    bone_of(m, who, ground, crate::name_hash(bone))
}
/// The same by [`crate::name_hash`] of its name.
pub fn bone_of(m: &Model, who: &Actor, ground: f32, bone: u32) -> Option<[f32; 3]> {
    let i = m.skeleton.bones.iter().position(|b| crate::name_hash(&b.name) == bone)?;
    let stand = m.skeleton.stand(&m.pose(who).pose);
    Some(apply(&placed(m, who, ground), [stand[i][3], stand[i][7], stand[i][11]]))
}
/// Measured in recorded frames 720 pixels high, of champions with heights of 93 to 120: 0.605 pixels for each.
pub const BAR_LIFT: f32 = 0.605 / 720.;
/// What its health bar floats over, see [`crate::Size::bar_height`]; it doesn't move with the animation, as in the game.
pub fn bar_at(m: &Model, who: &Actor, ground: f32) -> [f32; 3] {
    [who.at[0], who.height.unwrap_or(ground) + who.lift + m.size.bar_height * who.scale, who.at[1]]
}
pub fn apply(m: &Matrix, p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|r| m[r * 4] * p[0] + m[r * 4 + 1] * p[1] + m[r * 4 + 2] * p[2] + m[r * 4 + 3])
}
impl Skeleton {
    /// As [`Skeleton::skin`], but straight to the map: what the vertices are multiplied by for this actor.
    pub fn skin_on(&self, pose: &[Place], place: &Matrix, out: &mut Vec<Matrix>) {
        let from = out.len();
        self.skin(pose, out);
        out[from..].iter_mut().for_each(|m| *m = crate::pose::times(place, m));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Animation, Bone, Part, Track};

    fn bone(parent: Option<u16>) -> Bone {
        Bone { name: format!("B{}", parent.map_or(0, |p| p + 1)), parent, rest: Place::default(), inverse: [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.] }
    }
    /// Moves both bones to `x`, one second long, there from the first frame on; `ramp`: from 0 to x.
    fn anim(x: f32, ramp: bool) -> Animation {
        let at = if ramp { (0..11).map(|i| [x * i as f32 / 10., 0., 0.]).collect() } else { vec![[x, 0., 0.]] };
        Animation {
            frames: 11,
            rate: 10.,
            adds: false,
            tracks: (0..2).map(|bone| Track { bone, at: at.clone(), ..Default::default() }).collect(),
            ..Default::default()
        }
    }
    fn clip(name: &str, play: Play, loops: bool) -> Clip {
        Clip { id: name_hash(name), name: Some(name.into()), play, loops, parts: vec![] }
    }
    fn one(animation: u32) -> Play {
        Play::One { animation, mask: vec![] }
    }
    fn model() -> Model {
        let part = |name: &str, hidden| Part { name: name.into(), material: 0, first: 0, count: 3, hidden };
        let mut clips = vec![
            clip("Idle1", one(0), true),
            clip("Attack1", one(1), false),
            clip("Upper", Play::One { animation: 2, mask: vec![0., 1.] }, false),
            clip("Both", Play::Together(vec![0, 2]), false),
            clip("Row", Play::Sequence(vec![1, 0]), false),
            clip("Any", Play::Choice(vec![(0, 1.), (1, 1.), (2, 0.)]), false),
            clip("Run", Play::ByValue { what: "MoveSpeed".into(), steps: false, clips: vec![(0, 200.), (1, 500.)] }, true),
            clip("Circle", Play::Sequence(vec![7]), false),
        ];
        clips[1].parts = vec![(0.2, 0.5, 1, true)];
        Model {
            skeleton: Skeleton { bones: vec![bone(None), bone(Some(0))] },
            animations: vec![anim(1., false), anim(10., true), anim(5., false)],
            parts: vec![part("Body", false), part("Knife", true)],
            clips,
            scale: 1.,
            ..Default::default()
        }
    }
    fn who(clips: &[&str], t: f32) -> Actor {
        Actor { scale: 1., alpha: 1., now: Act { clips: clips.iter().map(|c| name_hash(c)).collect(), t, ..Default::default() }, ..Default::default() }
    }
    fn x(m: &Model, a: &Actor) -> [f32; 2] {
        let p = m.pose(a).pose;
        [p[0].at[0], p[1].at[0]]
    }
    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }
    #[test]
    fn takes_the_first_it_has_else_idle_else_rest() {
        let m = model();
        assert!(near(x(&m, &who(&["Nope", "attack1"], 0.5))[0], 5.));
        assert!(near(x(&m, &who(&["Nope"], 0.5))[0], 1.));
        let bare = Model { clips: vec![], ..model() };
        assert_eq!(x(&bare, &who(&["Run"], 0.5)), [0., 0.]);
    }
    #[test]
    fn stretched_and_held_at_the_end() {
        let (m, mut a) = (model(), who(&["Attack1"], 1.));
        a.now.last = Some(2.);
        assert!(near(x(&m, &a)[0], 5.));
        a.now.t = 9.;
        assert!(near(x(&m, &a)[0], 10.));
        a.now = Act { loops: true, t: 1.25, last: None, ..a.now };
        assert!(near(x(&m, &a)[0], 2.5));
    }
    #[test]
    fn blends_from_what_it_did() {
        let (m, mut a) = (model(), who(&["Idle1"], 0.));
        a.before = vec![(who(&["Attack1"], 1.).now, 0.25)];
        assert!(near(x(&m, &a)[0], 7.75));
        // it had only half begun with that when it changed its mind: 1 to 10 by half, then to 1 by a quarter
        a.before.insert(0, (who(&["Idle1"], 0.).now, 0.5));
        assert!(near(x(&m, &a)[0], 4.375));
        a.before[1].1 = 1.;
        assert!(near(x(&m, &a)[0], 1.));
    }
    #[test]
    fn mask_together_and_sequence() {
        let m = model();
        assert_eq!(x(&m, &who(&["Upper"], 0.1)), [0., 5.]);
        assert_eq!(x(&m, &who(&["Both"], 0.1)), [1., 5.]);
        assert!(near(x(&m, &who(&["Row"], 0.5))[0], 5.) && near(x(&m, &who(&["Row"], 1.5))[0], 1.));
        assert!(near(m.clip_seconds(4, &who(&[], 0.)), 2.));
        x(&m, &who(&["Circle"], 0.5)); // comes back
    }
    #[test]
    fn the_rest_of_the_body_goes_on() {
        let m = model();
        let over = |clips: &[&str], under: &[&str]| {
            let mut a = who(clips, 0.1);
            a.now.under = Some(Box::new(who(under, 0.5).now));
            x(&m, &a)
        };
        assert_eq!(over(&["Upper"], &["Idle1"]), [1., 5.]);
        assert!(near(over(&["Upper"], &["Attack1"])[0], 5.));
        // one for the whole body, or one that has its own for the rest
        assert_eq!((over(&["Idle1"], &["Attack1"]), over(&["Both"], &["Attack1"])), ([1., 1.], [1., 5.]));
    }
    #[test]
    fn choice_stays_and_differs_between_units() {
        let m = model();
        let at = |id| x(&m, &Actor { id, ..who(&["Any"], 1.) })[0];
        assert!((0..50).all(|i| at(i) == at(i) && !near(at(i), 5.)));
        let first = (0..200).filter(|&i| near(at(i), 1.)).count();
        assert!((60..140).contains(&first), "{first}");
    }
    #[test]
    fn runs_by_speed() {
        let (m, mut a) = (model(), who(&["Run"], 0.5));
        a.speed = Some(600.);
        assert!(near(x(&m, &a)[0], 5.));
        a.speed = Some(100.);
        assert!(near(x(&m, &a)[0], 1.));
        let c = [(4, 100.), (5, 300.), (6, 400.)];
        assert_eq!([50., 399., 900.].map(|s| by_value("MoveSpeed", true, &c, Some(s))), [Some(4), Some(5), Some(6)]);
        assert_eq!(by_value("Facing", false, &[(1, -90.), (2, 0.), (3, 90.)], Some(500.)), Some(2));
    }
    #[test]
    fn what_is_not_known_is_nothing() {
        let v = [(4, -90.), (5, 0.), (6, 90.)];
        assert_eq!(by_value("LogicDriverBool TaliyahPWallSpeedBuff", true, &[(1, 0.), (2, 1.)], Some(400.)), Some(1));
        assert_eq!((by_value("TurnAngle", false, &v, Some(500.)), by_value("EnemyDistance", true, &v, None)), (Some(5), Some(6)));
        let camp = [(1, 0.), (2, 450.)];
        assert_eq!([100., 449., 451.].map(|d| by_value("", true, &camp, Some(d))), [Some(1), Some(1), Some(2)]);
    }
    #[test]
    fn parts_by_clip_and_by_wish() {
        let (m, mut a) = (model(), who(&["Attack1"], 0.3));
        assert_eq!(m.pose(&a).shown, [true, true]);
        a.now.t = 0.6;
        assert_eq!(m.pose(&a).shown, [true, false]);
        a.parts = vec![(name_hash("knife"), true), (name_hash("body"), false)];
        assert_eq!(m.pose(&a).shown, [false, true]);
    }
    #[test]
    fn a_hidden_bone_takes_along_what_hangs_on_it() {
        let (m, mut a) = (model(), who(&["Idle1"], 0.));
        let far = |a: &Actor| {
            let mut v = vec![];
            m.skeleton.skin(&m.pose(a).pose, &mut v);
            v.iter().map(|b| (0..3).map(|r| apply(b, [1., 2., 3.])[r] - apply(b, [0.; 3])[r]).map(f32::abs).sum::<f32>()).collect::<Vec<_>>()
        };
        assert_eq!(far(&a), [6., 6.]);
        a.parts = vec![(name_hash("B1"), false)];
        assert_eq!(far(&a), [6., 0.]);
        a.parts = vec![(name_hash("B0"), false)];
        assert_eq!(far(&a), [0., 0.]);
    }
    #[test]
    fn stands_and_turns_on_the_map() {
        let (m, mut a) = (model(), who(&["Idle1"], 0.));
        a.at = [100., 200.];
        a.scale = 2.;
        a.turn = std::f32::consts::FRAC_PI_2; // looks east: what was ahead (z) is at +x, what was to the east (x) is at -z
        assert_eq!(apply(&placed(&m, &a, 7.), [0., 1., 3.]).map(f32::round), [106., 9., 200.]);
        assert_eq!(bone_at(&m, &a, 7., "b0").unwrap().map(f32::round), [100., 7., 198.]);
        assert!(bone_at(&m, &a, 7., "none").is_none());
        let mut out = vec![];
        m.skeleton.skin_on(&m.pose(&a).pose, &placed(&m, &a, 7.), &mut out);
        assert_eq!(out[0][11].round(), 198.);
    }
    #[test]
    fn body_and_bar_rise_over_where_it_stands() {
        let (m, a) = (model(), who(&["Idle1"], 0.));
        let up = Actor { lift: 300., ..a.clone() };
        let rises = |f: &dyn Fn(&Actor) -> [f32; 3]| (0..3).map(|i| f(&up)[i] - f(&a)[i]).collect::<Vec<_>>();
        assert_eq!(rises(&|a| bar_at(&m, a, 7.)), [0., 300., 0.]);
        assert_eq!(rises(&|a| bone_at(&m, a, 7., "b0").unwrap()), [0., 300., 0.]);
        assert_eq!(rises(&|a| apply(&placed(&m, a, 7.), [0.; 3])), [0., 300., 0.]);
    }
}
