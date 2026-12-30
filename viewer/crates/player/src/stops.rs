//! A shot of the others that something stopped where the team with whose eyes the page looks saw nothing: for it that shot flies on. Whoever asks the replay for
//! shots gets them that way. What is seen is worked out by whoever has the walls (`ovr_motion::fly_on`).
use crate::replay::Part;
use crate::Replay;
use ovr_format::*;
use std::collections::BTreeMap;

/// Shots that leave so soon are looked at too, so that never many have to be at once.
const AHEAD: Ms = 1500;

#[derive(Clone, Default)]
pub(crate) struct Stops {
    /// For whom: the team, how large the map was, and how often what is seen besides had changed.
    of: Option<(Team, u32, u32)>,
    /// The shots of a segment as that team knows them, and which of them are done.
    shots: BTreeMap<u32, (Vec<Projectile>, Vec<bool>)>,
}
impl Replay {
    /// The shots of a segment, as far as those know with whose eyes the page looks.
    pub(crate) fn projectiles<'a>(&'a self, p: &'a Part) -> &'a [Projectile] {
        let known = self.stops.shots.get(&(p.s.t0 / SEGMENT_MS)).filter(|_| self.eyes.is_some() && self.stops.of.map(|o| o.0) == self.eyes);
        known.map_or(&p.s.projectiles, |k| &k.0)
    }
    /// `ends`: when a shot is over for that team, if it did not see its end. Asked once for each shot around `t`. `map`: how large the map is, 0: none.
    pub fn fly_on(&mut self, t: f64, map: u32, ends: impl Fn(&Replay, Team, &Projectile) -> Option<Ms>) {
        let Some(team) = self.eyes else { return };
        let of = Some((team, map, self.sights()));
        if self.stops.of != of {
            self.stops = Stops { of, ..Default::default() };
        }
        let (ms, loaded) = (t.max(0.) as Ms, self.loaded());
        let k = ms / SEGMENT_MS;
        let mut all = std::mem::take(&mut self.stops.shots);
        for k in k.saturating_sub(1)..=k + 1 {
            let Some(part) = self.parts.get(&k) else { continue };
            let (shots, done) = all.entry(k).or_insert_with(|| (part.s.projectiles.clone(), vec![false; part.s.projectiles.len()]));
            for (i, p) in part.s.projectiles.iter().enumerate().filter(|(_, p)| p.t <= ms + AHEAD) {
                if !done[i] {
                    shots[i].end = ends(self, team, p).or(p.end);
                    // (what is seen by then may not have arrived yet)
                    done[i] = shots[i].end.is_none_or(|e| e <= loaded) || loaded >= self.end();
                }
            }
        }
        // (the last few parts are enough: another one is quickly done anew)
        while all.len() > KEPT {
            let far = all.keys().copied().max_by_key(|x| x.abs_diff(k));
            all.remove(&far.unwrap_or(0));
        }
        self.stops.shots = all;
    }
}
const KEPT: usize = 8;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shot_flies_on_for_whom_did_not_see_its_end() {
        let shot = |by, t| Projectile { by, slot: 0, t, from: [0, 0], to: [1000, 0], speed: 1000, end: Some(t + 300), spell: String::new() };
        let part = Segment { projectiles: vec![shot(7, 1000), shot(7, 9000)], ..Default::default() };
        let mut r = Replay::default();
        r.take(Section::Meta(Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() }));
        r.take(Section::Segment(part));
        let ends = |r: &Replay, t: f64| r.recent_shots(t, 900).iter().map(|p| p.end).collect::<Vec<_>>();
        let on = |_: &Replay, team: Team, p: &Projectile| (team == Team::Blue).then_some(p.t + 1000);
        r.fly_on(1500., 1, on);
        assert_eq!(ends(&r, 1500.), [Some(1300)], "with everybody's eyes");
        r.look_with(Some(Team::Blue));
        assert_eq!(ends(&r, 1500.), [Some(1300)], "nobody has asked yet");
        r.fly_on(1500., 1, on);
        assert_eq!((ends(&r, 1500.), r.shots(1500.).count()), (vec![Some(2000)], 1));
        assert_eq!(r.shots_since(8000., 9100.).map(|p| p.end).collect::<Vec<_>>(), [Some(9300)], "far ahead: not done yet");
        r.fly_on(9100., 1, on);
        assert_eq!(ends(&r, 9100.), [Some(10_000)]);
        // the other team saw it end, and so does everybody
        r.look_with(Some(Team::Red));
        assert_eq!(ends(&r, 9100.), [Some(9300)]);
        r.fly_on(9100., 1, on);
        assert_eq!((ends(&r, 9100.), r.shots(9500.).count()), (vec![Some(9300)], 0));
    }
}
