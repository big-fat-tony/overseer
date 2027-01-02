//! Files that are not as they should be: cut off, a remake, without a player, without minions, without a section. Asks everything the page asks, for
//! everybody, and says where it falls over. cargo run --release -p ovr-motion --example odd -- TIMINGS.ova GAME.ovr ...
use ovr_motion::{stage, throws::throws, Options};
use ovr_player::format::*;
use ovr_player::{calm, dodge, farm, Replay};
use ovr_scene::{from_bytes, Index, Timings};
use std::panic::{catch_unwind, AssertUnwindSafe};

fn write_again(all: &[Section]) -> Vec<u8> {
    let (mut meta, mut tables, mut coach, mut shown, mut parts) = (Meta::default(), Tables::default(), None, None, vec![]);
    for s in all.iter().cloned() {
        match s {
            Section::Meta(m) => meta = m,
            Section::Tables(t) => tables = t,
            Section::Coach(c) => coach = Some(c),
            Section::Shown(s) => shown = Some(s),
            Section::Segment(s) => parts.push(s),
            _ => {}
        }
    }
    let mut f = write(&meta, &tables, coach.as_ref(), shown.as_ref(), &parts);
    for s in all {
        f = match s {
            Section::Helpers(h) => with_helpers(f, h),
            Section::Followed(x) => with_followed(f, std::slice::from_ref(x)),
            Section::Fights(x) => with_fights(f, x),
            Section::Bounces(x) => with_bounces(f, x),
            Section::Ranges(x) => with_ranges(f, x),
            Section::Soldiers(x) => with_soldiers(f, x),
            Section::Told(x) => with_told(f, x),
            Section::Rest(x) => with_rest(f, x),
            Section::Spoken(x) => with_spoken(f, x),
            Section::Purses(x) => with_purses(f, x),
            Section::Stats(x) => with_stats(f, x),
            Section::MoreStats(x) => with_more_stats(f, x),
            Section::Gear(x) => with_gear(f, x),
            Section::Heights(x) => with_heights(f, x),
            Section::FastWays(x) => with_fast_ways(f, x),
            Section::Breakdown(x) => with_breakdown(f, x),
            Section::Inputs(x) => with_inputs(f, x),
            Section::Ranks(x) => with_ranks(f, x),
            _ => f,
        };
    }
    f
}
/// Everything at some moments.
fn ask(file: &[u8], timings: &Timings, every: usize) -> String {
    let mut r = Replay::default();
    let pushed = r.push(file).and_then(|_| r.finish());
    let index = Index::default();
    let o = Options { timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
    let mut bad = std::collections::BTreeMap::<String, (usize, usize)>::new();
    let mut took = std::collections::BTreeMap::<String, (f64, usize, f64)>::new();
    let end = r.end().max(60_000) as usize + 3000;
    for t in (0..end).step_by(every) {
        let mut one = |what: &str, f: &dyn Fn()| {
            let began = std::time::Instant::now();
            let fell = catch_unwind(AssertUnwindSafe(f)).is_err();
            let ms = began.elapsed().as_secs_f64() * 1000.;
            let x = took.entry(what.into()).or_default();
            (x.0, x.1, x.2) = (x.0 + ms, x.1 + 1, x.2.max(ms));
            if fell {
                bad.entry(what.into()).or_insert((t, 0)).1 += 1;
            }
        };
        let (at, ms) = (t as f64, t as Ms);
        one("picture", &|| drop(stage(&r, at, &o)));
        for me in 0..10u8 {
            one("ranges", &|| {
                let all = r.champions(at);
                calm::busy(&all, me);
                let _ = (r.own_circle(&all, me, ms), r.more_circles(&all, me, ms), r.circles(&all, me, ms, true), r.circles(&all, me, ms, false));
                let _ = (r.turret_circles(&all, me, ms), r.duel(&all, me, ms));
            });
            one("wave", &|| {
                let _ = r.wave(me, at);
            });
            one("fight", &|| drop(r.fight(Some(me), ms).map(|f| f.map(|f| (ovr_player::fight::reason(f, ms), ovr_player::fight::times(f, Some(me), &|p| p.to_string()))))));
            one("bounce", &|| {
                let _ = (r.bounce(me, at), r.bounced(me, at), r.bounce_word(me, at));
            });
            one("more", &|| drop((r.hooks(me, at, &|c| throws(timings, c), &|_, _| false), r.all_lost(me, ms), r.keys(me, ms), r.stretches(me), r.camp_counts(me, ms), r.jungler(me, true))));
            one("made", &|| {
                if let Some(h) = r.made(me) {
                    drop((farm::next(&h.farm, at), farm::tally(&h.farm, at), dodge::at(h, at).count()));
                }
            });
        }
    }
    let said = bad.iter().map(|(k, (t, n))| format!("{k}: {n} times, first at {t}")).collect::<Vec<_>>().join("; ");
    if every < 5000 {
        took.iter().for_each(|(k, (sum, n, most))| println!("  {k}: {:.2} ms, at most {most:.1}", sum / *n as f64));
    }
    format!("{}{}", pushed.err().map_or(String::new(), |e| format!("({e}) ")), if said.is_empty() { "fine" } else { &said })
}

fn main() {
    std::panic::set_hook(Box::new(|i| {
        thread_local!(static SAID: std::cell::RefCell<std::collections::HashSet<String>> = Default::default());
        let at = i.location().map_or(String::new(), |l| l.to_string());
        if SAID.with_borrow_mut(|s| s.insert(at.clone())) {
            println!(
                "  falls over at {at}: {}",
                i.payload().downcast_ref::<String>().cloned().or(i.payload().downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
            );
        }
    }));
    let mut args = std::env::args().skip(1);
    let timings: Timings = from_bytes(&std::fs::read(args.next().expect("timings")).unwrap()).unwrap();
    for file in args {
        let bytes = std::fs::read(&file).unwrap();
        let mut reader = Reader::default();
        reader.push(&bytes);
        let mut all = vec![];
        while let Ok(Some(s)) = reader.next() {
            all.push(s);
        }
        let with = |f: &dyn Fn(&mut Section)| {
            let mut all = all.clone();
            all.iter_mut().for_each(f);
            write_again(&all)
        };
        let keep = |f: &dyn Fn(&Section) -> bool| write_again(&all.iter().filter(|s| f(s)).cloned().collect::<Vec<_>>());
        let name = file.rsplit('/').next().unwrap();
        let say = |what: &str, bytes: &[u8]| println!("{name} {what}: {}", ask(bytes, &timings, 7300));
        println!("{name} as it is: {}", ask(&bytes, &timings, 3100));
        for k in [1, 5, 9] {
            say(&format!("cut after {k}0 %"), &bytes[..bytes.len() * k / 10]);
        }
        let first = write_again(
            &all.iter()
                .filter(|s| !matches!(s, Section::Segment(x) if x.t0 >= 60_000))
                .cloned()
                .map(|s| match s {
                    Section::Meta(m) => Section::Meta(Meta { end: 60_000, ..m }),
                    s => s,
                })
                .collect::<Vec<_>>(),
        );
        say("ends after 60 s", &first);
        say(
            "nobody's",
            &with(&|s| match s {
                Section::Meta(m) => m.pov = None,
                Section::Helpers(h) => h.me = None,
                Section::Fights(f) => f.me = None,
                _ => {}
            }),
        );
        say(
            "no units",
            &with(&|s| {
                if let Section::Segment(x) = s {
                    x.units.clear()
                }
            }),
        );
        say(
            "no buildings",
            &with(&|s| {
                if let Section::Tables(x) = s {
                    x.buildings.clear()
                }
            }),
        );
        say(
            "five players",
            &with(&|s| match s {
                Section::Meta(m) => m.players.truncate(5),
                Section::Tables(t) => t.players.truncate(5),
                Section::Segment(x) => x.champions.truncate(5),
                _ => {}
            }),
        );
        say("nothing worked out", &keep(&|s| matches!(s, Section::Meta(_) | Section::Tables(_) | Section::Segment(_))));
        say("no tables", &keep(&|s| !matches!(s, Section::Tables(_))));
        say("a hole", &keep(&|s| !matches!(s, Section::Segment(x) if (300_000..420_000).contains(&x.t0))));
    }
}
