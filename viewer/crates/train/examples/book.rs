//! The numbers the trainer plays with, from a pack's timings: `cargo run -p ovr-train --example book -- timings.ova`. A star: the pack does not say
//! enough about the spell, so the table's rounded numbers are used.
use ovr_scene::Timings;
use ovr_train::book::book;
use ovr_train::shot::Live;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = std::env::args().nth(1).ok_or("which timings.ova?")?;
    let t: Timings = Timings::read(&std::fs::read(file)?)?;
    println!("{:<16} {:>6} {:>5} {:>6} {:>6} {:>6}  spell / what flies   (in brackets: the table)", "patch ".to_string() + &t.patch, "cast", "size", "range", "speed", "lands");
    for (s, plain) in book(&t).iter().zip(book(&Timings::default())) {
        let own = if s.known { " " } else { "*" };
        let n = |v: Option<f32>| v.map_or("-".into(), |v| format!("{v:.2}").trim_end_matches('0').trim_end_matches('.').to_string());
        let lands = |x: &ovr_train::book::Shot| if x.round() { format!("{:.2}", (Live::new(x.clone(), 0., [0., 0.], [0., 700.]).ends - x.cast) / 1000.) } else { "-".into() };
        let row = |x: &ovr_train::book::Shot| format!("{:>5.0} {:>5.0} {:>6.0} {:>6} {:>6}", x.cast, x.size(), x.range(), n(x.area.speed), lands(x));
        println!("{own}{:<15} {}  {} / {}   ({})", s.title(), row(s), s.spell, s.missile, row(&plain));
    }
    Ok(())
}
