//! Does what the page says know anything from later? A game is cut off at a moment, as if it ended there, and what is said of that moment has to be
//! what the whole game says. cargo run --release -p ovr-player --example cut -- GAME.ovr ...
use ovr_player::aim::{Path, Screen};
use ovr_player::format::*;
use ovr_player::more::Throw;
use ovr_player::wave::Lanes;
use ovr_player::Replay;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::mem::take;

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
    for p in &mut s.projectiles {
        // (that it still flies is known: the end is only put off)
        p.end = p.end.map(|e| if e > t { t + SEGMENT_MS } else { e });
    }
    s.casts.retain(|c| c.t <= t);
    for c in &mut s.casts {
        // (what is broken off later is not broken off yet)
        c.stopped &= c.until.is_none_or(|u| u <= t);
        later(&mut c.until, t);
    }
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
fn cut(s: &Section, t: Ms) -> Option<Section> {
    Some(match s.clone() {
        Section::Helpers(mut h) => {
            h.reach.iter_mut().for_each(|x| steps(x, t));
            h.spans.retain(|s| s.t <= t);
            h.spans.iter_mut().filter(|s| s.t1 > t).for_each(|s| (s.t1, s.mark) = (t + SEGMENT_MS, Mark::None));
            Section::Helpers(h)
        }
        Section::Fights(mut x) => {
            x.list.retain(|c| c.t <= t);
            x.list.iter_mut().filter(|c| c.t1 > t).for_each(|c| c.t1 = t + SEGMENT_MS);
            Section::Fights(x)
        }
        Section::Breakdown(mut b) => {
            b.moments.retain(|m| m.t <= t);
            Section::Breakdown(b)
        }
        Section::Assumed(mut x) => {
            x.of.iter_mut().for_each(|(_, v)| spans(v, t, |a| (a.t, &mut a.t1)));
            Section::Assumed(x)
        }
        Section::Lasting(mut x) => {
            x.on.iter_mut().for_each(|v| spans(v, t, |e| (e.t, &mut e.t1)));
            Section::Lasting(x)
        }
        Section::Gear(mut x) => {
            for v in &mut x.on {
                v.retain(|e| e.t <= t);
                v.iter_mut().filter(|e| e.t + e.lasts > t).for_each(|e| e.lasts = t - e.t + SEGMENT_MS);
                v.iter_mut().for_each(|e| e.counts.retain(|c| e.t + c.0 <= t));
            }
            x.uses.retain(|u| u.t <= t);
            x.size.iter_mut().for_each(|s| steps(s, t));
            Section::Gear(x)
        }
        Section::FastWays(mut x) => {
            x.of.iter_mut().for_each(|v| v.retain(|a| *a <= t));
            Section::FastWays(x)
        }
        Section::Heights(mut x) => {
            x.of.iter_mut().for_each(|v| v.retain(|f| f.t <= t));
            Section::Heights(x)
        }
        Section::Structures(mut x) => {
            for b in &mut x.nexuses {
                steps(&mut b.hp, t);
                b.standing.retain(|s| s.0 <= t);
            }
            x.open.iter_mut().for_each(|o| o.1.retain(|o| o.0 <= t));
            Section::Structures(x)
        }
        Section::Stats(mut x) => {
            [&mut x.ability_power, &mut x.attack_base, &mut x.attack_bonus, &mut x.armor, &mut x.magic_resist, &mut x.haste, &mut x.lethality, &mut x.crit_chance].into_iter().flatten().for_each(|s| steps(s, t));
            Section::Stats(x)
        }
        Section::MoreStats(mut x) => {
            [&mut x.crit_damage, &mut x.attack_speed, &mut x.attack_times].into_iter().flatten().for_each(|s| steps(s, t));
            Section::MoreStats(x)
        }
        Section::Own(mut x) => {
            spans(&mut x.on, t, |e| (e.t, &mut e.t1));
            x.on.iter_mut().for_each(|e| e.said.retain(|s| s.t <= t));
            steps(&mut x.xp, t);
            Section::Own(x)
        }
        Section::Orders(mut x) => {
            let mut at = 0;
            x.to.retain(|o| {
                at += o.0;
                at <= t
            });
            Section::Orders(x)
        }
        // (bytes for another program; fog_check of the coach holds them against those of a game cut off)
        Section::Inputs(x) => Section::Inputs(x),
        Section::Bounces(mut b) => {
            b.shots.retain(|s| s.t <= t);
            b.shots.iter_mut().filter(|s| s.then.as_ref().is_some_and(|x| x.hit > t)).for_each(|s| (s.then, s.damage) = (None, None));
            b.missed.retain(|m| m.2 <= t);
            spans(&mut b.apart, t, |x| (x.1, &mut x.2));
            Section::Bounces(b)
        }
        Section::Ranges(mut r) => {
            r.from.iter_mut().chain(&mut r.body).for_each(|x| steps(x, t));
            r.marked.retain(|m| m.t <= t);
            Section::Ranges(r)
        }
        // (two numbers of the game's files)
        Section::Soldiers(x) => Section::Soldiers(x),
        Section::Rest(mut x) => {
            x.cards.retain(|c| c.1.t <= t);
            x.cards.iter_mut().filter(|c| c.1.t1 > t).for_each(|c| c.1.t1 = t + SEGMENT_MS);
            x.strips.retain(|s| s.1.t <= t);
            x.strips.iter_mut().filter(|s| s.1.t1 > t).for_each(|s| (s.1.t1, s.1.mark) = (t + SEGMENT_MS, Mark::None));
            Section::Rest(x)
        }
        Section::Spoken(mut x) => {
            x.of.iter_mut().for_each(|n| words(&mut n.coach, t));
            Section::Spoken(x)
        }
        Section::Aims(mut x) => {
            for a in &mut x.of {
                [&mut a.x, &mut a.y, &mut a.as_was, &mut a.hold, &mut a.rest].into_iter().for_each(|s| steps(s, t));
                a.show.retain(|s| s.0 <= t);
                a.away.retain(|s| s.0 <= t);
            }
            Section::Aims(x)
        }
        Section::Told(mut x) => {
            for o in &mut x.free {
                spans(&mut o.open, t, |x| (x.t, &mut x.t1));
                o.went.retain(|w| w.t <= t);
            }
            x.ultimates.retain(|u| u.t <= t);
            Section::Told(x)
        }
        _ => return None,
    })
}
/// What there is of a game that ends at `t`, but for the segments.
fn left(all: &[Section], t: Ms) -> [Vec<Section>; 2] {
    let (mut meta, mut tables, mut shown, mut coach, mut more) = (Meta::default(), Tables::default(), None, None, vec![]);
    for s in all.iter().filter(|s| !matches!(s, Section::Segment(_))) {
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
            Section::Ranks(mut x) => {
                ranks(&mut x, all, t);
                more.push(Section::Ranks(x));
            }
            Section::Purses(mut x) => {
                x.of.iter_mut().for_each(|p| steps(p, t));
                more.push(Section::Purses(x));
            }
            s => more.extend(cut(&s, t)),
        }
    }
    let first = [Some(Section::Meta(meta)), Some(Section::Tables(tables)), coach.map(Section::Coach), shown.map(Section::Shown)];
    [first.into_iter().flatten().collect(), more]
}
/// The file of a game that ends at `t`.
pub fn until(all: &[Section], t: Ms) -> Vec<u8> {
    let [first, more] = left(all, t);
    let parts = segments(all).filter(|x| x.t0 <= t).map(|x| {
        let mut x = x.clone();
        segment(&mut x, t);
        Section::Segment(x)
    });
    first.into_iter().chain(parts).chain(more).fold(vec![], |f, s| with(f, &s))
}
/// That game opened, without writing it and reading it again.
#[allow(dead_code)] // (this file is also a module of others)
pub fn game(all: &[Section], t: Ms) -> Replay {
    ends(&Replay::default(), all, &vec![Ms::MAX; segments(all).count()], t)
}
fn segments(all: &[Section]) -> impl Iterator<Item = &Segment> {
    all.iter().filter_map(|s| if let Section::Segment(s) = s { Some(s) } else { None })
}
/// From which of these times on (in order) cutting a segment there leaves it as it is.
fn settled(s: &Segment, times: &[Ms]) -> Ms {
    let same = |t: &Ms| {
        let mut x = s.clone();
        segment(&mut x, *t);
        x == *s
    };
    // (what lies before a time lies before every later one)
    times.get(times.partition_point(|t| *t < s.t0 || !same(t))).copied().unwrap_or(Ms::MAX)
}
/// The game that ends at `t`, as `until` has it, without a file in between. `settled`: of every segment.
fn ends(r: &Replay, all: &[Section], settled: &[Ms], t: Ms) -> Replay {
    let (mut then, [first, more]) = (Replay::default(), left(all, t));
    first.into_iter().for_each(|s| then.take(s));
    for (x, from) in segments(all).zip(settled).filter(|x| x.0.t0 <= t) {
        if t >= *from {
            then.share(r, x.t0);
        } else {
            let mut x = x.clone();
            segment(&mut x, t);
            then.take(Section::Segment(x));
        }
    }
    more.into_iter().for_each(|s| then.take(s));
    then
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
/// What is left is compared where the game itself says it: else it goes by how long others of that name lasted, which a shorter game knows less of.
fn own_bar(r: &Replay, me: u8, t: Ms) -> String {
    let own = r.own(None, me, t);
    let told = |name: &str, since: Ms| own.iter().flat_map(|b| &b.effects).any(|e| e.name == name && e.since == since && e.said.is_some());
    let mut on = r.on_bar(None, me, t);
    on.iter_mut().filter(|o| !told(&o.words, o.since)).for_each(|o| o.left = None);
    on.sort_by(|a, b| (&a.words, a.since, a.by).cmp(&(&b.words, b.since, b.by)));
    if own.is_none() && on.is_empty() {
        return "[]".into();
    }
    format!("{own:?} {on:?}")
}
fn said(r: &mut Replay, views: &[Option<Path>], wave: String, me: u8, t: Ms) -> Vec<(&'static str, String)> {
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
        ("wave", wave),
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
        (
            "camera, a team's eyes",
            format!(
                "{:?}",
                views.iter().skip(usize::from(me) + PLAYERS).step_by(PLAYERS).map(|v| Some(v.as_ref()?.at(at).map(|x| x.round()))).collect::<Vec<_>>()
            ),
        ),
        ("count on", format!("{:?}", r.assume_words(you, t))),
        ("the inhibitors and the nexuses", format!("{:?}", r.structures(t).map(|b| (b.standing, b.hp, r.is_open(b.building.id, t))).collect::<Vec<_>>())),
        ("what lasts", format!("{:?}", r.lasting(None, me, t))),
        ("own bar", own_bar(r, me, t)),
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
/// Differ, looked at, with something to say, differ in more than numbers; brightness and places at most.
type Count = ([usize; 4], [f64; 2]);
/// What came of one game, or of some.
#[derive(Default)]
pub struct Sum {
    /// By (on a sample, what).
    count: BTreeMap<(bool, &'static str), Count>,
    /// The first ones that differ: which one of its kind it is, and of those in more than numbers.
    first: Vec<First>,
}
struct First {
    of: (bool, &'static str),
    nth: usize,
    /// None: only in numbers.
    kind: Option<usize>,
    text: String,
}
impl First {
    fn told(&self) -> bool {
        self.nth <= 3 && self.of.0 || self.kind.is_some_and(|k| k <= 3)
    }
}
impl Sum {
    fn put(&mut self, on: bool, held: Held, at: impl Fn() -> String) {
        let of = (on, held.what);
        let (c, most) = self.count.entry(of).or_default();
        c[1] += 1;
        c[2] += usize::from(held.some);
        let Some((a, b)) = held.off else { return };
        c[0] += 1;
        let far = apart(&a, &b);
        c[3] += usize::from(far.is_none());
        *most = far.map_or(*most, |f| [most[0].max(f[0]), most[1].max(f[1])]);
        let mut new = First { of, nth: c[0], kind: far.is_none().then_some(c[3]), text: String::new() };
        if new.told() {
            new.text = format!("{}, {}\n  whole: {a:.600}\n  then:  {b:.600}\n", held.what, at());
            self.first.push(new);
        }
    }
    /// `o` comes after this one.
    pub fn add(&mut self, o: Sum) {
        for mut x in o.first {
            let before = self.count.get(&x.of).map_or([0; 4], |c| c.0);
            (x.nth, x.kind) = (x.nth + before[0], x.kind.map(|k| k + before[3]));
            if x.told() {
                self.first.push(x);
            }
        }
        for (of, (n, far)) in o.count {
            let (c, most) = self.count.entry(of).or_default();
            (0..4).for_each(|i| c[i] += n[i]);
            (0..2).for_each(|i| most[i] = most[i].max(far[i]));
        }
    }
    /// The words, and whether nothing differs.
    pub fn tell(&self) -> (String, bool) {
        let mut s: String = self.first.iter().map(|x| x.text.as_str()).collect();
        for ((on, what), ([off, n, some, kind], [bright, place])) in &self.count {
            let when = if *on { "on a sample" } else { "between two" };
            s += &format!(
                "{when}: {what}: {off} of {n} moments differ, {some} with something to say; {kind} in more than numbers, else brightness by up to {bright:.3}, places by up to {place:.1}\n"
            );
        }
        (s, self.count.values().all(|c| c.0[0] == 0))
    }
}
/// What was asked, whether the first answer says something, and both where they differ.
struct Held {
    what: &'static str,
    some: bool,
    off: Option<(String, String)>,
}
/// One game: `file` is what `r` was read from.
pub fn one(name: &str, file: &[u8], r: &Replay) -> Sum {
    look(name, file, r, false)
}
/// Between two samples of the places a champion is drawn half way to the next one: up to 0.1 s ahead, on purpose. With `between` such moments are
/// looked at too, and counted by themselves.
fn look(name: &str, file: &[u8], r: &Replay, between: bool) -> Sum {
    let (mut reader, mut all) = (Reader::default(), vec![]);
    reader.push(file);
    while let Ok(Some(s)) = reader.next() {
        all.push(s);
    }
    let views = |r: &Replay| {
        let eyes = [None, Some(Team::Blue), Some(Team::Red)].into_iter();
        eyes.flat_map(|eyes| (0..PLAYERS as u8).map(move |p| Path::of(r, p, eyes, &Screen::default()))).collect::<Vec<_>>()
    };
    let ways = views(r);
    // (not on a whole second or the border of two segments)
    // (a remake can be over before 90 s)
    let end = r.end().min(900_000);
    let from = 90_000.min(end / 2);
    let even = (0..MOMENTS).map(|i| (from + (end - from) / MOMENTS * i) / PLACE_MS * PLACE_MS + 300);
    // a bounce is seldom on offer: look for some
    let hers: Vec<u8> = r.bounces().iter().flat_map(|b| &b.of).map(|o| o.0).collect();
    let offered = (900..9000).map(|i| i * PLACE_MS).filter(|t| hers.iter().any(|h| r.bounce(*h, f64::from(*t)).is_some()));
    // and a free hit lasts for less than half a second
    let free: Vec<(Ms, Ms)> = r.said().iter().flat_map(|t| &t.free).flat_map(|o| &o.open).map(|o| (o.t, (o.t + o.t1) / 2)).collect();
    let free = free.iter().step_by((free.len() / MOMENTS as usize).max(1)).map(|(from, t)| {
        if between {
            *t
        } else {
            (t / PLACE_MS * PLACE_MS).max(from.next_multiple_of(PLACE_MS))
        }
    });
    let times: Vec<Ms> = even.chain(offered.step_by(7).take(MOMENTS as usize)).chain(free).collect();
    let lanes = Lanes::of(r);
    let mut order = times.clone();
    order.sort_unstable();
    let settled: Vec<Ms> = segments(&all).collect::<Vec<_>>().into_par_iter().map(|s| settled(s, &order)).collect();
    // (each piece asks a game of its own, as asking for one rank sets it)
    let answers = times.par_chunks(8).flat_map_iter(|times| {
        let mut whole = Replay::default();
        for s in &all {
            match s {
                Section::Segment(s) => whole.share(r, s.t0),
                s => whole.take(s.clone()),
            }
        }
        let one = |t: &Ms| {
            let mut then = ends(r, &all, &settled, *t);
            let then_ways = views(&then);
            let waves = |l: &Lanes| (0..PLAYERS as u8).map(|me| format!("{:?}", l.wave(me, f64::from(*t)))).collect::<Vec<_>>();
            let (mut wave, mut then_wave) = (waves(&lanes), waves(&Lanes::of(&then)));
            let mut of = |me: u8| {
                let (a, b) = (
                    said(&mut whole, &ways, take(&mut wave[usize::from(me)]), me, *t),
                    said(&mut then, &then_ways, take(&mut then_wave[usize::from(me)]), me, *t),
                );
                let held = |((what, a), (_, b)): ((&'static str, String), (_, String))| Held {
                    what,
                    some: !["None", "[]"].contains(&a.as_str()),
                    off: (a != b).then_some((a, b)),
                };
                a.into_iter().zip(b).map(held).collect::<Vec<_>>()
            };
            (*t, (0..PLAYERS as u8).map(&mut of).collect::<Vec<_>>())
        };
        times.iter().map(one).collect::<Vec<_>>()
    });
    let mut sum = Sum::default();
    for (t, players) in answers.collect::<Vec<_>>() {
        for (me, held) in players.into_iter().enumerate() {
            held.into_iter().for_each(|h| sum.put(t % PLACE_MS == 0, h, || format!("player {me} at {t} in {name}")));
        }
    }
    sum
}
#[allow(dead_code)] // (this file is also a module of others)
fn main() {
    let between = std::env::args().any(|a| a == "--between");
    let files: Vec<String> = std::env::args().skip(1).filter(|a| a != "--between").collect();
    let sums = files.par_iter().map(|path| {
        let (file, mut r) = (std::fs::read(path).unwrap(), Replay::default());
        r.push(&file).unwrap();
        look(path.rsplit('/').next().unwrap_or(""), &file, &r, between)
    });
    let mut all = Sum::default();
    sums.collect::<Vec<_>>().into_iter().for_each(|s| all.add(s));
    print!("{}", all.tell().0);
}
