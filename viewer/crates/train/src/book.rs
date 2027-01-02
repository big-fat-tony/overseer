//! The skill shots to train with: which champions have one that is worth it, and its size and speed.
//!
//! The numbers come from the pack's `timings`: those are the installed game's, and never part of this repository. Without a pack there are a few made-up
//! shots.
use ovr_scene::{ranked, Area, Kind, Spell, Stops, Timing, Timings};

/// One skill shot of one champion.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    /// Data Dragon's id ("MissFortune"), and as people say it.
    pub champion: &'static str,
    pub name: &'static str,
    /// 0-3: Q W E R.
    pub slot: u8,
    /// The game's name of the spell and of what flies, lower case.
    pub spell: String,
    pub missile: String,
    /// What the game casts along with it, if a look belongs to that and not to the spell, as Lux' beam: its name, and its own windup in milliseconds.
    pub part: Option<(String, f64)>,
    /// Milliseconds from the first sign of it until it goes off.
    pub cast: f64,
    /// A line or a circle, always with what [`usable`] asks for.
    pub area: Area,
    /// There is no pack: it is nobody's, and `name` is its own.
    pub made_up: bool,
}
impl Shot {
    pub fn key(&self) -> char {
        ['Q', 'W', 'E', 'R'][self.slot.min(3) as usize]
    }
    /// "Lux Q"
    pub fn title(&self) -> String {
        if self.made_up { self.name.into() } else { format!("{} {}", self.name, self.key()) }
    }
    pub fn range(&self) -> f64 {
        ranked(&self.area.range, 1).unwrap_or(0.) as f64
    }
    pub fn round(&self) -> bool {
        self.area.kind == Kind::Circle
    }
    /// Half the width of a line, the radius of a circle.
    pub fn size(&self) -> f64 {
        ranked(if self.round() { &self.area.radius } else { &self.area.half }, 1).unwrap_or(0.) as f64
    }
}

/// How a shot reaches somebody.
#[derive(Clone, Copy, PartialEq)]
enum Form {
    /// It flies.
    Bolt,
    /// A line that hits all along itself at one moment.
    Beam,
    Circle,
}
use Form::*;
/// Champion, name, key. (No numbers: those are the pack's, and stay on the computer it was made on.)
type Row = (&'static str, &'static str, u8, Form);
const Q: u8 = 0;
const W: u8 = 1;
const E: u8 = 2;
const R: u8 = 3;
const ROWS: [Row; 50] = [
    ("Ahri", "Ahri", E, Bolt),
    ("Amumu", "Amumu", Q, Bolt),
    ("Ashe", "Ashe", R, Bolt),
    ("Bard", "Bard", Q, Bolt),
    ("Blitzcrank", "Blitzcrank", Q, Bolt),
    ("Brand", "Brand", Q, Bolt),
    ("Brand", "Brand", W, Circle),
    ("Braum", "Braum", Q, Bolt),
    ("Caitlyn", "Caitlyn", Q, Bolt),
    ("Cassiopeia", "Cassiopeia", Q, Circle),
    ("Elise", "Elise", E, Bolt),
    ("Ezreal", "Ezreal", Q, Bolt),
    ("Ezreal", "Ezreal", W, Bolt),
    ("Ivern", "Ivern", Q, Bolt),
    ("Jhin", "Jhin", W, Beam),
    ("Jinx", "Jinx", W, Bolt),
    ("Kaisa", "Kai'Sa", W, Bolt),
    ("Kalista", "Kalista", Q, Bolt),
    ("Karma", "Karma", Q, Bolt),
    ("Karthus", "Karthus", Q, Circle),
    ("Khazix", "Kha'Zix", W, Bolt),
    ("KogMaw", "Kog'Maw", E, Bolt),
    ("KogMaw", "Kog'Maw", R, Circle),
    ("LeeSin", "Lee Sin", Q, Bolt),
    ("Leona", "Leona", E, Bolt),
    ("Lux", "Lux", Q, Bolt),
    ("Lux", "Lux", R, Beam),
    ("Morgana", "Morgana", Q, Bolt),
    ("Nami", "Nami", Q, Circle),
    ("Nautilus", "Nautilus", Q, Bolt),
    ("Neeko", "Neeko", E, Bolt),
    ("Nidalee", "Nidalee", Q, Bolt),
    ("Rakan", "Rakan", Q, Bolt),
    ("Renata", "Renata Glasc", Q, Bolt),
    ("Senna", "Senna", W, Bolt),
    ("Seraphine", "Seraphine", E, Bolt),
    ("Sivir", "Sivir", Q, Bolt),
    ("Syndra", "Syndra", Q, Circle),
    ("TahmKench", "Tahm Kench", Q, Bolt),
    ("Thresh", "Thresh", Q, Bolt),
    ("Varus", "Varus", R, Bolt),
    ("Veigar", "Veigar", W, Circle),
    ("Velkoz", "Vel'Koz", E, Circle),
    ("Xerath", "Xerath", W, Circle),
    ("Xerath", "Xerath", E, Bolt),
    ("Zed", "Zed", Q, Bolt),
    ("Zeri", "Zeri", W, Bolt),
    ("Ziggs", "Ziggs", E, Circle),
    ("Zoe", "Zoe", E, Bolt),
    ("Zyra", "Zyra", E, Bolt),
];

