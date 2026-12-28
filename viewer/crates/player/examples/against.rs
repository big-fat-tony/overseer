//! Every note that says the opposite of the box "What to do now" at its moment, for all ten players of every game, and how many there are of each kind.
//! cargo run --release -p ovr-player --example against -- [--own] [--rank=N] GAME.ovr ... ; --own: only the file's own player; --rank: what he hears at that rank, 0-5
use ovr_player::{format::*, Replay};
use std::collections::BTreeMap;

fn main() {
    let (mut games, mut players, mut notes, mut beside) = (0, 0, 0, 0);
    let mut kinds: BTreeMap<(String, String), (usize, std::collections::BTreeSet<String>)> = BTreeMap::new();
    let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
    let (mut own, mut rank) = (false, None);
    let clock = |t: Ms| format!("{}:{:02}", t / 60_000, t / 1000 % 60);
    for file in std::env::args().skip(1) {
        if let Some(n) = file.strip_prefix("--rank=") {
            rank = Some(n.parse().expect("--rank=0 to --rank=5"));
            continue;
        }
        if file == "--own" {
            own = true;
            continue;
        }
        let mut r = Replay::default();
        if let Err(e) = r.push(&std::fs::read(&file).expect(&file)) {
            println!("{file}: {e}");
            continue;
        }
        games += 1;
        r.only_for(rank);
        let Some(m) = r.meta() else { continue };
        for p in (0..10).filter(|p| r.spoken_to(Some(*p)) == Some(*p) && (!own || m.pov == Some(*p))) {
            players += 1;
            let x = r.against(Some(p));
            notes += x.notes;
            beside += x.beside;
            for u in x.unknown {
                *unknown.entry(u.into()).or_default() += 1;
            }
            for a in x.against {
                let k = kinds.entry((a.note.name.clone(), format!("{:?}: {}", a.is, a.line.now))).or_default();
                k.0 += 1;
                k.1.insert(m.game.clone());
                let name = m.players.get(p as usize).map_or("?", |x| x.name.as_str());
                println!("{} {name} {} | {} {:?} | {} || {} | {} | {:.1} of {:.1} s", m.game, clock(a.note.t), a.note.name, a.note.mark, a.note.detail, a.line.now, a.line.why, f64::from(a.ms.0) / 1000., f64::from(a.ms.1) / 1000.);
            }
        }
    }
    let mut list: Vec<_> = kinds.iter().collect();
    list.sort_by_key(|x| std::cmp::Reverse(x.1.0));
    for ((note, line), (n, of)) in &list {
        println!("{n:5} in {:2} games: \"{note}\" while the box says {line}", of.len());
    }
    for (u, n) in &unknown {
        println!("not known to this check, {n} times: {u}");
    }
    let all: usize = list.iter().map(|x| x.1.0).sum();
    println!("{games} games, {players} players, {notes} notes that want something, {beside} beside a line of the box, {all} against it");
    std::process::exit(i32::from(all > 0 || !unknown.is_empty() || games == 0));
}
