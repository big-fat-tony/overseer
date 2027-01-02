//! How fast each character walks and strikes, and which clip belongs to which spell: a small table from the game's property files, written by
//! the converter as `timings.ova`. What decides which clip plays needs it, and it does not have to load a model for that.
use crate::{check, from_bytes, Stored};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timings {
    pub patch: String,
    /// By name.
    pub characters: Vec<Timing>,
    /// What throws somebody into the air, by [`Throw::what`]. It lies behind all that the characters have there.
    #[serde(skip)]
    pub throws: Vec<Throw>,
}
/// How fast somebody comes down again whom something throws into the air. Who is thrown by what is not in here is not known to rise.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Throw {
    /// [`crate::name_hash`] of what lasts on them from the throw on; where one name stands for two throws, of that, "/" and the spell that hurts them then.
    pub what: u32,
    /// What the first numbers of `pulls` are.
    pub by: By,
    /// (`by`, how strongly they are pulled down), by the first: between two of them it goes evenly; outside of them, and beside one below 0, nobody
    /// knows. Only one: it is always that. None: it throws, but how strongly nobody can tell.
    pub pulls: Vec<(f32, f32)>,
    /// How many seconds it usually takes, for one that ends too soon because of the next; 0: now this, now that.
    pub usual: f32,
}
/// What it goes by how strongly a throw pulls somebody down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum By {
    /// The seconds in the air.
    #[default]
    Time,
    /// How far they are from who throws them.
    Apart,
    /// How far the shot with this [`crate::name_hash`] flew before.
    Flown(u32),
}
impl Throw {
    /// How strongly somebody is pulled down, by what `by` says. None: not known.
    pub fn pull(&self, long: f32) -> Option<f32> {
        // (so far outside of what is known it still counts as the nearest one)
        let near = if self.by == By::Time { 0.02 } else { 0. };
        let (first, last) = (self.pulls.first()?, self.pulls.last()?);
        if self.pulls.len() == 1 {
            return Some(first.1);
        }
        if !(first.0 - near..=last.0 + near).contains(&long) {
            return None;
        }
        let long = long.clamp(first.0, last.0);
        if let Some(just) = self.pulls.iter().find(|p| p.0 == long) {
            return Some(just.1).filter(|g| *g >= 0.);
        }
        let w = self.pulls.windows(2).find(|w| long <= w[1].0)?;
        if w[0].1 < 0. || w[1].1 < 0. {
            return None;
        }
        Some(w[0].1 + (w[1].1 - w[0].1) * (long - w[0].0) / (w[1].0 - w[0].0).max(1e-6))
    }
}
impl Timings {
    pub fn throw(&self, what: u32) -> Option<&Throw> {
        self.throws.binary_search_by_key(&what, |x| x.what).ok().map(|i| &self.throws[i])
    }
    /// A file of this version, or of the one before. From 8 to 9 no type is another one, and all that 8 says means the same. The other way it does not,
    /// so a viewer of 8 must not get a file of 9: [`Course::Both`] where a missile bursts is a cross, [`Course::Comes`] a circle and the leap after it,
    /// `ahead` of a line may be behind the caster. If a type is another one with the next version, the older one has to stay here until the one after that.
    pub fn read(b: &[u8]) -> Result<Timings, String> {
        from_bytes(b).or_else(|e| {
            let from = check(b, Timings::VERSION - 1).map_err(|_| e)?;
            postcard::from_bytes(&b[from]).map_err(|e| e.to_string())
        })
    }
}
/// What an attack is called in [`Timing::starts`] where one skin has another bone for it.
pub fn of_skin(attack: &str, skin: u16) -> String {
    format!("{attack}@{skin}")
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timing {
    /// Lower case: "jinx", "sru_blue".
    pub name: String,
    /// Units a second without any help.
    pub speed: f32,
    /// Attacks a second at the start.
    pub attack_speed: f32,
    /// Bonus attack speed counts as a share of this.
    pub attack_ratio: f32,
    /// The usual attacks, the first one first, then those that crit, each in the order of the champion's file: the replay names them by it.
    pub attacks: Vec<Strike>,
    pub crits: Vec<Strike>,
    pub spells: Vec<Spell>,
    /// ([`crate::name_hash`] of a clip, its length in seconds); by hash. From the base skin.
    pub clips: Vec<(u32, f32)>,
    /// (clip, units a second at which its feet stand still on the ground), for the clips that walk; by hash.
    pub paces: Vec<(u32, f32)>,
    /// ([`crate::name_hash`] of what flies, units a second it is pulled down by each second), of what is thrown in an arc; by hash. It lies behind
    /// the rest of the file, see [`crate::Stored::behind`].
    #[serde(skip)]
    pub pulls: Vec<(u32, f32)>,
    /// ([`crate::name_hash`] of a bone, how high it stands over the ground), for the bones a hit may sit on; by hash. 0: where it sits if nothing
    /// says on which. They lie behind the pulls.
    #[serde(skip)]
    pub heights: Vec<(u32, f32)>,
    /// ([`crate::name_hash`] of an attack, or of a spell that throws something, that of the bone its shot leaves from); by hash. They lie behind the heights.
    #[serde(skip)]
    pub starts: Vec<(u32, u32)>,
    /// How wide it is in units, for what is larger on somebody large. 0: not known. It lies behind the starts.
    #[serde(skip)]
    pub wide: f32,
}
impl Timing {
    /// The bone the shot of this attack leaves from, in this skin. None: not known.
    pub fn start(&self, attack: &str, skin: u16) -> Option<u32> {
        let of = |n: &str| self.starts.binary_search_by_key(&crate::name_hash(n), |s| s.0).ok().map(|i| self.starts[i].1);
        of(&of_skin(attack, skin)).or_else(|| of(attack))
    }
    /// How high over the ground a hit on this bone sits (0: on none that is said); on one it does not have, as on none. None: not known.
    pub fn height(&self, bone: u32) -> Option<f32> {
        [bone, 0].iter().find_map(|b| self.heights.iter().find(|h| h.0 == *b)).map(|h| h.1)
    }
}
/// The bone at the feet: who has no body of their own in the pack (a ward) is hit there on the ground all the same.
pub const GROUND: &str = "Buffbone_Glb_Ground_Loc";
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Strike {
    /// Lower case: "jinxbasicattack2"
    pub spell: String,
    /// "Attack2"; empty: not said.
    pub clip: String,
    /// Seconds until the shot leaves or the blow lands, and for all of it, at `attacks a second = 1 / total`.
    pub cast: f32,
    pub total: f32,
    /// Units a second of what it shoots; None: nothing flies.
    pub missile: Option<f32>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spell {
    /// Lower case: "jinxw"
    pub name: String,
    /// "Spell2"; empty: not said, then no times either.
    pub clip: String,
    /// Seconds until it goes off, and for all of it but a channel, as the clip has it.
    pub cast: Option<f32>,
    pub total: Option<f32>,
    /// For what plays while it is channelled, and at its end.
    pub during: Option<String>,
    pub after: Option<String>,
    /// The spell it is a part of ("luxlightbinding" for "luxlightbindingmis"), itself for a whole one; empty: of none.
    pub root: String,
    /// 0-3: that one is on Q W E R when the game begins.
    pub slot: Option<u8>,
    pub area: Area,
}
/// How a spell reaches what it hits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    /// The game's data does not say.
    #[default]
    Unknown,
    /// On the caster.
    OnSelf,
    /// On somebody; `radius`: around whom it hits.
    Target,
    /// From the caster on towards the aim.
    Line,
    /// Around the aim.
    Circle,
    /// Around the caster.
    Around,
    Cone,
    /// Across the way to the aim, at the aim. `radius`: half its length, `half`: half its thickness.
    Wall,
    /// The caster leaps. `half`: half as wide as what it hits on its way, `radius`: around where it comes down; empty: not said, or it hits nobody.
    Dash,
}
/// What ends the flight of a shot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Stops {
    /// Neither the game's data nor the games say.
    #[default]
    Unknown,
    /// Nothing before its range.
    Never,
    /// The first enemy it hits, or the first champion.
    AtFirst,
    AtChampion,
}
/// How the ground of a spell goes on, where its kind does not say it all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Course {
    /// It lies where it was cast; around the caster it goes with him.
    #[default]
    Stays,
    /// With its caster, the way it was cast, until it ends.
    Carried,
    /// The same, but it turns with him: always the way he looks.
    Faced,
    /// On the ground its caster walks over while it is on: `half` to each side, each piece for `lasts`. Casting it again puts it off, and costs nothing.
    Walked,
    /// Before and behind its caster.
    Both,
    /// With each of his attacks for `lasts`: a cone towards the one he attacks, or a circle around that one.
    Struck,
    /// Around the place where the missile in `Pet::carriers` ended, `delay` after that.
    Fell,
    /// Of what flies: around the place where it comes down.
    Lands,
    /// What he throws lies there; it goes off, as large as `Pet::radius`, when somebody sets it off and the unit is gone.
    Trap,
    /// The caster leaps a while after the cast: around where he comes down, `delay` after that. A circle with a `speed`: he goes there so fast.
    Comes,
    /// Like `Struck`, but only with the next of his attacks.
    Strikes,
    /// Along the ways the units `Pet` go that the cast sends off, `half` to each side; they are there after `lasts` at the latest.
    Sent,
}
/// A thing of the caster's that a spell goes off from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pet {
    /// As units are named, lower case.
    pub name: String,
    /// Not from the caster too. There is only one of it then; when it does not lie on the ground, he has it or the friend he gave it to.
    pub alone: bool,
    /// If it is another one than the caster's.
    pub radius: Vec<f32>,
    /// What flies when it moves, lower case.
    pub carriers: Vec<String>,
    /// If its size depends on how far from the caster it came down: (units at most, radius); the last one for all that is farther.
    pub sizes: Vec<(f32, Vec<f32>)>,
}
/// A way in a bow: how far it is aside (more than 0: to the right) is `h10 a + h11 b` of the straight way (Hermite), with a and b in `side`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bend {
    pub side: [f32; 2],
    /// Of a pair that flies side by side: `side` is their middle, and this half of what they are apart.
    pub apart: [f32; 2],
}
impl Bend {
    /// (how far aside, half of what they are apart) at `u` of the way, both as shares of its length.
    pub fn at(&self, u: f32) -> (f32, f32) {
        let (a, b) = (u * u * u - 2. * u * u + u, u * u * u - u * u);
        let of = |v: [f32; 2]| a * v[0] + b * v[1];
        (of(self.side), of(self.apart).abs())
    }
}
/// Where a spell hits, in map units and seconds. For numbers that differ by rank one for each, else one; empty or None: the game's data does not say.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub kind: Kind,
    pub range: Vec<f32>,
    /// Of a cone: how far beyond the aim it opens (less than 0: before it); empty: at the caster.
    pub radius: Vec<f32>,
    /// Half the width of a line, or of what flies.
    pub half: Vec<f32>,
    /// Of a cone: degrees from its middle to its side.
    pub angle: Option<f32>,
    /// Of what flies: units a second, or the seconds it takes however far.
    pub speed: Option<f32>,
    pub flight: Option<f32>,
    /// From the moment it goes off (or lands) until it hits, and how long the area then stays.
    pub delay: Option<f32>,
    pub lasts: Option<f32>,
    /// Units a second it gains each second on top of `speed`, less than 0: it slows down; and the speed it ends up with.
    pub gains: Option<(f32, f32)>,
    /// It goes off as the cast begins; the windup that is announced is only for show.
    pub at_once: bool,
    pub stops: Stops,
    /// Goes off when the player lets go of the key, not after its windup.
    pub charged: bool,
    /// Something that flies and can be seen; false: also one that only makes a sound.
    pub flies: bool,
    pub course: Course,
    pub pet: Option<Pet>,
    /// What flies to the aim flies in a bow, and hits on its way.
    pub bend: Option<Bend>,
    /// Its middle is so far beyond the aim, and that is at most `range` before the caster (no range: it is where he stands); 0: not so.
    pub ahead: f32,
    /// More lines than the one to the aim: how far each is turned from it, radians.
    pub fan: Vec<f32>,
    /// Parts of it, lower case: the one that is cast along with it says how it hits this time.
    pub forms: Vec<String>,
}
impl Area {
    /// Units flown after `s` seconds.
    pub fn flown(&self, s: f32) -> Option<f32> {
        let v = self.speed?;
        let Some((a, top)) = self.gains.filter(|g| g.0 != 0.) else { return Some(v * s) };
        // (asked a hair before it leaves, s is below 0)
        let until = ((top - v) / a).clamp(0., s.max(0.));
        Some(v * until + a / 2. * until * until + top * (s - until))
    }
    /// Seconds until it has flown `long` units.
    pub fn takes(&self, long: f32) -> Option<f32> {
        let v = self.speed.filter(|v| *v > 0.)?;
        let Some((a, top)) = self.gains.filter(|g| g.0 != 0.) else { return Some(long / v) };
        let until = ((top - v) / a).max(0.);
        let there = v * until + a / 2. * until * until;
        Some(if long >= there { until + (long - there) / top } else { ((v * v + 2. * a * long).max(0.).sqrt() - v) / a })
    }
}
/// The number of a rank, 1 and up.
pub fn ranked(v: &[f32], rank: usize) -> Option<f32> {
    v.get(rank.max(1) - 1).or(v.last()).copied()
}
impl Timings {
    /// Whether these are the numbers of a game of that patch.
    pub fn are_of(&self, patch: &str) -> bool {
        crate::short(&self.patch) == crate::short(patch)
    }
    /// For a game of another patch: how large a spell is and when it lands may have been different, so nothing of that is left. Which clip
    /// belongs to a spell stays, for the models are this patch's too.
    pub fn without_areas(&self) -> Timings {
        let mut t = self.clone();
        t.characters.iter_mut().flat_map(|c| &mut c.spells).for_each(|s| s.area = Area::default());
        t.without_platings()
    }
    /// How tall everybody is, and which bones they have, goes by the models, and those are the installed ones whatever patch the numbers are of.
    pub fn as_tall_as(mut self, installed: &Timings) -> Timings {
        for c in &mut self.characters {
            (c.heights, c.starts, c.wide) = installed.of(&c.name).map_or_else(Default::default, |i| (i.heights.clone(), i.starts.clone(), i.wide));
        }
        // (and how high a spell throws somebody has not been another number in any patch so far)
        self.throws = installed.throws.clone();
        self
    }
    /// They too are of one patch only.
    pub fn without_platings(mut self) -> Timings {
        self.characters.retain(|c| !c.name.starts_with(PLATINGS));
        self
    }
    /// Those of a kind of turret: "outer", "inner", "inhibitor". None: it has none, or the pack does not know.
    pub fn platings(&self, kind: &str) -> Option<Platings> {
        let t = self.of(&format!("{PLATINGS}{kind}"))?;
        let of = |v: &[(u32, f32)]| v.iter().map(|x| x.1).collect();
        Some(Platings { full: t.speed, lines: of(&t.clips), falls: of(&t.paces), until: t.spells.first().and_then(|s| s.cast) })
    }
    pub fn of(&self, name: &str) -> Option<&Timing> {
        self.characters.binary_search_by(|c| c.name.as_str().cmp(name)).ok().map(|i| &self.characters[i])
    }
}
/// Begins the names of the entries that are no characters but the platings of a kind of turret. They are written into the fields of a [`Timing`], for
/// a new field would be a new version of the file, and a viewer from before never asks for these names.
const PLATINGS: &str = "#platings ";
/// The platings of a kind of turret, all in health, the first to fall first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Platings {
    /// Health of a turret that nobody has hit.
    pub full: f32,
    /// Where the game divides the turret's bar.
    pub lines: Vec<f32>,
    /// At this health, or less, one is gone: a little above its line.
    pub falls: Vec<f32>,
    /// Seconds into the game from which there are none any more; None: they stay.
    pub until: Option<f32>,
}
impl Platings {
    /// How the file has it.
    pub fn entry(&self, kind: &str) -> Timing {
        let of = |v: &[f32]| (0..).zip(v.iter().copied()).collect();
        let until = self.until.map(|s| Spell { name: "until".into(), cast: Some(s), ..Default::default() });
        Timing {
            name: format!("{PLATINGS}{kind}"),
            speed: self.full,
            clips: of(&self.lines),
            paces: of(&self.falls),
            spells: until.into_iter().collect(),
            ..Default::default()
        }
    }
}
impl Timing {
    /// Units a second that this shot is pulled down by each second; 0: it does not fly in an arc, or nobody knows.
    pub fn pull(&self, spell: &str) -> f32 {
        let what = crate::name_hash(spell);
        self.pulls.binary_search_by_key(&what, |p| p.0).map_or(0., |i| self.pulls[i].1)
    }
    /// Ends the name of an entry that says how long a spell takes until it goes off and nothing else, for programs that have no replay. A replay
    /// carries the windup of each cast, so the viewer asks for none of these.
    pub const WINDUP: &'static str = "#windup";
    /// Ends the name of an entry that says that the clip of a spell goes as fast as whoever casts it attacks, and nothing else.
    pub const HASTED: &'static str = "#hasted";
    pub fn hasted(&self, spell: &str) -> bool {
        self.spells.iter().any(|s| s.name.strip_suffix(Timing::HASTED).is_some_and(|n| n.eq_ignore_ascii_case(spell)))
    }
    /// Ends the name of an entry that says with which share of attack speed the windup of an attack gets shorter (its `cast`), and nothing else.
    pub const SHARE: &'static str = "#share";
    /// How much faster than drawn the clip of this attack goes for somebody who attacks `faster` times as fast as with no attack speed of their own.
    /// None: nothing says it.
    pub fn sped(&self, attack: &str, faster: f64) -> Option<f64> {
        let share = f64::from(self.spell(&format!("{attack}{}", Timing::SHARE))?.cast?);
        Some(1. / (1. - share + share / faster.max(0.1)))
    }
    /// With which share of attack speed the windup of their ordinary attacks gets shorter; 1, with all of it: nothing says another one.
    pub fn windup_share(&self) -> f64 {
        let said = self.attacks.first().and_then(|a| self.spell(&format!("{}{}", a.spell, Timing::SHARE))?.cast);
        said.map_or(1., f64::from)
    }
    /// Ends the name of an entry that says how long the windup of an attack is at the first level (its `cast`) and at the 18th (its `total`), without
    /// attack speed of one's own, and nothing else.
    pub const LEVELS: &'static str = "#levels";
    /// Seconds from the start of an ordinary attack until the shot leaves or the blow lands, for somebody of this level who attacks `faster` times as
    /// fast as with no attack speed of their own. None: nothing is known of their attacks.
    pub fn windup(&self, level: u32, faster: f64) -> Option<f64> {
        let a = self.attacks.first().filter(|a| a.cast > 0.)?;
        let levels = self.spell(&format!("{}{}", a.spell, Timing::LEVELS)).and_then(|s| s.cast.zip(s.total));
        let slow = levels.map_or(f64::from(a.cast), |(a, b)| f64::from(a) + f64::from(b - a) * f64::from(level.clamp(1, 18) - 1) / 17.);
        let share = self.windup_share();
        Some(slow * (1. - share + share / faster.max(0.1)))
    }
    /// The name of an entry that says that the shots of their attacks are whole from the start and do not grow out of the hand, and nothing else.
    pub const WHOLE: &'static str = "#whole";
    pub fn whole(&self) -> bool {
        self.spells.iter().any(|s| s.name == Timing::WHOLE)
    }
    /// Ends the name of an entry that says that the shot of a spell leaves from its bone ([`Timing::start`]), and how long its windup is as its clip is
    /// drawn (its `cast`): a shorter one has a faster clip, which brings the bone there and shows what it shows sooner. Without one the shot begins at
    /// the body, for a bone alone may be a guess.
    pub const BONE: &'static str = "#bone";
    /// The seconds of that windup. None: nothing says that the shot leaves from its bone.
    pub fn from_bone(&self, spell: &str) -> Option<f32> {
        self.spell(&format!("{spell}{}", Timing::BONE))?.cast
    }
    /// The name of an entry that says how many seconds before the recording tells of a recall the body begins to move for it (its `cast`), and nothing else.
    pub const SETS_OUT: &'static str = "#recall";
    /// 0: as the recording tells it.
    pub fn sets_out(&self) -> f32 {
        self.spell(Timing::SETS_OUT).and_then(|s| s.cast).unwrap_or(0.)
    }
    /// Seconds, without attack speed of one's own; None: `Spell::cast` is right, or nobody measured it.
    pub fn windup_without_replay(&self, spell: &str) -> Option<f32> {
        self.spell(&format!("{spell}{}", Timing::WINDUP))?.cast
    }
    pub fn clip(&self, id: u32) -> Option<f32> {
        self.clips.binary_search_by_key(&id, |c| c.0).ok().map(|i| self.clips[i].1)
    }
    pub fn pace(&self, id: u32) -> Option<f32> {
        self.paces.binary_search_by_key(&id, |c| c.0).ok().map(|i| self.paces[i].1)
    }
    pub fn spell(&self, name: &str) -> Option<&Spell> {
        self.spells.iter().find(|s| s.name.eq_ignore_ascii_case(name))
    }
}

