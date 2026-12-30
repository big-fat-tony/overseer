//! The skill shots that were judged beforehand, for `hidden`: what the page draws, says and counts of them, and a copy of the game whose list has other ones
//! wherever that team cannot know. Which these are is worked out here on its own, from what the replay has, not as the page does it.
use ovr_player::format::*;
use ovr_player::{dodge, Replay};
use std::borrow::Cow;

type Lit<'a> = &'a dyn Fn(f64, [f64; 2]) -> bool;
/// Closer in time than the page looks (ms).
const STEP: usize = 20;
/// The list is worked out for somebody who acts so much later than they know of it (ms): what comes later than this is no advice.
const LATE: f64 = 150.;

/// All that is to be seen of the list for `me` at `t`: `Dodge` of `web`'s helpers has nothing else. And the coach's notes on the same shots.
pub fn told(r: &Replay, me: u8, t: f64, lit: Lit) -> String {
    // (the planted fault: the list as it is)
    let lit: Lit = if std::env::var("LISTED").is_ok() { &|_, _| true } else { lit };
    let Some(h) = r.made(me) else { return String::new() };
    let one = |k: &dodge::Known| {
        let over = k.over(t).then_some((k.d.way, k.d.from, k.d.to));
        format!("{:?} {:?} {:?} {over:?}", dodge::whose(r, k.d), k.lanes, k.left(t))
    };
    dodge::known(r, h, t, lit).iter().map(one).collect::<Vec<_>>().join("; ") + " / " + &notes(r, h, me, t, lit)
}
/// The notes on skill shots for `me` that stand open at `t`, each with what the list has of it: so one that should not be there differs in the copy.
fn notes(r: &Replay, h: &Helpers, me: u8, t: f64, lit: Lit) -> String {
    let open: Vec<Moment> = r.notes_for(me).iter().filter(|m| m.tool.starts_with("dodge") && f64::from(m.t1) <= t && t < f64::from(m.t1) + dodge::AFTER).cloned().collect();
    let late = dodge::not_in_time(r, h, &open, lit);
    let there = open.iter().enumerate().filter(|(i, _)| !late.contains(i)).map(|x| x.1);
    let one = |m: &Moment| h.dodge.iter().filter(|d| (d.t, d.t1) == (m.t, m.t1)).map(|d| format!("{} {:?} {:?} {:?}", m.name, d.way, d.from, d.to)).collect::<String>();
    there.map(one).collect::<Vec<_>>().join("; ")
}
/// Is it sure that their team knows nothing of `d` by `t`? They did not see who cast it, neither as it went off nor, before that, now, nothing of it was
/// over ground they saw, and it hit nobody yet.
fn unknown(r: &Replay, d: &Dodge, team: Team, t: f64, lit: Lit) -> bool {
    let Some((by, slot)) = dodge::whose(r, d) else { return false };
    if t >= d.t1.into() && d.way != Way::Dodged {
        return false;
    }
    let sees = |x: f64| [-30., 0., 30.].iter().any(|b| r.visible_to(Some(team), by.into(), x + b));
    // what left, as the replay has it, else the cast (the later part of a shot has no key of its own)
    let its = |p: &Projectile| p.by == by && p.t <= d.t1 + 50 && d.shapes.iter().any(|s| far(p.to, s.1) <= 5. && on(p, s.0));
    let flown: Vec<f64> = r.recent_shots(d.t1.into(), 6000).into_iter().filter(|p| its(p)).map(|p| f64::from(p.t)).collect();
    // (they may leave one after the other, from champions and shadows: it is enough to have seen one of them off)
    if flown.iter().any(|x| sees(t.min(*x))) {
        return false;
    }
    let left = flown.into_iter().reduce(f64::min);
    let last = r.casts(d.t1.into(), 3000).filter(|c| (c.by, c.slot) == (by, slot) && !c.stopped).max_by_key(|c| c.t);
    let went = last.map(|c| f64::from((c.t + Ms::from(c.windup)).min(d.t1)));
    let Some(off) = left.or(went) else { return false };
    if sees(t.min(off)) {
        return false;
    }
    if t < off {
        return true;
    }
    let mut looks = (0..=((t - off) as usize / STEP)).map(|i| off + (i * STEP) as f64).chain([t]);
    if left.is_none() {
        // (one dark place of it is enough, and its middle is one)
        let middle = |s: &(Point, Point, u16)| [0, 1].map(|i| (f64::from(s.0[i]) + f64::from(s.1[i])) / 2.);
        return !looks.any(|x| d.shapes.iter().any(|s| lit(x, middle(s))));
    }
    !looks.any(|x| r.shots(x).any(|s| its(s.shot) && lit(x, s.at)))
}
fn far(a: Point, b: Point) -> f64 {
    (f64::from(a[0]) - f64::from(b[0])).hypot(f64::from(a[1]) - f64::from(b[1]))
}
/// Is this place on the way of `p`?
fn on(p: &Projectile, at: Point) -> bool {
    (far(p.from, at) + far(at, p.to) - far(p.from, p.to)).abs() < 5.
}
/// The list of `me` as somebody else would have it who knows no more than `team` at `t`. Gives how much of it is other.
fn change(r: &Replay, team: Team, t: f64, lit: Lit, list: &mut Vec<Dodge>) -> usize {
    let near = |d: &Dodge| f64::from(d.t) <= t && t < f64::from(d.t1) + dodge::AFTER;
    let was = list.len();
    list.retain(|d| !near(d) || !unknown(r, d, team, t, lit));
    let mut n = was - list.len();
    for d in list.iter_mut().filter(|d| near(d)) {
        // how it ends is not told before, and where a step would have been is only for whom knew in time
        let late = matches!(d.way, Way::Walk | Way::Spot) && unknown(r, d, team, f64::from(d.t) + LATE, lit);
        if f64::from(d.t1) > t || late {
            n += 1;
            d.way = if d.way == Way::Walk { Way::Spot } else { Way::Walk };
            (d.from, d.to) = (d.from.map(|x| x + 90), Some([4000, 4000]));
        }
    }
    n
}
/// The same for all of the file's lists of players of `team`.
pub fn others(r: &Replay, team: Team, t: Ms, lit: Lit, more: &mut [Section]) -> usize {
    let mine = |p: u8| (p < 5) == (team == Team::Blue);
    let of = |s: &mut Section| match s {
        Section::Helpers(h) if h.me.is_some_and(mine) => change(r, team, t.into(), lit, &mut h.dodge),
        Section::Followed(f) if mine(f.player) => change(r, team, t.into(), lit, &mut f.dodge),
        _ => 0,
    };
    more.iter_mut().map(of).sum()
}
/// Another world whose lists are to be compared: what they were made from is in it as in `was`, and where a shot begins or goes elsewhere, their ground does
/// too. (Else the page would look for a shot that is not there, and take its ground for one that lands all at once.) What they show of a shot that `team`
/// cannot know is looked at by `others`. Gives how much was put.
pub fn fit(r: &Replay, team: Team, t: Ms, was: &[Cow<Segment>], new: &mut [Cow<Segment>], more: &mut [Section]) -> usize {
    let mine = |p: u8| (p < 5) == (team == Team::Blue);
    let mut n = 0;
    for list in more.iter_mut().filter_map(|s| match s {
        Section::Helpers(h) if h.me.is_some_and(mine) => Some(&mut h.dodge),
        Section::Followed(f) if mine(f.player) => Some(&mut f.dodge),
        _ => None,
    }) {
        for d in list.iter_mut().filter(|d| d.t <= t && f64::from(t) < f64::from(d.t1) + dodge::AFTER) {
            let Some((by, slot)) = dodge::whose(r, d) else { continue };
            let (shapes, until) = (d.shapes.clone(), d.t1);
            // (two in a row can go almost the same way: not the one that leaves later)
            let its = |p: &Projectile, s: &(Point, Point, u16)| p.by == by && p.t <= until + 50 && far(p.to, s.1) <= 5. && on(p, s.0);
            for (a, b) in was.iter().zip(new.iter_mut()) {
                let casts = |s: &Segment| s.casts.iter().filter(|c| (c.by, c.slot) == (by, slot)).cloned().collect::<Vec<_>>();
                if casts(a) != casts(b) {
                    let b = b.to_mut();
                    b.casts.retain(|c| (c.by, c.slot) != (by, slot));
                    b.casts.extend(casts(a));
                    b.casts.sort_by_key(|c| c.t);
                    n += 1;
                }
                // (some were taken away: those of the list come back to their place)
                if a.projectiles.len() != b.projectiles.len() {
                    let all: Vec<Projectile> = a.projectiles.iter().filter(|p| b.projectiles.contains(p) || shapes.iter().any(|s| its(p, s))).cloned().collect();
                    n += usize::from(all != b.projectiles);
                    b.to_mut().projectiles = all;
                    continue;
                }
                for (i, p) in a.projectiles.iter().enumerate().filter(|(_, p)| shapes.iter().any(|s| its(p, s))) {
                    let q = &b.projectiles[i];
                    if (q.from, q.to) == (p.from, p.to) {
                        continue;
                    }
                    // (whom it hit knows of it: that one is no secret)
                    if d.way != Way::Dodged && d.t1 <= t {
                        b.to_mut().projectiles[i] = p.clone();
                        n += 1;
                        continue;
                    }
                    for (new, old) in d.shapes.iter_mut().zip(&shapes).filter(|(new, old)| *new == *old && its(p, old)) {
                        // (their ground may begin on the way of the shot)
                        let k = far(p.from, old.0) / far(p.from, p.to).max(1.);
                        for i in 0..2 {
                            new.0[i] = (f64::from(q.from[i]) + k * f64::from(i32::from(q.to[i]) - i32::from(q.from[i]))).round() as i16;
                            new.1[i] += q.to[i] - p.to[i];
                        }
                        n += 1;
                    }
                }
            }
        }
    }
    n
}
/// The moments to look at: of every one whose champion was out of sight for a part of it.
pub fn moments(r: &Replay) -> Vec<(u8, Ms)> {
    let mut out = vec![];
    for me in 0..PLAYERS as u8 {
        let team = if me < 5 { Team::Blue } else { Team::Red };
        for d in r.made(me).iter().flat_map(|h| &h.dodge) {
            let hidden = dodge::whose(r, d).is_none_or(|w| (0..=(d.t1 - d.t) / 50).any(|i| !r.visible_to(Some(team), w.0.into(), f64::from(d.t + i * 50))));
            if hidden {
                let long = d.t1.saturating_sub(d.t);
                out.extend([d.t + 7, d.t + long / 4, d.t + long / 2, d.t + long * 3 / 4, d.t1.saturating_sub(7), d.t1 + 7, d.t1 + 400].map(|t| (me, t)));
            }
        }
    }
    out.retain(|x| x.1 < r.end());
    out.dedup();
    out
}
