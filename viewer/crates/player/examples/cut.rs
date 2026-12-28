//! Does what the page says know anything from later? A game is cut off at a moment, as if it ended there, and what is said of that moment has to be
//! what the whole game says. cargo run --release -p ovr-player --example cut -- GAME.ovr ...
use ovr_player::format::*;
use ovr_player::aim::{Path, Screen};
use ovr_player::more::Throw;
use ovr_player::Replay;
use std::collections::BTreeMap;

const MOMENTS: u32 = 40;

fn steps(s: &mut Steps, t: Ms) {
    *s = Steps::new(s.rows().into_iter().filter(|r| r.0 <= t));
}
/// How many are left.
fn marks(m: &mut Marks, t: Ms) -> usize {
    let v: Vec<_> = m.rows().into_iter().filter(|r| r.0 <= t).collect();
    *m = Marks::new(v.iter().copied());
    v.len()
}
/// What has begun; when it ends is not known.
fn spans<X>(v: &mut Vec<X>, t: Ms, of: impl Fn(&mut X) -> (Ms, &mut Ms)) {
    v.retain_mut(|x| of(x).0 <= t);
    for x in v {
        let end = of(x).1;
        if *end > t {
            *end = t + SEGMENT_MS;
        }
    }
}
fn later(x: &mut Option<Ms>, t: Ms) {
    *x = x.filter(|x| *x <= t);
}
fn segment(s: &mut Segment, t: Ms) {
    for c in &mut s.champions {
        let mut places = c.places.rows();
        let last = ((t - s.t0) / PLACE_MS) as usize;
        if let Some(at) = places.get(last).copied() {
            places[last..].fill(at);
        }
        c.places = Places::new(&places);
        c.jumps.retain(|j| *j as usize <= last);
        [&mut c.hp, &mut c.hp_max, &mut c.mana, &mut c.mana_max, &mut c.shield, &mut c.look, &mut c.attack_speed].into_iter().for_each(|x| steps(x, t));
        spans(&mut c.seen, t, |x| (x.0, &mut x.1));
        spans(&mut c.control, t, |x| (x.0, &mut x.1));
        spans(&mut c.recall, t, |x| (x.0, &mut x.1));
        spans(&mut c.dashes, t, |x| (x.0, &mut x.1));
        spans(&mut c.frozen, t, |x| (x.0, &mut x.1));
        spans(&mut c.stealth, t, |x| (x.0, &mut x.1));
        spans(&mut c.forms, t, |x| (x.0, &mut x.1));
        c.attacks.retain(|a| a.t <= t);
        c.attacks.iter_mut().for_each(|a| [&mut a.fired, &mut a.hit, &mut a.stopped].into_iter().for_each(|x| later(x, t)));
        c.dealt.retain(|d| d.t <= t);
    }
    s.units.retain(|u| u.born <= t);
    for u in &mut s.units {
        if u.gone.is_some_and(|g| g > t) {
            (u.gone, u.killer) = (None, None);
        }
        // (never empty)
        let n = u.legs.partition_point(|l| l.t <= t).max(1);
        u.legs.truncate(n);
        steps(&mut u.hp, t);
        steps(&mut u.hp_max, t);
        marks(&mut u.strikes, t);
        let n = marks(&mut u.starts, t);
        u.slots.truncate(n);
        u.windups.truncate(n);
        u.seen.iter_mut().for_each(|v| spans(v, t, |x| (x.0, &mut x.1)));
    }
    s.projectiles.retain(|p| p.t <= t);
    s.projectiles.iter_mut().for_each(|p| later(&mut p.end, t));
    s.casts.retain(|c| c.t <= t);
    s.casts.iter_mut().for_each(|c| later(&mut c.until, t));
    s.pings.retain(|p| p.t <= t);
}
/// A note is there once its story is over.
fn words(c: &mut Coach, t: Ms) {
    c.moments.retain(|m| m.t1 <= t);
    spans(&mut c.plan, t, |a| (a.t, &mut a.t1));
    spans(&mut c.draws, t, |d| (d.t, &mut d.t1));
}
/// `all`: of the whole game, as these go by the place of a word among all of them.
fn ranks(r: &mut Ranks, all: &[Section], t: Ms) {
    let pov = all.iter().find_map(|s| if let Section::Meta(m) = s { m.pov } else { None });
    let whole = |p: u8| {
        all.iter().find_map(|s| match s {
            Section::Coach(c) if pov == Some(p) => Some(c),
            Section::Spoken(s) => s.of.iter().find(|n| n.player == p).map(|n| &n.coach),
            _ => None,
        })
    };
    for x in &mut r.of {
        let Some(c) = whole(x.player) else { continue };
        x.moments = x.moments.iter().zip(&c.moments).filter(|(_, m)| m.t1 <= t).map(|x| *x.0).collect();
        x.draws = x.draws.iter().zip(&c.draws).filter(|(_, d)| d.t <= t).map(|x| *x.0).collect();
        x.plans.iter_mut().for_each(|p| spans(p, t, |a| (a.t, &mut a.t1)));
    }
}
/// None: all of it is later. What can be counted down to stays: who is dead comes back, a spell or a camp too.
fn cut(s: &Section, t: Ms) -> Option<Vec<u8>> {
    let mut f = vec![];
    match s.clone() {
        Section::Helpers(mut h) => {
            h.reach.iter_mut().for_each(|x| steps(x, t));
            h.spans.retain(|s| s.t <= t);
            h.spans.iter_mut().filter(|s| s.t1 > t).for_each(|s| (s.t1, s.mark) = (t + SEGMENT_MS, Mark::None));
            f = with_helpers(f, &h);
        }
        Section::Fights(mut x) => {
            x.list.retain(|c| c.t <= t);
            x.list.iter_mut().filter(|c| c.t1 > t).for_each(|c| c.t1 = t + SEGMENT_MS);
            f = with_fights(f, &x);
        }
        Section::Bounces(mut b) => {
            b.shots.retain(|s| s.t <= t);
            b.shots.iter_mut().filter(|s| s.then.as_ref().is_some_and(|x| x.hit > t)).for_each(|s| (s.then, s.damage) = (None, None));
            b.missed.retain(|m| m.2 <= t);
            spans(&mut b.apart, t, |x| (x.1, &mut x.2));
            f = with_bounces(f, &b);
        }
        Section::Ranges(mut r) => {
            r.from.iter_mut().chain(&mut r.body).for_each(|x| steps(x, t));
            r.marked.retain(|m| m.t <= t);
            f = with_ranges(f, &r);
        }
        // (two numbers of the game's files)
        Section::Soldiers(x) => f = with_soldiers(f, &x),
        Section::Rest(mut x) => {
            x.cards.retain(|c| c.1.t <= t);
            x.cards.iter_mut().filter(|c| c.1.t1 > t).for_each(|c| c.1.t1 = t + SEGMENT_MS);
            x.strips.retain(|s| s.1.t <= t);
            x.strips.iter_mut().filter(|s| s.1.t1 > t).for_each(|s| (s.1.t1, s.1.mark) = (t + SEGMENT_MS, Mark::None));
            f = with_rest(f, &x);
        }
        Section::Spoken(mut x) => {
            x.of.iter_mut().for_each(|n| words(&mut n.coach, t));
            f = with_spoken(f, &x);
        }
        Section::Aims(mut x) => {
            for a in &mut x.of {
                [&mut a.x, &mut a.y, &mut a.as_was, &mut a.hold, &mut a.rest].into_iter().for_each(|s| steps(s, t));
                a.show.retain(|s| s.0 <= t);
                a.away.retain(|s| s.0 <= t);
            }
            f = with_aims(f, &x);
        }
        Section::Told(mut x) => {
            for o in &mut x.free {
                spans(&mut o.open, t, |x| (x.t, &mut x.t1));
                o.went.retain(|w| w.t <= t);
            }
            x.ultimates.retain(|u| u.t <= t);
            f = with_told(f, &x);
        }
        _ => return None,
    }
    Some(f)
}
pub fn until(all: &[Section], t: Ms) -> Vec<u8> {
    let (mut meta, mut tables, mut shown, mut coach, mut parts, mut more) = (Meta::default(), Tables::default(), None, None, vec![], vec![]);
    for s in all {
        match s.clone() {
            // (of the last second nothing is said of the wave)
            Section::Meta(m) => meta = Meta { end: t + 1000, winner: None, ..m },
            Section::Tables(mut x) => {
                for p in &mut x.players {
                    steps(&mut p.level, t);
                    steps(&mut p.gold, t);
                    p.items.retain(|i| i.0 <= t);
                    p.dead.retain(|d| d.0 <= t);
                    p.minions.retain(|m| *m <= t);
                    p.monsters.retain(|m| m.0 <= t);
                    p.cooldowns.retain(|c| c.0 <= t);
                }
                for b in &mut x.buildings {
                    steps(&mut b.hp, t);
                    b.standing.retain(|s| s.0 <= t);
                    b.target.retain(|s| s.0 <= t);
                    marks(&mut b.strikes, t);
                    let n = marks(&mut b.starts, t);
                    b.windups.truncate(n);
                }
                x.events.retain(|e| e.t <= t);
                tables = x;
            }
            Section::Shown(mut x) => {
                x.gold.iter_mut().for_each(|g| g.retain(|g| g.t <= t));
                x.hits.retain(|h| h.t <= t);
                x.ranks.iter_mut().for_each(|r| r.retain(|r| r.0 <= t));
                x.camps.retain(|c| c.up <= t);
                x.camps.iter_mut().filter(|c| c.cleared.is_none_or(|x| x > t)).for_each(|c| (c.cleared, c.next) = (None, None));
                shown = Some(x);
            }
            Section::Coach(mut x) => {
                words(&mut x, t);
                coach = Some(x);
            }
            Section::Segment(mut x) if x.t0 <= t => {
                segment(&mut x, t);
                parts.push(x);
            }
            Section::Ranks(mut x) => {
                ranks(&mut x, all, t);
                more.push(with_ranks(vec![], &x));
            }
            Section::Purses(mut x) => {
                x.of.iter_mut().for_each(|p| steps(p, t));
                more.push(with_purses(vec![], &x));
            }
            s => more.extend(cut(&s, t)),
        }
    }
    let mut f = write(&meta, &tables, coach.as_ref(), shown.as_ref(), &parts);
    more.into_iter().for_each(|m| f.extend(m));
    f
}
/// What to do now, the note and the drawings.
fn coach(r: &Replay, me: u8, t: Ms) -> [String; 3] {
    let you = Some(me);
    [
        format!("{:?}", r.advice(you, t).map(|a| Advice { t1: 0, ..a.clone() })),
        format!("{:?}", r.note_at(you, t, None, |_| true).map(|i| &r.coach(you).moments[i])),
        format!("{:?}", r.draws(you, t).map(|d| Draw { t1: 0, ..d.clone() }).collect::<Vec<_>>()),
    ]
}
fn said(r: &mut Replay, views: &[Option<Path>], me: u8, t: Ms) -> Vec<(&'static str, String)> {
    let at = f64::from(t);
    let ranks: Vec<String> = (0..RANKS.len() as u8)
        .map(|rank| {
            r.only_for(Some(rank));
            coach(r, me, t).join(" ")
        })
        .collect();
    r.only_for(None);
    let [now, note, draws] = coach(r, me, t);
    let all = r.champions(at);
    let you = Some(me);
    let open: Vec<_> = r.notes_in_order(you).into_iter().filter(|i| r.note_open(you, t, *i, None, false)).map(|i| &r.coach(you).moments[i]).collect();
    vec![
        ("now", now),
        ("note", note),
        ("notes to read", format!("{open:?}")),
        ("draws", draws),
        ("ranks", ranks.join(" / ")),
        ("bounce", format!("{:?}", r.bounce(me, at))),
        ("wave", format!("{:?}", r.wave(me, at))),
        ("hook", format!("{:?}", r.hooks(me, at, &|_| (0..3).map(|slot| Throw { slot, range: 1100., half: 70., walls: false }).collect(), &|_, _| false))),
        ("strip", format!("{:?}", r.stretches_until(me, t))),
        ("lane", format!("{:?}", r.lane(me, t))),
        ("lost", format!("{:?}", r.all_lost(me, t))),
        ("keys", format!("{:?}", ovr_player::more::foes(me).map(|p| r.keys(p, t)).collect::<Vec<_>>())),
        ("camps", format!("{:?}", r.camp_counts(me, t))),
        ("circles", format!("{:?}", (r.own_circle(&all, me, t), r.more_circles(&all, me, t), r.circles(&all, me, t, false), r.circles(&all, me, t, true)))),
        ("turrets", format!("{:?}", r.turret_circles(&all, me, t))),
        ("duel", format!("{:?}", r.duel(&all, me, t))),
        ("fight", format!("{:?}", r.fight_card(Some(me), t).ok().flatten().map(|f| Fight { t1: 0, ..f }))),
        ("camera", format!("{:?}", views[usize::from(me)].as_ref().map(|v| v.at(at).map(|x| x.round())))),
        ("ultimate", format!("{:?}", r.ultimate(me, t))),
    ]
}
/// How two answers differ: None: in a word, a player, a colour, or whether it is there at all; else by how much at most (brightness, places).
fn apart(a: &str, b: &str) -> Option<[f64; 2]> {
    let words = |s: &str| s.split(|c: char| " ,()[]{}".contains(c)).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
    let (a, b) = (words(a), words(b));
    if a.len() != b.len() {
        return None;
    }
    let (mut most, mut field) = ([0f64; 2], "");
    for (x, y) in a.iter().zip(&b) {
        if x.ends_with(':') {
            field = x;
        }
        if x == y {
            continue;
        }
        let far = (x.parse::<f64>().ok()? - y.parse::<f64>().ok()?).abs();
        match field {
            "shown:" | "inside:" | "worth:" => most[0] = most[0].max(far),
            "at:" | "from:" | "to:" => most[1] = most[1].max(far),
            _ => return None,
        }
    }
    Some(most)
}
/// Between two samples of the places a champion is drawn half way to the next one: up to 0.1 s ahead, on purpose. With `--between` such moments are
/// looked at too, and counted by themselves.
fn main() {
    let between = std::env::args().any(|a| a == "--between");
    let mut count = BTreeMap::<(bool, &str), ([usize; 4], [f64; 2])>::new();
    for file in std::env::args().skip(1).filter(|a| a != "--between") {
        let bytes = std::fs::read(&file).unwrap();
        let (mut reader, mut all) = (Reader::default(), vec![]);
        reader.push(&bytes);
        while let Ok(Some(s)) = reader.next() {
            all.push(s);
        }
        let open = |b: &[u8]| {
            let mut r = Replay::default();
            r.push(b).unwrap();
            r
        };
        let views = |r: &Replay| [None, Some(Team::Blue), Some(Team::Red)].into_iter().flat_map(|eyes| (0..PLAYERS as u8).map(move |p| Path::of(r, p, eyes, &Screen::default()))).collect::<Vec<_>>();
        let mut whole = open(&bytes);
        let ways = views(&whole);
        // (not on a whole second or the border of two segments)
        // (a remake can be over before 90 s)
        let end = whole.end().min(900_000);
        let from = 90_000.min(end / 2);
        let even = (0..MOMENTS).map(|i| (from + (end - from) / MOMENTS * i) / PLACE_MS * PLACE_MS + 300);
        // a bounce is seldom on offer: look for some
        let hers: Vec<u8> = whole.bounces().iter().flat_map(|b| &b.of).map(|o| o.0).collect();
        let offered = (900..9000).map(|i| i * PLACE_MS).filter(|t| hers.iter().any(|h| whole.bounce(*h, f64::from(*t)).is_some()));
        // and a free hit lasts for less than half a second
        let free: Vec<(Ms, Ms)> = whole.said().iter().flat_map(|t| &t.free).flat_map(|o| &o.open).map(|o| (o.t, (o.t + o.t1) / 2)).collect();
        let free = free.iter().step_by((free.len() / MOMENTS as usize).max(1)).map(|(from, t)| {
            if between {
                *t
            } else {
                (t / PLACE_MS * PLACE_MS).max(from.next_multiple_of(PLACE_MS))
            }
        });
        let times: Vec<Ms> = even.chain(offered.step_by(7).take(MOMENTS as usize)).chain(free).collect();
        for t in times {
            let mut then = open(&until(&all, t));
            let then_ways = views(&then);
            for me in 0..PLAYERS as u8 {
                for ((what, a), (_, b)) in said(&mut whole, &ways, me, t).into_iter().zip(said(&mut then, &then_ways, me, t)) {
                    let on = t % PLACE_MS == 0;
                    let (c, most) = count.entry((on, what)).or_default();
                    c[1] += 1;
                    c[2] += usize::from(!["None", "[]"].contains(&a.as_str()));
                    if a != b {
                        c[0] += 1;
                        let far = apart(&a, &b);
                        c[3] += usize::from(far.is_none());
                        *most = far.map_or(*most, |f| [most[0].max(f[0]), most[1].max(f[1])]);
                        if c[0] <= 3 && on || far.is_none() && c[3] <= 3 {
                            println!("{what}, player {me} at {t} in {}\n  whole: {a:.600}\n  then:  {b:.600}", file.rsplit('/').next().unwrap_or(""));
                        }
                    }
                }
            }
        }
    }
    for ((on, what), ([off, n, some, kind], [bright, place])) in &count {
        let when = if *on { "on a sample" } else { "between two" };
        println!(
            "{when}: {what}: {off} of {n} moments differ, {some} with something to say; {kind} in more than numbers, else brightness by up to {bright:.3}, places by up to {place:.1}"
        );
    }
}
