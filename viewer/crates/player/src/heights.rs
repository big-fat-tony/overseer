//! How high the moves of the champions go, as the recording says.
use crate::Replay;
use ovr_format::*;

impl Replay {
    /// Does this replay say of each move how high it goes? None made before number 8 does.
    pub fn tells_heights(&self) -> bool {
        !self.heights.of.is_empty()
    }
    /// The move of `h` that begins at `t`, if it leaves the ground. Who sees it is not asked here.
    pub fn height_of(&self, h: u8, t: Ms) -> Option<Height> {
        let all = self.heights.of.get(usize::from(h))?;
        all.get(all.partition_point(|f| f.t < t)).filter(|f| f.t == t).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_is_known_by_its_beginning() {
        let f = |t| Height { t, whole: 500, pull: 2000 };
        let mut r = Replay::default();
        assert!(!r.tells_heights() && r.height_of(0, 5).is_none(), "one from before");
        r.take(Section::Heights(Heights { of: vec![vec![], vec![f(5), f(900)]] }));
        assert!(r.tells_heights());
        assert_eq!([5, 6, 900, 901].map(|t| r.height_of(1, t)), [Some(f(5)), None, Some(f(900)), None]);
        assert!(r.height_of(0, 5).is_none() && r.height_of(9, 5).is_none());
    }
}
