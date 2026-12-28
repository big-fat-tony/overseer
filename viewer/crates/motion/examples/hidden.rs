//! Does the page tell a team anything of an enemy it cannot see? In a copy of the game the enemies that are out of sight at a moment do something else
//! since they were seen last: what the page says and draws for that team has to stay the same.
//! cargo run --release -p ovr-motion --example hidden -- TIMINGS.ova GAME.ovr ...   (MOMENTS=40, SHOW=2 of each are written out)
use ovr_player::format::*;
use ovr_player::{Replay, UnitNow};
use ovr_scene::{Index, Timings};
use std::collections::BTreeMap;

/// Parts of the game before the moment that what is said may look back to.
const BACK: Ms = 5;
/// (first, last] of a span in a part
type Span = (Ms, Ms);

fn steps(s: &mut Steps, (from, to): Span, new: impl Fn(i32) -> i32) {
    let rows = s.rows();
    let Some(was) = rows.iter().rev().find(|r| r.0 <= from).map(|r| r.1) else { return };
    let mut out: Vec<_> = rows.iter().copied().filter(|r| r.0 <= from).collect();
    out.push((from + 1, new(was)));
    out.extend(rows.iter().copied().filter(|r| r.0 > to));
    *s = Steps::new(out);
}
fn foe(team: Team, h: usize) -> bool {
    (h < 5) == (team == Team::Red)
}
fn side(team: Team) -> usize {
    usize::from(team == Team::Red)
}
/// The last moment until `t` in one of these spans.
fn last<'a>(all: impl Iterator<Item = &'a Vec<(Ms, Ms)>>, t: Ms) -> Option<Ms> {
    all.flatten().filter(|s| s.0 <= t).map(|s| s.1.min(t)).max()
}
struct Game {
    meta: Meta,
    tables: Tables,
    shown: Option<Shown>,
    parts: Vec<Segment>,
    purses: Purses,
    more: Vec<u8>,
    aims: Aims,
}
impl Game {
    fn read(b: &[u8]) -> Game {
        let (mut reader, mut g) = (Reader::default(), Game { meta: Meta::default(), tables: Tables::default(), shown: None, parts: vec![], purses: Purses::default(), more: vec![], aims: Aims::default() });
        reader.push(b);
        while let Ok(Some(s)) = reader.next() {
            let f = std::mem::take(&mut g.more);
            g.more = match s {
                Section::Meta(m) => (g.meta = m, f).1,
                Section::Tables(t) => (g.tables = t, f).1,
                Section::Shown(s) => (g.shown = Some(s), f).1,
                Section::Segment(s) => (g.parts.push(s), f).1,
                Section::Purses(p) => (g.purses = p, f).1,
                Section::Helpers(h) => with_helpers(f, &h),
                Section::Followed(h) => with_followed(f, &[h]),
                Section::Fights(x) => with_fights(f, &x),
                Section::Rest(x) => with_rest(f, &x),
                Section::Told(x) => with_told(f, &x),
                Section::Bounces(x) => with_bounces(f, &x),
                Section::Ranges(x) => with_ranges(f, &x),
                Section::Soldiers(x) => with_soldiers(f, &x),
                Section::Ranks(x) => with_ranks(f, &x),
                Section::Aims(x) => (g.aims = x, f).1,
                Section::Coach(_) | Section::Spoken(_) => f,
            };
        }
        g
    }
    /// What the file says of the cameras of the other team, who knew other things: something else for all of the game.
    fn other_aims(&self, team: Team) -> Aims {
        let mut a = self.aims.clone();
        for a in a.of.iter_mut().filter(|a| foe(team, a.player as usize)) {
            (a.x, a.y) = (Steps::new([(0, -300)]), Steps::new([(0, 200)]));
            (a.show, a.hold, a.away) = (vec![], Steps::default(), a.away.iter().map(|x| (x.0, Away::Place([2000, 12_000]))).collect());
        }
        a
    }
    fn open(&self, tables: &Tables, purses: &Purses, parts: &[Segment], aims: &Aims) -> Replay {
        let mut f = with_purses(write(&self.meta, tables, None, self.shown.as_ref(), parts), purses);
        f.extend(&self.more);
        let f = if aims.of.is_empty() { f } else { with_aims(f, aims) };
        let mut r = Replay::default();
        r.push(&f).unwrap();
        r
    }
    fn around(&self, t: Ms) -> Vec<Segment> {
        self.parts.iter().filter(|p| p.t0 <= t && p.t0 + BACK * SEGMENT_MS >= t / SEGMENT_MS * SEGMENT_MS).cloned().collect()
    }
}
/// The champions `team` does not see at `t` do something else since. Gives how many there are.
fn champions(team: Team, t: Ms, tables: &mut Tables, parts: &mut [Segment]) -> usize {
    let mut n = 0;
    for h in (0..PLAYERS).filter(|h| foe(team, *h)) {
        let since = last(parts.iter().map(|p| &p.champions[h].seen), t).unwrap_or(parts[0].t0);
        // (just gone: the next place is still that of the last look)
        if since + 2 * PLACE_MS >= t {
            continue;
        }
        let all = (since, t);
        let p = &mut tables.players[h];
        let dead = p.dead.iter().any(|d| d.0 <= t && d.1.is_none_or(|b| t < b));
        n += 1;
        steps(&mut p.level, all, |l| l + 2);
        steps(&mut p.gold, all, |g| g + 1300);
        let between = |x: Ms| since < x && x <= t;
        p.items.retain(|i| !between(i.0));
        let at = p.items.partition_point(|i| i.0 <= t);
        p.items.insert(at, (t, 0, Some(3031), 1));
        p.minions.retain(|m| !between(*m));
        let at = p.minions.partition_point(|m| *m <= t);
        (0..7).for_each(|_| p.minions.insert(at, t));
        p.cooldowns.retain(|c| !between(c.0));
        let at = p.cooldowns.partition_point(|c| c.0 <= t);
        (0..6).for_each(|k| p.cooldowns.insert(at, (t, k, t + 60_000)));
        for s in parts.iter_mut().filter(|s| s.t0 + SEGMENT_MS > since) {
            let c = &mut s.champions[h];
            let part = (since.max(s.t0), t);
            // (what a part begins with is of its first moment)
            let hp = if since < s.t0 { (s.t0, t) } else { all };
            if dead {
                continue;
            }
            for x in [&mut c.hp, &mut c.mana] {
                steps(x, hp, |v| v / 3);
            }
            steps(&mut c.shield, hp, |v| v + 200);
            let mut v = c.places.rows();
            for (i, p) in v.iter_mut().enumerate() {
                let at = s.t0 + i as Ms * PLACE_MS;
                if at > since + PLACE_MS && at <= t + PLACE_MS {
                    *p = p.map(|x| if x > 7400 { x - 1500 } else { x + 1500 });
                }
            }
            c.places = Places::new(&v);
            let new = |x: Ms| part.0 < x && x <= t;
            c.look = Steps::new(c.look.rows().into_iter().filter(|r| !new(r.0)));
            c.attacks.retain(|a| !new(a.t));
            c.dealt.retain(|a| !new(a.t));
            c.dashes.retain(|a| !new(a.0));
            c.frozen.retain(|a| !new(a.0));
            c.stealth.retain(|a| !new(a.0));
            c.forms.retain(|a| !new(a.0));
            c.control.retain(|a| !new(a.0));
            c.recall.retain(|a| !new(a.0));
            if s.t0 + SEGMENT_MS > t {
                c.recall.push((t - 100, t + 7900, true, false));
                c.control.push((t - 100, t + 900, "stun".into()));
            }
            // (what flies is there for whoever sees that place)
            s.casts.retain(|k| k.by as usize != h || !new(k.t));
        }
    }
    n
}
/// The units and monsters `team` does not see stand elsewhere with another health since.
fn units(team: Team, t: Ms, camps: bool, parts: &mut [Segment]) -> usize {
    let mut seen = BTreeMap::<Who, Ms>::new();
    for u in parts.iter().flat_map(|p| &p.units).filter(|u| u.team != team) {
        let x = seen.entry(u.id).or_insert(u.born);
        *x = (*x).max(last([&u.seen[side(team)]].into_iter(), t).unwrap_or(0));
    }
    let mut n = 0;
    for s in parts {
        let end = s.t0 + SEGMENT_MS;
        for u in s.units.iter_mut().filter(|u| u.team != team && u.born <= t && u.gone.is_none_or(|g| t < g)) {
            let since = seen[&u.id];
            if since + 2 * PLACE_MS >= t || end <= since {
                continue;
            }
            n += usize::from(end > t);
            if camps {
                // killed there, by somebody nobody saw
                if u.team == Team::Neutral {
                    (u.gone, u.killer) = (Some(since + 100), Some(if team == Team::Blue { 6 } else { 1 }));
                }
                continue;
            }
            let hp = if since < s.t0 { (s.t0.max(u.born), t) } else { (since, t) };
            steps(&mut u.hp, hp, |v| v / 3);
            let to = u.legs.last().and_then(|l| l.path.last()).map_or([5000; 2], |p| p.map(|x| if x > 7400 { x - 1500 } else { x + 1500 }));
            u.legs.retain(|l| l.t <= since);
            u.legs.push(Leg { t: since + 1, speed: 0, path: vec![to], dash: false });
            let (from, slots, windups) = (u.starts.rows(), std::mem::take(&mut u.slots), std::mem::take(&mut u.windups));
            let stay: Vec<usize> = (0..from.len()).filter(|i| from[*i].0 <= since).collect();
            u.starts = Marks::new(stay.iter().map(|i| from[*i]));
            u.slots = stay.iter().filter_map(|i| slots.get(*i).copied()).collect();
            u.windups = stay.iter().filter_map(|i| windups.get(*i).copied()).collect();
        }
    }
    n
}

