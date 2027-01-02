//! How many platings a turret has left and how broken it is, as far as the followed team can know.
use crate::watchers;
use ovr_player::format::{BuildingKind, Ms, Team};
use ovr_player::Replay;
use ovr_scene::sight::Cover;
use ovr_scene::stage::{Act, Stage};
use ovr_scene::{name_hash, Platings, Timings};
use std::cell::RefCell;
use std::collections::HashMap;

/// So often it is asked whether the team sees the turret by now.
const LOOKS: Ms = 500;
/// (which building, whose eyes, from when it had the health it has) -> looked up to here, and whether it was seen by then.
type Asked = HashMap<(usize, Team, Ms), (Ms, bool)>;

/// Those of that kind of turret in the game's patch.
pub fn of(timings: &Timings, kind: BuildingKind) -> Option<Platings> {
    timings.platings(match kind {
        BuildingKind::Outer => "outer",
        BuildingKind::Inner => "inner",
        BuildingKind::Inhibitor => "inhibitor",
        _ => return None,
    })
}
/// What a turret's own model calls the ways it stands when it is hurt, and up to which part of its health. The first was seen to begin in the game between
/// 69 % and 65 %, the second between 43 % and 21 %: that they are thirds is taken from that, the game's data does not say it.
const BROKEN: [(&str, f64); 2] = [("State3", 1. / 3.), ("State2", 2. / 3.)];
/// Turrets that lost much stand broken. `health`: of the n-th of [`Replay::buildings`] as far as one may know, see [`Counter::health`]; None: whole.
pub fn broken(r: &Replay, t: f64, health: &dyn Fn(usize) -> Option<i32>, s: &mut Stage) {
    for (n, now) in r.buildings(t.max(0.) as Ms).enumerate().filter(|(_, b)| b.standing && b.building.kind != BuildingKind::Crystal) {
        let Some(actor) = s.actors.iter_mut().find(|a| a.id == now.building.id) else { continue };
        let Some((full, hp)) = now.building.hp_max.filter(|h| *h > 0).zip(health(n)) else { continue };
        if let Some((name, _)) = BROKEN.iter().find(|b| f64::from(hp) <= b.1 * f64::from(full)) {
            stand(&mut actor.now, name_hash(name));
        }
    }
}
/// `clip` instead of its usual stand, also for the part of the body that does not shoot. A model without that clip stands as before.
fn stand(act: &mut Act, clip: u32) {
    if let Some(i) = act.clips.iter().position(|c| *c == name_hash("Idle1")) {
        act.clips.insert(i, clip);
    }
    if let Some(under) = &mut act.under {
        stand(under, clip);
    }
}
/// Counts, and keeps when a team came to know of a plating that fell out of its sight.
#[derive(Default)]
pub struct Counter {
    asked: RefCell<(Ms, Asked)>,
}
impl Counter {
    /// Another replay, or another map.
    pub fn forget(&self) {
        *self.asked.borrow_mut() = Default::default();
    }
    /// (left, of how many) for a turret, the `n`-th of [`Replay::buildings`]; the last of them goes with the turret. None: draw none, for it has no
    /// platings, not any more, or nobody knows. One that is gone stays gone when the turret is healed. `timings`: of the game's patch, else there are
    /// none in them. `view`: with these eyes only; of an enemy's turret the team learns when it sees it.
    pub fn left(&self, r: &Replay, timings: &Timings, cover: &Cover, view: Option<Team>, n: usize, t: f64) -> Option<(usize, usize)> {
        let ms = t.max(0.) as Ms;
        let now = r.buildings(ms).nth(n)?;
        let b = now.building;
        let p = of(timings, b.kind)?;
        // (in another mode a turret may have another health: then these are not its numbers)
        if !now.standing || b.hp_max? as f32 != p.full || p.falls.is_empty() || p.until.is_some_and(|s| t >= f64::from(s) * 1000.) {
            return None;
        }
        now.hp?;
        let gone = p.falls.iter().filter_map(|h| r.first_down_to(n, *h)).filter(|at| *at <= ms);
        // (known with any health that it was seen with from then on)
        let changes = r.changes(n);
        let since = |at: Ms| (changes.partition_point(|c| c.0 < at)..changes.partition_point(|c| c.0 <= ms)).any(|i| self.met(r, cover, view, n, i, ms));
        let known = gone.filter(|at| since(*at)).count();
        Some((p.falls.len() + 1 - known, p.falls.len() + 1))
    }
    /// The health of the `n`-th of [`Replay::structures`] as far as `view` can know: of an enemy's the one it had when the team saw it last, at first the
    /// whole of it. All of it known: with everybody's eyes, one's own, and one that has fallen, for its fall is announced; so is that it stands again, and with what. None: not known, and without the
    /// map of an enemy's never.
    pub fn health(&self, r: &Replay, cover: &Cover, view: Option<Team>, n: usize, t: f64) -> Option<i32> {
        let ms = t.max(0.) as Ms;
        let now = r.structures(ms).nth(n)?;
        let back = now.building.standing.iter().rev().find(|s| s.1 && s.0 <= ms).map_or(0, |s| s.0);
        if !now.standing || view.is_none_or(|v| v == now.building.team) {
            // (it stands again, and with what is not told yet)
            return now.hp.filter(|h| back == 0 || !now.standing || *h > 0);
        }
        if cover.side() == 0 {
            return None;
        }
        let changes = r.changes(n);
        let last = changes.partition_point(|c| c.0 <= ms).checked_sub(1)?;
        // (what it had when it fell is over; with what it comes back may be told a moment before or later)
        let first = changes.iter().position(|c| back == 0 || c.0 + LOOKS >= back && c.1 > 0)?;
        // (told much later, it is the health after a hit: only who saw that knows it, and nobody before it)
        let announced = Some(first).filter(|i| back == 0 || changes[*i].0 <= back + LOOKS);
        (first..=last).rev().find(|i| self.met(r, cover, view, n, *i, ms)).or(announced).map(|i| changes[i].1)
    }
    /// When the `n`-th of [`Replay::structures`] broke further in the last `within` milliseconds, before the eyes of `view`: (as which of its ways to stand it
    /// stands since, when). What it lost out of their sight breaks nothing, also not once they see it.
    pub fn broke(&self, r: &Replay, cover: &Cover, view: Option<Team>, n: usize, t: f64, within: Ms) -> Vec<(&'static str, Ms)> {
        let ms = t.max(0.) as Ms;
        let Some(now) = r.structures(ms).nth(n).filter(|b| b.standing) else { return vec![] };
        let Some(full) = now.building.hp_max.filter(|h| *h > 0) else { return vec![] };
        let changes = r.changes(n);
        let step = |hp: i32| BROKEN.iter().position(|b| f64::from(hp) <= b.1 * f64::from(full)).unwrap_or(BROKEN.len());
        let from = changes.partition_point(|c| c.0 + within < ms).max(1);
        let new = (from..changes.partition_point(|c| c.0 <= ms)).filter(|i| step(changes[*i].1) < step(changes[i - 1].1));
        new.filter(|i| self.met(r, cover, view, n, *i, changes[*i].0)).map(|i| (BROKEN[step(changes[i].1)].0, changes[i].0)).collect()
    }
    /// Did `view` see the building while it had the health of its `i`-th change, up to `now`?
    fn met(&self, r: &Replay, cover: &Cover, view: Option<Team>, n: usize, i: usize, now: Ms) -> bool {
        let Some(b) = r.structures(now).nth(n).map(|b| b.building) else { return false };
        let Some(team) = view.filter(|v| *v != b.team) else { return true };
        // (without the map nobody knows what is seen)
        if cover.side() == 0 {
            return false;
        }
        let mut k = self.asked.borrow_mut();
        if k.0 != r.loaded() {
            // (what had not arrived was nobody's light: from there on it is looked again)
            let before = k.0;
            k.1.iter_mut().filter(|(_, x)| !x.1).for_each(|(k, x)| x.0 = x.0.min(k.2 + before.saturating_sub(k.2) / LOOKS * LOOKS));
            k.0 = r.loaded();
        }
        let changes = r.changes(n);
        let until = changes.get(i + 1).map_or(Ms::MAX, |c| c.0 - 1).min(now);
        let at = b.at.map(f32::from);
        let x = k.1.entry((n, team, changes[i].0)).or_insert((changes[i].0, false));
        while !x.1 && x.0 <= until {
            if watchers(r, cover, team, x.0.into()).iter().any(|w| cover.sees(w, at)) {
                x.1 = true;
            } else {
                x.0 += LOOKS;
            }
        }
        // (seen only later than `now`: back in time it is not known yet)
        x.1 && x.0 <= now
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_player::format::*;
    use ovr_scene::Ground;

    const RED: usize = 1;
    /// A turret of each side with 1000 health that loses it step by step and is healed once. Red's is seen by blue's champion only from 20 s on:
    /// until then the champion is far away.
    fn game() -> Replay {
        played(|ms| ms >= 20_000)
    }
    /// The same, but blue's champion is there from the start and leaves at 5.8 s.
    fn goes() -> Replay {
        played(|ms| ms < 5800)
    }
    fn played(there: impl Fn(Ms) -> bool) -> Replay {
        let mut r = Replay::default();
        r.push(&file(there).0).unwrap();
        r
    }
    /// The file, and how much of it comes before the part with the champions.
    fn file(there: impl Fn(Ms) -> bool) -> (Vec<u8>, usize) {
        let turret = |id, team, x| Building {
            id,
            team,
            kind: BuildingKind::Outer,
            lane: Lane::Mid,
            at: [x, 1000],
            hp: Steps::new([(0, 1000), (5000, 705), (6000, 650), (7000, 900), (25_000, 300)]),
            hp_max: Some(1000),
            standing: vec![(28_000, false)],
            target: vec![],
            strikes: Marks::default(),
            starts: Marks::default(),
            windups: vec![],
        };
        let steps = (SEGMENT_MS / PLACE_MS) as usize + 1;
        let comes = |i: usize| if there(i as Ms * PLACE_MS) { [8000, 1000] } else { [1000, 1000] };
        let mut champions = vec![Champion::default(); 10];
        champions[0].places = Places::new(&(0..steps).map(comes).collect::<Vec<_>>());
        let tables = Tables { players: vec![PlayerTable::default(); 10], buildings: vec![turret(1, Team::Blue, 1500), turret(2, Team::Red, 8500)], ..Default::default() };
        let meta = Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        let head = write(&meta, &tables, None, None, &[]).len();
        (write(&meta, &tables, None, None, &[Segment { champions, ..Default::default() }]), head)
    }
    fn timings(until: Option<f32>) -> Timings {
        let p = Platings { full: 1000., lines: vec![700., 300.], falls: vec![710., 310.], until };
        Timings { patch: "1.2".into(), characters: vec![p.entry("outer")], ..Default::default() }
    }
    fn open() -> Cover {
        Cover::new(&Ground { low: [0.; 2], cell: 100., width: 100, height: 100, heights: vec![0.; 10_000], cells: vec![0; 10_000] })
    }
    #[test]
    fn one_that_is_gone_stays_gone() {
        let (r, c, k) = (game(), open(), Counter::default());
        let left = |t| k.left(&r, &timings(None), &c, None, RED, t).map(|x| x.0);
        assert_eq!([4999., 5000., 6500., 7500., 25_000., 28_000.].map(left), [Some(3), Some(2), Some(2), Some(2), Some(1), None]);
    }
    #[test]
    fn of_the_enemys_a_team_knows_what_it_saw() {
        let (r, c, k) = (game(), open(), Counter::default());
        let left = |view, n, t| k.left(&r, &timings(None), &c, view, n, t).unwrap().0;
        let blue = Some(Team::Blue);
        assert_eq!([left(blue, RED, 10_000.), left(blue, RED, 21_000.), left(blue, RED, 10_000.)], [3, 2, 3], "and going back it is not told");
        assert_eq!([left(None, RED, 10_000.), left(Some(Team::Red), RED, 10_000.), left(blue, 0, 10_000.)], [2; 3]);
        assert_eq!(k.left(&r, &timings(None), &Cover::default(), blue, RED, 21_000.).unwrap().0, 3, "without the map: not known");
    }
    #[test]
    fn an_enemys_turret_keeps_the_health_it_was_last_seen_with() {
        let (r, c, k) = (game(), open(), Counter::default());
        let of = |view, n, t| k.health(&r, &c, view, n, t);
        let blue = Some(Team::Blue);
        // full until the champion comes at 20 s, then as it is; and going back it is not told
        assert_eq!([0., 10_000., 19_999., 21_000., 26_000., 10_000.].map(|t| of(blue, RED, t)), [1000, 1000, 1000, 900, 300, 1000].map(Some));
        // the champion left blue's own turret; red never comes near it, and the fall of one is known to all
        assert_eq!([of(blue, 0, 26_000.), of(None, RED, 10_000.), of(Some(Team::Red), RED, 10_000.)], [300, 900, 900].map(Some));
        assert_eq!([of(Some(Team::Red), 0, 26_000.), of(Some(Team::Red), 0, 28_000.)], [1000, 300].map(Some));
        assert_eq!([of(blue, 0, 26_000.), k.health(&r, &Cover::default(), blue, RED, 10_000.)], [Some(300), None], "without the map: not known");
    }
    /// A nexus and an inhibitor are asked for like a turret. This one is hit at 21 s in sight of blue's champion, falls and comes back.
    #[test]
    fn what_comes_back_is_whole_and_a_nexus_is_no_exception() {
        let mut core = game().tables().unwrap().buildings[RED].clone();
        (core.id, core.kind) = (9, BuildingKind::Core);
        core.hp = Steps::new([(0, 1000), (10_000, 700), (21_000, 400), (22_000, 0), (24_010, 1000), (29_900, 600)]);
        core.standing = vec![(22_000, false), (24_000, true)];
        let n = Structures { nexuses: vec![core], open: vec![(9, vec![(0, false), (20_000, true), (22_000, false)])] };
        let with = |there: fn(Ms) -> bool| {
            let mut r = Replay::default();
            r.push(&with_structures(file(there).0, &n)).unwrap();
            r
        };
        let of = |r: &Replay, t| Counter::default().health(r, &open(), Some(Team::Blue), 2, t);
        let r = with(|ms| (20_000..25_000).contains(&ms));
        assert_eq!([15_000., 20_500., 21_500., 24_000., 26_000., 29_950.].map(|t| of(&r, t)), [1000, 700, 400, 1000, 1000, 1000].map(Some));
        assert_eq!(of(&with(|ms| ms < 23_000), 26_000.), Some(1000), "with what it comes back is announced");
        // (it is back at 24 s, but its health is told only at the next hit, at 26 s)
        let mut late = n.clone();
        late.nexuses[0].hp = Steps::new([(0, 1000), (22_000, 0), (26_000, 800)]);
        let of_late = |there: fn(Ms) -> bool, view| {
            let mut r = Replay::default();
            r.push(&with_structures(file(there).0, &late)).unwrap();
            [25_000., 27_000.].map(|t| Counter::default().health(&r, &open(), view, 2, t))
        };
        assert_eq!(of_late(|_| true, Some(Team::Blue)), [None, Some(800)], "a hit to come is not told");
        assert_eq!(of_late(|ms| ms < 23_000, Some(Team::Blue)), [None, None], "nor one nobody saw");
        assert_eq!(of_late(|_| false, None), [None, Some(800)], "nor is it empty");
        assert_eq!([19_999, 20_000, 22_000].map(|t| r.is_open(9, t)), [false, true, false]);
        assert!(!game().is_open(9, 21_000), "a file without it");
        assert_eq!((game().structures(0).count(), r.structures(0).count(), r.buildings(0).count()), (2, 3, 2));
    }
    #[test]
    fn it_is_seen_to_break_only_by_who_was_there() {
        let (r, gone, c, k) = (game(), goes(), open(), Counter::default());
        let of = |r, view, t| k.broke(r, &c, view, RED, t, 3000);
        let blue = Some(Team::Blue);
        assert_eq!([5999., 6500., 9100.].map(|t| of(&r, None, t)), [vec![], vec![("State2", 6000)], vec![]]);
        assert_eq!([6500., 20_500., 25_000., 6500.].map(|t| of(&r, blue, t)), [vec![], vec![], vec![("State3", 25_000)], vec![]]);
        assert_eq!(of(&r, None, 28_000.), [], "it has fallen");
        let k = Counter::default();
        assert_eq!([6500., 25_500.].map(|t| k.broke(&gone, &c, blue, RED, t, 3000)), [[]; 2], "just missed");
        assert_eq!(k.broke(&r, &Cover::default(), blue, RED, 25_500., 3000), [], "without the map: not known");
    }
    #[test]
    fn a_turret_breaks_with_the_health_one_knows() {
        let (r, c, k) = (game(), open(), Counter::default());
        let clips = |view, t: f64| {
            let idle = Act { clips: vec![name_hash("Idle1")], ..Default::default() };
            let now = Act { clips: vec![name_hash("Attack1")], under: Some(Box::new(idle)), ..Default::default() };
            let mut s = Stage { actors: vec![ovr_scene::stage::Actor { id: 2, now, ..Default::default() }], ..Default::default() };
            broken(&r, t, &|n| k.health(&r, &c, view, n, t), &mut s);
            let now = &s.actors[0].now;
            assert_eq!(now.clips, [name_hash("Attack1")], "it still shoots");
            now.under.as_ref().unwrap().clips.clone()
        };
        let [idle, two, three] = ["Idle1", "State2", "State3"].map(name_hash);
        // (705, 650, healed to 900, then 300 of 1000; blue comes at 20 s)
        assert_eq!([5000., 6000., 7000., 25_000., 28_000.].map(|t| clips(None, t)), [vec![idle], vec![two, idle], vec![idle], vec![three, idle], vec![idle]]);
        assert_eq!([clips(Some(Team::Blue), 6000.), clips(Some(Team::Blue), 26_000.)], [vec![idle], vec![three, idle]], "what nobody saw is not shown");
    }
    #[test]
    fn what_arrives_later_is_looked_at_then() {
        let ((bytes, head), c, k, mut r) = (file(|ms| ms >= 20_000), open(), Counter::default(), Replay::default());
        let of = |r: &Replay| k.health(r, &c, Some(Team::Blue), RED, 21_000.);
        r.push(&bytes[..head]).unwrap();
        assert_eq!((r.loaded(), of(&r)), (0, Some(1000)));
        r.push(&bytes[head..]).unwrap();
        assert_eq!((r.loaded(), of(&r)), (SEGMENT_MS, Some(900)));
    }
    /// It is hit, seen, and hit again out of sight.
    #[test]
    fn what_changes_after_they_left_is_not_told() {
        let (r, c, k) = (goes(), open(), Counter::default());
        let of = |t| k.health(&r, &c, Some(Team::Blue), RED, t);
        assert_eq!([5500., 6500., 27_000.].map(of), [705, 705, 705].map(Some));
    }
    #[test]
    fn none_after_their_end_nor_of_another_patch() {
        let (r, c, k) = (game(), open(), Counter::default());
        let t = timings(Some(10.));
        assert_eq!([9_999., 10_000.].map(|at| k.left(&r, &t, &c, None, RED, at)), [Some((2, 3)), None]);
        assert_eq!(k.left(&r, &t.without_areas(), &c, None, RED, 5000.), None);
    }
}
