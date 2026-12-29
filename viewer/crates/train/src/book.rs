//! The skill shots to train with: which champions have one that is worth it, and its size and speed.
//!
//! The numbers come from the pack's `timings` where there is one: those are the installed game's. The table here has rounded ones for a viewer without
//! a pack, and for a spell whose data does not say enough.
use ovr_scene::{ranked, Area, Kind, Spell, Stops, Timings};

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
    /// Milliseconds from the first sign of it until it goes off.
    pub cast: f64,
    /// A line or a circle, always with what [`usable`] asks for.
    pub area: Area,
    /// Its numbers are the pack's, not the table's.
    pub known: bool,
}
impl Shot {
    pub fn key(&self) -> char {
        ['Q', 'W', 'E', 'R'][self.slot.min(3) as usize]
    }
    /// "Lux Q"
    pub fn title(&self) -> String {
        format!("{} {}", self.name, self.key())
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

enum Form {
    /// Half its width, units a second; 0: all of it hits at once.
    Line(f32, f32),
    /// Radius, seconds from when it goes off until it hits.
    Circle(f32, f32),
}
use Form::*;
/// Champion, name, key, seconds of its windup, range, form.
type Row = (&'static str, &'static str, u8, f32, f32, Form);
const Q: u8 = 0;
const W: u8 = 1;
const E: u8 = 2;
const R: u8 = 3;
const ROWS: [Row; 50] = [
    ("Ahri", "Ahri", E, 0.25, 975., Line(60., 1550.)),
    ("Amumu", "Amumu", Q, 0.25, 1100., Line(80., 2000.)),
    ("Ashe", "Ashe", R, 0.25, 2500., Line(130., 1600.)),
    ("Bard", "Bard", Q, 0.25, 850., Line(60., 1500.)),
    ("Blitzcrank", "Blitzcrank", Q, 0.25, 1080., Line(70., 1800.)),
    ("Brand", "Brand", Q, 0.25, 1050., Line(60., 1600.)),
    ("Brand", "Brand", W, 0.25, 900., Circle(260., 0.63)),
    ("Braum", "Braum", Q, 0.25, 1000., Line(70., 1700.)),
    ("Caitlyn", "Caitlyn", Q, 0.63, 1250., Line(60., 2200.)),
    ("Cassiopeia", "Cassiopeia", Q, 0.25, 850., Circle(200., 0.4)),
    ("Elise", "Elise", E, 0.25, 1075., Line(55., 1600.)),
    ("Ezreal", "Ezreal", Q, 0.25, 1200., Line(60., 2000.)),
    ("Ezreal", "Ezreal", W, 0.25, 1200., Line(80., 1700.)),
    ("Ivern", "Ivern", Q, 0.25, 1100., Line(80., 1300.)),
    ("Jhin", "Jhin", W, 0.75, 2550., Line(45., 0.)),
    ("Jinx", "Jinx", W, 0.6, 1450., Line(60., 3300.)),
    ("Kaisa", "Kai'Sa", W, 0.4, 3000., Line(100., 1750.)),
    ("Kalista", "Kalista", Q, 0.25, 1150., Line(40., 2400.)),
    ("Karma", "Karma", Q, 0.25, 950., Line(60., 1700.)),
    ("Karthus", "Karthus", Q, 0.25, 875., Circle(160., 0.75)),
    ("Khazix", "Kha'Zix", W, 0.25, 1000., Line(70., 1700.)),
    ("KogMaw", "Kog'Maw", E, 0.25, 1300., Line(120., 1400.)),
    ("KogMaw", "Kog'Maw", R, 0.25, 1300., Circle(240., 0.6)),
    ("LeeSin", "Lee Sin", Q, 0.25, 1200., Line(60., 1800.)),
    ("Leona", "Leona", E, 0.25, 900., Line(70., 2000.)),
    ("Lux", "Lux", Q, 0.25, 1240., Line(70., 1200.)),
    ("Lux", "Lux", R, 1., 3400., Line(100., 0.)),
    ("Morgana", "Morgana", Q, 0.25, 1300., Line(70., 1200.)),
    ("Nami", "Nami", Q, 0.25, 850., Circle(200., 0.73)),
    ("Nautilus", "Nautilus", Q, 0.25, 1120., Line(90., 2000.)),
    ("Neeko", "Neeko", E, 0.25, 1000., Line(70., 1300.)),
    ("Nidalee", "Nidalee", Q, 0.25, 1500., Line(40., 1300.)),
    ("Rakan", "Rakan", Q, 0.25, 900., Line(65., 1850.)),
    ("Renata", "Renata Glasc", Q, 0.25, 900., Line(70., 1450.)),
    ("Senna", "Senna", W, 0.25, 1250., Line(70., 1200.)),
    ("Seraphine", "Seraphine", E, 0.25, 1300., Line(70., 1200.)),
    ("Sivir", "Sivir", Q, 0.25, 1250., Line(90., 1450.)),
    ("Syndra", "Syndra", Q, 0., 800., Circle(200., 0.6)),
    ("TahmKench", "Tahm Kench", Q, 0.25, 900., Line(70., 2800.)),
    ("Thresh", "Thresh", Q, 0.5, 1075., Line(70., 1900.)),
    ("Varus", "Varus", R, 0.25, 1370., Line(120., 1500.)),
    ("Veigar", "Veigar", W, 0.25, 950., Circle(240., 1.22)),
    ("Velkoz", "Vel'Koz", E, 0.25, 800., Circle(225., 0.8)),
    ("Xerath", "Xerath", W, 0.25, 1000., Circle(275., 0.78)),
    ("Xerath", "Xerath", E, 0.25, 1125., Line(60., 1400.)),
    ("Zed", "Zed", Q, 0.25, 925., Line(50., 1700.)),
    ("Zeri", "Zeri", W, 0.55, 1200., Line(40., 2500.)),
    ("Ziggs", "Ziggs", E, 0.25, 900., Circle(325., 0.6)),
    ("Zoe", "Zoe", E, 0.25, 800., Line(50., 1850.)),
    ("Zyra", "Zyra", E, 0.25, 1100., Line(70., 1150.)),
];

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

/// What the table says, as the game's files would.
fn plain(&(champion, _, slot, cast, range, ref form): &Row) -> Spell {
    let name = format!("{}{}", champion.to_lowercase(), ["q", "w", "e", "r"][slot as usize]);
    let area = match *form {
        Line(half, speed) => Area {
            kind: Kind::Line,
            range: vec![range],
            half: vec![half],
            speed: (speed > 0.).then_some(speed),
            stops: Stops::AtChampion,
            flies: speed > 0.,
            ..Default::default()
        },
        Circle(radius, delay) => Area { kind: Kind::Circle, range: vec![range], radius: vec![radius], delay: Some(delay), ..Default::default() },
    };
    Spell { root: name.clone(), name, clip: format!("Spell{}", slot + 1), cast: Some(cast), total: Some(cast + 0.25), slot: Some(slot), area, ..Default::default() }
}

/// All skill shots there are, by champion.
pub fn book(t: &Timings) -> Vec<Shot> {
    let one = |row: &Row| {
        let &(champion, name, slot, cast, ..) = row;
        let known = t.of(&champion.to_lowercase());
        let own = plain(row);
        let whole = known.and_then(|k| k.spells.iter().find(|s| s.slot == Some(slot) && usable(&s.area)));
        let s = whole.unwrap_or(&own);
        let part = known.and_then(|k| k.spells.iter().find(|m| m.area.flies && !m.root.is_empty() && m.root == s.root && m.name != s.name));
        let mut area = s.area.clone();
        if area.kind == Kind::Line && own.area.speed.is_some() && area.speed.is_none() {
            // (what flies may be a spell of its own; without a speed it would hit at once)
            let of = part.map(|m| &m.area).filter(|m| m.speed.is_some()).unwrap_or(&own.area);
            (area.speed, area.gains) = (of.speed, of.gains);
        }
        let (cast, delay) = windup(s, &area, cast);
        area.delay = delay;
        let missile = match part {
            Some(m) => m.name.clone(),
            None if s.area.flies || whole.is_none() => s.name.clone(),
            // (the viewer leaves out what it knows as not flying; a name it does not know is a plain streak)
            None => format!("{}_shot", s.name),
        };
        Shot { champion, name, slot, spell: s.name.clone(), missile, cast: cast * 1000., area, known: whole.is_some() }
    };
    ROWS.iter().map(one).collect()
}

/// Gives `t` the numbers of those shots it does not know, so that whatever draws by them draws what is played.
pub fn teach(t: &mut Timings) {
    for row in &ROWS {
        let name = row.0.to_lowercase();
        let i = match t.characters.binary_search_by(|c| c.name.cmp(&name)) {
            Ok(i) => i,
            Err(_) => continue,
        };
        let spells = &mut t.characters[i].spells;
        if !spells.iter().any(|s| s.slot == Some(row.2) && usable(&s.area)) {
            let s = plain(row);
            if !spells.iter().any(|x| x.name == s.name) {
                spells.push(s);
            }
        }
    }
}

/// Seconds of the windup, and the delay after it. The data's are made for replays: some spells are noted there only when they go off, so that nothing
/// of their windup is left, and some announce another one than they have. What is far from the table's (`usual`) is not taken.
fn windup(s: &Spell, area: &Area, usual: f32) -> (f64, Option<f32>) {
    let cast = if s.area.at_once { 0. } else { s.cast.filter(|c| (0. ..=1.5).contains(c)).unwrap_or(usual) };
    if area.kind == Kind::Circle {
        return (cast.into(), area.delay);
    }
    let near = |x: f32| (x - usual).abs() <= 0.35 * usual;
    match area.delay.unwrap_or(0.) {
        _ if near(cast) => (cast.into(), None),
        d if near(cast + d) => ((cast + d).into(), None),
        _ => (usual.into(), None),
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
    use ovr_scene::Timing;

    fn game(area: Area) -> Timings {
        let whole = Spell { name: "luxlightbinding".into(), root: "luxlightbinding".into(), slot: Some(0), cast: Some(0.3), area, ..Default::default() };
        let mis = Spell { name: "luxlightbindingmis".into(), area: Area { flies: true, ..whole.area.clone() }, slot: None, ..whole.clone() };
        Timings { patch: "1".into(), characters: vec![Timing { name: "lux".into(), spells: vec![whole, mis], ..Default::default() }] }
    }
    fn lux(t: &Timings) -> Shot {
        book(t).into_iter().find(|s| s.title() == "Lux Q").unwrap()
    }

    #[test]
    fn every_row_can_be_trained_with() {
        for s in book(&Timings::default()) {
            assert!(usable(&s.area), "{}", s.title());
            assert!(s.range() >= 500. && s.size() >= 20. && s.spell == s.missile);
        }
    }
    #[test]
    fn no_shot_is_listed_twice() {
        let mut v: Vec<String> = book(&Timings::default()).iter().map(Shot::title).collect();
        let n = v.len();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), n);
    }
    #[test]
    fn the_games_numbers_win() {
        let s = lux(&game(Area { kind: Kind::Line, range: vec![1300.], half: vec![70.], speed: Some(1234.), ..Default::default() }));
        assert_eq!((s.area.speed, s.cast.round(), s.spell.as_str(), s.missile.as_str()), (Some(1234.), 300., "luxlightbinding", "luxlightbindingmis"));
    }
    #[test]
    fn data_that_says_too_little_is_not_taken() {
        let s = lux(&game(Area { kind: Kind::Line, range: vec![1300.], ..Default::default() }));
        assert_eq!((s.area.speed, s.size(), s.spell.as_str()), (Some(1200.), 70., "luxq"));
    }
    #[test]
    fn taught_timings_and_the_book_agree() {
        for known in [Area { kind: Kind::Line, range: vec![1300.], half: vec![70.], speed: Some(1234.), ..Default::default() }, Area::default()] {
            let mut t = game(known);
            teach(&mut t);
            let s = lux(&t);
            assert_eq!(t.of("lux").unwrap().spell(&s.spell).and_then(|x| x.area.speed), s.area.speed);
            let n = t.characters[0].spells.len();
            teach(&mut t);
            assert_eq!(t.characters[0].spells.len(), n, "twice is once");
        }
    }
    fn line() -> Area {
        Area { kind: Kind::Line, range: vec![1300.], half: vec![70.], speed: Some(1200.), ..Default::default() }
    }
    #[test]
    fn a_shot_that_flies_has_a_speed() {
        let mut t = game(Area { speed: None, ..line() });
        t.characters[0].spells[1].area.speed = Some(1111.);
        assert_eq!(lux(&t).area.speed, Some(1111.), "of what flies");
        t.characters[0].spells.pop();
        let s = lux(&t);
        assert_eq!((s.area.speed, s.missile.as_str(), s.known), (Some(1200.), "luxlightbinding_shot", true), "the table's");
    }
    #[test]
    fn there_is_always_a_windup_to_see() {
        let cast = |cast: f32, at_once, delay| {
            let s = Spell { cast: Some(cast), area: Area { at_once, delay, ..line() }, ..Default::default() };
            let (c, d) = windup(&s, &s.area, 0.6);
            ((c * 1000.).round(), d)
        };
        assert_eq!(cast(0., false, None), (600., None));
        assert_eq!(cast(0.25, false, None), (600., None), "far too short");
        assert_eq!(cast(0.5, true, None), (600., None));
        assert_eq!(cast(0., true, Some(0.55)), (550., None), "all of it is in the delay");
        assert_eq!(cast(0.6, false, Some(0.27)), (600., None));
        assert_eq!(cast(0.98, false, Some(-0.37)), (610., None));
        assert_eq!(cast(0.63, false, None), (630., None));
    }
    #[test]
    fn what_cannot_be_walked_out_of_is_left_out() {
        let line = Area { kind: Kind::Line, range: vec![1000.], half: vec![60.], speed: Some(1500.), ..Default::default() };
        assert!(usable(&line));
        assert!(!usable(&Area { charged: true, ..line.clone() }) && !usable(&Area { half: vec![400.], ..line.clone() }) && !usable(&Area { fan: vec![0.2], ..line }));
        let round = Area { kind: Kind::Circle, range: vec![900.], radius: vec![200.], delay: Some(0.6), ..Default::default() };
        assert!(usable(&round) && !usable(&Area { delay: None, ..round }));
    }
}