/// The champions of the list.
#[cfg(test)]
pub(crate) fn listed() -> impl Iterator<Item = &'static str> {
    let mut last = "";
    ROWS.iter().map(|r| r.0).filter(move |n| std::mem::replace(&mut last, n) != *n)
}

/// Who has a shot on which key.
#[cfg(test)]
pub(crate) fn slots() -> impl Iterator<Item = (&'static str, u8)> {
    ROWS.iter().map(|r| (r.0, r.2))
}

/// Whether such an area can be trained with: it says where it hits and when, and a player on foot can get out of it.
pub fn usable(a: &Area) -> bool {
    let is = |v: &[f32], low: f32, high: f32| ranked(v, 1).is_some_and(|x| (low..=high).contains(&x));
    let plain = !a.charged && a.bend.is_none() && a.pet.is_none() && a.fan.is_empty() && a.ahead == 0. && a.course == Default::default();
    plain
        && match a.kind {
            Kind::Line => is(&a.half, 20., 180.) && is(&a.range, 500., 30_000.) && a.speed.is_none_or(|v| (700. ..=6000.).contains(&v)),
            Kind::Circle => is(&a.radius, 80., 350.) && is(&a.range, 500., 5000.) && (0.3..=1.6).contains(&lands_after(a, 700.)),
            _ => false,
        }
}
/// Seconds from when a circle goes off until it hits, thrown so far.
pub(crate) fn lands_after(a: &Area, long: f32) -> f32 {
    a.flight.or(a.takes(long)).unwrap_or(0.) + a.delay.unwrap_or(0.)
}

// What the trainer takes where the pack says nothing: the same for all shots, not those of any.
/// Seconds of a windup; of a line that hits at one moment at least the longer one, for nothing else warns of it.
const WINDUP: f32 = 0.25;
const WARNING: f32 = 0.75;
/// Seconds until a circle hits, after its windup.
const LANDS: f32 = 0.6;
/// Milliseconds of the windup of what is cast along with a beam.
const PART: f64 = 1000.;
/// Units a second of a shot that flies, and how far it does.
const SPEED: f32 = 1500.;
const REACH: f32 = 3000.;

