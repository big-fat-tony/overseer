//! A champion in the brush can be seen through, as in the game.
use ovr_player::format::{Team, PLAYERS};
use ovr_scene::sight::{Cover, Watcher};
use ovr_scene::stage::Actor;

/// So much of a champion in the brush is left. Measured in the game's pictures; more of it is easier to find.
pub const IN_BRUSH: f32 = 0.3;

/// Lets those champions of `actors` be seen through who stand in brush. `ours`: whose eyes these are. Of the others only one who stands where our own opened
/// the brush, for behind solid blades nobody would find him. `eyes`: who sees for `ours`; asked only if one of the others is in the brush.
pub fn see_through(actors: &mut [Actor], cover: &Cover, ours: Team, eyes: impl Fn() -> Vec<Watcher>) {
    let mut near = None;
    for a in actors.iter_mut().filter(|a| (a.id as usize) < PLAYERS) {
        let mut deep = cover.deep(a.at, None);
        if deep > 0. && (a.id < 5) != (ours == Team::Blue) {
            deep = cover.deep(a.at, Some(near.get_or_insert_with(&eyes)));
        }
        // (who hides anyway is not more solid for it)
        a.alpha = a.alpha.min(1. - deep * (1. - IN_BRUSH));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_scene::Ground;
    use std::cell::Cell;

    #[test]
    fn who_stands_in_the_brush() {
        // 20 by 20 squares of 50, the west is brush
        let cells = (0..400).map(|i| if i % 20 < 10 { 2 } else { 0 }).collect();
        let c = Cover::new(&Ground { low: [0.; 2], cell: 50., width: 20, height: 20, heights: vec![0.; 400], cells });
        let one = |id, at, alpha| Actor { id, at, alpha, ..Default::default() };
        let asked = Cell::new(0);
        let look = |who: Vec<Actor>, eyes: &[[f32; 2]]| {
            let mut who = who;
            asked.set(0);
            see_through(&mut who, &c, Team::Blue, || {
                asked.set(asked.get() + 1);
                eyes.iter().map(|at| Watcher { at: *at, range: 900., over_walls: false }).collect()
            });
            who.iter().map(|a| a.alpha).collect::<Vec<_>>()
        };
        let (deep, out) = ([225., 225.], [825., 225.]);
        assert_eq!(look(vec![one(0, deep, 1.), one(4, out, 1.), one(7, out, 1.), one(3, deep, 0.1), one(99, deep, 1.)], &[]), [IN_BRUSH, 1., 1., 0.1, 1.]);
        assert_eq!(asked.get(), 0);
        assert_eq!(look(vec![one(7, deep, 1.), one(8, deep, 1.)], &[out]), [1., 1.], "ours are outside");
        assert_eq!(asked.get(), 1);
        assert_eq!(look(vec![one(7, deep, 1.), one(8, [225., 825.], 1.)], &[[225., 325.]]), [IN_BRUSH, 1.], "one is near, one far");
        let edge = look(vec![one(0, [500., 225.], 1.)], &[])[0];
        assert!(edge > IN_BRUSH + 0.1 && edge < 0.9, "{edge}");
    }
}
