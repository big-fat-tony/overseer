//! What two in the death realm see of each other: see `ovr_player::Replay::realms`. Asked with the walls and the brush, as from any champion.
use ovr_player::format::*;
use ovr_player::{Replay, SIGHT};
use ovr_scene::sight::{Cover, Watcher};

/// Lets those in there see each other, if one of them is followed. If somebody else is, nothing changes, for nobody sees in from outside. If nobody is
/// followed, what those of the team see whose eyes are chosen. To be called whenever one of these may have changed; it is quick if not.
pub fn look_inside(r: &mut Replay, cover: &Cover, follow: Option<u8>) {
    let of = (follow, r.looking(), r.loaded(), cover.side());
    if !r.besides_for(of) {
        let spans = inside(r, cover, follow, of.1);
        r.sees_besides(of, spans);
    }
}
fn inside(r: &Replay, cover: &Cover, follow: Option<u8>, team: Option<Team>) -> Vec<(u8, Ms, Ms)> {
    if cover.side() == 0 {
        return vec![];
    }
    let counts = |me: u8, other: u8| follow.map_or(team == Some(crate::spells::side(me)), |f| [me, other].contains(&f));
    let mut out: Vec<(u8, Ms, Ms)> = vec![];
    for (me, other, from, to) in r.realms().into_iter().filter(|x| counts(x.0, x.1)) {
        for t in (from..to).step_by(PLACE_MS as usize).filter(|t| sees(r, cover, me, other, *t)) {
            let end = (t + PLACE_MS).min(to);
            match out.last_mut() {
                Some(l) if (l.0, l.2) == (other, t) => l.2 = end,
                _ => out.push((other, t, end)),
            }
        }
    }
    out
}
fn sees(r: &Replay, cover: &Cover, me: u8, other: u8, t: Ms) -> bool {
    let place = |h: u8| r.place_of(h.into(), t.into()).map(|p| p.map(|v| v as f32));
    let (Some(at), Some(there)) = (place(me), place(other)) else { return false };
    !r.stealthy(other, t) && cover.sees(&Watcher { at, range: SIGHT as f32, over_walls: false }, there)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovr_scene::Ground;

    /// 20 x 20 squares of 50; brush at x 600 to 749, a wall at x 850 to 899.
    fn cover() -> Cover {
        let cells = (0..400).map(|i| if (12..15).contains(&(i % 20)) { 2 } else if i % 20 == 17 { 1 } else { 0 }).collect();
        Cover::new(&Ground { low: [0.; 2], cell: 50., width: 20, height: 20, heights: vec![0.; 400], cells })
    }
    /// 5 takes 0 in from 1 s to 3 s. 5 stands at x 100 and 0 at `x`; the recording has 0 not seen from 1 s on. When does red see 0 at 0.9, 1, 2, 2.9 and 3 s?
    fn red(x: i16, realm: bool, eyes: Option<Team>, follow: Option<u8>, change: impl Fn(&mut Champion)) -> [bool; 5] {
        let mut champions = vec![Champion { places: Places::new(&[[100, 100]; 301]), ..Default::default() }; 10];
        champions[0] = Champion { places: Places::new(&[[x, 100]; 301]), seen: vec![(0, 1000)], ..Default::default() };
        change(&mut champions[0]);
        let meta = Meta { end: SEGMENT_MS, players: vec![Player::default(); 10], ..Default::default() };
        let mut r = Replay::default();
        r.push(&write(&meta, &Tables::default(), None, None, &[Segment { champions, ..Default::default() }])).unwrap();
        if realm {
            let mut on = vec![vec![]; 10];
            for h in [0, 5] {
                on[h] = vec![Effect { t: 1000, t1: 3000, name: 0, by: Some(5) }];
            }
            r.take(Section::Lasting(Lasting { names: vec!["mordekaiserr_insidespiritrealm".into()], on }));
        }
        r.look_with(eyes);
        look_inside(&mut r, &cover(), follow);
        [900., 1000., 2000., 2900., 3000.].map(|t| r.visible_to(Some(Team::Red), 0, t))
    }
    const RED: Option<Team> = Some(Team::Red);
    const PLAIN: [bool; 5] = [true, false, false, false, false];
    const INSIDE: [bool; 5] = [true, true, true, true, false];

    #[test]
    fn only_who_is_in_there_sees_in() {
        assert_eq!([RED, None].map(|eyes| red(300, true, eyes, Some(5), |_| ())), [INSIDE; 2], "followed in there");
        assert_eq!(red(300, true, RED, Some(0), |_| ()), INSIDE, "the other one is followed");
        assert_eq!([RED, None].map(|eyes| red(300, true, eyes, Some(6), |_| ())), [PLAIN; 2], "a teammate outside is followed");
        assert_eq!(red(300, true, RED, None, |_| ()), INSIDE, "nobody is followed, with the team's eyes");
        assert_eq!([Some(Team::Blue), None].map(|eyes| red(300, true, eyes, None, |_| ())), [PLAIN; 2], "with others' eyes");
        assert_eq!(red(300, false, RED, Some(5), |_| ()), PLAIN, "the recording does not say what lasts on whom");
    }
    #[test]
    fn brush_walls_and_stealth_hide_in_there_too() {
        assert_eq!(red(700, true, RED, Some(5), |_| ()), PLAIN, "in the brush");
        assert_eq!(red(800, true, RED, Some(5), |_| ()), INSIDE, "behind the brush");
        assert_eq!(red(950, true, RED, Some(5), |_| ()), PLAIN, "behind the wall");
        assert_eq!(red(300, true, RED, Some(5), |c| c.stealth = vec![(1500, 2500)]), [true, true, false, true, false]);
    }
}