/// Seconds of the windup, where nobody measured it. The data's are made for replays: some spells are noted there only when they go off, so that all of
/// their windup is in the delay after that, or nowhere.
fn windup(s: &Spell, form: Form) -> f32 {
    let cast = if s.area.at_once { 0. } else { s.cast.filter(|c| (0. ..=1.5).contains(c)).unwrap_or(0.) };
    let delay = s.area.delay.filter(|_| form != Circle).unwrap_or(0.);
    let all = if cast >= 0.2 { cast + delay.min(0.) } else { cast + delay };
    if form == Beam {
        all.max(WARNING)
    } else if all >= 0.2 {
        all
    } else {
        WINDUP
    }
}
/// The area with all that has to be known to play it. `part`: what flies, if that is a spell of its own.
fn whole(a: &Area, form: Form, part: Option<&Area>) -> Area {
    let mut a = Area { at_once: false, ..a.clone() };
    if form == Circle {
        if a.delay.is_none() && a.flight.is_none() && a.speed.is_none() {
            a.delay = Some(LANDS);
        }
        return a;
    }
    // (it is in the windup)
    a.delay = None;
    if a.range.is_empty() {
        a.range = vec![REACH];
    }
    if form == Bolt {
        if a.speed.is_none() {
            (a.speed, a.gains) = part.filter(|p| p.speed.is_some()).map_or((Some(SPEED), None), |p| (p.speed, p.gains));
        }
        a.flies |= part.is_none();
    }
    a
}
/// The shot as the pack has it; None: it does not say enough.
fn of_pack(known: &Timing, &(champion, name, slot, form): &Row) -> Option<Shot> {
    let kind = if form == Circle { Kind::Circle } else { Kind::Line };
    let one = |s: &Spell| {
        let flies = |m: &&Spell| m.area.flies && m.name != s.name;
        let of_it = |m: &&Spell| !m.root.is_empty() && m.root == s.root;
        // (some missiles only have the spell's name in theirs: "brandw" is not in that of "brandwildfire")
        let named = |m: &&Spell| m.name.strip_prefix(s.name.as_str()).is_some_and(|x| x.starts_with("mis"));
        let mut parts = known.spells.iter().filter(flies);
        let part = if s.name.ends_with("missile") { None } else { parts.clone().find(of_it).or_else(|| parts.find(named)) };
        let area = whole(&s.area, form, part.map(|m| &m.area));
        let missile = part.map_or(&s.name, |m| &m.name).clone();
        let measured = known.windup_without_replay(&s.name).filter(|w| *w > 0.);
        let cast = f64::from(measured.unwrap_or_else(|| windup(s, form))) * 1000.;
        let along = known.spell(&format!("{}mis", s.name)).filter(|_| form == Beam);
        let part = along.map(|m| (m.name.clone(), m.cast.filter(|c| *c > 0.).map_or(PART, |c| f64::from(c) * 1000.)));
        usable(&area).then(|| Shot { champion, name, slot, spell: s.name.clone(), missile, part, cast, area, made_up: false })
    };
    let there = || known.spells.iter().filter(|s| s.slot == Some(slot) && s.area.kind == kind && !s.name.ends_with(Timing::WINDUP));
    // (the spell itself before its parts)
    there().filter(|s| s.name == s.root).find_map(one).or_else(|| there().find_map(one))
}
/// Shots for a viewer without a pack. They are nobody's: round numbers, one of each sort.
fn made_up() -> Vec<Shot> {
    let line = |half, speed: Option<f32>| Area { kind: Kind::Line, range: vec![1200.], half: vec![half], speed, stops: Stops::AtChampion, flies: speed.is_some(), ..Default::default() };
    let circle = |radius, delay| Area { kind: Kind::Circle, range: vec![1000.], radius: vec![radius], delay: Some(delay), ..Default::default() };
    let all = [
        ("Lux", "Slow ball", 0.3, line(80., Some(1000.))),
        ("Ezreal", "Fast bolt", 0.3, line(50., Some(1900.))),
        ("Jhin", "Long beam", 0.8, line(50., None)),
        ("Karthus", "Small blast", 0.3, circle(150., 0.7)),
        ("Brand", "Large blast", 0.3, circle(250., 0.9)),
    ];
    let one = |(champion, name, cast, area): (&'static str, &'static str, f64, Area)| {
        let spell = format!("madeup{}", champion.to_lowercase());
        Shot { champion, name, slot: 0, missile: spell.clone(), spell, part: None, cast: cast * 1000., area, made_up: true }
    };
    all.into_iter().map(one).collect()
}

/// All skill shots there are, by champion.
pub fn book(t: &Timings) -> Vec<Shot> {
    let v: Vec<Shot> = ROWS.iter().filter_map(|row| of_pack(t.of(&row.0.to_lowercase())?, row)).collect();
    if v.is_empty() { made_up() } else { v }
}
/// Shots of the list that the pack does not say enough about: "Lux Q".
pub fn lacking(t: &Timings) -> Vec<String> {
    let there = book(t);
    let title = |r: &Row| format!("{} {}", r.1, ['Q', 'W', 'E', 'R'][r.2 as usize]);
    ROWS.iter().map(title).filter(|x| there.iter().all(|s| s.title() != *x)).collect()
}

/// Tells `t` of what is played, so that whatever draws by it draws just that: what the pack left open, and the made-up shots.
pub fn teach(t: &mut Timings, shots: &[Shot]) {
    for s in shots {
        let Ok(i) = t.characters.binary_search_by(|c| c.name.as_str().cmp(&s.champion.to_lowercase())) else { continue };
        let spells = &mut t.characters[i].spells;
        match spells.iter_mut().find(|x| x.name == s.spell) {
            Some(x) if x.area == s.area => {}
            Some(x) => x.area = s.area.clone(),
            None => {
                let cast = (s.cast / 1000.) as f32;
                let (name, area) = (s.spell.clone(), s.area.clone());
                spells.push(Spell { root: name.clone(), name, clip: "Spell1".into(), cast: Some(cast), total: Some(cast + 0.25), slot: Some(s.slot), area, ..Default::default() });
            }
        }
    }
}

