//! Every note that says the opposite of the box "What to do now" at its moment, for all ten players of every game, and how many there are of each kind.
//! cargo run --release -p ovr-player --example against -- [--own] [--rank=N] GAME.ovr ... ; --own: only the file's own player; --rank: what he hears at that rank, 0-5
//! `one` looks at one game and `Sum` adds them up: ovr-checks (private) asks all its checks of a game that is loaded once.
use ovr_player::{format::*, Replay};
use std::collections::BTreeMap;

type Kinds = BTreeMap<(String, String), (usize, std::collections::BTreeSet<String>)>;
#[derive(Default)]
pub struct Sum {
    games: usize,
    players: usize,
    notes: usize,
    beside: usize,
    kinds: Kinds,
    unknown: BTreeMap<String, usize>,
    out: String,
}
/// At the rank that `r` is set to (`only_for`).
pub fn one(r: &Replay, own: bool) -> Sum {
    let mut n = Sum::default();
    let clock = |t: Ms| format!("{}:{:02}", t / 60_000, t / 1000 % 60);
    n.games += 1;
    let Some(m) = r.meta() else { return n };
    for p in (0..10).filter(|p| r.spoken_to(Some(*p)) == Some(*p) && (!own || m.pov == Some(*p))) {
        n.players += 1;
        let x = r.against(Some(p));
        n.notes += x.notes;
        n.beside += x.beside;
        for u in x.unknown {
            *n.unknown.entry(u.into()).or_default() += 1;
        }
        for a in x.against {
            let k = n.kinds.entry((a.note.name.clone(), format!("{:?}: {}", a.is, a.line.now))).or_default();
            k.0 += 1;
            k.1.insert(m.game.clone());
            let name = m.players.get(p as usize).map_or("?", |x| x.name.as_str());
            n.out += &format!("{} {name} {} | {} {:?} | {} || {} | {} | {:.1} of {:.1} s\n", m.game, clock(a.note.t), a.note.name, a.note.mark, a.note.detail, a.line.now, a.line.why, f64::from(a.ms.0) / 1000., f64::from(a.ms.1) / 1000.);
        }
    }
    n
}
impl Sum {
    pub fn add(&mut self, o: Sum) {
        (self.games, self.players, self.notes, self.beside) = (self.games + o.games, self.players + o.players, self.notes + o.notes, self.beside + o.beside);
        for (k, (n, of)) in o.kinds {
            let x = self.kinds.entry(k).or_default();
            x.0 += n;
            x.1.extend(of);
        }
        o.unknown.into_iter().for_each(|(u, n)| *self.unknown.entry(u).or_default() += n);
        self.out += &o.out;
    }
    pub fn tell(&self) -> (String, bool) {
        let Sum { games, players, notes, beside, kinds, unknown, .. } = self;
        let mut out = self.out.clone();
        let mut list: Vec<_> = kinds.iter().collect();
        list.sort_by_key(|x| std::cmp::Reverse(x.1.0));
        for ((note, line), (n, of)) in &list {
            out += &format!("{n:5} in {:2} games: \"{note}\" while the box says {line}\n", of.len());
        }
        for (u, n) in unknown {
            out += &format!("not known to this check, {n} times: {u}\n");
        }
        let all: usize = list.iter().map(|x| x.1.0).sum();
        out += &format!("{games} games, {players} players, {notes} notes that want something, {beside} beside a line of the box, {all} against it\n");
        (out, all == 0 && unknown.is_empty() && *games > 0)
    }
}
fn main() {
    let (mut all, mut own, mut rank) = (Sum::default(), false, None);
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
        match r.push(&std::fs::read(&file).expect(&file)) {
            Ok(()) => {
                r.only_for(rank);
                all.add(one(&r, own));
            }
            Err(e) => all.out += &format!("{file}: {e}\n"),
        }
    }
    let (text, good) = all.tell();
    print!("{text}");
    std::process::exit(i32::from(!good));
}
