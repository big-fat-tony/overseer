//! What the effects of one moment cost before the graphics card gets them, effect by effect: `cost CACHE GAME.ovr SECONDS WHO`
use ovr_motion::effects::{effects, files, Looks};
use ovr_player::Replay;
use ovr_render::eye::{usual, View};
use ovr_render::sprites;
use ovr_scene::effects::Effects;
use ovr_scene::{from_bytes, Index, Terrain, Timings, TIMINGS};
use std::collections::HashMap;
use std::time::Instant;

/// How often each is done; more with TIMES=, for a profiler.
const USUAL: u32 = 400;
fn main() {
    let times = std::env::var("TIMES").ok().and_then(|n| n.parse().ok()).unwrap_or(USUAL);
    let a: Vec<String> = std::env::args().skip(1).collect();
    let read = |n: &str| std::fs::read(format!("{}/{n}.ova", a[0])).ok();
    let index: Index = from_bytes(&read("index").expect("an index")).expect("this version");
    let timings: Timings = from_bytes(&read(TIMINGS).expect("timings")).expect("this version");
    let terrain: Terrain = from_bytes(&read("terrain").expect("a map")).expect("this version");
    let mut r = Replay::default();
    r.push(&std::fs::read(&a[1]).expect("a game")).expect("a game");
    let (t, who) = (a[2].parse::<f64>().expect("seconds") * 1000., a[3].parse::<u32>().expect("0-9"));
    let units = ["shared", "turret", "turret_3", "sru_orderminionranged", "sru_chaosminionranged", "sru_orderminionsiege", "sru_chaosminionsiege"];
    let wanted = (0..10).filter_map(|h| files(&r, h)).flatten().chain(units.into_iter().chain(ovr_motion::alone::Needed::of(&r)).map(String::from));
    let all: HashMap<String, Effects> = wanted.filter_map(|f| Some((f.clone(), from_bytes(&read(&format!("effect/{f}"))?).ok()?))).collect();
    let ground = |x: f32, z: f32| terrain.ground.at(x, z);
    let o = ovr_motion::Options {
        timings: &timings,
        index: &index,
        model: &|_| None,
        things: &terrain.things,
        ground: &ground,
        view: None,
        follow: None,
        colours: Default::default(),
        bare: &[],
        lit: &|_, _| false,
    };
    let l = Looks { file: &|n| all.get(n), me: Some(who as u8), others: 1. };
    let first = ovr_motion::stage(&r, t, &o);
    let at = first.actors.iter().find(|a| a.id == who).map_or([7500., 7500.], |a| a.at);
    let mut s = first.clone();
    let was = Instant::now();
    for _ in 0..times {
        s = first.clone();
        effects(&r, t, &o, &l, &mut s);
    }
    println!("deciding {:.0} us, {} effects", was.elapsed().as_secs_f64() * 1e6 / times as f64, s.effects.len());
    let view = View::new(&usual([at[0], ground(at[0], at[1]), at[1]]), (1600, 900));
    let mut rows = vec![];
    for p in s.effects.iter().filter(|p| view.sees(p.at.into(), 700.) || view.sees(p.from.into(), 700.)) {
        let was = Instant::now();
        let mut n = 0;
        for _ in 0..times {
            let mut out = <[sprites::Heap; 3]>::default();
            sprites::add(p, &all[&p.file], &mut |_| Some(0), &view, &terrain.ground, &mut out);
            n = out[0].triangles() + out[1].triangles();
        }
        rows.push((
            was.elapsed().as_secs_f64() * 1e6 / times as f64,
            n,
            format!("{} {} age {:.2} emitters {}", p.file, p.effect, p.age, all[&p.file].effects[p.effect as usize].emitters.len()),
        ));
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("placing {:.0} us, {} triangles, {} in sight", rows.iter().map(|r| r.0).sum::<f64>(), rows.iter().map(|r| r.1).sum::<usize>(), rows.len());
    rows.iter().take(14).for_each(|r| println!("{:7.1} us {:6} triangles  {}", r.0, r.1, r.2));
}
