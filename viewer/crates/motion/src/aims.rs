//! The line from a turret to whom it shoots at: thin, and brighter and darker along the way.

/// One piece of the unevenness, in units.
const PIECE: f64 = 100.;
/// The line repeats after so many units.
const REPEATS: f64 = 700.;
/// It drifts by that much in so many ms.
const DRIFTS: f64 = 12_000.;
/// How strong the line is along its way at `t` ms, from its start to its end: between a third and all of it. It drifts both ways at once.
pub fn strengths(long: f64, t: f64) -> Vec<f64> {
    let pieces = (long / PIECE).round().clamp(1., 30.);
    let wave = |at: f64, goes: f64, times: f64| (std::f64::consts::TAU * times * (at / REPEATS + goes * t / DRIFTS)).sin();
    (0..=pieces as usize).map(|i| i as f64 / pieces * long).map(|at| (2. + wave(at, 1., 1.) / 2. + wave(at, -1., 2.) / 2.) / 3.).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_turrets_line_is_uneven_and_drifts() {
        let (now, later) = (strengths(900., 0.), strengths(900., 2_000.));
        assert_eq!(now.len(), 10);
        assert!(now.iter().chain(&later).all(|s| (0.33..=1.).contains(s)) && now != later);
        assert!(now.iter().cloned().fold(0., f64::max) - now.iter().cloned().fold(1., f64::min) > 0.2);
        assert_eq!((strengths(0., 0.).len(), strengths(1e9, 0.).len()), (2, 31));
    }
}
