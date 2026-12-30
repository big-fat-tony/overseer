//! The crystals that grow around a turret while no enemy champion hits it.
use crate::clips::Clips;
use crate::Options;
use ovr_player::format::Team;
use ovr_scene::name_hash;
use ovr_scene::stage::Act;

/// So long they are only a ring at its foot, in milliseconds. Read off the game's pictures (a ring at 64 s, the first clumps at 122 s, not at the top yet at 214 s, there at 304 s): the game's
/// data has only the clip in which they grow, which takes four minutes.
const LOW: f64 = 60_000.;

/// Where they look, in degrees: to the other side's base. Read off the game's pictures of one turret of each side.
pub(crate) fn looks(team: Team) -> f64 {
    if team == Team::Red { 225. } else { 45. }
}

/// Their model: red's turrets have red ones.
pub(crate) fn model(o: &Options, team: Team) -> String {
    let red = o.colours.shown(team) == Team::Red;
    crate::unit::model(o, if red { "turretovergrowth_2" } else { "turretovergrowth" })
}
/// `age`: milliseconds since they came.
pub(crate) fn act(k: &Clips, age: f64) -> Act {
    // (the model first: the timings do not know that this clip is played slower than it was made)
    let own = || k.model.and_then(|m| Some(f64::from(m.clip_seconds(m.clip(name_hash("Phase2"))?, &Default::default()))));
    let grows = own().or_else(|| k.seconds("Phase2")).unwrap_or(0.) * 1000.;
    match age - LOW {
        t if t < 0. => k.once(&["Phase1", "Idle1"], age),
        t if t < grows => k.once(&["Phase2", "Idle1"], t),
        t => Act { loops: true, ..k.once(&["Phase3", "Phase2", "Idle1"], t - grows) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Colours;
    use ovr_player::format::*;
    use ovr_player::Replay;
    use ovr_scene::{Index, Timings};

    /// Around red's turret from 10 s to 400 s.
    fn game() -> Replay {
        let crystals = Unit {
            id: 0x4000_0001,
            kind: UnitKind::Other,
            team: Team::Red,
            name: Some(CRYSTALS.into()),
            owner: None,
            born: 10_000,
            gone: Some(400_000),
            killer: None,
            legs: vec![Leg { t: 10_000, speed: 0, path: vec![[1000, 2000]], dash: false }],
            hp: Steps::default(),
            hp_max: Steps::default(),
            strikes: Marks::default(),
            starts: Marks::default(),
            slots: vec![],
            windups: vec![],
            walked: 0,
            seen: Default::default(),
        };
        let mut r = Replay::default();
        let meta = Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        r.push(&write(&meta, &Tables::default(), None, None, &[Segment { units: vec![crystals], ..Default::default() }])).unwrap();
        r
    }
    #[test]
    fn a_team_sees_an_enemys_only_where_it_has_light() {
        let r = game();
        let there = |view, light: bool, t| {
            let (timings, index) = (Timings::default(), Index::default());
            let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view, follow: None, colours: Colours::default(), bare: &[], lit: &|_, at| light && at == [1000., 2000.] };
            crate::stage(&r, t, &o).actors.into_iter().map(|a| a.model).collect::<Vec<_>>()
        };
        let red = ["unit/turretovergrowth_2"];
        assert_eq!([there(Some(Team::Blue), true, 20_000.), there(None, false, 20_000.), there(Some(Team::Red), false, 20_000.)], [red; 3]);
        let turned = |team| looks(team).to_radians().sin();
        assert!(turned(Team::Blue) > 0. && turned(Team::Red) < 0., "each to the other's side");
        assert!(there(Some(Team::Blue), false, 20_000.).is_empty() && there(None, true, 9000.).is_empty());
        assert_eq!(r.units_for(None, 20_000.).count(), 0, "not on the flat maps");
    }
    #[test]
    fn they_are_as_dark_as_their_turret() {
        let (r, timings, index) = (game(), Timings::default(), Index::default());
        let o = Options { timings: &timings, index: &index, model: &|_| None, things: &[], ground: &|_, _| 0., view: None, follow: None, colours: Default::default(), bare: &[], lit: &|_, _| false };
        let s = crate::stage(&r, 20_000., &o);
        assert!(s.actors.iter().any(|a| a.model.contains("overgrowth")) && s.actors.iter().all(|a| !a.seen));
    }
    #[test]
    fn they_grow_for_as_long_as_the_clip_lasts() {
        let clips = ["Phase1", "Phase2", "Phase3"].map(|n| (name_hash(n), 240.));
        let known = ovr_scene::Timing { clips: clips.to_vec(), ..Default::default() };
        let k = Clips { t: Some(&known), ..Default::default() };
        let at = |age| act(&k, age);
        let first = |age: f64| at(age).clips[0];
        assert_eq!([5000., 60_000., 299_000., 301_000.].map(first), ["Phase1", "Phase2", "Phase2", "Phase3"].map(name_hash));
        assert_eq!(at(160_000.).t, 100.);
    }
}
