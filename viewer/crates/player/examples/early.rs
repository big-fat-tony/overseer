//! Looks for words that name a moment before it has come: as the viewer shows them, and as they stand in the file.
//! cargo run --release -p ovr-player --example early -- GAME.ovr ...
//! `one` looks at one game and `Sum` adds them up: ovr-checks (private) asks all its checks of a game that is loaded once.
use ovr_player::{format::*, told_early, Replay};
use std::fmt::Write;

#[derive(Default)]
pub struct Sum {
    games: usize,
    texts: usize,
    shown: usize,
    written: usize,
    out: String,
}
/// The file without what changes all the time, which has no words and is nearly all of it (kind 3; kind, flags, packed and plain length, data).
fn words_only(file: &[u8]) -> Vec<u8> {
    let (mut v, mut at) = (file[..file.len().min(6)].to_vec(), 6);
    while let Some(n) = file.get(at + 2..at + 6) {
        let end = at + 10 + u32::from_le_bytes([n[0], n[1], n[2], n[3]]) as usize;
        if file[at] != 3 {
            v.extend(&file[at..end.min(file.len())]);
        }
        at = end;
    }
    v
}
pub fn one(name: &str, file: &[u8], r: &Replay) -> Sum {
    let (mut n, mut x) = (Sum { games: 1, ..Default::default() }, Reader::default());
    // (without its kills a countdown to a later dragon or Baron is red)
    let events = r.tables().map_or(&[][..], |t| &t.events);
    let spans = r.helpers().map_or(&[][..], |h| &h.spans);
    // the file's own player, and everybody else it has words for
    for who in [None].into_iter().chain((0..10).map(Some).filter(|p| r.spoken_to(*p) == *p)) {
        let (texts, early) = told_early(r.coach(who), if who.is_none() { spans } else { &[] }, events);
        n.texts += texts;
        n.shown += early.len();
        for (t, words) in early {
            let _ = writeln!(n.out, "{name}, {who:?}, at {}:{:04.1}: {words}", t / 60_000, f64::from(t % 60_000) / 1000.);
        }
    }
    x.push(&words_only(file));
    while let Ok(Some(s)) = x.next() {
        n.written += match s {
            Section::Coach(c) => told_early(&c, spans, events).1.len(),
            Section::Spoken(s) => s.of.iter().map(|n| told_early(&n.coach, &[], events).1.len()).sum(),
            _ => 0,
        };
    }
    n
}
impl Sum {
    pub fn add(&mut self, o: Sum) {
        (self.games, self.texts, self.shown, self.written) = (self.games + o.games, self.texts + o.texts, self.shown + o.shown, self.written + o.written);
        self.out += &o.out;
    }
    pub fn tell(&self) -> (String, bool) {
        let Sum { games, texts, shown, written, out } = self;
        let all = format!("{games} games, {texts} texts with a time in them, too early: {shown} as shown, {written} as written in the files\n");
        (format!("{out}{all}"), *shown == 0 && *games > 0)
    }
}
fn main() {
    let mut all = Sum::default();
    for file in std::env::args().skip(1) {
        let bytes = std::fs::read(&file).expect(&file);
        let mut r = Replay::default();
        match r.push(&bytes) {
            Ok(()) => all.add(one(&file, &bytes, &r)),
            Err(e) => all.out += &format!("{file}: {e}\n"),
        }
    }
    let (text, good) = all.tell();
    print!("{text}");
    std::process::exit(i32::from(!good));
}
