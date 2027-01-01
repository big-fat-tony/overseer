//! Which clips a character has, and how the times of a replay go with those of a clip.
use ovr_player::format::{Attack, Ms, Team, SLOT_ATTACK, SLOT_CRIT};
use ovr_player::Replay;
use ovr_scene::stage::{Act, Actor};
use ovr_scene::{name_hash, Model, Spell, Strike, Timing};
use std::cell::RefCell;
use std::rc::Rc;

/// A character's clips and numbers; without its timings every clip may be there.
#[derive(Clone, Copy, Default)]
pub struct Clips<'a> {
    pub t: Option<&'a Timing>,
    pub model: Option<&'a Model>,
    /// The clips of its shape begin with this ("ranged_").
    pub shape: &'a str,
    /// How it attacks while a state lasts: see [`Clips::instead`].
    pub instead: Option<Instead<'a>>,
}
/// (since when, until when, the attack that takes the place of its own)
pub type Instead<'a> = (Ms, Ms, &'a Spell);
/// Behind the name of a state: the attack its owner makes while it lasts.
const ATTACK: &str = "/attack";
/// The game breaks off the ordinary attack within so many milliseconds then, and makes the other one in its place.
const AT_ONCE: Ms = 50;
/// How a character walks at some speed.
#[derive(Clone, Debug, PartialEq)]
pub struct Gait {
    clips: Vec<u32>,
    /// Seconds of the clip, and units a second at which its feet stand still on the ground.
    long: f64,
    pace: f64,
    /// Another round may have another clip.
    anew: bool,
}
/// How one body walks, kept while one picture is worked out: at the moments looked at for it, it is mostly the same.
#[derive(Default)]
pub struct Gaits(RefCell<Vec<(f64, u32, Rc<Gait>)>>);
impl Gaits {
    /// As [`Clips::gait`].
    pub fn of(&self, k: &Clips, speed: f64, me: u32, round: u32) -> Rc<Gait> {
        let mut known = self.0.borrow_mut();
        if let Some(g) = known.iter().rev().find(|g| g.0 == speed && (g.1 == round || !g.2.anew)) {
            return g.2.clone();
        }
        let g = Rc::new(k.gait(speed, me, round));
        known.push((speed, round, g.clone()));
        g
    }
}
/// Which clip it stands with, and since when.
#[derive(Clone, Debug, PartialEq)]
pub struct Stand {
    clips: Vec<u32>,
    since: f64,
    /// It chooses between several clips, again and again.
    anew: bool,
}
impl Stand {
    /// Whether it stood so already at `t`, if it stood.
    pub fn since_before(&self, t: f64) -> bool {
        !self.anew || self.since <= t
    }
    pub fn act(&self, t: f64) -> Act {
        Act { clips: self.clips.clone(), t: ((t - self.since) / 1000.) as f32, last: None, loops: true, under: None }
    }
}
impl Gait {
    /// Units that one round of the clip takes it.
    pub fn far(&self) -> f64 {
        self.long * self.pace
    }
    pub fn clip(&self) -> u32 {
        self.clips.first().copied().unwrap_or(0)
    }
    pub fn anew(&self) -> bool {
        self.anew
    }
    /// After this many rounds.
    pub fn act(&self, rounds: f64) -> Act {
        // (rounds without number would leave nothing of the fractions)
        Act { clips: self.clips.clone(), t: (rounds.rem_euclid(64.) * self.long) as f32, last: None, loops: true, under: None }
    }
}
impl<'a> Clips<'a> {
    /// Whether its clip for `act` moves only a part of the body.
    pub fn leaves_some(&self, act: &Act) -> bool {
        self.model.is_none_or(|m| m.choose(&act.clips).is_some_and(|c| m.leaves_some(c.0, &Actor::default())))
    }
    /// The hashes of those of `names` that it has, best first; all of them if that is not known. Those of its shape come first.
    pub fn of(&self, names: &[&str]) -> Vec<u32> {
        // (a few more are often put in)
        let mut v = Vec::with_capacity(names.len() + 2);
        for n in names.iter().filter(|n| !n.is_empty()) {
            if !self.shape.is_empty() {
                v.push(name_hash(&format!("{}{n}", self.shape)));
            }
            v.push(name_hash(n));
        }
        if let Some(m) = self.model {
            v.retain(|c| m.clip(*c).is_some());
        } else if let Some(t) = self.t.filter(|t| !t.clips.is_empty()) {
            v.retain(|c| t.clip(*c).is_some());
        }
        v
    }
    /// The first of `of(&[name])`.
    fn id(&self, name: &str) -> Option<u32> {
        let there = |id: &u32| match (self.model, self.t.filter(|t| !t.clips.is_empty())) {
            (Some(m), _) => m.clip(*id).is_some(),
            (_, Some(t)) => t.clip(*id).is_some(),
            _ => true,
        };
        let shaped = || (!self.shape.is_empty()).then(|| name_hash(&format!("{}{name}", self.shape))).filter(there);
        if name.is_empty() {
            return None;
        }
        shaped().or_else(|| Some(name_hash(name)).filter(there))
    }
    pub fn has(&self, name: &str) -> bool {
        self.seconds(name).is_some()
    }
    /// Length of a clip; None: it has none of that name, or nothing is known of it.
    pub fn seconds(&self, name: &str) -> Option<f64> {
        let id = self.id(name)?;
        // (the timings know the clips of the base skin; a worn one may have others, and the model some that stand in)
        let own = || self.model.and_then(|m| Some(m.clip_seconds(m.clip(id)?, &Default::default())));
        self.t?.clip(id).or_else(own).filter(|s| *s > 0.).map(f64::from)
    }
    /// Walking: the feet go as far as the body does. `me`: its id, for a model that has several clips to choose from.
    pub fn run(&self, walked: f64, speed: f64, me: u32) -> Act {
        let rounds = walked / self.gait(speed, me, 0).far();
        self.gait(speed, me, rounds as u32).act(rounds)
    }
    /// How it walks at this speed, in this round of its clip.
    pub fn gait(&self, speed: f64, me: u32, round: u32) -> Gait {
        let usual = self.t.map_or(330., |t| t.speed as f64).max(100.);
        let names: &[&str] = match speed / usual {
            x if x > 1.8 => &["Run_Homeguard", "Run_Haste", "Run_Fast", "Run", "Walk"],
            // (its own "Run" may know which clip goes with which speed)
            x if x > 1.4 && !self.model.and_then(|m| Some(m.settled(m.clip(name_hash("Run"))?, me, 0, speed as f32).1)).unwrap_or(false) => {
                &["Run_Haste", "Run_Fast", "Run", "Walk"]
            }
            x if x < 0.6 => &["Run_Slow", "Run", "Walk"],
            _ => &["Run", "Run_Base", "Walk"],
        };
        let mut clips = self.of(names);
        let first = clips.first().copied();
        let who = Actor { id: me, speed: Some(speed as f32), ..Default::default() };
        let one = self.model.and_then(|m| Some((m, m.settled(m.clip(first?)?, me, round, speed as f32))));
        let anew = one.is_some_and(|x| x.1 .2);
        let one = one.map(|(m, c)| (m, c.0));
        let id = one.map(|(m, c)| m.clips[c as usize].id);
        let pace = [id, first].iter().flatten().find_map(|c| self.t?.pace(*c)).map_or(usual, f64::from);
        let long = one.map(|(m, c)| m.clip_seconds(c, &who)).filter(|s| *s > 0.).map_or(1., f64::from);
        if let Some(id) = id.filter(|i| first != Some(*i)) {
            clips.insert(0, id);
        }
        clips.extend(self.id("Idle1"));
        Gait { clips, long, pace, anew }
    }
    /// `apart`: so that not everybody breathes at once.
    pub fn idle(&self, t: f64, apart: u32) -> Act {
        self.stands(t, apart, None).act(t)
    }
    /// Does the way it stands depend on who is near?
    pub fn sleeps(&self) -> bool {
        self.model.is_some_and(|m| self.of(&["Idle1", "Idle"]).first().and_then(|c| m.clip(*c)).is_some_and(|c| m.woken(c, 0.).is_some()))
    }
    /// The clip it stands with if the nearest enemy is this far away, where that matters.
    pub fn woken(&self, enemy: f64) -> Option<u32> {
        let m = self.model?;
        let first = m.clip(self.id("Idle1").or_else(|| self.id("Idle"))?)?;
        Some(m.clips[m.woken(first, enemy as f32)? as usize].id)
    }
    /// How it stands at `t`. `enemy`: how far away the nearest one is, if that is known.
    pub fn stands(&self, t: f64, apart: u32, enemy: Option<f64>) -> Stand {
        /// One who chooses between several clips begins to choose anew this often, in milliseconds.
        const ANEW: f64 = 60_000.;
        let mut clips = self.of(&["Idle1", "Idle"]);
        if let Some(c) = enemy.and_then(|d| self.woken(d)) {
            clips.insert(0, c);
        }
        let off = (super::mixed(apart, 7) % 64) as f64 * 62.5;
        let whole = Stand { clips: clips.clone(), since: -off, anew: false };
        let Some((m, first)) = self.model.and_then(|m| Some((m, m.clip(*clips.first()?)?))) else { return whole };
        if !m.chooses(first) {
            return whole;
        }
        let mut since = ((t + off) / ANEW).floor() * ANEW - off;
        clips.insert(0, 0);
        loop {
            let c = m.settled(first, apart, (since + off) as u32, 0.).0;
            clips[0] = m.clips[c as usize].id;
            let long = (m.clip_seconds(c, &Actor::default()) as f64 * 1000.).max(500.);
            if since + long > t {
                return Stand { clips, since, anew: true };
            }
            since += long;
        }
    }
    pub fn once(&self, names: &[&str], ms: f64) -> Act {
        Act { clips: self.of(names), t: (ms.max(0.) / 1000.) as f32, last: None, loops: false, under: None }
    }
    /// The clip of a spell: its own, else that of its key ("Q2") or the usual one of its slot if the cast takes any time. None: nobody sees the body do it.
    pub fn cast(&self, spell: &str, slot: u8, takes_time: bool) -> Option<String> {
        let named = self.t.and_then(|t| t.spell(spell)).map(|s| s.clip.clone()).filter(|n| self.has(n));
        let usual = || (slot < 4 && takes_time).then(|| format!("Spell{}", slot + 1)).filter(|n| self.t.is_none() || self.has(n));
        let key = || spell.get(self.t?.name.len()..).filter(|k| (1..3).contains(&k.len()) && slot < 4 && takes_time && self.has(k)).map(String::from);
        named.or_else(key).or_else(usual).or_else(|| self.at_once(spell))
    }
    /// The clip of a spell that takes no time and names none: that of the part of it that is the cast ("SeraphineQCast", "AmbessaQ1"). The usual
    /// clip of its slot would be a guess, and most of those looked at were wrong.
    fn at_once(&self, spell: &str) -> Option<String> {
        let part = |e: &str| self.t?.spell(&format!("{spell}{e}")).map(|s| s.clip.clone()).filter(|c| self.has(c));
        part("cast").or_else(|| part("1"))
    }
    /// The attack that the last state of `h` says, if one does that is on them at `t` or was `back` before.
    pub fn while_it_lasts((r, view): (&Replay, Option<Team>), h: u8, of: Option<&'a Timing>, t: f64, back: Ms) -> Option<Instead<'a>> {
        let mut all = of?.spells.iter().filter(|s| s.name.ends_with(ATTACK)).peekable();
        all.peek()?;
        let on = r.lasted(view, h, t.max(0.) as Ms, back);
        let one = |s: &'a Spell| on.iter().rev().find(|x| s.name.strip_suffix(ATTACK) == Some(x.0.name)).map(|x| (x.0.since, x.1.unwrap_or(Ms::MAX), s));
        all.filter_map(one).max_by_key(|x| x.0)
    }
    /// What this attack is instead of an ordinary one.
    pub fn instead(&self, a: &Attack) -> Option<&'a Spell> {
        let at_once = a.stopped.is_none_or(|s| s <= a.t + AT_ONCE);
        self.instead.filter(|x| x.0 <= a.t && a.t <= x.1 && at_once).map(|x| x.2)
    }
    pub fn strike(&self, crit: bool, which: usize) -> Option<&'a Strike> {
        let t = self.t?;
        let list = if crit && !t.crits.is_empty() { &t.crits } else { &t.attacks };
        // (one without a clip keeps its place in the list, for its slot)
        let drawn = || list.iter().filter(|s| !s.clip.is_empty());
        drawn().nth(which % drawn().count().max(1))
    }
    /// The clip of an attack and after how many seconds of it the attack goes off: that of its name or its slot. Where neither is known, or has
    /// no clip, one of the usual ones, always the same for the same `which`.
    pub fn attack(&self, slot: Option<u8>, spell: Option<u32>, which: usize) -> Option<(&'a str, f32)> {
        let t = self.t?;
        let known = match (spell, slot) {
            (Some(h), _) => {
                let strike = t.attacks.iter().chain(&t.crits).find(|s| elf(&s.spell) == h).map(|s| (s.clip.as_str(), Some(s.cast)));
                strike.or_else(|| t.spells.iter().find(|s| elf(&s.name) == h).map(|s| (s.clip.as_str(), s.cast)))
            }
            (_, Some(s @ SLOT_ATTACK..SLOT_CRIT)) => t.attacks.get((s - SLOT_ATTACK) as usize).map(|s| (s.clip.as_str(), Some(s.cast))),
            (_, Some(s)) if (SLOT_CRIT..SLOT_CRIT + 9).contains(&s) => t.crits.get((s - SLOT_CRIT) as usize).map(|s| (s.clip.as_str(), Some(s.cast))),
            _ => None,
        };
        let crit = slot.is_some_and(|s| (SLOT_CRIT..SLOT_CRIT + 9).contains(&s));
        let usual = self.strike(crit, which);
        let cast = |c: Option<f32>| c.filter(|c| *c > 0.).or(usual.map(|s| s.cast)).unwrap_or(0.25);
        known.filter(|k| self.has(k.0)).map(|k| (k.0, cast(k.1))).or(usual.map(|s| (s.clip.as_str(), s.cast)))
    }
    /// The usual time in the clip at which an attack goes off, for one that is a spell of its own (Jhin's fourth shot): its record has the time of a cast,
    /// which an attack seldom keeps. None: it is one of the ordinary ones.
    pub fn usual(&self, spell: Option<u32>) -> Option<f32> {
        let (t, h) = (self.t?, spell?);
        let ordinary = t.attacks.iter().chain(&t.crits).any(|s| elf(&s.spell) == h);
        self.strike(false, 0).filter(|_| !ordinary).map(|s| s.cast)
    }
}
/// After how many seconds of its clip such an attack goes off: when the clip has come there as fast as they attack (`came`), but neither before nor after
/// both the time its record says and the usual one. Of the attacks of 30 games nearly all go off at the usual one.
pub fn goes_off(record: f64, usual: f64, came: Option<f64>) -> f64 {
    came.unwrap_or(usual).clamp(record.min(usual), record.max(usual))
}

/// The game's 28-bit hash of a spell's name (ELF, lower case).
pub fn elf(name: &str) -> u32 {
    name.bytes().fold(0u32, |h, c| {
        let h = (h << 4).wrapping_add(c.to_ascii_lowercase() as u32);
        let g = h & 0xf000_0000;
        (h ^ (g >> 24)) & !g
    })
}

/// Seconds of a clip `at` milliseconds after its start, if it goes off after `cast` seconds in the clip and after `went` milliseconds in the
/// game; past that it goes on `rate` times as fast as drawn.
pub fn moment(at: f64, went: f64, cast: f64, rate: f64) -> f64 {
    if at < went {
        cast * at / went
    } else {
        cast + (at - went) / 1000. * rate
    }
}
