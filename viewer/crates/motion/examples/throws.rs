//! Which shots does somebody in the way stop? Every spell on Q W E R that flies in a line, thrown at somebody in its reach: how often it hit them with nobody in
//! the way, behind a minion or a teammate, behind a jungle monster, behind a wall.
//! cargo run --release -p ovr-motion --example throws -- TIMINGS.ova TERRAIN.ova GAME.ovr ...   (SHOW=1: each shot a line is drawn for)
use ovr_motion::throws::{lines, throws};
use ovr_player::format::*;
use ovr_player::more::foes;
use ovr_player::Replay;
use ovr_scene::{from_bytes, sight::Cover, Stops, Terrain, Timings};
use std::collections::BTreeMap;

/// The shot goes by them within this, to be one at them.
const AT: f64 = 100.;
const WAYS: [&str; 5] = ["open", "past somebody", "behind somebody", "behind a monster", "behind a wall"];

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let read = |p: &str| std::fs::read(p).expect("a file");
    let show = std::env::var("SHOW").is_ok();
    let timings: Timings = from_bytes(&read(&a[0])).expect("timings");
    let cover = Cover::new(&from_bytes::<Terrain>(&read(&a[1])).expect("a terrain").ground);
    let wall = |a: [f64; 2], b: [f64; 2]| cover.between(a.map(|v| v as f32), b.map(|v| v as f32));
    // (stops, champion, slot) -> per half of the games, per way: hits, thrown
    let mut all = BTreeMap::<(Stops, String, u8, i64, i64), [[[usize; 2]; 5]; 2]>::new();
    for (g, f) in a[2..].iter().enumerate() {
        let mut r = Replay::default();
        r.push(&read(f)).expect("a replay");
        let who: Vec<String> = r.meta().unwrap().players.iter().map(|p| p.champion.to_lowercase()).collect();
        let casts: Vec<Cast> =
            (1..=r.end() / 1000 + 1).flat_map(|s| r.casts(f64::from(s) * 1000. - 1., 1000).cloned().collect::<Vec<_>>()).filter(|c| !c.stopped).collect();
        for c in casts {
            let Some(spells) = timings.of(&who[usize::from(c.by)]) else { continue };
            let root = spells.spell(&c.spell).map(|s| s.root.clone()).filter(|r| !r.is_empty());
            let Some((throw, stops, _)) = lines(&timings, &who[usize::from(c.by)]).into_iter().find(|l| l.0.slot == c.slot && root.as_deref() == Some(l.2))
            else {
                continue;
            };
            let Some(aim) = c.aim.map(|a| a.map(f64::from)) else { continue };
            let from_t = f64::from(c.t + u32::from(c.windup));
            // the one it goes closest by
            let at = foes(c.by)
                .filter_map(|me| {
                    let h = r.in_way(c.by, me, f64::from(c.t.saturating_sub(50)), &throw, &wall)?;
                    let (u, v) = ([aim[0] - h.from[0], aim[1] - h.from[1]], [h.to[0] - h.from[0], h.to[1] - h.from[1]]);
                    let off = (u[0] * v[1] - u[1] * v[0]).abs() / u[0].hypot(u[1]).max(1.);
                    (off <= AT && u[0] * v[0] + u[1] * v[1] > 0.).then_some((v[0].hypot(v[1]), me, h))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, me, h)) = at else { continue };
            let own = |n: &str| spells.spell(n).is_some_and(|s| Some(&s.root) == root.as_ref());
            let hit = r.dealt(c.by, f64::from(c.t), from_t + 1500.).any(|d| d.to == Who::from(me) && d.spell.as_deref().is_some_and(own));
            let way = if h.aside && h.open {
                1
            } else if h.open {
                0
            } else if h.wall {
                4
            } else if h.monster {
                3
            } else {
                2
            };
            let e = &mut all.entry((stops, who[usize::from(c.by)].clone(), c.slot, throw.range as i64, throw.half as i64)).or_default()[g % 2][way];
            *e = [e[0] + usize::from(hit), e[1] + 1];
            if show && throws(&timings, &who[usize::from(c.by)]).iter().any(|t| t.slot == c.slot) {
                println!("SHOW {} {} {} at {me}: {}, {hit}", f.rsplit(['/', '\\']).next().unwrap(), c.t, who[usize::from(c.by)], WAYS[way]);
            }
        }
    }
    let mut sums = BTreeMap::<Stops, [[usize; 2]; 5]>::new();
    for ((stops, who, slot, range, half), n) in &all {
        let both: [[usize; 2]; 5] = std::array::from_fn(|w| std::array::from_fn(|k| n[0][w][k] + n[1][w][k]));
        let s = sums.entry(*stops).or_default();
        (0..5).for_each(|w| (0..2).for_each(|k| s[w][k] += both[w][k]));
        let says = |n: &[[usize; 2]; 5]| (0..5).filter(|w| n[*w][1] > 0).map(|w| format!("{} {}/{}", WAYS[w], n[w][0], n[w][1])).collect::<Vec<_>>().join(", ");
        println!("{stops:?} {who} {} range {range} half {half}: {}   | half B: {}", b"QWER"[usize::from(*slot)] as char, says(&both), says(&n[1]));
    }
    let mut shown = [[0; 2]; 5];
    for (_, n) in all.iter().filter(|x| throws(&timings, &x.0 .1).iter().any(|t| t.slot == x.0 .2)) {
        (0..5).for_each(|w| (0..2).for_each(|k| shown[w][k] += n[0][w][k] + n[1][w][k]));
    }
    println!(
        "SHOWN AS A LINE: {}",
        (0..5)
            .map(|w| format!("{} {} of {} ({:.0} %)", WAYS[w], shown[w][0], shown[w][1], 100. * shown[w][0] as f64 / shown[w][1].max(1) as f64))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let names: Vec<String> = timings
        .characters
        .iter()
        .flat_map(|c| throws(&timings, &c.name).into_iter().map(|t| format!("{} {}", c.name, b"QWER"[usize::from(t.slot)] as char)))
        .collect();
    println!("{}: {}", names.len(), names.join(", "));
    for (s, n) in sums {
        println!(
            "ALL {s:?}: {}",
            (0..5)
                .map(|w| format!("{} {} of {} ({:.0} %)", WAYS[w], n[w][0], n[w][1], 100. * n[w][0] as f64 / n[w][1].max(1) as f64))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
}