#[test]
fn a_windup_goes_by_level_and_by_the_share_of_attack_speed() {
    let entry = |end: &str, cast, total| Spell { name: format!("blow{end}"), cast: Some(cast), total, ..Default::default() };
    let of = |spells| Timing { attacks: vec![Strike { spell: "blow".into(), cast: 0.4, total: 1.6, ..Default::default() }], spells, ..Default::default() };
    let ms = |t: &Timing, level, faster| t.windup(level, faster).map(|s| (s * 1000.).round());
    let (plain, half) = (of(vec![]), of(vec![entry(Timing::SHARE, 0.5, None)]));
    assert_eq!([ms(&plain, 1, 1.), ms(&plain, 18, 2.), ms(&half, 18, 2.)], [Some(400.), Some(200.), Some(300.)]);
    let levels = of(vec![entry(Timing::SHARE, 0.5, None), entry(Timing::LEVELS, 0.51, Some(0.34))]);
    assert_eq!([ms(&levels, 1, 1.), ms(&levels, 2, 1.), ms(&levels, 18, 2.), ms(&levels, 30, 1.)], [Some(510.), Some(500.), Some(255.), Some(340.)]);
    assert_eq!(ms(&Timing::default(), 1, 1.), None);
}
#[test]
fn a_game_of_another_patch_gets_no_areas() {
    let spell =
        Spell { name: "q".into(), clip: "Spell1".into(), area: Area { kind: Kind::Line, range: vec![900.], ..Default::default() }, ..Default::default() };
    let t = Timings { patch: "16.24.8469498".into(), characters: vec![Timing { name: "x".into(), spells: vec![spell], ..Default::default() }], ..Default::default() };
    assert!(t.are_of("16.24") && !t.are_of("16.22") && !t.are_of("16.2"));
    let s = &t.without_areas().characters[0].spells[0];
    assert_eq!((&s.area, s.clip.as_str()), (&Area::default(), "Spell1"));
    assert_eq!((crate::timings_of("16.24.8469498"), crate::timings_of("16.22")), (format!("{}-16-24", crate::TIMINGS), format!("{}-16-22", crate::TIMINGS)));
    assert_eq!(crate::timings_before_of("16.22.1"), format!("{}-16-22", crate::TIMINGS_BEFORE));
    // a server of packs may refuse other letters
    assert!(crate::timings_of("16.22").bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
}
#[test]
fn platings_are_of_one_patch() {
    let some = Platings { full: 1000., lines: vec![700., 300.], falls: vec![710., 310.], until: Some(60.) };
    let t = Timings { patch: "1.2".into(), characters: vec![some.entry("outer"), Timing { name: "x".into(), ..Default::default() }], ..Default::default() };
    let t = Timings::read(&crate::to_bytes(&t)).unwrap();
    assert_eq!((t.platings("outer"), t.platings("inner")), (Some(some), None));
    let other = t.without_areas();
    assert_eq!((other.platings("outer"), other.characters.len()), (None, 1));
}
#[test]
fn the_version_before_is_read_too() {
    let far = Area { kind: Kind::Circle, range: vec![500.], ahead: 100., course: Course::Trap, ..Default::default() };
    let near = Area { ahead: 0., ..far.clone() };
    let of = |areas: &[&Area]| Timings {
        characters: vec![Timing { spells: areas.iter().map(|a| Spell { area: (*a).clone(), ..Default::default() }).collect(), ..Default::default() }],
        ..Default::default()
    };
    let mut b = crate::to_bytes(&of(&[&far, &near]));
    assert_eq!(Timings::read(&b), Ok(of(&[&far, &near])));
    b[4] -= 1;
    assert_eq!(Timings::read(&b), Ok(of(&[&far, &near])));
    b[4] -= 1;
    assert!(Timings::read(&b).unwrap_err().contains("another version"));
    assert!(Timings::read(b"half").is_err());
}
#[test]
fn numbers_by_rank() {
    assert_eq!((ranked(&[], 1), ranked(&[5.], 3), ranked(&[5., 6.], 2), ranked(&[5., 6.], 4)), (None, Some(5.), Some(6.), Some(6.)));
}
#[test]
fn a_bow_is_widest_in_its_middle() {
    let b = Bend { side: [1.6, -1.2], apart: [0.4, -0.2] };
    let at = |u| b.at(u);
    assert_eq!((at(0.), at(1.)), ((0., 0.), (0., 0.)));
    assert!((at(0.5).0 - 0.35).abs() < 1e-6 && (at(0.5).1 - 0.075).abs() < 1e-6 && at(0.1).0 < at(0.5).0);
}
#[test]
fn a_shot_asked_too_soon_has_not_flown() {
    let a = Area { speed: Some(1000.), gains: Some((1000., 2000.)), ..Default::default() };
    assert!(a.flown(-1e-6).unwrap().abs() < 0.01);
}
#[test]
fn a_shot_that_gains_speed() {
    let a = |speed, gains| Area { speed: Some(speed), gains: Some(gains), ..Default::default() };
    // three seconds from 1500 to 2100, then as it is
    let up = a(1500., (200., 2100.));
    assert_eq!((up.flown(3.), up.flown(4.), up.takes(5400.), up.takes(7500.)), (Some(5400.), Some(7500.), Some(3.), Some(4.)));
    let down = a(2500., (-3000., 1000.));
    assert_eq!((down.flown(0.5), down.flown(1.5)), (Some(875.), Some(1875.)));
    assert!((down.takes(700.).unwrap() - 0.356).abs() < 1e-3 && Area::default().takes(1.).is_none());
}
#[test]
fn what_pulls_a_shot_down_is_kept() {
    let pulls = vec![(crate::name_hash("lob"), 9000.)];
    let t = Timings { patch: "1.2".into(), characters: vec![Timing { name: "x".into(), pulls, ..Default::default() }], ..Default::default() };
    let back = Timings::read(&crate::to_bytes(&t)).unwrap();
    assert_eq!((back.characters[0].pull("LOB"), back.characters[0].pull("flat")), (9000., 0.));
    // a file without them reads as before
    let flat = Timings { characters: vec![Timing { name: "x".into(), ..Default::default() }], ..t };
    assert_eq!(Timings::read(&crate::to_bytes(&flat)).unwrap(), flat);
}
#[test]
fn where_a_shot_leaves_from_is_kept_behind_the_heights() {
    let mut starts = vec![(crate::name_hash("xattack"), 7), (crate::name_hash("xattack2"), 8), (crate::name_hash("xattack@31"), 9)];
    starts.sort_unstable();
    let all = Timings { patch: "1.2".into(), characters: vec![Timing { name: "x".into(), heights: vec![(0, 34.)], starts, ..Default::default() }], ..Default::default() };
    let b = crate::to_bytes(&all);
    let back = Timings::read(&b).unwrap();
    assert_eq!(back, all);
    assert_eq!([("XAttack2", 31), ("xattack", 0), ("xattack", 31), ("xcrit", 0)].map(|a| back.characters[0].start(a.0, a.1)), [Some(8), Some(7), Some(9), None]);
    // a viewer from before reads the heights as ever and no further
    let (_, behind) = postcard::take_from_bytes::<Timings>(&b[8..]).unwrap();
    let (_, rest) = postcard::take_from_bytes::<Vec<Vec<(u32, f32)>>>(behind).unwrap();
    assert_eq!(postcard::from_bytes::<Vec<Vec<(u32, f32)>>>(rest).unwrap(), [vec![(0, 34.)]]);
}
#[test]
fn how_high_the_bones_stand_is_kept_and_goes_by_the_installed_models() {
    let of = |pulls: &[(u32, f32)], heights: &[(u32, f32)]| {
        Timings { patch: "1.2".into(), characters: vec![Timing { name: "x".into(), pulls: pulls.to_vec(), heights: heights.to_vec(), ..Default::default() }], ..Default::default() }
    };
    let all = of(&[], &[(0, 34.), (9, 2.)]);
    let b = crate::to_bytes(&all);
    assert_eq!(Timings::read(&b).unwrap(), all);
    let x = &all.characters[0];
    assert_eq!([x.height(9), x.height(8), x.height(0), Timing::default().height(9)], [Some(2.), Some(34.), Some(34.), None]);
    // a viewer from before finds no pulls and reads no further
    let (_, behind) = postcard::take_from_bytes::<Timings>(&b[8..]).unwrap();
    assert_eq!(postcard::from_bytes::<Vec<Vec<(u32, f32)>>>(behind).unwrap(), [vec![]]);
    // the numbers of an older patch
    assert_eq!(of(&[(1, 5.)], &[]).as_tall_as(&all), of(&[(1, 5.)], &[(0, 34.), (9, 2.)]));
}
#[test]
fn how_wide_somebody_is_lies_behind_all_the_rest() {
    let of = |starts: Vec<(u32, u32)>, wide| Timings { patch: "1.2".into(), characters: vec![Timing { name: "x".into(), starts, wide, ..Default::default() }], ..Default::default() };
    for starts in [vec![], vec![(1, 2)]] {
        let all = of(starts.clone(), 250.);
        assert_eq!(crate::from_bytes::<Timings>(&crate::to_bytes(&all)).unwrap(), all);
        // a file from before says nothing of it
        assert_eq!(crate::from_bytes::<Timings>(&crate::to_bytes(&of(starts, 0.))).unwrap().characters[0].wide, 0.);
    }
}
#[test]
fn what_throws_somebody_is_kept_behind_all_the_rest() {
    let of = |throws: Vec<Throw>, wide| Timings { patch: "1.2".into(), characters: vec![Timing { name: "x".into(), wide, ..Default::default() }], throws };
    let steps = Throw { what: 9, by: By::Flown(7), pulls: vec![(0., 5.), (10., 5.), (11., -1.), (99., -1.), (100., 7.)], usual: 0. };
    let all = of(vec![Throw { what: 3, pulls: vec![(0., 20.)], usual: 0.9, ..Default::default() }, Throw { what: 8, pulls: vec![(0.5, 60.), (1., 20.)], ..Default::default() }, steps.clone()], 0.);
    let b = crate::to_bytes(&all);
    let back = Timings::read(&b).unwrap();
    assert_eq!(back, all);
    assert_eq!([9., 50., 99., 100., 101.].map(|x| steps.pull(x)), [Some(5.), None, None, Some(7.), None], "nobody knows what lies between");
    let pull = |what, long| back.throw(what).and_then(|t| t.pull(long));
    assert_eq!([pull(3, 0.1), pull(3, 9.), pull(8, 0.5), pull(8, 0.75), pull(8, 1.01), pull(8, 1.1), pull(8, 0.4), pull(4, 1.)], [Some(20.), Some(20.), Some(60.), Some(40.), Some(20.), None, None, None]);
    // a viewer from before reads the four lists of the characters as ever and no further
    let (_, behind) = postcard::take_from_bytes::<Timings>(&b[8..]).unwrap();
    let lists = |b| postcard::take_from_bytes::<Vec<Vec<(u32, f32)>>>(b).unwrap().1;
    assert_eq!(postcard::from_bytes::<Vec<f32>>(lists(lists(lists(behind)))).unwrap(), [0.]);
    // a file from before has none
    let old = of(vec![], 70.);
    assert_eq!(Timings::read(&crate::to_bytes(&old)).unwrap(), old);
    assert_eq!(old.clone().as_tall_as(&all).throws, all.throws, "the numbers of an older patch");
}
