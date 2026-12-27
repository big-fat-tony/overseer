use ovr_format::Ms;

/// What monsters add to the creep score up to a moment, from how much each is worth in hundredths. The game adds them up as 32-bit floats and shows the
/// whole number below. 0.4 is not exact in those: after many camps the sum can end a little under a whole number, and one less is shown. How little
/// still counts as whole was measured: a hundred-thousandth gives the number of the match record for 857 of 858 players.
pub fn camps(monsters: &[(Ms, u16)], t: Ms) -> u32 {
    (monsters.iter().take_while(|m| m.0 <= t).fold(0f32, |sum, m| sum + f32::from(m.1) / 100.) + 1e-5) as u32
}

#[test]
fn adds_up_as_the_game_does() {
    let camp = |n: usize| (0..n).flat_map(|i| [200, 40, 40, 40, 40, 40].map(|w| (i as Ms, w))).collect::<Vec<_>>();
    assert_eq!((camps(&[], 9), camps(&camp(1), 9), camps(&camp(3), 9), camps(&camp(3), 0)), (0, 4, 12, 4));
    // exactly 1.9 is not 2
    assert_eq!(camps(&[(0, 100), (0, 50), (0, 40)], 0), 1);
    let sums: Vec<u32> = (0..60).map(|n| camps(&camp(n), 60)).collect();
    assert!(sums.iter().enumerate().all(|(n, s)| [4 * n as u32, (4 * n as u32).saturating_sub(1)].contains(s)));
    assert!(sums.iter().enumerate().any(|(n, s)| *s < 4 * n as u32));
}