/// Champions to play as: what a marksman player plays, then a few others.
pub const PLAYED: [(&str, &str); 14] = [
    ("Ashe", "Ashe"),
    ("MissFortune", "Miss Fortune"),
    ("Caitlyn", "Caitlyn"),
    ("Ezreal", "Ezreal"),
    ("Jhin", "Jhin"),
    ("Jinx", "Jinx"),
    ("Kaisa", "Kai'Sa"),
    ("Lucian", "Lucian"),
    ("Sivir", "Sivir"),
    ("Tristana", "Tristana"),
    ("Vayne", "Vayne"),
    ("Xayah", "Xayah"),
    ("Ahri", "Ahri"),
    ("Lux", "Lux"),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// (the numbers here are made up too)
    fn line() -> Area {
        Area { kind: Kind::Line, range: vec![1000.], half: vec![50.], speed: Some(1000.), ..Default::default() }
    }
    fn round() -> Area {
        Area { kind: Kind::Circle, range: vec![1000.], radius: vec![200.], delay: Some(0.5), ..Default::default() }
    }
    fn pack(name: &str, slot: u8, cast: f32, area: Area, part: Option<Area>) -> Timings {
        let whole = Spell { name: "whole".into(), root: "whole".into(), slot: Some(slot), cast: Some(cast), area, ..Default::default() };
        let part = part.map(|area| Spell { name: "part".into(), root: "whole".into(), area: Area { flies: true, ..area }, ..Default::default() });
        Timings { patch: "1".into(), characters: vec![Timing { name: name.into(), spells: std::iter::once(whole).chain(part).collect(), ..Default::default() }], ..Default::default() }
    }
    fn only(t: &Timings) -> Shot {
        let v = book(t);
        assert_eq!(v.len(), 1);
        v[0].clone()
    }

    #[test]
    fn without_a_pack_there_are_made_up_ones() {
        let v = book(&Timings::default());
        assert!(v.len() == 5 && v.iter().all(|s| s.made_up && usable(&s.area) && s.title() == s.name));
        assert_eq!(lacking(&Timings::default()).len(), ROWS.len());
    }
    #[test]
    fn no_shot_is_listed_twice() {
        let mut v: Vec<_> = ROWS.iter().map(|r| (r.0, r.2)).collect();
        v.dedup();
        assert_eq!(v.len(), ROWS.len());
        assert!(v.is_sorted_by_key(|r| r.0), "a champion's shots stand together");
    }
    #[test]
    fn a_measured_windup_goes_before_all_others() {
        let mut t = pack("lux", 0, 0.5, Area { speed: Some(1234.), ..line() }, Some(line()));
        t.characters[0].spells.insert(0, Spell { name: "Whole#windup".into(), slot: Some(0), cast: Some(0.625), area: line(), ..Default::default() });
        let s = only(&t);
        assert_eq!((s.spell.as_str(), s.cast), ("whole", 625.));
        t.characters[0].spells[0].cast = None;
        assert_eq!(only(&t).cast, 500.);
    }
    #[test]
    fn everything_is_as_the_pack_says() {
        let t = pack("lux", 0, 0.5, Area { speed: Some(1234.), ..line() }, Some(line()));
        let s = only(&t);
        assert_eq!((s.title().as_str(), s.area.speed, s.cast, s.spell.as_str(), s.missile.as_str()), ("Lux Q", Some(1234.), 500., "whole", "part"));
        assert!(!s.made_up && !lacking(&t).contains(&"Lux Q".to_string()) && lacking(&t).len() == ROWS.len() - 1);
    }
    #[test]
    fn a_shot_that_flies_has_a_speed() {
        let still = Area { speed: None, ..line() };
        assert_eq!(only(&pack("lux", 0, 0.5, still.clone(), Some(Area { speed: Some(1111.), ..line() }))).area.speed, Some(1111.), "of what flies");
        let s = only(&pack("lux", 0, 0.5, still.clone(), None));
        assert_eq!((s.area.speed, s.missile.as_str()), (Some(SPEED), "whole"));
        assert_eq!(only(&pack("lux", 3, 1., still, None)).area.speed, None, "a beam has none");
    }
    #[test]
    fn what_is_cast_along_with_a_beam_is_known() {
        let still = Area { speed: None, ..line() };
        let mut t = pack("lux", 3, 1.5, still.clone(), None);
        assert_eq!(only(&t).part, None);
        t.characters[0].spells.push(Spell { name: "wholemis".into(), area: still, ..Default::default() });
        assert_eq!(only(&t).part, Some(("wholemis".into(), PART)));
        t.characters[0].spells[1].cast = Some(0.5);
        assert_eq!(only(&t).part, Some(("wholemis".into(), 500.)));
        t.characters[0].spells[0].slot = Some(0);
        assert_eq!(only(&t).part, None, "what flies has its look itself");
    }
    #[test]
    fn there_is_always_a_windup_to_see() {
        let cast = |cast, at_once, delay, form| (windup(&Spell { cast: Some(cast), area: Area { at_once, delay, ..line() }, ..Default::default() }, form) * 100.).round() / 100.;
        assert_eq!(cast(0.4, false, None, Bolt), 0.4);
        assert_eq!(cast(0., false, None, Bolt), WINDUP);
        assert_eq!(cast(0.5, true, None, Bolt), WINDUP);
        assert_eq!(cast(0., true, Some(0.35), Bolt), 0.35, "all of it is in the delay");
        assert_eq!(cast(0.4, false, Some(0.3), Bolt), 0.4);
        assert_eq!(cast(1.5, false, Some(-0.5), Beam), 1.);
        assert_eq!(cast(0.3, false, None, Beam), WARNING);
        assert_eq!(cast(0., false, Some(0.5), Circle), WINDUP, "a circle's delay is not its windup");
    }
    #[test]
    fn a_circle_keeps_its_delay() {
        let s = only(&pack("brand", 1, 0., round(), None));
        assert_eq!((s.cast, s.area.delay, s.round()), (250., Some(0.5), true));
        let s = only(&pack("brand", 1, 0.3, Area { delay: None, ..round() }, None));
        assert_eq!(s.area.delay, Some(LANDS));
        let s = only(&pack("brand", 1, 0.3, Area { delay: None, flight: Some(0.4), ..round() }, None));
        assert_eq!((s.area.delay, s.area.flight), (None, Some(0.4)));
    }
    #[test]
    fn finds_the_missile_by_its_name() {
        let mut t = pack("lux", 0, 0.5, Area { speed: None, ..line() }, Some(Area { speed: Some(900.), ..line() }));
        (t.characters[0].spells[1].name, t.characters[0].spells[1].root) = ("wholemissile".into(), "wholemissile".into());
        let s = only(&t);
        assert_eq!((s.missile.as_str(), s.area.speed), ("wholemissile", Some(900.)));
        t.characters[0].spells[1].name = "wholeother".into();
        assert_eq!(only(&t).missile, "whole", "another spell that begins alike");
    }
    #[test]
    fn a_missile_is_its_own() {
        let mut t = pack("lux", 0, 0.5, line(), Some(line()));
        t.characters[0].spells[0].name = "wholemissile".into();
        assert_eq!(only(&t).missile, "wholemissile");
    }
    #[test]
    fn a_shot_without_an_end_flies_far() {
        assert_eq!(only(&pack("lux", 0, 0.5, Area { range: vec![], ..line() }, None)).range(), f64::from(REACH));
    }
    #[test]
    fn data_that_says_too_little_is_left_out() {
        assert!(book(&pack("lux", 0, 0.5, Area { half: vec![], ..line() }, None))[0].made_up);
        assert!(book(&pack("lux", 0, 0.5, round(), None))[0].made_up, "another form than it has");
    }
    #[test]
    fn shots_are_drawn_as_they_are_played() {
        // (without a pack, and for a pack that leaves something open)
        for (area, n) in [(Area::default(), 2), (Area { speed: None, ..line() }, 1)] {
            let mut t = pack("lux", 0, 0.5, area, None);
            let v = book(&t);
            teach(&mut t, &v);
            teach(&mut t, &v);
            assert_eq!(t.characters[0].spells.len(), n, "twice is once");
            assert_eq!(t.of("lux").unwrap().spell(&v[0].spell).map(|x| &x.area), Some(&v[0].area));
        }
    }
    #[test]
    fn what_cannot_be_walked_out_of_is_left_out() {
        assert!(usable(&line()) && usable(&round()));
        assert!(!usable(&Area { charged: true, ..line() }) && !usable(&Area { half: vec![400.], ..line() }) && !usable(&Area { fan: vec![0.2], ..line() }));
        assert!(!usable(&Area { delay: None, ..round() }));
    }
}
