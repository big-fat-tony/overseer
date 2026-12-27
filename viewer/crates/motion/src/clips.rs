//! Which clips a character has, and how the times of a replay go with those of a clip.
use ovr_player::format::{SLOT_ATTACK, SLOT_CRIT};
use ovr_scene::stage::Act;
use ovr_scene::{name_hash, Model, Strike, Timing};

/// A character's clips and numbers; without its timings every clip may be there.
#[derive(Clone, Copy, Default)]
pub struct Clips<'a> {
    pub t: Option<&'a Timing>,
    pub model: Option<&'a Model>,
    /// The clips of its shape begin with this ("ranged_").
    pub shape: &'a str,
}
impl<'a> Clips<'a> {
    /// The hashes of those of `names` that it has, best first; all of them if that is not known. Those of its shape come first.
    pub fn of(&self, names: &[&str]) -> Vec<u32> {
        let mut v = Vec::with_capacity(names.len());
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
    pub fn has(&self, name: &str) -> bool {
        self.seconds(name).is_some()
    }
    /// Length of a clip; None: it has none of that name, or nothing is known of it.
    pub fn seconds(&self, name: &str) -> Option<f64> {
        let id = *self.of(&[name]).first()?;
        // (the timings know the clips of the base skin; a worn one may have others, and the model some that stand in)
        let own = || self.model.and_then(|m| Some(m.clip_seconds(m.clip(id)?, &Default::default())));
        self.t?.clip(id).or_else(own).filter(|s| *s > 0.).map(f64::from)
    }
    /// Walking: the feet go as far as the body does.
    pub fn run(&self, walked: f64, speed: f64) -> Act {
        let usual = self.t.map_or(330., |t| t.speed as f64).max(100.);
        let names: &[&str] = match speed / usual {
            x if x > 1.8 => &["Run_Homeguard", "Run_Haste", "Run_Fast", "Run", "Walk"],
            x if x > 1.4 => &["Run_Haste", "Run_Fast", "Run", "Walk"],
            x if x < 0.6 => &["Run_Slow", "Run", "Walk"],
            _ => &["Run", "Run_Base", "Walk"],
        };
        let mut clips = self.of(names);
        let pace = clips.first().and_then(|c| self.t?.pace(*c)).map_or(usual, f64::from);
        clips.extend(self.of(&["Idle1"]));
        Act { clips, t: (walked / pace) as f32, last: None, loops: true, under: None }
    }
    /// `apart`: so that not everybody breathes at once.
    pub fn idle(&self, t: f64, apart: u32) -> Act {
        Act { clips: self.of(&["Idle1", "Idle"]), t: (t / 1000.) as f32 + (super::mixed(apart, 7) % 64) as f32 / 16., last: None, loops: true, under: None }
    }
    pub fn once(&self, names: &[&str], ms: f64) -> Act {
        Act { clips: self.of(names), t: (ms.max(0.) / 1000.) as f32, last: None, loops: false, under: None }
    }
    /// The clip of a spell: its own, else that of its key ("Q2") or the usual one of its slot if the cast takes any time. None: nobody sees the body do it.
    pub fn cast(&self, spell: &str, slot: u8, takes_time: bool) -> Option<String> {
        let named = self.t.and_then(|t| t.spell(spell)).map(|s| s.clip.clone()).filter(|n| self.has(n));
        let usual = || (slot < 4 && takes_time).then(|| format!("Spell{}", slot + 1)).filter(|n| self.t.is_none() || self.has(n));
        let key = || spell.get(self.t?.name.len()..).filter(|k| (1..3).contains(&k.len()) && slot < 4 && takes_time && self.has(k)).map(String::from);
        named.or_else(key).or_else(usual)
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
