//! What is in the file. Times are milliseconds of game time, places are map units (0,0 = blue base corner), players are 0-9 in the match record's
//! order: 0-4 blue, 5-9 red. `None` always means "not known", never "none" or zero, unless said otherwise.
//!
//! postcard has no field names: any change to a type here is a new `VERSION`, or a new section kind.
use crate::track::{Marks, Places, Steps};
use serde::{Deserialize, Serialize};
use std::{string::String, vec::Vec};

pub type Ms = u32;
pub type Point = [i16; 2];
/// A champion by its number 0-9, or a unit by its id in the replay (always above 0x4000_0000).
pub type Who = u32;
pub const PLAYERS: usize = 10;
/// So much of the time before and after a segment is in it where something under way matters: attacks, casts, looks, the dead.
pub const AROUND_MS: Ms = 3000;
/// No shot is followed for longer than this.
pub const FLOWN_MS: Ms = 6000;
/// A dead unit is in the segments for this much longer.
pub const BODY_MS: Ms = 5000;
/// Length of a segment and time between two places of a champion.
pub const SEGMENT_MS: Ms = 30_000;
pub const PLACE_MS: Ms = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Team { Blue, Red, Neutral }

// ---------------------------------------------------------------------------------------------- Meta
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub game: String,
    /// "16.24"
    pub patch: String,
    /// Data Dragon's version for the icons: "16.24.1"
    pub icons: String,
    pub end: Ms,
    pub players: Vec<Player>,
    /// The player the coach speaks to.
    pub pov: Option<u8>,
    /// The team that won, if the match record says so.
    pub winner: Option<Team>,
    /// What this file does not know, in words for the user.
    pub missing: Vec<Missing>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Missing { pub what: String, pub why: String }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Player {
    /// Data Dragon's id: "MonkeyKing"
    pub champion: String,
    /// As people say it: "Wukong"
    pub name: String,
    pub summoner: Option<String>,
    /// Icon files of Q W E R, D F ("ThreshQ.png"); empty if not known.
    pub spells: Vec<String>,
    /// Number of the skin worn; for a chroma that of the skin it belongs to.
    pub skin: Option<u16>,
}

