//! Which of the coach's notes on skill shots hold: only those on shots the player's team knew of in time, by the rule the picture goes by.
use crate::eyes::Eyes;
use ovr_player::{dodge, Replay};
use ovr_scene::sight::Cover;

/// For the notes of whoever is followed, once all of the file is there. To be called whenever somebody else may be followed; it is quick if nothing changed.
pub fn late(r: &mut Replay, cover: &Cover, follow: Option<u8>) {
    let Some(of) = r.asks_late(follow, cover.side()) else { return };
    let (me, eyes) = (of.0, Eyes::default());
    let lit = |t: f64, at: [f64; 2]| eyes.lit(r, cover, crate::spells::side(me), t, at);
    let all = r.made(me).map_or(vec![], |h| dodge::not_in_time(r, h, r.notes_for(me), &lit));
    r.are_late(of, all);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_player::format::*;

    const COULD: &str = "Dodge: could walk out";
    /// Red's 7 hits player 2 three times: seen as it shoots, seen only after it, never. The file has a note on each. How many notes are there, and what
    /// does the goal count, before and after it is known which hold?
    #[test]
    fn only_notes_on_shots_known_in_time_are_there_and_count_for_the_goal() {
        let times = [1000, 9000, 17_000];
        let stands = |at: Point, seen: &[(Ms, Ms)]| Champion { places: Places::new(&[at; 301]), seen: seen.to_vec(), ..Default::default() };
        let champions = (0..10).map(|i| if i == 7 { stands([0, 0], &[(0, 1200), (9300, 9600)]) } else { stands([700, 0], &[]) }).collect();
        let shot = |t| Projectile { by: 7, slot: 0, t, from: [0, 0], to: [1000, 0], speed: 1000, end: Some(t + 700), spell: String::new() };
        let part = Segment { t0: 0, champions, projectiles: times.map(shot).to_vec(), ..Default::default() };
        let entry = |t| Dodge { t, t1: t + 565, by: Some(7), slot: Some(0), way: Way::Walk, from: [700, 0], to: None, shapes: vec![([0, 0], [1000, 0], 70)], detail: String::new() };
        let note = |t| Moment { t, t1: t + 565, name: COULD.into(), detail: String::new(), ask: None, mark: Mark::Bad, tool: "dodge".into() };
        let coach = Coach { moments: times.map(note).to_vec(), ..Default::default() };
        let meta = Meta { pov: Some(2), end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        let helpers = Helpers { me: Some(2), dodge: times.map(entry).to_vec(), ..Default::default() };
        r.push(&with_helpers(write(&meta, &Tables::default(), Some(&coach), None, &[part]), &helpers)).unwrap();
        let goal = ovr_player::goal::GOALS.iter().position(|g| g.name == "Walk out of their skill shots").unwrap();
        let set = ovr_player::goal::Set { goal, missed: 3, of: 3 };
        let there = |r: &Replay| (r.notes_in_order(None), r.goes(None, &set, SEGMENT_MS).2);
        assert_eq!(there(&r).0.len(), 3, "nobody works it out here");
        r.asks_late(None, 0);
        assert_eq!(there(&r), (vec![], "did not come up".into()), "not known yet");
        late(&mut r, &Cover::default(), None);
        assert_eq!(there(&r), (vec![0], "0 right, 1 wrong".into()));
        assert!(r.asks_late(None, 0).is_none() && r.asks_late(None, 1).is_some(), "once, until the map comes");
    }
}
