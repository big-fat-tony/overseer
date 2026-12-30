//! A Flash has two ends, and a team may be told of each only if it saw them there. Worked out from the recording alone and not asked of the picture: an end
//! in the dark lies elsewhere, as far from the other one as it was. (The aim of a Flash is where the mouse was, not where it ends.)
use ovr_player::format::*;
use ovr_player::Replay;
use std::borrow::Cow;

/// So long after one something of it may still be seen or heard.
const LONG: Ms = 3000;
/// Looked at so long after each (ms).
const AFTER: [Ms; 5] = [50, 150, 350, 700, 1500];
/// Nobody walks as far between two places of the recording.
const JUMP: f64 = 150.;

fn is(c: &Cast) -> bool {
    c.slot >= 4 && c.spell.to_lowercase().starts_with("summonerflash")
}
fn other(h: u8) -> Team {
    if h < 5 { Team::Red } else { Team::Blue }
}
/// When the places of the recording jump to where it ended: up to 0.2 s late, now and then a moment early. A few never do.
fn ended(parts: &[Cow<Segment>], c: &Cast) -> Option<Ms> {
    let of = |s: &Cow<Segment>| {
        let rows = s.champions.get(usize::from(c.by))?.places.rows();
        let far = |i: usize| f64::from(rows[i][0] - rows[i - 1][0]).hypot(f64::from(rows[i][1] - rows[i - 1][1]));
        (1..rows.len()).map(|i| (s.t0 + i as Ms * PLACE_MS, i)).find(|(t, i)| *t + 50 > c.t && *t <= c.t + 300 && far(*i) > JUMP).map(|x| x.0)
    };
    parts.iter().filter(|s| s.t0 <= c.t + 300 && c.t < s.t0 + SEGMENT_MS + 50).find_map(of)
}
/// Did the others see where it began, and where it ended until `t`? (Seen only between the cast and the jump they are at its end already: that says
/// nothing of the beginning, though the places still are there.)
fn seen(r: &Replay, c: &Cast, ended: Ms, t: Ms) -> [bool; 2] {
    let at = |x: Ms| r.visible_to(Some(other(c.by)), c.by.into(), x.into());
    [at(c.t.saturating_sub(1)) && at(c.t), (ended..t.max(ended)).step_by(20).chain([t.max(ended)]).any(at)]
}
/// Shortly after each that began or ended out of sight.
pub fn moments(r: &Replay, parts: &[Segment]) -> Vec<Ms> {
    let all: Vec<Cow<Segment>> = parts.iter().map(Cow::Borrowed).collect();
    let dark = |c: &&Cast| is(c) && ended(&all, c).is_none_or(|e| seen(r, c, e, e + 100) != [true; 2]);
    let mut out: Vec<Ms> = all.iter().flat_map(|s| &s.casts).filter(dark).flat_map(|c| AFTER.map(|a| c.t + a)).collect();
    out.sort_unstable();
    out.dedup();
    out
}
/// The ends of them that `team` did not see until `t` lie elsewhere. Gives how many there are.
pub fn elsewhere(r: &Replay, team: Team, t: Ms, parts: &mut [Cow<Segment>]) -> usize {
    let mut n = 0;
    let near: Vec<Cast> = parts.iter().flat_map(|s| &s.casts).filter(|c| is(c) && other(c.by) == team && c.t <= t && t < c.t + LONG).cloned().collect();
    for c in near {
        let Some(ended) = ended(parts, &c) else { continue };
        let at = |t: Ms| r.place_of(c.by.into(), t.into());
        let ([began, there], Some(from), Some(to)) = (seen(r, &c, ended, t), at(ended.saturating_sub(PLACE_MS)), at(ended)) else { continue };
        if began == there {
            // (nothing is known of it, which the others look at, or all)
            continue;
        }
        // (his poison lies where he walked, and who sees that ground sees it: his way is no secret)
        if !began && r.meta().is_some_and(|m| m.players[usize::from(c.by)].champion.eq_ignore_ascii_case("singed")) {
            continue;
        }
        // (a quarter of a turn around the end that was seen, towards the middle of the map)
        let (stays, goes) = if began { (from, to) } else { (to, from) };
        let d = [goes[0] - stays[0], goes[1] - stays[1]];
        let far = |p: [f64; 2]| (p[0] - 7400.).hypot(p[1] - 7400.);
        let new = [[-d[1], d[0]], [d[1], -d[0]]].map(|d| [stays[0] + d[0], stays[1] + d[1]]).into_iter().min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap();
        let by = [0, 1].map(|i| (new[i] - goes[i]) as i16);
        // from when they were last seen before it, or until they are seen again
        let sight = |x: Ms| r.visible_to(Some(team), c.by.into(), x.into());
        // (what they did before it went off where they stood, and what they let go of came from there)
        let done = |k: &Cast| k.t + Ms::from(k.windup.max(k.total)) + 2 * PLACE_MS;
        let sent = parts.iter().flat_map(|s| s.projectiles.iter().filter(|p| p.by == c.by && p.t < ended).map(|p| p.t + PLACE_MS).chain(s.casts.iter().filter(|k| k.by == c.by && **k != c && k.t < ended).map(done))).max().unwrap_or(0);
        let since = (0..=c.t / PLACE_MS).rev().map(|i| i * PLACE_MS).find(|x| sight(*x)).map_or(0, |x| x + 2 * PLACE_MS).max(sent + 1);
        // (gone or busy until just before it: where they started is as good as known)
        if !began && since + 2 * PLACE_MS > c.t {
            continue;
        }
        n += 1;
        let moved = |x: Ms| if began { x >= ended && x <= t + 2 * PLACE_MS } else { x >= since && x < ended };
        for s in parts.iter_mut().filter(|s| s.t0 <= t + 2 * PLACE_MS && if began { s.t0 + SEGMENT_MS >= c.t } else { s.t0 <= c.t && s.t0 + SEGMENT_MS > since }) {
            let s = s.to_mut();
            let t0 = s.t0;
            let p = &mut s.champions[usize::from(c.by)].places;
            let mut rows = p.rows();
            rows.iter_mut().enumerate().filter(|(i, _)| moved(t0 + *i as Ms * PLACE_MS)).for_each(|(_, p)| *p = [p[0] + by[0], p[1] + by[1]]);
            *p = Places::new(&rows);
            // (and nobody walked from the one to the other)
            let on = |i: usize| moved(t0 + i as Ms * PLACE_MS);
            let cuts: Vec<u16> = (1..rows.len()).filter(|i| on(*i) != on(i - 1)).map(|i| i as u16).collect();
            let jumps = &mut s.champions[usize::from(c.by)].jumps;
            jumps.extend(cuts);
            jumps.sort_unstable();
            jumps.dedup();
            for k in s.casts.iter_mut().filter(|k| **k == c) {
                k.aim = k.aim.map(|a| [a[0] + by[0], a[1] + by[1]]);
            }
        }
    }
    n
}
/// Figures without which walk is just faded out, and how far on in its steps: that goes by how fast and how far they walked until then. It tells no place, and
/// any other way through the dark changes it. (How many are faded out, and how much of each is left, stays.)
pub fn without_steps(figures: &str) -> String {
    let one = |l: &str| {
        let Some((now, before)) = l.split_once("before: [") else { return l.to_string() };
        let mut parts = before.split("clips: [");
        let first = parts.next().unwrap_or_default().to_string();
        // (up to the comma after its time)
        let rest = |x: &str| x.split_once("], t: ").and_then(|x| x.1.split_once(',')).map_or(x.to_string(), |x| x.1.to_string());
        now.to_string() + "before: [" + &parts.fold(first, |s, p| s + "a clip," + &rest(p))
    };
    figures.lines().map(one).collect::<Vec<_>>().join("\n")
}