// ---------------------------------------------------------------------------------------------- Tables
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tables {
    /// One per player.
    pub players: Vec<PlayerTable>,
    pub buildings: Vec<Building>,
    /// By time.
    pub events: Vec<Event>,
    /// Names of the items that appear.
    pub items: Vec<(u32, String)>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerTable {
    pub level: Steps,
    /// Gold earned in all; at most one change a second.
    pub gold: Steps,
    /// (time, slot 0-5 items, 6 trinket, more: special; item, None: now empty; count)
    pub items: Vec<(Ms, u8, Option<u32>, u16)>,
    /// (death, back in the game; None: not before the end)
    pub dead: Vec<(Ms, Option<Ms>)>,
    /// Times of lane minions killed, and of wards and whatever else counts as one.
    pub minions: Vec<Ms>,
    /// (time of a monster's death, hundredths it adds to the creep score: a camp is 400)
    pub monsters: Vec<(Ms, u16)>,
    /// (time, slot 0-3 Q W E R, 4-5 D F; ready at)
    pub cooldowns: Vec<(Ms, u8, Ms)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildingKind { Outer, Inner, Inhibitor, Nexus, Fountain, /** the inhibitor itself */ Crystal, /** the nexus itself: only in the section [`Structures`], in `Tables` it would need a new `VERSION` */ Core }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lane { Top, Mid, Bot, Base }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Building {
    pub id: Who,
    pub team: Team,
    pub kind: BuildingKind,
    pub lane: Lane,
    pub at: Point,
    /// Health at each change; empty: not known.
    pub hp: Steps,
    pub hp_max: Option<i32>,
    /// (time, now standing); before the first: standing.
    pub standing: Vec<(Ms, bool)>,
    /// (time, whom it shoots at; None: nobody)
    pub target: Vec<(Ms, Option<Who>)>,
    /// Its shots: when each hit, and whom.
    pub strikes: Marks,
    /// Its shots: when each began, and at whom; and milliseconds from there until it leaves, 0: not known.
    pub starts: Marks,
    pub windups: Vec<u16>,
}
/// What only a later version tells of the inhibitors and the nexuses. A section of its own: files made before there was one lack it, and a game whose replay does not tell it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Structures {
    pub nexuses: Vec<Building>,
    /// Of an inhibitor or a nexus: (time, it can be attacked from now on). Before the first: it cannot.
    pub open: Vec<(Who, Vec<(Ms, bool)>)>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event { pub t: Ms, pub at: Option<Point>, pub what: What }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum What {
    /// `killer` None: not a champion.
    Kill { victim: u8, killer: Option<u8>, assists: Vec<u8> },
    /// "dragon_fire", "baron", "herald", "grub"
    Epic { name: String, team: Option<Team>, killer: Option<u8> },
    /// `team`: who lost it.
    Building { kind: BuildingKind, lane: Lane, team: Team, killer: Option<u8> },
}

// ---------------------------------------------------------------------------------------------- Segment
/// Everything that moves in [t0, t0 + SEGMENT_MS), complete in itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub t0: Ms,
    /// One per player.
    pub champions: Vec<Champion>,
    pub units: Vec<Unit>,
    pub projectiles: Vec<Projectile>,
    pub casts: Vec<Cast>,
    pub pings: Vec<Ping>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Champion {
    /// Every PLACE_MS from t0 on, one more than the segment is long, so that the last stretch can be drawn. Empty: never moved, place not known.
    pub places: Places,
    /// Steps (numbers in `places`) that are reached by a jump: nothing in between.
    pub jumps: Vec<u16>,
    /// Steps [from, to) whose place the decoder calls unsure.
    pub unsure: Vec<(u16, u16)>,
    /// These start with what held at t0; before their first row: not known.
    pub hp: Steps,
    pub hp_max: Steps,
    /// Mana or whatever the champion uses instead.
    pub mana: Steps,
    pub mana_max: Steps,
    pub shield: Steps,
    /// Spans seen by the other team.
    pub seen: Vec<(Ms, Ms)>,
    /// Crowd control: (from, to, "stun").
    pub control: Vec<(Ms, Ms, String)>,
    /// Channels home or teleports: (from, to, came through, teleport).
    pub recall: Vec<(Ms, Ms, bool, bool)>,
    /// Which way it turns to, in tenths of a degree from north to the east, at the moment it begins to. Starts AROUND_MS before t0 with what held then.
    pub look: Steps,
    pub attacks: Vec<Attack>,
    /// The damage it did other than with attacks, by time, from FLOWN_MS before t0 on: what a shot that is not among the projectiles hit.
    pub dealt: Vec<Dealt>,
    /// Attack speed in hundredths of the one it starts with; empty: not known.
    pub attack_speed: Steps,
    /// Moves that are not walking: (from, to, against its will).
    pub dashes: Vec<(Ms, Ms, bool)>,
    /// Not moving a finger (Zhonya).
    pub frozen: Vec<(Ms, Ms)>,
    pub stealth: Vec<(Ms, Ms)>,
    /// In another shape than usual: (from, to, the buff that goes with it).
    pub forms: Vec<(Ms, Ms, String)>,
    /// Units walked before t0, so that the feet go on over the border of two segments.
    pub walked: u32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dealt {
    pub t: Ms,
    pub to: Who,
    /// The game's name of the spell or effect; None: not known, as for everything that is not a champion.
    pub spell: Option<String>,
}
/// A basic attack of a champion.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attack {
    /// The arm goes up.
    pub t: Ms,
    pub target: Option<Who>,
    /// The shot leaves; None: struck by hand, or it never went off.
    pub fired: Option<Ms>,
    /// It arrives, or its damage is done.
    pub hit: Option<Ms>,
    pub stopped: Option<Ms>,
    /// Which of its attacks: `SLOT_ATTACK` and up the usual ones, `SLOT_CRIT` and up those that crit, others: see `spell`. None: not known.
    pub slot: Option<u8>,
    /// The game's 28-bit hash (ELF) of the attack's name, if it is not one of the usual ones.
    pub spell: Option<u32>,
}
/// The first of the usual attacks, in the order of the champion's file, and the first of those that crit; nine of each at most.
pub const SLOT_ATTACK: u8 = 64;
pub const SLOT_CRIT: u8 = 73;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitKind {
    Melee, Caster, Siege, Super,
    /// Jungle monsters; the big one of a camp, and the small ones with it.
    Monster, SmallMonster,
    Dragon, Baron, Herald, Grub, Scuttle,
    WardTrinket, WardStealth, WardControl, WardFarsight,
    /// Plants, traps, pets: see `name`.
    Other,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unit {
    pub id: Who,
    pub kind: UnitKind,
    pub team: Team,
    /// The game's name, for monsters and `Other`.
    pub name: Option<String>,
    pub owner: Option<u8>,
    /// First and last moment in the whole game, not only in this segment; None: still there at the end.
    pub born: Ms,
    pub gone: Option<Ms>,
    /// Killed by; None: not known, or it ran out.
    pub killer: Option<Who>,
    /// Walking orders, the first from before the segment. Never empty.
    pub legs: Vec<Leg>,
    pub hp: Steps,
    pub hp_max: Steps,
    /// Its blows: when each did its damage, and to whom.
    pub strikes: Marks,
    /// When it began to strike at whom, and with which attack (`Attack::slot`). Minions and monsters say so only for the first blow of several.
    pub starts: Marks,
    pub slots: Vec<u8>,
    /// Milliseconds from each start until the shot leaves; 0: not known, or struck by hand.
    pub windups: Vec<u16>,
    /// Units walked before its first leg here.
    pub walked: u32,
    /// Spans seen by blue, by red. A unit's own team always sees it: its list is empty.
    pub seen: [Vec<(Ms, Ms)>; 2],
}
/// The game's name for what grows around a turret while no enemy champion hits it.
pub const CRYSTALS: &str = "TurretOvergrowth";
impl Unit {
    /// Its `seen` is empty: the replay does not say who sees it, it is where the turret of its team stands.
    pub fn crystals(&self) -> bool {
        self.kind == UnitKind::Other && self.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(CRYSTALS))
    }
}
/// From `t` on along `path` at `speed` units a second, and stay at its end. `dash`: a leap, or thrown, not walked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Leg {
    pub t: Ms,
    pub speed: u16,
    pub path: Vec<Point>,
    pub dash: bool,
}
/// Slots: 0-3 Q W E R, 4-5 D F (summoner spells), 6 and up: anything else.
pub const SLOT_OTHER: u8 = 6;
/// From here to `SLOT_ATTACK`: the parts of its spells that a champion casts by itself, like what a charged spell lets go. Older files have none.
pub const SLOT_PART: u8 = 45;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Projectile {
    pub by: u8,
    pub slot: u8,
    pub t: Ms,
    pub from: Point,
    pub to: Point,
    /// Units a second; 0: not known.
    pub speed: u16,
    /// When it arrived or was removed; None: not known, the speed decides.
    pub end: Option<Ms>,
    /// The game's name of what flies: "EzrealQ"
    pub spell: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cast {
    pub by: u8,
    pub slot: u8,
    pub t: Ms,
    /// Where it was aimed; None: at itself or not known.
    pub aim: Option<Point>,
    pub target: Option<Who>,
    /// Stopped before it went off.
    pub stopped: bool,
    /// The game's name of the spell: "EzrealQ"
    pub spell: String,
    /// Milliseconds until it goes off, and until the caster is done with it as announced.
    pub windup: u16,
    pub total: u16,
    /// Broken off, before or after it went off.
    pub until: Option<Ms>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ping { pub by: u8, pub t: Ms, /** "enemy missing"; None: a kind without a name yet */ pub kind: Option<String>, pub at: Point }

// ---------------------------------------------------------------------------------------------- Shown
/// The numbers the game writes over the heads, and what else its packets say outright. A section of its own: files made before there was one lack it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    /// Per player by time: every payment the game shows, one for each thing paid for. What trickles in by itself is not among them.
    pub gold: Vec<Vec<Gold>>,
    /// By time: the damage of champions and to champions.
    pub hits: Vec<Hit>,
    /// Per player by time: (time, slot 0-3 Q W E R, its new rank).
    pub ranks: Vec<Vec<(Ms, u8, u8)>>,
    /// (time, player, how many kills in a row this one is: 2 a double kill)
    pub streaks: Vec<(Ms, u8, u8)>,
    /// (time of a death, victim, the bounty that was on it)
    pub bounties: Vec<(Ms, u8, u16)>,
    /// Every camp of monsters, big and small, by the time it comes.
    pub camps: Vec<Camp>,
    /// (from, to, when it would run out by itself, player, which), by time.
    pub boons: Vec<(Ms, Ms, Ms, u8, Boon)>,
}
/// What a champion carries away from a monster.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Boon { Red, Blue, Baron, Elder }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gold {
    pub t: Ms,
    /// Over whom the number stands: the one that died, or the player.
    pub on: Who,
    /// Tenths of gold.
    pub tenths: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hurt { Physical, Magic, True }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit { pub t: Ms, pub by: Who, pub to: Who, pub amount: u32, pub kind: Hurt, pub crit: bool }
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Camp {
    /// "dragon_fire", "baron", "herald", "grubs"; "red", "gromp", "crab"
    pub name: String,
    pub at: Point,
    /// The big ones: when they have come up and can be fought.
    pub up: Ms,
    /// All of it dead; None: not in this game.
    pub cleared: Option<Ms>,
    /// The time the game announces for the next one.
    pub next: Option<Ms>,
}

// ---------------------------------------------------------------------------------------------- Coach
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mark { Good, Bad, Unsure, None }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Coach { pub moments: Vec<Moment>, pub plan: Vec<Advice>, pub draws: Vec<Draw> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    pub t: Ms,
    /// When the last thing its words tell of has happened.
    pub t1: Ms,
    /// "Plan followed"
    pub name: String,
    pub detail: String,
    /// A question to answer before reading on.
    pub ask: Option<String>,
    pub mark: Mark,
    /// The coach's tool that says so: "review", "dodge", "ideas"...
    pub tool: String,
}
/// What to do now, for a while. `did` and `mark`: what came of the advice before it, never of this one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Advice { pub t: Ms, pub t1: Ms, pub now: String, pub why: String, pub next: Option<(Ms, String)>, pub mark: Mark, pub did: Option<String> }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tone { Go, Danger, Ours, Theirs, Assumed, Plain }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Draw { pub t: Ms, pub t1: Ms, pub shape: Shape, pub tone: Tone, pub text: String }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Ring { at: Point, r: u16 },
    /// `half`: half its width.
    Line { from: Point, to: Point, half: u16 },
    /// Only words, at the top.
    Say,
}

// ---------------------------------------------------------------------------------------------- Helpers
/// What was worked out beforehand for the helpers drawn over the game: ranges, last hits, skill shots. A section of its own: files made
/// before there was one, or without the tools, lack it. Everything here is for one player, `me`, but the ranges; `Followed` has the others.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Helpers {
    pub me: Option<u8>,
    /// Per player by time: how far an attack reaches a champion, from middle to middle: the range at that moment and both bodies.
    pub reach: Vec<Steps>,
    /// Hits on their marksman that could not be answered, by time.
    pub free: Vec<Free>,
    pub farm: Farm,
    pub dodge: Vec<Dodge>,
    /// Stretches of time to say something about, by time: a strip of them, or a word at the top.
    pub spans: Vec<Span>,
    /// Lower case, in order: the shots whose way alone tells whom they hit and when.
    pub sound: Vec<String>,
}
/// Last hits and skill shots of one of the players `Helpers` is not for, as their own team saw the game. A section for each; older files have none.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Followed {
    pub player: u8,
    /// Empty for junglers and supports.
    pub farm: Farm,
    pub dodge: Vec<Dodge>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Free { pub t: Ms, pub t1: Ms, pub on: u8, /** Good: taken, Unsure: taken and answered, Bad: let go */ pub mark: Mark }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Farm {
    /// From then on an attack takes `same` from `unit`, `new` from any other minion.
    pub autos: Vec<Auto>,
    /// Per unit: from then on a health this low is enough to begin the attack, for its own side's minions take the rest before it lands.
    pub enough: Vec<(Who, Vec<(Ms, u16)>)>,
    /// What to hit next, by time.
    pub next: Vec<Next>,
    /// Every lane minion of the other side that died near, by time.
    pub gone: Vec<Gone>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Auto { pub t: Ms, pub unit: Who, pub same: u16, pub new: u16 }
/// `hits`: (unit, when to begin the attack, it is the last hit; else one before it, as under a turret), in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Next { pub t: Ms, pub t1: Ms, pub hits: Vec<(Who, Ms, bool)> }
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gone {
    pub t: Ms,
    pub unit: Who,
    pub at: Point,
    /// Good: got, Bad: could have been, None: could not.
    pub mark: Mark,
    /// Why it was missed, in a few words; may be empty.
    pub why: String,
    /// So long after it died an attack at it landed.
    pub late: Option<Ms>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way { /** Hit, and a walk would have been out of it */ Walk, /** Hit, but not from a better spot near */ Spot, /** Hit, no way out */ No, Dodged }
/// A skill shot that came at `me`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dodge {
    /// First to be seen, and when it hit or passed.
    pub t: Ms,
    pub t1: Ms,
    pub by: Option<u8>,
    pub slot: Option<u8>,
    pub way: Way,
    /// Where they stood, and where to step or stand.
    pub from: Point,
    pub to: Option<Point>,
    /// The ground it takes: everything this close to a line.
    pub shapes: Vec<(Point, Point, u16)>,
    pub detail: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub t: Ms,
    pub t1: Ms,
    /// What it is of: "go in", "back off", "hook", "bounce", "ultimate"
    pub kind: String,
    pub mark: Mark,
    pub words: String,
    pub detail: String,
}

// ---------------------------------------------------------------------------------------------- Ranges
/// How far attacks go, for any two champions. A section of its own; files without it have only `Helpers::reach`, against one opponent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ranges {
    /// Per player by time: from their middle to the edge of the target. 0: they cannot attack; empty: not known.
    pub from: Vec<Steps>,
    /// Per player by time: from their middle to their edge.
    pub body: Vec<Steps>,
    /// By time.
    pub marked: Vec<Marked>,
}
/// `by` can hit `on` from further away for a while (Caitlyn whom her trap or net caught).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marked { pub t: Ms, pub t1: Ms, pub by: u8, pub on: u8, /** As in `Ranges::from` */ pub from: u16 }
/// Azir's soldiers. A section of its own, only in games with him.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Soldiers {
    /// How far they stab, from their middle to the middle of the target, however wide it is.
    pub stab: u16,
    /// How far from him they still do.
    pub command: u16,
}
