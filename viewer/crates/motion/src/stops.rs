//! What stops a shot in the dark is not told: see `ovr_player::stops`.
use crate::course::on_bow;
use crate::eyes::Eyes;
use crate::far;
use crate::spells::{ahead, burst_at, chain, side, way};
use ovr_player::format::*;
use ovr_player::Replay;
use ovr_scene::sight::Cover;
use ovr_scene::Timings;

/// The shots of the others around `t` whose end the team did not see with whose eyes the page looks fly on, as far as they go. To be called before every picture;
/// each shot is looked at once.
pub fn fly_on(r: &mut Replay, cover: &Cover, timings: &Timings, t: f64) {
    let eyes = Eyes::default();
    // (what the data says may arrive after the first picture)
    let map = cover.side() as u32 * 2 + u32::from(!timings.characters.is_empty());
    r.fly_on(t, map, |r, team, p| flown_on(r, cover, &eyes, timings, team, p));
}
/// When the shot `p` is over for `team`, if they did not see what became of it. None: they did, or it is one of their own.
pub fn flown_on(r: &Replay, cover: &Cover, eyes: &Eyes, timings: &Timings, team: Team, p: &Projectile) -> Option<Ms> {
    let end = p.end.filter(|_| side(p.by) != team && p.speed > 0 && !chain(p))?;
    let name = r.meta()?.players.get(usize::from(p.by))?.champion.to_lowercase();
    let area = timings.of(&name).and_then(|x| x.spell(&p.spell)).map(|s| &s.area);
    let (from, to, k) = way(area, p, end.into());
    // (by the speed in the replay and by that of the data)
    let (plain, long) = (burst_at(p), far(from, to));
    let at = area.and_then(|a| a.bend.as_ref()).map_or_else(|| ahead(from, to, long * k), |b| on_bow(from, to, b, k));
    if [at, plain].iter().any(|at| eyes.lit(r, cover, team, end.into(), *at)) {
        return None;
    }
    // (some are said to go to the end of the world: no further than the spell reaches, if that is known, and it was not further already)
    let reach = area.and_then(|a| a.range.iter().copied().reduce(f32::max)).filter(|r| *r > 0.).map(|r| f64::from(r) * MORE + BESIDE);
    let long = reach.filter(|r| *r > long * k).map_or(long, |r| r.min(long));
    let takes = area.filter(|a| a.gains.is_some()).and_then(|a| a.takes(long as f32)).map_or(long / f64::from(p.speed), f64::from);
    // (one that stays for a while where it arrived does so)
    let on = end.max(p.t + (takes * 1000.).round().min(LONGEST) as Ms);
    // (until it would be over ground they see, for there they see that it is gone. At the same times whenever it really ended)
    let whole = Projectile { end: Some(on), ..p.clone() };
    let place = |t: Ms| {
        let (from, to, k) = way(area, &whole, t.into());
        area.and_then(|a| a.bend.as_ref()).map_or_else(|| ahead(from, to, far(from, to) * k), |b| on_bow(from, to, b, k))
    };
    // (gone just before that, to the millisecond: one that nobody could see before is never in the light, not even for a moment)
    let there = |t: &Ms| eyes.lit(r, cover, team, (*t).into(), place(*t));
    let look = (end / LOOK + 1..).map(|i| i * LOOK).take_while(|t| *t < on).find(there);
    Some(look.map_or(on, |l| (end.max(l - LOOK) + 1..=l).find(there).unwrap_or(l) - 1))
}
/// Milliseconds from one look at such a shot to the next.
const LOOK: Ms = 25;
/// A shot may begin beside its champion, and go a bit further than its range says.
const MORE: f64 = 1.3;
const BESIDE: f64 = 300.;
/// None flies longer (ms).
const LONGEST: f64 = 15_000.;

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_scene::Ground;

    /// Red's 5 shoots from (100, 100) along x, 1000 units a second, 4800 to go. Blue's 0 stands near the start, 1 at `other`. When does the shot end for blue,
    /// if something stopped it at `end`? And for red.
    fn ends(other: i16, end: Ms) -> [Option<Ms>; 2] {
        let cover = Cover::new(&Ground { low: [0.; 2], cell: 50., width: 100, height: 10, heights: vec![0.; 1000], cells: vec![0; 1000] });
        let stands = |x: i16| Champion { places: Places::new(&[[x, 100]; 301]), ..Default::default() };
        let champions = (0..10).map(|i| stands([300, other].get(i).copied().unwrap_or(if i < 5 { 300 } else { 100 }))).collect();
        let shot = Projectile { by: 5, slot: 0, t: 1000, from: [100, 100], to: [4900, 100], speed: 1000, end: Some(end), spell: String::new() };
        let meta = Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables::default(), None, None, &[Segment { champions, projectiles: vec![shot], ..Default::default() }])).unwrap();
        [Team::Blue, Team::Red].map(|team| {
            r.look_with(Some(team));
            fly_on(&mut r, &cover, &Timings::default(), 1500.);
            r.shots_since(0., 1500.).next().unwrap().end
        })
    }
    #[test]
    fn a_shot_stopped_in_the_dark_flies_on_until_they_would_see_it() {
        assert_eq!(ends(300, 2000), [Some(2000); 2], "they saw it end");
        assert_eq!(ends(300, 4000), [Some(5800), Some(4000)], "as far as it goes, and its own team knows");
        assert_eq!(ends(300, 3500)[0], ends(300, 4000)[0], "wherever it ended");
        // (1 sees from about x 3300 on)
        let again = ends(4500, 3000)[0].unwrap();
        assert!((4000..4600).contains(&again), "{again}");
        assert_eq!(ends(4500, 3300)[0], Some(again));
        // (it flies a unit in a millisecond: they do not see it as it ends, and would a millisecond later)
        let cover = Cover::new(&Ground { low: [0.; 2], cell: 50., width: 100, height: 10, heights: vec![0.; 1000], cells: vec![0; 1000] });
        let eyes = |t: Ms| cover.sees(&ovr_scene::sight::Watcher { at: [4500., 100.], range: 1350., over_walls: false }, [t as f32 - 900., 100.]);
        assert_eq!([again, again + 1].map(eyes), [false, true]);
    }
}
