//! The numbers the trainer plays with, from a pack's timings: `cargo run -p ovr-train --example book -- timings.ova`. They are the game's: what this prints
//! never belongs in this repository. "comes": how often a minute the shot comes at a player who stands still, at the first level and at the last.
use ovr_scene::Timings;
use ovr_train::book::{book, lacking, Shot};
use ovr_train::game::{Game, Mode, Settings, LEVELS};

fn comes(s: &Shot, level: u32) -> u32 {
    let set = Settings { mode: Mode::Practice(level), speed: 355., middle: ovr_train::lane::MIDDLE, shots: vec![s.clone()], seed: 1 };
    let mut g = Game::new(&set, Box::new(|_, _| true));
    g.go_on(60_000.);
    g.tally.hit
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let t = Timings::read(&std::fs::read(std::env::args().nth(1).ok_or("which timings.ova?")?)?)?;
    println!("{:<16} {:>5} {:>5} {:>6} {:>6} {:>5}  comes", format!("patch {}", t.patch), "cast", "size", "range", "speed", "lands");
    for s in book(&t) {
        let speed = s.area.speed.map_or("-".into(), |v| format!("{v:.0}"));
        let lands = if s.round() { format!("{:.2}", s.area.flight.unwrap_or(0.) + s.area.delay.unwrap_or(0.)) } else { "-".into() };
        let n = [1, LEVELS].map(|l| comes(&s, l));
        println!("{:<16} {:>5.0} {:>5.0} {:>6.0} {speed:>6} {lands:>5}  {} {}  {} / {}", s.title(), s.cast, s.size(), s.range(), n[0], n[1], s.spell, s.missile);
    }
    println!("lacking: {:?}", lacking(&t));
    Ok(())
}