/// What the page has of a moment with this team's eyes. "all: ...": the same without them, where the page asks for everything by intention.
fn said(r: &Replay, timings: &Timings, team: Team, t: Ms) -> Vec<(&'static str, String)> {
    let at = f64::from(t);
    let eyes = Some(team);
    let all = r.champions(at);
    let mine: Vec<u8> = (0..PLAYERS as u8).filter(|h| !foe(team, *h as usize)).collect();
    let theirs = || (0..PLAYERS as u8).filter(|h| foe(team, *h as usize));
    let each = |f: &dyn Fn(u8) -> String| mine.iter().map(|h| f(*h)).collect::<Vec<_>>().join("\n");
    let index = Index::default();
    let o = ovr_motion::Options { timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: eyes, follow: None, bare: &[] };
    let s = ovr_motion::stage(r, at, &o);
    let there = |id: Who| s.actors.iter().any(|a| a.id == id);
    let units: Vec<UnitNow> = r.units(at).filter(|u| u.seen[side(team)]).collect();
    let numbers = |known: bool| {
        let v = r.hits(at, 1100).iter().filter(|h| [h.by, h.to].iter().any(|w| mine.iter().any(|m| Who::from(*m) == *w)));
        v.filter(|h| !known || there(h.to)).map(|h| (h.t, r.whereabouts(h.to, at))).collect::<Vec<_>>()
    };
    let lines = |known: bool| {
        r.buildings(t)
            .filter_map(|b| b.target)
            .filter_map(|w| all.iter().find(|c| Who::from(c.player) == w))
            .filter(|c| !known || r.seen_by(eyes, c, t))
            .map(|c| c.at)
            .collect::<Vec<_>>()
    };
    // all the page asks for about one player, but for the words the coach wrote before (`Replay::coach`)
    let about = |me: u8| {
        let drawn = (r.own_circle(&all, me, t), r.more_circles(&all, me, t), r.circles(&all, me, t, true), r.circles(&all, me, t, false), r.duel(&all, me, t));
        let words = (r.steady_fight(Some(me), t), r.stretches_until(me, t), r.ultimate(me, t), r.wave(me, at), r.hooks(me, at, &|c| ovr_motion::throws::throws(timings, c), &|_, _| false));
        format!("{drawn:?} {words:?} {:?} {:?} {:?}", r.takes(me, at), r.all_lost(me, t), r.camp_counts(me, t))
    };
    let straight = |p: &Projectile| ovr_motion::straight(r, timings, p).filter(|_| r.helpers().is_some_and(|h| ovr_player::dodge::sound(h, &p.spell)));
    vec![
        ("figures", s.actors.iter().map(|a| format!("{a:?}")).collect::<Vec<_>>().join("\n")),
        ("spells and shots", s.shapes.iter().map(|a| format!("{a:?}")).collect::<Vec<_>>().join("\n")),
        ("small map, bars", format!("{:?}", all.iter().filter(|c| r.seen_by(eyes, c, t)).map(|c| (c.at, c.hp, c.mana, c.dead, c.recall)).collect::<Vec<_>>())),
        ("bodies nobody saw fall (before)", format!("{:?}", all.iter().filter(|c| c.dead && !r.seen_by(eyes, c, t)).map(|c| c.at).collect::<Vec<_>>())),
        ("units", format!("{units:?}")),
        ("darkness", format!("{:?}", r.eyes(at, team))),
        ("side panel", theirs().map(|h| format!("{:?}", r.score_for(eyes, h, t))).collect::<Vec<_>>().join("\n")),
        ("side panel (before)", theirs().map(|h| format!("{:?}", r.score(h, t))).collect::<Vec<_>>().join("\n")),
        (
            "tip of a champion (before)",
            theirs().map(|h| format!("{:?}", all.iter().find(|c| c.player == h).map(|c| (c.hp, c.mana, &c.control, c.recall)))).collect::<Vec<_>>().join("\n"),
        ),
        ("one of the others is followed", theirs().filter_map(|h| r.helped(Some(h))).map(about).collect::<Vec<_>>().join("\n")),
        ("one of the others is followed (before)", theirs().map(about).collect::<Vec<_>>().join("\n")),
        ("damage numbers", format!("{:?}", numbers(true))),
        ("damage numbers (before)", format!("{:?}", numbers(false))),
        ("whom a turret shoots at", format!("{:?}", lines(true))),
        ("whom a turret shoots at (before)", format!("{:?}", lines(false))),
        ("bounce", each(&|me| format!("{:?}", (r.bounce(me, at), r.bounced(me, at), r.bounce_word(me, at))))),
        ("wave", each(&|me| format!("{:?}", r.wave(me, at)))),
        ("hook", each(&|me| format!("{:?}", r.hooks(me, at, &|c| ovr_motion::throws::throws(timings, c), &|_, _| false)))),
        ("last seen", format!("{:?}", r.all_lost(mine[0], t))),
        (
            "key spells",
            all.iter()
                .filter(|c| foe(team, c.player as usize) && !c.dead && c.seen_by_enemy)
                .map(|c| format!("{:?}", r.keys(c.player, t)))
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        ("camps", format!("{:?}", r.camp_counts(mine[0], t))),
        ("own circles", each(&|me| format!("{:?}", (r.own_circle(&all, me, t), r.more_circles(&all, me, t), r.circles(&all, me, t, true))))),
        ("enemy circles", each(&|me| format!("{:?}", r.circles(&all, me, t, false)))),
        ("turret circles", each(&|me| format!("{:?}", r.turret_circles(&all, me, t)))),
        ("free hits", each(&|me| format!("{:?}", r.duel(&all, me, t)))),
        ("fight card", each(&|me| format!("{:?}", r.steady_fight(Some(me), t)))),
        ("go in, back off", each(&|me| format!("{:?}", r.stretches_until(me, t)))),
        ("ultimate", each(&|me| format!("{:?}", r.ultimate(me, t)))),
        ("last hits", each(&|me| format!("{:?}", r.takes(me, at)))),
        ("where to step", each(&|me| format!("{:?}", ovr_motion::step(r, timings, me, at, &|_, _| true)))),
        ("clock of a shot", each(&|me| format!("{:?}", ovr_player::dodge::loose(r, r.made(me), me, at, &straight).map(|x| x.1)))),
    ]
}
/// Where the smart camera stands. It is worked out from the start of the game on, so it needs all parts until then.
fn cameras(r: &Replay, team: Team, t: Ms) -> Vec<(&'static str, String)> {
    let at = |h: u8| ovr_player::aim::Path::of(r, h, Some(team), &Default::default()).map(|p| p.at(r.looked_at(Some(team), h, f64::from(t))));
    let of = |theirs: bool| (0..PLAYERS as u8).filter(|h| foe(team, *h as usize) == theirs).map(|h| format!("{:?}", at(h))).collect::<Vec<_>>().join("\n");
    vec![("camera", of(false)), ("camera on an enemy", of(true))]
}
fn main() {
    let number = |name: &str, usual: usize| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual);
    let (moments, show) = (number("MOMENTS", 40), number("SHOW", 2));
    let mut args = std::env::args().skip(1);
    let timings: Timings = ovr_scene::from_bytes(&std::fs::read(args.next().expect("the timings")).unwrap()).unwrap();
    let files: Vec<String> = args.collect();
    // what: (kind: differ, looked at)
    let mut count = BTreeMap::<&str, BTreeMap<&str, [usize; 3]>>::new();
    for file in &files {
        let g = Game::read(&std::fs::read(file).unwrap());
        let end = g.meta.end.min(1_800_000);
        for i in 0..moments as Ms {
            // (not on a whole second or the border of two parts)
            let t = (60_000 + (end - 60_000) / moments as Ms * i) / PLACE_MS * PLACE_MS + 37;
            let parts = g.around(t);
            let until: Vec<Segment> = g.parts.iter().filter(|p| p.t0 <= t).cloned().collect();
            let mut whole = g.open(&g.tables, &g.purses, &parts, &g.aims);
            for team in [Team::Blue, Team::Red] {
                let others = g.other_aims(team);
                whole.look_with(Some(team));
                let truth = said(&whole, &timings, team, t);
                for kind in ["champions", "units", "camps", "cameras"] {
                    let camera = kind == "cameras";
                    if camera && i % 4 != 0 {
                        continue;
                    }
                    let (mut tables, mut purses, mut other) = (g.tables.clone(), g.purses.clone(), if camera { until.clone() } else { parts.clone() });
                    let n = if camera || kind == "champions" { champions(team, t, &mut tables, &mut other) } else { units(team, t, kind == "camps", &mut other) };
                    if camera || kind == "champions" {
                        purses.of.iter_mut().enumerate().filter(|(h, _)| foe(team, *h)).for_each(|(_, p)| *p = Steps::new(p.rows().into_iter().map(|r| (r.0, r.1 + 700))));
                    }
                    if n == 0 {
                        continue;
                    }
                    let mut new = g.open(&tables, &purses, &other, &others);
                    new.look_with(Some(team));
                    let views;
                    let (truth, new) = if camera {
                        views = cameras(&g.open(&g.tables, &g.purses, &until, &g.aims), team, t);
                        (&views, cameras(&new, team, t))
                    } else {
                        (&truth, said(&new, &timings, team, t))
                    };
                    for ((what, a), (_, b)) in truth.iter().zip(new) {
                        let c = count.entry(what).or_default().entry(kind).or_default();
                        c[1] += 1;
                        c[2] += usize::from(!["", "None", "[]"].contains(&a.as_str()));
                        if *a != b {
                            c[0] += 1;
                            if c[0] <= show {
                                let (x, y) = a.lines().zip(b.lines()).find(|(x, y)| x != y).unwrap_or((a, &b));
                                // (from shortly before the first difference on)
                                let from = x.bytes().zip(y.bytes()).take_while(|(p, q)| p == q).count().saturating_sub(60);
                                let cut = |s: &str| s.chars().skip(from).take(260).collect::<String>();
                                println!(
                                    "{what} / {kind}, {team:?} at {t} in {} ({} and {} lines)\n  true:  {}\n  other: {}",
                                    file.rsplit('/').next().unwrap_or(""),
                                    a.lines().count(),
                                    b.lines().count(),
                                    cut(x),
                                    cut(y)
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    for (what, kinds) in count {
        println!("{what}: {}", kinds.iter().map(|(k, [off, n, some])| format!("{k} {off} of {n} ({some} with something)")).collect::<Vec<_>>().join(", "));
    }
}
