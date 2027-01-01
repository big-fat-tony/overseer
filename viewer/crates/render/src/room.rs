//! Which effects are drawn where there are too many for one picture.
use crate::sprites::MOST;
use ovr_scene::effects::Played;
use std::collections::HashMap;

/// What was left out of the last picture only comes back while there are no more triangles than these, so that nothing comes and goes at the ceiling.
const FREE: usize = MOST / 10 * 9;
/// What was in the last picture counts as so much nearer: two that are as far away don't take turns.
const STAYS: f32 = 300.;

/// Its seed and effect; whether it flies in the dark, so that what was decided there counts for nothing once it is seen; and which one it is of those
/// that are alike: the arrows of one volley have the same seed.
type Key = (u32, u32, bool, u32);
fn keys(all: &[Played]) -> Vec<Key> {
    let mut alike: HashMap<(u32, u32, bool), u32> = HashMap::new();
    let mut key = |p: &Played| {
        let n = alike.entry((p.seed, p.effect, p.lit > 0.)).or_default();
        *n += 1;
        (p.seed, p.effect, p.lit > 0., *n)
    };
    all.iter().map(&mut key).collect()
}
#[derive(Default)]
pub struct Room {
    /// Of each one in the last picture, and in this: whether it was drawn.
    last: HashMap<Key, bool>,
    now: HashMap<Key, bool>,
    /// Of each one in this picture.
    keys: Vec<Key>,
}
impl Room {
    /// The numbers of `all`, who comes first in front: what is of whom the picture follows or at them, then what is nearest to `about`.
    /// What flies where the watching team does not see comes last, so that nothing is missing because of it. A new picture begins.
    pub fn turns(&mut self, all: &[Played], about: [f32; 2]) -> Vec<usize> {
        self.last = std::mem::take(&mut self.now);
        self.keys = keys(all);
        let off = |at: [f32; 3]| (at[0] - about[0]).hypot(at[2] - about[1]);
        let far = |i: usize, p: &Played| off(p.at).min(off(p.from)) - if self.last.get(&self.keys[i]) == Some(&true) { STAYS } else { 0. };
        let mut turns: Vec<((bool, bool), f32, usize)> = all.iter().enumerate().map(|(i, p)| ((p.lit > 0., !p.mine), far(i, p), i)).collect();
        turns.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        turns.into_iter().map(|t| t.2).collect()
    }
    /// Whether `p`, which has this number among all, is drawn, whole, after so many triangles.
    pub fn takes(&mut self, number: usize, p: &Played, triangles: usize) -> bool {
        let key = self.keys[number];
        let most = if self.last.get(&key) == Some(&false) { FREE } else { MOST };
        let takes = p.mine || triangles < most;
        self.now.insert(key, takes);
        takes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(seed: u32, x: f32, mine: bool) -> Played {
        Played { seed, at: [x, 0., 0.], from: [x, 0., 0.], mine, ..crate::sprites::tests::played(1., None) }
    }
    /// The seeds of those drawn in the next picture, each of `each` triangles.
    fn next(r: &mut Room, all: &[Played], each: usize) -> Vec<u32> {
        let (mut n, mut out) = (0, vec![]);
        for i in r.turns(all, [0.; 2]) {
            if r.takes(i, &all[i], n) {
                n += each;
                out.push(all[i].seed);
            }
        }
        out
    }
    #[test]
    fn the_farthest_is_left_out_and_never_ones_own() {
        let all = [at(1, 900., false), at(2, 100., false), at(3, 5000., true), at(4, 400., false)];
        assert_eq!(next(&mut Room::default(), &all, 1), [3, 2, 4, 1]);
        assert_eq!(next(&mut Room::default(), &all, MOST / 2), [3, 2]);
        let own = [at(1, 0., true), at(2, 0., true), at(3, 0., true)];
        assert_eq!(next(&mut Room::default(), &own, MOST), [1, 2, 3]);
    }
    #[test]
    fn what_flies_in_the_dark_takes_no_room_from_the_others() {
        let hidden = Played { lit: 1., ..at(1, 0., true) };
        assert_eq!(next(&mut Room::default(), &[hidden, at(2, 900., false)], MOST), [2, 1]);
    }
    #[test]
    fn what_comes_out_of_the_dark_begins_anew() {
        let (mut r, near) = (Room::default(), at(1, 0., false));
        assert_eq!(next(&mut r, &[near.clone(), Played { lit: 1., ..at(2, 900., false) }], MOST), [1]);
        assert_eq!(next(&mut r, &[near, at(2, 900., false)], MOST - 1), [1, 2], "as if nobody had known of it");
    }
    #[test]
    fn of_several_that_are_alike_each_keeps_its_own() {
        let mut r = Room::default();
        let volley = [at(1, 100., false), at(1, 300., false), at(1, 900., false)];
        let drawn = |r: &mut Room, all: &[Played]| {
            let (mut n, mut out) = (0, vec![]);
            for i in r.turns(all, [0.; 2]) {
                if r.takes(i, &all[i], n) {
                    n += MOST / 2;
                    out.push(i);
                }
            }
            out
        };
        assert_eq!(drawn(&mut r, &volley), [0, 1]);
        // (the other two stay, though one that was left out is nearer now)
        assert_eq!(drawn(&mut r, &[at(1, 400., false), at(1, 300., false), at(1, 200., false)]), [1, 0]);
    }
    #[test]
    fn what_is_there_stays_until_something_much_nearer_comes() {
        let mut r = Room::default();
        assert_eq!(next(&mut r, &[at(1, 500., false)], MOST), [1]);
        assert_eq!(next(&mut r, &[at(1, 500., false), at(2, 400., false)], MOST), [1]);
        assert_eq!(next(&mut r, &[at(1, 500., false), at(2, 100., false)], MOST), [2]);
    }
    #[test]
    fn what_was_left_out_waits_until_there_is_room_to_spare() {
        let mut r = Room::default();
        let all = [at(1, 0., false), at(2, 900., false)];
        assert_eq!(next(&mut r, &all, MOST - 1), [1, 2], "a new one comes in");
        assert_eq!(next(&mut r, &all, MOST), [1]);
        assert_eq!(next(&mut r, &all, MOST - 1), [1]);
        assert_eq!(next(&mut r, &all, FREE - 1), [1, 2]);
    }
}
