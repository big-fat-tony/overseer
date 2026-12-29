//! The shots of a decoded game that hit its player though a walk would have been out of them: `cargo run -p ovr-train --example hit_again -- game.ovr`.
//! `--made-up game.ovr` writes a small game that nobody played, to try the page with.
use ovr_player::format::*;
use ovr_player::Replay;
use ovr_train::moment::moments;

fn made_up() -> Vec<u8> {
    // Ashe walks up and down across the middle; Lux stands in the north east and throws at her
    let at = |t: Ms| {
        let k = (t % 10_000) as i32;
        let along = if k < 5000 { k } else { 10_000 - k } * 34 / 100;
        [(6600 + along) as i16, (8200 - along) as i16]
    };
    const LUX: Point = [8000, 8000];
    let names = ["Garen", "Amumu", "Ahri", "Ashe", "Braum", "Teemo", "Vi", "Zed", "Lux", "Leona"];
    let players = names.map(|n| Player { champion: n.into(), name: n.into(), ..Default::default() }).to_vec();
    let end = 2 * SEGMENT_MS;
    let (mut dodge, mut casts, mut shots) = (vec![], vec![], vec![]);
    for t in [8000, 16_500, 24_000, 33_000, 41_500] {
        let hit = at(t + 1000);
        let d = [f64::from(hit[0] - LUX[0]), f64::from(hit[1] - LUX[1])];
        let long = d[0].hypot(d[1]);
        let to = [0, 1].map(|i| (f64::from(LUX[i]) + d[i] / long * 1200.) as i16);
        casts.push(Cast { by: 8, slot: 0, t, aim: Some(to), target: None, stopped: false, spell: "MadeUpBall".into(), windup: 300, total: 300, until: None });
        shots.push(Projectile { by: 8, slot: 0, t: t + 300, from: LUX, to, speed: (long / 0.7) as u16, end: Some(t + 1000), spell: "MadeUpBall".into() });
        dodge.push(Dodge { t, t1: t + 1000, by: Some(8), slot: Some(0), way: Way::Walk, from: at(t), to: None, shapes: vec![(LUX, to, 80)], detail: String::new() });
    }
    let segment = |k: Ms| {
        let t0 = k * SEGMENT_MS;
        let within = |t: Ms| t + FLOWN_MS > t0 && t < t0 + SEGMENT_MS;
        let champion = |i: Ms| {
            let place = |s: Ms| match i {
                3 => at(t0 + s * PLACE_MS),
                8 => LUX,
                _ => [1000 + 200 * i as i16, 1000],
            };
            Champion { places: Places::new(&(0..=SEGMENT_MS / PLACE_MS).map(place).collect::<Vec<_>>()), seen: vec![(0, end)], ..Default::default() }
        };
        let champions = (0..10).map(champion).collect();
        Segment { t0, champions, casts: casts.iter().filter(|c| within(c.t)).cloned().collect(), projectiles: shots.iter().filter(|c| within(c.t)).cloned().collect(), ..Default::default() }
    };
    let meta = Meta { players, pov: Some(3), end, ..Default::default() };
    let tables = Tables { players: vec![PlayerTable { level: Steps::new([(0, 1)]), ..Default::default() }; PLAYERS], ..Default::default() };
    with_helpers(write(&meta, &tables, None, None, &[segment(0), segment(1)]), &Helpers { me: Some(3), dodge, ..Default::default() })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [what, file] = &args[..] {
        assert_eq!(what, "--made-up");
        return Ok(std::fs::write(file, made_up())?);
    }
    let mut r = Replay::default();
    r.push(&std::fs::read(args.first().ok_or("which game?")?)?)?;
    let me = r.helpers().and_then(|h| h.me).ok_or("this game was read without the helpers")?;
    let all = r.made(me).map_or(&[][..], |h| &h.dodge);
    let of = |w: Way| all.iter().filter(|d| d.way == w).count();
    let v = moments(&r, me, &|_| None, &|_, _| false);
    println!("{} shots: {} dodged, {} hit with a way out, {} from another spot, {} without; {} to train with", all.len(), of(Way::Dodged), of(Way::Walk), of(Way::Spot), of(Way::No), v.len());
    for m in &v {
        let by = m.by.and_then(|(p, s)| Some(format!("{} {}", r.meta()?.players.get(p as usize)?.champion, ["Q", "W", "E", "R"].get(s as usize)?))).unwrap_or("?".into());
        println!("{:>6.1} s  {by:<16} {:>5.0} ms to see it, {:>3.0} a second{}{}, {}", m.hit / 1000., m.hit - m.seen, m.speed, m.slowed.map_or(String::new(), |s| if s.1 > m.hit { format!(", slowed to {:.0}", s.0) } else { format!(", slowed to {:.0} for {:.0} ms", s.0, s.1 - m.seen) }), if m.held > m.seen { format!(", held for {:.0} ms", m.held - m.seen) } else { String::new() }, if m.lanes.iter().any(|l| l.flies.is_some()) { "flies" } else { "lands" });
    }
    Ok(())
}
