//! What was worked out beforehand for the players the file is not about: kept as helpers of their own, so that every helper asks the same way
//! whoever is followed.
use ovr_format::*;

#[derive(Default)]
pub(crate) struct All(Vec<Helpers>);
impl All {
    pub fn put(&mut self, f: Followed) {
        self.0.retain(|h| h.me != Some(f.player));
        self.0.push(Helpers { me: Some(f.player), farm: f.farm, dodge: f.dodge, ..Default::default() });
    }
    pub fn of(&self, player: u8) -> Option<&Helpers> {
        self.0.iter().find(|h| h.me == Some(player))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Replay;

    fn shot(t: Ms) -> Dodge {
        Dodge { t, t1: t + 500, by: Some(7), slot: Some(0), way: Way::Walk, from: [0, 0], to: None, shapes: vec![], detail: String::new() }
    }
    fn game(me: Option<u8>, others: &[Followed]) -> Replay {
        let plain = write(&Meta::default(), &Tables::default(), None, None, &[]);
        let mut r = Replay::default();
        r.push(&with_followed(with_helpers(plain, &Helpers { me, dodge: vec![shot(1)], ..Default::default() }), others)).unwrap();
        r
    }
    fn first(r: &Replay, player: u8) -> Option<Ms> {
        r.made(player)?.dodge.first().map(|d| d.t)
    }
    #[test]
    fn everybody_has_their_own() {
        let next = |t| Farm { next: vec![Next { t, t1: t + 9, hits: vec![] }], ..Default::default() };
        let r = game(Some(3), &[Followed { player: 2, farm: next(20), dodge: vec![shot(2)] }, Followed { player: 8, farm: next(80), dodge: vec![] }]);
        assert_eq!([3, 2, 8, 5].map(|p| first(&r, p)), [Some(1), Some(2), None, None]);
        assert_eq!([3, 2, 8].map(|p| r.made(p).unwrap().farm.next.first().map(|n| n.t)), [None, Some(20), Some(80)]);
        assert!(r.made(5).is_none(), "nothing is known of them");
        assert_eq!(r.helpers().unwrap().me, Some(3));
    }
    #[test]
    fn files_without_the_others_still_work_for_their_one() {
        let r = game(Some(3), &[]);
        assert_eq!((first(&r, 3), first(&r, 2)), (Some(1), None));
        assert!(game(None, &[]).made(0).is_none(), "nobody's");
    }
}
