//! The coach's list of notes while the replay plays.
use crate::Replay;
use ovr_format::*;

impl Replay {
    /// The note the list stands at, of those `shown`: the last one whose story is over. Its words say how it went, so it does not come up before.
    /// `picked`: one the reader chose himself, which stays while its story runs.
    pub fn note_at(&self, t: Ms, picked: Option<usize>, shown: impl Fn(&Moment) -> bool) -> Option<usize> {
        let all = &self.coach().moments;
        let running = |m: &Moment| m.t <= t && t < m.t1 && shown(m);
        picked.filter(|&i| all.get(i).is_some_and(running)).or_else(|| {
            let over = all.iter().enumerate().filter(|(_, m)| m.t1 <= t && shown(m));
            over.max_by_key(|(_, m)| m.t1).map(|x| x.0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_comes_up_once_its_story_is_over() {
        let note = |t, t1, tool: &str| Moment { t, t1, name: "n".into(), detail: String::new(), ask: None, mark: Mark::None, tool: tool.into() };
        // the first one tells of a death at 322 s, after the second is over
        let coach = Coach { moments: vec![note(300_000, 322_000, "ideas"), note(305_000, 307_000, "dodge")], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&Meta { end: 400_000, ..Default::default() }, &Tables::default(), Some(&coach), None, &[])).unwrap();
        let at = |t, picked| r.note_at(t, picked, |_| true);
        assert_eq!([at(301_000, None), at(306_999, None), at(307_000, None), at(321_999, None), at(322_000, None)], [None, None, Some(1), Some(1), Some(0)]);
        assert_eq!([at(300_000, Some(0)), at(310_000, Some(0)), at(299_000, Some(0)), at(330_000, Some(1))], [Some(0), Some(0), None, Some(0)], "picked by a click");
        assert_eq!(r.note_at(330_000, None, |m| m.tool == "dodge"), Some(1));
        assert_eq!(r.note_at(310_000, Some(0), |m| m.tool == "dodge"), Some(1), "no longer in the list");
    }
}
