//! How marksmen play the bottom lane, in numbers: the same ones for recorded games and for the enemy of the last hit game, so that one can be held against
//! the other. Nothing of a game stands here or comes out of it but sums over many.
//!
//! [`trace`] is a lane looked at ten times a second, [`from_game`] and [`from_round`] make one; [`place`], [`farm`], [`trades`], [`casts`] and [`habits`] count, into
//! [`numbers`], and [`table`] writes it down. [`supports`] counts the same of who plays beside them.
pub mod casts;
pub mod farm;
pub mod from_game;
pub mod from_round;
pub mod habits;
pub mod hands;
pub mod numbers;
pub mod place;
pub mod supports;
pub mod table;
pub mod trace;
pub mod trades;

use numbers::Numbers;
use trace::Trace;

/// Everything about one of the two marksmen. `alone`: only while neither support is near.
pub fn measure(t: &Trace, pair: (usize, usize), alone: bool) -> Numbers {
    let fits: Vec<bool> = (0..t.looks()).map(|i| t.meet(pair, i) && (!alone || t.alone(pair, i))).collect();
    let mut n = Numbers::default();
    n.value("minutes in the lane", fits.iter().filter(|f| **f).count() as f64 * f64::from(trace::LOOK) / 60_000.);
    place::measure(t, pair, &fits, &mut n);
    farm::measure(t, pair, &fits, &mut n);
    trades::measure(t, pair, &fits, &mut n);
    casts::measure(t, pair, &fits, &mut n);
    for (i, l) in t.laners.iter().enumerate() {
        if l.red == t.laners[pair.0].red {
            casts::ours(t, (i, pair.1), &fits, &mut n);
        }
    }
    habits::measure(t, pair, &fits, &mut n);
    n
}
