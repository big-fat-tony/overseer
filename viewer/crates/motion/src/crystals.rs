//! The crystals that grow around a turret while no enemy champion hits it.
use crate::clips::Clips;
use crate::{watchers, Options};
use ovr_player::format::{Ms, Team, Unit};
use ovr_player::Replay;
use ovr_scene::name_hash;
use ovr_scene::sight::Cover;
use ovr_scene::stage::{Act, Actor, Stage};
use std::cell::RefCell;

/// So long they are only a ring at its foot, in milliseconds. Read off the game's pictures (a ring at 64 s, the first clumps at 122 s, not at the top yet at 214 s, there at 304 s): the game's
/// data has only the clip in which they grow, which takes four minutes.
const LOW: f64 = 60_000.;

/// Where they look, in degrees: to the other side's base. Read off the game's pictures of one turret of each side.
pub(crate) fn looks(team: Team) -> f64 {
    if team == Team::Red { 225. } else { 45. }
}

/// Their model: red's turrets have red ones, also for red itself, who sees the turret in blue. Read off the game's pictures.
pub(crate) fn model(o: &Options, team: Team) -> String {
    crate::unit::model(o, if team == Team::Red { "turretovergrowth_2" } else { "turretovergrowth" })
}
/// `age`: milliseconds since they came.
pub(crate) fn act(k: &Clips, age: f64) -> Act {
    // (the model first: the timings do not know that this clip is played slower than it was made)
    let own = || k.model.and_then(|m| Some(f64::from(m.clip_seconds(m.clip(name_hash("Phase2"))?, &Default::default()))));
    let grows = own().or_else(|| k.seconds("Phase2")).unwrap_or(0.) * 1000.;
    match age - LOW {
        t if t < 0. => k.once(&["Phase1", "Idle1"], age),
        t if t < grows => k.once(&["Phase2", "Idle1"], t),
        t => Act { loops: true, ..k.once(&["Phase3", "Phase2", "Idle1"], t - grows) },
    }
}

