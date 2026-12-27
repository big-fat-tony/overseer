//! Holds the remembered wave against the one worked out anew: `cargo run --release -p ovr-player --example waves -- GAME.ovr ...`: every player, every
//! second of the lane phase, as it plays and after jumps; and how long both take.
use ovr_player::wave::Memo;
use ovr_player::Replay;
use std::time::Instant;

fn say(what: &str, v: &mut [f64]) {
    v.sort_by(f64::total_cmp);
    let at = |q: f64| v[((v.len() - 1) as f64 * q) as usize];
    println!("{what}: ms half {:.2}, p95 {:.2}, p99 {:.2}, longest {:.2}", at(0.5), at(0.95), at(0.99), at(1.));
}
fn main() {
    let (mut asked, mut said, mut wrong) = (0, 0, 0);
    let mut took = [vec![], vec![], vec![]];
    for path in std::env::args().skip(1) {
        let mut r = Replay::default();
        r.push(&std::fs::read(&path).expect("a file")).expect("a game");
        r.finish().expect("a whole game");
        for me in 0..10u8 {
            let mut memo = Memo::default();
            // as it plays, and then the same seconds in jumps
            let on = (80..850u32).map(|s| (0, s));
            for (way, s) in on.chain((0..200u32).map(|i| (1, 80 + i * 389 % 770))) {
                if way == 1 && s % 7 == 0 {
                    memo = Memo::default();
                }
                let t = s as f64 * 1000. + 400.;
                let a = Instant::now();
                let again = r.wave_again(&mut memo, me, t);
                took[way].push(a.elapsed().as_secs_f64() * 1e3);
                let a = Instant::now();
                let anew = r.wave(me, t);
                took[2].push(a.elapsed().as_secs_f64() * 1e3);
                asked += 1;
                said += anew.is_some() as usize;
                if again != anew {
                    wrong += 1;
                    println!("{path}: player {me} at {s} s: {again:?}, anew {anew:?}");
                }
            }
        }
    }
    println!("asked {asked} times, {said} with something to say, {wrong} different");
    let [a, b, c] = &mut took;
    say("remembered, as it plays", a);
    say("remembered, jumps", b);
    say("anew", c);
    std::process::exit((wrong > 0) as i32);
}
