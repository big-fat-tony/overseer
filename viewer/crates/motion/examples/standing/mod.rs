//! The buildings of the others: what their health is since the team saw them last nobody of it knows, how broken they stand neither, nor how many platings are left.
use super::cover;
use ovr_motion::platings::{broken, Counter};
use ovr_motion::watchers;
use ovr_player::format::*;
use ovr_player::Replay;
use ovr_scene::stage::Stage;

/// The game is asked who sees what this often (ms), and at most so far back.
const LOOKS: Ms = 50;
const FAR: Ms = 30_000;
/// From each change of its health on the page looks this often (ms): a light that is on for less than [`LOOKS`] may be on just then.
const PAGE_LOOKS: Ms = 500;

/// As a control: the page is told the health of every building.
pub fn planted() -> bool {
    static PLANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PLANTED.get_or_init(|| std::env::var("BUILDINGS").is_ok())
}
/// Those of the others lost most of their health since `team` saw them last, or in the last [`FAR`]. Gives how many there are.
pub fn hurt(r: &Replay, team: Team, t: Ms, tables: &mut Tables) -> usize {
    let mut dark: Vec<(usize, Ms)> = vec![];
    if cover().side() == 0 {
        return 0;
    }
    let theirs = |(_, b): &(usize, &Building)| b.team != team && b.standing.iter().rev().find(|s| s.0 <= t).is_none_or(|s| s.1);
    let mut left: Vec<(usize, [f32; 2])> = tables.buildings.iter().enumerate().filter(theirs).map(|(i, b)| (i, b.at.map(f32::from))).collect();
    let first = t.saturating_sub(FAR);
    for at in (first..=t).rev().step_by(LOOKS as usize) {
        let eyes = watchers(r, cover(), team, at.into());
        left.retain(|(i, p)| {
            let seen = eyes.iter().any(|w| cover().sees(w, *p));
            // (within one look of it: nobody can say)
            if seen && at + 2 * LOOKS < t {
                dark.push((*i, at + LOOKS));
            }
            !seen
        });
    }
    dark.extend(left.into_iter().map(|(i, _)| (i, first)));
    let mut n = 0;
    for (i, mut since) in dark {
        let p = tables.buildings[i].at.map(f32::from);
        let seen = |x: Ms| watchers(r, cover(), team, x.into()).iter().any(|w| cover().sees(w, p));
        // (that one stands again, and with what, is announced)
        let b = &tables.buildings[i];
        if let Some(back) = b.standing.iter().rev().find(|s| s.1 && s.0 <= t).map(|s| s.0) {
            let whole = b.hp.rows().iter().map(|x| (x.0, x.1)).find(|x| x.0 + PAGE_LOOKS >= back && x.1 > 0).map(|x| x.0);
            since = since.max(whole.filter(|x| *x <= t && *x <= back + PAGE_LOOKS).unwrap_or(back));
        }
        let hit: Vec<Ms> = tables.buildings[i].hp.rows().iter().map(|x| x.0).filter(|x| *x <= t).collect();
        // (the change it gets below is looked for in the same way)
        while let Some(x) = hit.iter().copied().chain([since + 1]).flat_map(|c| (c..=t).step_by(PAGE_LOOKS as usize)).filter(|x| *x > since && seen(*x)).max() {
            since = x + LOOKS;
        }
        if since + LOOKS >= t {
            continue;
        }
        let hp = &mut tables.buildings[i].hp;
        let was = hp.rows();
        let Some(now) = was.iter().rev().find(|x| x.0 <= t).map(|x| x.1).filter(|h| *h > 9) else { continue };
        let mut rows: Vec<_> = was.iter().copied().filter(|x| x.0 <= since).collect();
        rows.push((since + 1, now / 9));
        rows.extend(was.iter().copied().filter(|x| x.0 > t));
        *hp = Steps::new(rows);
        n += 1;
    }
    n
}
/// As the page makes them stand, and what it writes at them.
pub fn stand(r: &Replay, timings: &ovr_scene::Timings, team: Team, t: Ms, s: &mut Stage) -> String {
    let (at, counter, eyes) = (f64::from(t), Counter::default(), (!planted()).then_some(team));
    broken(r, at, &|n| counter.health(r, cover(), eyes, n, at), s);
    let one = |n: usize| (counter.health(r, cover(), eyes, n, at), counter.left(r, timings, cover(), eyes, n, at));
    (0..r.structures(t).count()).map(|n| format!("{n} {:?}", one(n))).collect::<Vec<_>>().join("\n")
}
/// When it broke further before their eyes.
pub fn broke(r: &Replay, team: Team, t: Ms, n: usize) -> Vec<(&'static str, Ms)> {
    Counter::default().broke(r, cover(), (!planted()).then_some(team), n, t.into(), ovr_motion::breaks::LONG)
}