/// So often it is asked whether a team sees the ground at the turrets of the other.
const LOOKS: Ms = 500;
/// So many looks at most for one picture: after a jump the crystals in the dark are there a few pictures later.
const AT_ONCE: usize = 60;
/// So close to its turret crystals grow.
const CLOSE: f64 = 300.;
/// Whose eyes, up to where it was looked, and for each building of the other side the spans in which its ground was seen (first and last look).
#[derive(Default)]
struct Seen {
    team: Option<Team>,
    loaded: u32,
    next: Ms,
    spans: Vec<Vec<(Ms, Ms)>>,
    /// What stood there at such a look: it is asked in every picture, and the search goes through all units.
    found: Vec<(Ms, Option<Unit>)>,
}
/// Keeps when a team saw the ground at the turrets of the others: there their crystals stand in the picture as they were seen last.
#[derive(Default)]
pub struct Memory(RefCell<Seen>);
impl Memory {
    /// Another replay, or another map.
    pub fn forget(&self) {
        *self.0.borrow_mut() = Default::default();
    }
    /// For each building when `team` looked at its ground last, up to `t`. None: it is not known yet.
    fn last(&self, r: &Replay, cover: &Cover, team: Team, t: Ms) -> Option<Vec<Option<Ms>>> {
        let all = &r.tables()?.buildings;
        let mut k = self.0.borrow_mut();
        if k.team != Some(team) || k.spans.len() != all.len() {
            *k = Seen { team: Some(team), loaded: r.loaded(), next: 0, spans: vec![vec![]; all.len()], found: vec![] };
        }
        if k.loaded != r.loaded() {
            // (what had not arrived was nobody's light: from there on it is looked again)
            k.next = k.next.min(k.loaded / LOOKS * LOOKS);
            k.loaded = r.loaded();
            k.found.clear();
            let next = k.next;
            for v in &mut k.spans {
                v.retain(|s| s.0 < next);
                v.last_mut().into_iter().for_each(|s| s.1 = s.1.min(next.saturating_sub(LOOKS)));
            }
        }
        for _ in 0..AT_ONCE {
            if k.next > t {
                break;
            }
            let now = k.next;
            let eyes = watchers(r, cover, team, now.into());
            for (b, v) in all.iter().zip(&mut k.spans).filter(|x| x.0.team != team) {
                if eyes.iter().any(|w| cover.sees(w, b.at.map(f32::from))) {
                    match v.last_mut().filter(|s| s.1 + LOOKS == now) {
                        Some(s) => s.1 = now,
                        None => v.push((now, now)),
                    }
                }
            }
            k.next += LOOKS;
        }
        let of = |v: &Vec<(Ms, Ms)>| v.iter().rev().find(|s| s.0 <= t).map(|s| s.1.min(t / LOOKS * LOOKS));
        (k.next > t).then(|| k.spans.iter().map(of).collect())
    }
    /// The crystals around turrets of the others that the team does not see now: as they were when it looked last, neither grown since nor burst. They are
    /// gone once the team sees that they are, or the turret has fallen, which everybody is told. For after the splinters: these never burst. True while it is not
    /// known yet, as after a jump: then another picture is needed, also while the game stands still.
    pub fn remembered(&self, r: &Replay, t: f64, o: &Options, cover: &Cover, s: &mut Stage) -> bool {
        let ms = t.max(0.) as Ms;
        let Some(team) = o.view.filter(|_| cover.side() > 0) else { return false };
        let Some(last) = self.last(r, cover, team, ms) else { return r.tables().is_some() };
        let found = |n: usize, last: Ms, near: &dyn Fn([f64; 2]) -> bool| {
            let mut k = self.0.borrow_mut();
            let all = k.spans.len();
            k.found.resize(all, (Ms::MAX, None));
            if k.found[n].0 != last {
                k.found[n] = (last, r.units(last.into()).find(|u| u.unit.crystals() && u.unit.team != team && near(u.at)).map(|u| u.unit.clone()));
            }
            k.found[n].1.clone()
        };
        for (n, (now, last)) in r.buildings(ms).zip(last).enumerate().filter(|x| x.1.0.standing && x.1.0.building.team != team) {
            let at = now.building.at.map(f64::from);
            let Some(last) = last.filter(|_| !(o.lit)(t, at)) else { continue };
            let near = |p: [f64; 2]| (p[0] - at[0]).hypot(p[1] - at[1]) < CLOSE;
            let Some(u) = found(n, last, &near) else { continue };
            let at = u.legs.first().and_then(|l| l.path.first()).map_or(at, |p| p.map(f64::from));
            // (they burst between two looks, and that was seen)
            let burst = u.gone.is_some_and(|g| g <= ms && (o.lit)(g.saturating_sub(1).into(), at));
            if burst || s.actors.iter().any(|a| a.id == u.id) {
                continue;
            }
            let file = model(o, u.team);
            let k = Clips { t: o.timings.of(&crate::unit::name(&u)), model: (o.model)(&file), ..Default::default() };
            let now = act(&k, f64::from(last.saturating_sub(u.born)));
            let turn = (looks(u.team) as f32).to_radians();
            s.actors.push(Actor { id: u.id, model: file, at: at.map(|v| v as f32), turn, scale: 1., now, alpha: 1., tint: [1.; 3], seen: false, ..Default::default() });
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Colours;
    use ovr_player::format::*;
    use ovr_player::Replay;
    use ovr_scene::{Index, Timings};

    /// Around red's turret from 10 s to 400 s.
    fn game() -> Replay {
        let crystals = Unit {
            id: 0x4000_0001,
            kind: UnitKind::Other,
            team: Team::Red,
            name: Some(CRYSTALS.into()),
            owner: None,
            born: 10_000,
            gone: Some(400_000),
            killer: None,
            legs: vec![Leg { t: 10_000, speed: 0, path: vec![[1000, 2000]], dash: false }],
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
        r.push(&write(&meta, &Tables::default(), None, None, &[Segment { units: vec![crystals], ..Default::default() }])).unwrap();
        r
    }
    #[test]
    fn a_team_sees_an_enemys_only_where_it_has_light() {
        let r = game();
        let there_as = |colours, view, light: bool, t| {
            let (timings, index) = (Timings::default(), Index::default());
            let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours, bare: &[], lit: &|_, at| light && at == [1000., 2000.] };
            crate::stage(&r, t, &o).actors.into_iter().map(|a| a.model).collect::<Vec<_>>()
        };
        let there = |view, light, t| there_as(Colours::default(), view, light, t);
        let red = ["unit/turretovergrowth_2"];
        assert_eq!([there(Some(Team::Blue), true, 20_000.), there(None, false, 20_000.), there(Some(Team::Red), false, 20_000.)], [red; 3]);
        assert_eq!(there_as(Colours::of(Some(5)), Some(Team::Red), false, 20_000.), red, "red's own are red too");
        let turned = |team| looks(team).to_radians().sin();
        assert!(turned(Team::Blue) > 0. && turned(Team::Red) < 0., "each to the other's side");
        assert!(there(Some(Team::Blue), false, 20_000.).is_empty() && there(None, true, 9000.).is_empty());
        assert_eq!(r.units_for(None, 20_000.).count(), 0, "not on the flat maps");
    }
    /// Red's turret with crystals from `born` until they burst at 22 s. Blue's champion is beside it until 5 s, and from 27 s to 28.5 s.
    fn left_and_back(born: Ms, falls: Option<Ms>) -> Replay {
        let turret = Building {
            id: 2,
            team: Team::Red,
            kind: BuildingKind::Outer,
            lane: Lane::Mid,
            at: [8500, 1000],
            hp: Steps::new([(0, 1000)]),
            hp_max: Some(1000),
            standing: falls.map(|t| (t, false)).into_iter().collect(),
            target: vec![],
            strikes: Marks::default(),
            starts: Marks::default(),
            windups: vec![],
        };
        let mut u = game().units(20_000.).next().unwrap().unit.clone();
        (u.born, u.gone, u.legs[0].t, u.legs[0].path) = (born, Some(22_000), born, vec![[8500, 1000]]);
        let steps = (SEGMENT_MS / PLACE_MS) as usize + 1;
        let beside = |ms: Ms| ms < 5000 || (27_000..28_500).contains(&ms);
        let mut champions = vec![Champion::default(); 10];
        champions[0].places = Places::new(&(0..steps).map(|i| if beside(i as Ms * PLACE_MS) { [8000, 1000] } else { [1000, 1000] }).collect::<Vec<_>>());
        let tables = Tables { players: vec![PlayerTable::default(); 10], buildings: vec![turret], ..Default::default() };
        let meta = Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &tables, None, None, &[Segment { champions, units: vec![u], ..Default::default() }])).unwrap();
        r
    }
    /// How long they have grown in what blue remembers.
    fn kept(r: &Replay, k: &Memory, t: f64) -> Option<f32> {
        use ovr_scene::Ground;
        let cover = Cover::new(&Ground { low: [0.; 2], cell: 100., width: 100, height: 100, heights: vec![0.; 10_000], cells: vec![0; 10_000] });
        let (timings, index, eyes) = (Timings::default(), Index::default(), crate::Eyes::default());
        let lit = |t: f64, at: [f64; 2]| eyes.lit(r, &cover, Team::Blue, t, at);
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: Some(Team::Blue), follow: None, colours: Colours::default(), bare: &[], lit: &lit };
        let mut s = Stage::default();
        // (as the page does: a picture more until it is known)
        let mut pictures = 1;
        while k.remembered(r, t, &o, &cover, &mut s) {
            assert!(s.actors.is_empty() && pictures < 20);
            pictures += 1;
        }
        // (and a page at rest is left at rest)
        assert!(!k.remembered(r, t, &o, &cover, &mut Stage::default()));
        assert!(s.actors.len() < 2 && s.effects.is_empty() && s.actors.iter().all(|a| !a.seen));
        s.actors.first().map(|a| a.now.t)
    }
    #[test]
    fn in_the_dark_they_stand_as_they_were_seen_last() {
        let (r, k) = (left_and_back(2000, None), Memory::default());
        let of = |t| kept(&r, &k, t);
        assert_eq!([1000., 3000.].map(of), [None; 2], "none yet, and in the light the picture has them");
        let then = of(10_000.).unwrap();
        assert!((2. ..=3.).contains(&then), "as at the last look: {then}");
        assert_eq!([21_000., 24_000., 26_000.].map(of), [Some(then); 3], "nothing tells of the burst at 22 s");
        assert_eq!([27_500., 29_500.].map(of), [None; 2], "seen that they are gone");
        assert_eq!(of(24_000.), Some(then), "and going back it is not told");
    }
    #[test]
    fn after_a_long_jump_it_asks_for_more_pictures() {
        let (r, k) = (left_and_back(2000, None), Memory::default());
        let late = f64::from(LOOKS) * AT_ONCE as f64 + 5000.;
        let kept = kept(&r, &k, late);
        assert!(kept.is_none() && k.0.borrow().next > late as Ms, "they are gone by then, and that is known");
    }
    #[test]
    fn what_nobody_saw_grow_is_not_there_and_a_fall_is_announced() {
        assert_eq!(kept(&left_and_back(10_000, None), &Memory::default(), 15_000.), None);
        let r = left_and_back(2000, Some(12_000));
        assert_eq!([11_000., 13_000.].map(|t| kept(&r, &Memory::default(), t).is_some()), [true, false]);
    }
    #[test]
    fn they_are_as_dark_as_their_turret() {
        let (r, timings, index) = (game(), Timings::default(), Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let s = crate::stage(&r, 20_000., &o);
        assert!(s.actors.iter().any(|a| a.model.contains("overgrowth")) && s.actors.iter().all(|a| !a.seen));
    }
    #[test]
    fn they_grow_for_as_long_as_the_clip_lasts() {
        let clips = ["Phase1", "Phase2", "Phase3"].map(|n| (name_hash(n), 240.));
        let known = ovr_scene::Timing { clips: clips.to_vec(), ..Default::default() };
        let k = Clips { t: Some(&known), ..Default::default() };
        let at = |age| act(&k, age);
        let first = |age: f64| at(age).clips[0];
        assert_eq!([5000., 60_000., 299_000., 301_000.].map(first), ["Phase1", "Phase2", "Phase2", "Phase3"].map(name_hash));
        assert_eq!(at(160_000.).t, 100.);
    }
}
