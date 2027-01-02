//! The dodge trainer: champions stand around the player and cast skill shots, as large and as fast as in the game. Nothing here knows a browser.
//!
//! [`book`] has the skill shots, [`shot`] says where one is and whom it hits, [`aim`] is how the enemies aim, [`game`] is one round, [`tally`] is what
//! to learn from it, [`setup`] what the player chose, [`lane`] where and against whom, [`skins`] in which look, [`rounds`] what was played so far, [`heard`] says which sounds begin, and [`film`] writes the round down as a piece of a replay, so that the replay viewer can draw it.
//! [`keys`] says which key does what, as the player has it in the game.
//! [`moment`] is the other kind of round: the shots that hit the player in a real game, once more.
//!
//! [`farm`] is last hitting in the bottom lane: [`stats`] has the numbers of minions and champions, [`fight`] lets the waves fight, [`turret`] has the turrets at both ends, [`xp`] says what a level needs, [`spells`] what the enemy can cast at each, [`harass`] is the
//! enemy beside them: [`mind`] decides what they do, [`stance`] where they go, [`reckon`] when a minion falls, all as real players do by the numbers of [`manner`]. [`farm_film`] writes it down for the replay viewer.
pub mod aim;
pub mod book;
pub mod farm;
pub mod farm_film;
pub mod fight;
pub mod film;
pub mod game;
pub mod harass;
pub mod keys;
pub mod pointer;
pub mod heard;
pub mod lane;
pub mod manner;
pub mod mind;
pub mod moment;
pub mod reckon;
pub mod rounds;
pub mod setup;
pub mod silent;
pub mod shot;
pub mod skins;
pub mod spells;
pub mod stance;
pub mod stats;
pub mod strokes;
pub mod tally;
pub mod turret;
pub mod xp;

/// A place on the map: to the east, to the north.
pub type At = [f64; 2];

/// Half as wide as a champion: a shot hits when its edge touches this circle.
pub const BODY: f64 = 65.;

pub(crate) fn far(a: At, b: At) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
/// From a on towards b, `long` units; a itself if the two are one place.
pub(crate) fn ahead(a: At, b: At, long: f64) -> At {
    let l = far(a, b);
    if l < 1e-6 {
        return a;
    }
    [a[0] + (b[0] - a[0]) / l * long, a[1] + (b[1] - a[1]) / l * long]
}

/// Numbers that look thrown, the same ones for the same seed.
#[derive(Clone, Debug)]
pub struct Dice(u64);
impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed ^ 0x9e37_79b9_7f4a_7c15)
    }
    /// 0 to 1, without 1.
    pub fn roll(&mut self) -> f64 {
        // (splitmix64)
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.roll()
    }
    /// Around 0, mostly not farther than 1 and hardly ever than 3, as most things are spread.
    pub fn bell(&mut self) -> f64 {
        let (r, turn) = (1. - self.roll(), self.roll());
        (-2. * r.ln()).sqrt() * (turn * std::f64::consts::TAU).cos()
    }
    /// How long until something comes that comes every `mean` on average, at any moment as likely.
    pub fn wait(&mut self, mean: f64) -> f64 {
        -mean * (1. - self.roll()).ln()
    }
    /// 0 to n - 1; 0 for no choice.
    pub fn pick(&mut self, n: usize) -> usize {
        ((self.roll() * n as f64) as usize).min(n.saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dice_are_fair_and_repeat() {
        let (mut a, mut b) = (Dice::new(7), Dice::new(7));
        let v: Vec<f64> = (0..4000).map(|_| a.roll()).collect();
        assert!(v.iter().all(|x| (0. ..1.).contains(x) && *x == b.roll()));
        assert!((v.iter().sum::<f64>() / 4000. - 0.5).abs() < 0.03);
        assert_ne!(Dice::new(1).roll(), Dice::new(2).roll());
        let (bells, waits): (Vec<f64>, Vec<f64>) = (0..4000).map(|_| (a.bell(), a.wait(7.))).unzip();
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        assert!(mean(&bells).abs() < 0.06 && (mean(&bells.iter().map(|x| x * x).collect::<Vec<_>>()) - 1.).abs() < 0.1 && (mean(&waits) - 7.).abs() < 0.5);
        assert_eq!(a.pick(0), 0);
        assert!((0..500).all(|_| a.pick(3) < 3));
    }
    #[test]
    fn ahead_of_nothing_stays() {
        assert_eq!(ahead([3., 4.], [3., 4.], 100.), [3., 4.]);
        assert_eq!(ahead([0., 0.], [0., 10.], 25.), [0., 25.]);
    }
}
