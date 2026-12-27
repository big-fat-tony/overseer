//! Moments of games by what goes on around the player of the replay, to look at the picture with.
//! cargo run --release -p ovr-player --example moments -- [EVERY SECONDS] GAME.ovr ...   prints: game time player kind champions minions
use ovr_player::{farm::is_lane_minion, format::*, Replay};

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let every: u32 = args.peek().and_then(|a| a.parse().ok()).unwrap_or(5);
    for file in args.filter(|a| a.ends_with(".ovr")) {
        let mut r = Replay::default();
        if r.push(&std::fs::read(&file).expect(&file)).is_err() {
            continue;
        }
        let Some(me) = r.helpers().and_then(|h| h.me) else { continue };
        let name = std::path::Path::new(&file).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        for t in (90..r.end() / 1000).step_by(every as usize) {
            let (ms, at) = (t * 1000, t as f64 * 1000.);
            let all = r.champions(at);
            let Some(m) = all.iter().find(|c| c.player == me && !c.dead) else { continue };
            let far = |p: [f64; 2]| (p[0] - m.at[0]).hypot(p[1] - m.at[1]);
            let foe = |p: u8| (p < 5) != (me < 5);
            let near = |d: f64, foes: bool| all.iter().filter(|c| !c.dead && foe(c.player) == foes && (!foes || c.seen_by_enemy) && far(c.at) < d).count();
            let (friends, foes) = (near(1700., false), near(1700., true));
            let minions = r.units(at).filter(|u| is_lane_minion(u.unit.kind) && far(u.at) < 1300.).count();
            let camp = r.units(at).any(|u| matches!(u.unit.kind, UnitKind::SmallMonster | UnitKind::Monster) && far(u.at) < 900.);
            let blows = r.hits(at, 2000).iter().filter(|h| h.by < 10 && h.to < 10).count();
            let turret = r.turret_circles(&all, me, ms).iter().any(|x| x.circle.inside > 0.5);
            let kind = match () {
                _ if foes >= 3 && friends + foes >= 7 && blows > 3 => "team-fight",
                _ if turret => "turret",
                _ if foes >= 2 && blows > 3 => "lane-fight",
                _ if minions >= 14 => "big-wave",
                _ if camp && minions == 0 => "jungle",
                _ if foes >= 1 && minions > 0 && blows == 0 => "quiet-lane",
                _ if foes == 0 => "alone",
                _ => "other",
            };
            println!("{name} {t} {me} {kind} {} {minions}", friends + foes);
        }
    }
}
