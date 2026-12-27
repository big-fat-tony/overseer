//! Looks for words that name a moment before it has come: as the viewer shows them, and as they stand in the file.
//! cargo run --release -p ovr-player --example early -- GAME.ovr ...
use ovr_player::{Replay, format::*, told_early};

fn main() {
    let (mut games, mut texts, mut shown, mut written) = (0, 0, 0, 0);
    for file in std::env::args().skip(1) {
        let bytes = std::fs::read(&file).expect(&file);
        let (mut r, mut x) = (Replay::default(), Reader::default());
        if let Err(e) = r.push(&bytes) {
            println!("{file}: {e}");
            continue;
        }
        games += 1;
        let spans = r.helpers().map_or(&[][..], |h| &h.spans);
        // the file's own player, and everybody else it has words for
        for who in [None].into_iter().chain((0..10).map(Some).filter(|p| r.spoken_to(*p) == *p)) {
            let (n, early) = told_early(r.coach(who), if who.is_none() { spans } else { &[] });
            texts += n;
            shown += early.len();
            for (t, words) in early {
                println!("{file}, {who:?}, at {}:{:04.1}: {words}", t / 60_000, f64::from(t % 60_000) / 1000.);
            }
        }
        x.push(&bytes);
        while let Ok(Some(s)) = x.next() {
            written += match s {
                Section::Coach(c) => told_early(&c, spans).1.len(),
                Section::Spoken(s) => s.of.iter().map(|n| told_early(&n.coach, &[]).1.len()).sum(),
                _ => 0,
            };
        }
    }
    println!("{games} games, {texts} texts with a time in them, too early: {shown} as shown, {written} as written in the files");
    std::process::exit(i32::from(shown > 0 || games == 0));
}
