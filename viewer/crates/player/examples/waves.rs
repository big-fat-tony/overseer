//! Holds the remembered wave against the one worked out anew: `cargo run --release -p ovr-player --example waves -- GAME.ovr ...`: every player, every
//! second of the lane phase, as it plays and after jumps; and how long both take, from seconds that are there already.
use ovr_player::wave::{Lanes, Memo};
use ovr_player::Replay;
use rayon::prelude::*;
use std::time::Instant;

fn say(what: &str, v: &[f64]) -> String {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    if v.is_empty() {
        return format!("{what}: nothing\n");
    }
    let at = |q: f64| v[((v.len() - 1) as f64 * q) as usize];
    format!("{what}: ms half {:.2}, p95 {:.2}, p99 {:.2}, longest {:.2}\n", at(0.5), at(0.95), at(0.99), at(1.))
}
/// What came of one game, or of some.
#[derive(Default)]
pub struct Sum {
    asked: usize,
    said: usize,
    wrong: Vec<String>,
    took: [Vec<f64>; 3],
}
impl Sum {
    pub fn add(&mut self, o: Sum) {
        (self.asked, self.said) = (self.asked + o.asked, self.said + o.said);
        self.wrong.extend(o.wrong);
        self.took.iter_mut().zip(o.took).for_each(|(all, v)| all.extend(v));
    }
    /// The words, and whether nothing differs.
    pub fn tell(&self) -> (String, bool) {
        let mut s: String = self.wrong.iter().map(|w| format!("{w}\n")).collect();
        s += &format!("asked {} times, {} with something to say, {} different\n", self.asked, self.said, self.wrong.len());
        for (what, took) in ["remembered, as it plays", "remembered, jumps", "anew"].iter().zip(&self.took) {
            s += &say(what, took);
        }
        (s, self.wrong.is_empty())
    }
}
/// One game.
pub fn one(name: &str, _file: &[u8], r: &Replay) -> Sum {
    // (a second of a lane is the same for five players and for every line that looks back on it)
    let lanes = Lanes::of(r);
    let player = |me: u8| {
        let (mut sum, mut memo) = (Sum::default(), Memo::default());
        // as it plays, and then the same seconds in jumps
        let on = (80..850u32).map(|s| (0, s));
        for (way, s) in on.chain((0..200u32).map(|i| (1, 80 + i * 389 % 770))) {
            if way == 1 && s % 7 == 0 {
                memo = Memo::default();
            }
            let t = s as f64 * 1000. + 400.;
            let a = Instant::now();
            let again = lanes.wave_again(&mut memo, me, t);
            sum.took[way].push(a.elapsed().as_secs_f64() * 1e3);
            let a = Instant::now();
            let anew = lanes.wave(me, t);
            sum.took[2].push(a.elapsed().as_secs_f64() * 1e3);
            sum.asked += 1;
            sum.said += usize::from(anew.is_some());
            if again != anew {
                sum.wrong.push(format!("{name}: player {me} at {s} s: {again:?}, anew {anew:?}"));
            }
        }
        sum
    };
    let mut all = Sum::default();
    (0..10u8).into_par_iter().map(player).collect::<Vec<_>>().into_iter().for_each(|s| all.add(s));
    all
}
#[allow(dead_code)] // (this file is also a module of others)
fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    let sums = files.par_iter().map(|path| {
        let (file, mut r) = (std::fs::read(path).expect("a file"), Replay::default());
        r.push(&file).expect("a game");
        r.finish().expect("a whole game");
        one(path, &file, &r)
    });
    let mut all = Sum::default();
    sums.collect::<Vec<_>>().into_iter().for_each(|s| all.add(s));
    let (words, good) = all.tell();
    print!("{words}");
    std::process::exit(i32::from(!good));
}
