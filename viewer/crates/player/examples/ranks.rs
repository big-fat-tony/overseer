//! What each rank is told: `ranks FILE.ovr ..` says for every player of every game how many notes and lines of "What to do now" there are up to each
//! rank, and for how long a line stands. `--next` instead: the moments at which a lower rank hears another line than the whole plan has.
use ovr_player::format::{Advice, Ms, RANKS};
use ovr_player::Replay;

/// "Go back to lane" and "You are dead" ask nothing of anybody
fn is_line(a: &Advice) -> bool {
    !["Go back to lane", "You are dead"].contains(&a.now.as_str())
}
/// (lines, seconds in which one stands): a line is cut where the next thing to come changes, and is still the same line
fn lines(plan: &[Advice]) -> (usize, Ms) {
    let said: Vec<&Advice> = plan.iter().filter(|a| is_line(a)).collect();
    let new = said.iter().enumerate().filter(|(i, a)| *i == 0 || said[i - 1].now != a.now || said[i - 1].t1 != a.t).count();
    (new, said.iter().map(|a| a.t1 - a.t).sum::<Ms>() / 1000)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let next = std::env::args().any(|a| a == "--next");
    for path in std::env::args().skip(1).filter(|a| !a.starts_with("--")) {
        let game = path.rsplit('/').next().unwrap_or(&path).trim_end_matches(".ovr").to_string();
        let mut r = Replay::default();
        r.push(&std::fs::read(&path)?)?;
        let ranks = r.ranks().clone();
        for x in &ranks.of {
            let me = Some(x.player);
            r.only_for(None);
            let whole = r.coach(me).plan.clone();
            for (rank, name) in RANKS.iter().enumerate() {
                let plan = x.plans.get(rank).unwrap_or(&whole);
                if next {
                    for a in plan.iter().filter(|a| is_line(a) && a.t1 - a.t >= 4000) {
                        let t = a.t + 2000;
                        if let Some(b) = whole.iter().find(|b| b.t + 1000 <= t && t + 1000 < b.t1 && b.now != a.now) {
                            println!("{game}\t{}\t{}\t{name}\t{t}\t{} | {}\t{} | {}", x.player, x.role, b.now, b.why, a.now, a.why);
                        }
                    }
                    continue;
                }
                let notes = x.moments.iter().filter(|m| usize::from(**m) <= rank).count();
                let (n, s) = lines(plan);
                println!("{game}\t{}\t{}\t{rank}\t{notes}\t{n}\t{s}", x.player, x.role);
            }
        }
    }
    Ok(())
}
