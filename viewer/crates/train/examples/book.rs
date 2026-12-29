//! The numbers the trainer plays with, from a pack's timings: `cargo run -p ovr-train --example book -- timings.ova`. A star: the pack does not say
//! enough about the spell, so the table's rounded numbers are used.
use ovr_scene::{from_bytes, Timings};
use ovr_train::book::book;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = std::env::args().nth(1).ok_or("which timings.ova?")?;
    let t: Timings = from_bytes(&std::fs::read(file)?)?;
    println!("{:<16} {:>6} {:>5} {:>6} {:>6} {:>6}  spell / what flies   (in brackets: the table)", "patch ".to_string() + &t.patch, "cast", "size", "range", "speed", "lands");
    for (s, plain) in book(&t).iter().zip(book(&Timings::default())) {
        let own = if s.spell == plain.spell { "*" } else { " " };
        let n = |v: Option<f32>| v.map_or("-".into(), |v| format!("{v:.2}").trim_end_matches('0').trim_end_matches('.').to_string());
        let row = |x: &ovr_train::book::Shot| format!("{:>5.0} {:>5.0} {:>6.0} {:>6} {:>6}", x.cast, x.size(), x.range(), n(x.area.speed), n(x.area.delay));
        println!("{own}{:<15} {}  {} / {}   ({})", s.title(), row(s), s.spell, s.missile, row(&plain));
    }
    Ok(())
}
