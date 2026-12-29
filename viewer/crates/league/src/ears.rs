//! How loud a sound is and from which side it comes, and which go when there are too many. For the dodge trainer and the replay viewer alike.

/// As loud as it is up to here, in the game's units, and silent from there on: nearly every champion's sounds in the game have these two numbers.
/// (The game does not say from where it counts. That it is the middle of the picture is a guess.)
const FULL: f64 = 1350.;
pub const LOST: f64 = 2412.;
/// To the side so far it is only on that side.
const ASIDE: f64 = 1600.;

/// For ears in the middle of the picture: how loud, 0 to 1, and from which side, -1 (left) to 1.
pub fn ears(at: [f64; 2], middle: [f64; 2]) -> (f64, f64) {
    let far = (at[0] - middle[0]).hypot(at[1] - middle[1]);
    (((LOST - far) / (LOST - FULL)).clamp(0., 1.), ((at[0] - middle[0]) / ASIDE).clamp(-0.8, 0.8))
}

/// Who is heard first when too many sound at once: more goes before less, and of the same the louder one.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Matters(pub u8, pub f64);

/// What sounds just now. `T`: whatever makes it end.
pub struct Voices<T> {
    most: usize,
    all: Vec<(f64, Matters, T)>,
}
impl<T> Voices<T> {
    pub fn new(most: usize) -> Voices<T> {
        Voices { most, all: vec![] }
    }
    /// Is there room for one more at `now`? None: no, all the others matter as much or more. Else those that have to go for it.
    pub fn room(&mut self, now: f64, m: Matters) -> Option<Vec<T>> {
        self.all.retain(|v| v.0 > now);
        let mut gone = vec![];
        while self.all.len() >= self.most {
            let least = (0..self.all.len()).min_by(|a, b| self.all[*a].1.partial_cmp(&self.all[*b].1).unwrap_or(std::cmp::Ordering::Equal))?;
            if self.all[least].1 >= m {
                return None;
            }
            gone.push(self.all.swap_remove(least).2);
        }
        Some(gone)
    }
    pub fn add(&mut self, until: f64, m: Matters, what: T) {
        self.all.push((until, m, what));
    }
    /// All of them go.
    pub fn clear(&mut self) -> Vec<T> {
        self.all.drain(..).map(|v| v.2).collect()
    }
}

/// So close together the same sound of the same one is one sound: a fan of shots, each with a name of its own.
const ONE_MS: f64 = 40.;
/// What began just now.
pub struct Fresh<K>(Vec<(f64, K)>);
impl<K> Default for Fresh<K> {
    fn default() -> Fresh<K> {
        Fresh(vec![])
    }
}
impl<K: PartialEq> Fresh<K> {
    /// Whether `what` did not begin just before `t`, in milliseconds. From then on it did.
    pub fn first(&mut self, t: f64, what: K) -> bool {
        self.0.retain(|x| (x.0 - t).abs() < 1000.);
        let new = !self.0.iter().any(|x| x.1 == what && (x.0 - t).abs() < ONE_MS);
        self.0.push((t, what));
        new
    }
}

/// The replay starts as loud as this if the game's own volume would be silence, or is not known.
pub const USUAL: f64 = 0.3;
/// Quieter than this the game is as good as silent: its two volumes are multiplied, so two low ones end up far down.
const QUIET: f64 = 0.05;
/// How loud the replay starts, and why that is not as loud as the game. `game`: how loud that is, 0 to 1, if known.
pub fn first(game: Option<f64>) -> (f64, &'static str) {
    match game {
        None => (USUAL, "Sound at 30 %: League's own volume isn't known."),
        Some(v) if v <= 0. => (USUAL, "Sound at 30 %: League is muted."),
        Some(v) if v < QUIET => (USUAL, "Sound at 30 %: League is very quiet."),
        Some(v) => (v.min(1.), ""),
    }
}

/// What the user chose, in words to keep: "on 0.30".
pub fn kept(on: bool, loud: f64) -> String {
    format!("{} {loud:.2}", if on { "on" } else { "off" })
}
/// The other way round: on, unless it was turned off, and how loud, if that was chosen.
pub fn chosen(kept: &str) -> (bool, Option<f64>) {
    let (on, loud) = kept.split_once(' ').unwrap_or((kept, ""));
    (on != "off", loud.parse().ok().filter(|v: &f64| v.is_finite()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_fan_of_shots_is_one_sound() {
        let mut f = Fresh::default();
        let all = [(100., "a"), (100., "a"), (110., "b"), (120., "a"), (400., "a"), (90., "b")];
        assert_eq!(all.map(|(t, k)| f.first(t, k)), [true, false, true, false, true, false]);
    }
    #[test]
    fn what_was_chosen_is_kept() {
        let of = [chosen(""), chosen("off 0.25"), chosen(&kept(true, 0.5)), chosen("on NaN")];
        assert_eq!(of, [(true, None), (false, Some(0.25)), (true, Some(0.5)), (true, None)]);
    }
    #[test]
    fn a_muted_game_does_not_silence_the_replay() {
        assert_eq!([Some(0.5), Some(0.05), Some(3.)].map(first), [(0.5, ""), (0.05, ""), (1., "")]);
        assert_eq!([None, Some(0.), Some(0.04)].map(|g| first(g).0), [USUAL; 3]);
        assert!([None, Some(0.), Some(0.04)].iter().all(|g| first(*g).1.starts_with("Sound at 30 %")) && USUAL == 0.3);
    }
    #[test]
    fn far_away_is_silent_and_the_side_is_heard() {
        let of = |x: f64, z: f64| ears([1000. + x, z], [1000., 0.]);
        assert_eq!([of(0., 0.), of(0., 1350.), of(0., 2412.), of(9000., 0.)], [(1., 0.), (1., 0.), (0., 0.), (0., 0.8)]);
        assert!((of(0., 1881.).0 - 0.5).abs() < 1e-9);
        assert_eq!((of(-400., 0.).1, of(400., 0.).1), (-0.25, 0.25));
    }
    #[test]
    fn what_matters_least_goes_first() {
        let mut v = Voices::new(2);
        for (until, m, name) in [(10., Matters(1, 0.9), "a"), (20., Matters(2, 0.1), "b")] {
            assert_eq!(v.room(0., m), Some(vec![]));
            v.add(until, m, name);
        }
        assert_eq!(v.room(5., Matters(1, 0.5)), None, "quieter than all that matter as little");
        assert_eq!(v.room(5., Matters(1, 1.)), Some(vec!["a"]));
        v.add(30., Matters(1, 1.), "c");
        assert_eq!(v.room(20., Matters(0, 0.1)), Some(vec![]), "one is over");
        assert_eq!(v.clear(), ["c"]);
    }
}
