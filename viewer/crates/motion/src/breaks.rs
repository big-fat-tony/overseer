//! The splinters: what is seen as a turret breaks or falls, and as the crystals around one burst.
use crate::effects::{seed, Looks};
use crate::Options;
use ovr_player::format::{BuildingKind, Ms, Who};
use ovr_player::Replay;
use ovr_scene::effects::{On, Played};
use ovr_scene::name_hash;
use ovr_scene::stage::{Actor, Stage};

/// No look of these lasts longer.
pub const LONG: Ms = 12_000;
/// The name of a look, as the converter writes it: of a turret as it comes to stand so, or falls; and of crystals.
fn look(how: &str) -> u32 {
    name_hash(&format!("{}#breaks", how.to_lowercase()))
}
/// A turret's fall is announced and everybody sees it. `broke`: when the n-th building broke before the eyes that watch, see
/// [`crate::platings::Counter::broke`]. Crystals burst only for those who see them: the stage has the others not. `s`: what [`crate::stage`] made of
/// the same moment.
pub fn breaks(r: &Replay, t: f64, o: &Options, l: &Looks, broke: &dyn Fn(usize) -> Vec<(&'static str, Ms)>, s: &mut Stage) {
    let ms = t.max(0.) as Ms;
    let mut all: Vec<(Who, &str, Ms)> = vec![];
    for (n, b) in r.structures(ms).enumerate().filter(|b| !matches!(b.1.building.kind, BuildingKind::Fountain | BuildingKind::Crystal | BuildingKind::Core)) {
        match b.building.standing.iter().rev().find(|x| x.0 <= ms) {
            Some((at, false)) => all.push((b.building.id, "falls", *at)),
            _ => all.extend(broke(n).into_iter().map(|(how, at)| (b.building.id, how, at))),
        }
    }
    all.extend(r.unit_bodies(t).filter(|b| b.u.crystals()).filter_map(|b| Some((b.u.id, "falls", b.u.gone.filter(|g| *g <= ms)?))));
    for (id, how, at) in all.into_iter().filter(|x| ms - x.2 < LONG) {
        let new = s.actors.iter().find(|a| a.id == id).map_or(vec![], |a| of(a, t, o, l, how, at));
        s.effects.extend(new);
    }
}
fn of(a: &Actor, t: f64, o: &Options, l: &Looks, how: &str, began: Ms) -> Vec<Played> {
    let model = crate::in_its_place(&a.model);
    let file = model.as_deref().unwrap_or(&a.model).rsplit('/').next().unwrap_or("");
    let Some(e) = (l.file)(file) else { return vec![] };
    let (sin, cos) = a.turn.sin_cos();
    let floor = a.height.unwrap_or_else(|| (o.ground)(a.at[0], a.at[1]));
    let age = ((t - f64::from(began)) / 1000.) as f32;
    let now = e.of(look(how), On::Marks).iter().filter(|u| age < e.effects[u.effect as usize].lasts).enumerate();
    now.map(|(i, u)| {
        let [x, y, z] = u.at.map(|v| v * a.scale);
        let at = [a.at[0] + cos * x + sin * z, floor + y, a.at[1] - sin * x + cos * z];
        Played {
            file: file.into(),
            effect: u.effect,
            seed: seed(a.id, began.into(), u.effect ^ (i as u32) << 16),
            age,
            over: None,
            from: at,
            at,
            ahead: [sin, cos],
            pull: 0.,
            flies: false,
            tied: at,
            strength: l.others,
            mine: false,
            scale: a.scale,
            wide: 0.,
            lit: 0.,
            of: None,
            worn: None,
            bone: 0,
            up: 0.,
        }
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Colours;
    use ovr_player::format::*;
    use ovr_scene::effects::{Effect, Effects, Use};
    use ovr_scene::{Index, Thing, Timings};

    /// A turret of blue's that falls at 20 s, and crystals around it that burst at 10 s.
    fn game() -> Replay {
        let turret = Building {
            id: 0x4000_0002,
            team: Team::Blue,
            kind: BuildingKind::Outer,
            lane: Lane::Mid,
            at: [1000, 2000],
            hp: Steps::new([(0, 1000), (20_000, 0)]),
            hp_max: Some(1000),
            standing: vec![(20_000, false)],
            target: vec![],
            strikes: Marks::default(),
            starts: Marks::default(),
            windups: vec![],
        };
        let crystals = Unit {
            id: 0x4000_0001,
            kind: UnitKind::Other,
            team: Team::Blue,
            name: Some(CRYSTALS.into()),
            owner: None,
            born: 0,
            gone: Some(10_000),
            killer: None,
            legs: vec![Leg { t: 0, speed: 0, path: vec![[1000, 2000]], dash: false }],
            hp: Steps::default(),
            hp_max: Steps::default(),
            strikes: Marks::default(),
            starts: Marks::default(),
            slots: vec![],
            windups: vec![],
            walked: 0,
            seen: Default::default(),
        };
        let mut r = Replay::default();
        let meta = Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        let tables = Tables { buildings: vec![turret], ..Default::default() };
        r.push(&write(&meta, &tables, None, None, &[Segment { units: vec![crystals], ..Default::default() }])).unwrap();
        r
    }
    /// (file, where) of all that breaks at `t` for red, who has light there or not. A look lasts two seconds and stands 100 before what breaks.
    fn seen(light: bool, t: f64, broke: Vec<(&'static str, Ms)>) -> Vec<(String, [i32; 3], bool)> {
        let one = |how: &str| Use { what: look(how), on: On::Marks, effect: 0, start: 0., at: [0., 50., 100.], goes: false };
        let mut uses = vec![one("falls"), one("State2")];
        uses.sort_by_key(|u| u.what);
        let e = Effects { effects: vec![Effect { emitters: vec![], lasts: 2., fades: 0., faint: false }], uses, ..Default::default() };
        let (r, timings, index) = (game(), Timings::default(), Index::default());
        let things = [Thing { model: "unit/turret".into(), at: [1000., 7., 2000.], turn: std::f32::consts::FRAC_PI_2, scale: 1., name: Default::default() }];
        let o = Options {
            timings: &timings,
            index: &index,
            model: &|_| None,
            things: &things,
            ground: &|_, _| 3.,
            view: Some(Team::Red),
            follow: None,
            colours: Colours::default(),
            bare: &[],
            lit: &|_, _| light,
        };
        let mut s = crate::stage(&r, t, &o);
        breaks(&r, t, &o, &Looks { file: &|_| Some(&e), me: None, others: 1. }, &|_| broke.clone(), &mut s);
        s.effects.into_iter().map(|p| (p.file, p.at.map(|v| v.round() as i32), p.age < 2.)).collect()
    }
    #[test]
    fn crystals_burst_only_for_who_sees_them() {
        assert_eq!(seen(false, 10_500., vec![]), []);
        assert_eq!(seen(true, 10_500., vec![]).len(), 1);
        assert_eq!(seen(true, 9500., vec![]).len() + seen(true, 12_500., vec![]).len(), 0, "not before, and it is over");
    }
    #[test]
    fn a_fall_is_seen_by_all_and_turned_as_the_turret() {
        assert_eq!(seen(false, 20_500., vec![]), [("turret".into(), [1100, 57, 2000], true)]);
        assert_eq!(
            [seen(false, 15_000., vec![("State2", 14_500)]).len(), seen(false, 15_000., vec![("State3", 14_500)]).len()],
            [1, 0],
            "only what has a look"
        );
        assert_eq!(seen(false, 20_500., vec![("State2", 19_500)]).len(), 1, "it has fallen since");
    }
}
