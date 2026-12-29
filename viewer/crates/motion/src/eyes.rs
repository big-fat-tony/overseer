//! Which ground a team sees at a time, asked place by place.
use ovr_player::format::Team;
use ovr_player::{Eye, Replay};
use ovr_scene::sight::{Cover, Watcher};
use std::cell::RefCell;
use std::rc::Rc;

/// So many moments are kept: shots fly some seconds.
const KEPT: usize = 128;
type Kept = (Team, i64, Rc<Vec<Watcher>>);

/// Who sees for `team` at `t`, wards that are blinded left out.
pub fn watchers(r: &Replay, cover: &Cover, team: Team, t: f64) -> Vec<Watcher> {
    let watcher = |e: &Eye| Watcher { at: e.0.map(|v| v as f32), range: e.1 as f32, over_walls: e.2 };
    r.eyes(t, team, |e, at| cover.sees(&watcher(e), at.map(|v| v as f32))).iter().map(watcher).collect()
}
/// Who sees for a team, ten times a second, kept for as long as the same is asked again.
#[derive(Default)]
pub struct Eyes {
    /// How much of the file was there, and what was asked for last.
    kept: RefCell<(u32, Vec<Kept>)>,
}
impl Eyes {
    fn of(&self, r: &Replay, cover: &Cover, team: Team, t: f64) -> Rc<Vec<Watcher>> {
        let (tick, mut k) = ((t.max(0.) / 100.).floor() as i64, self.kept.borrow_mut());
        if k.0 != r.loaded() {
            *k = (r.loaded(), vec![]);
        }
        if let Some(x) = k.1.iter().find(|x| (x.0, x.1) == (team, tick)) {
            return x.2.clone();
        }
        let new = Rc::new(watchers(r, cover, team, tick as f64 * 100.));
        if k.1.len() >= KEPT {
            k.1.remove(0);
        }
        k.1.push((team, tick, new.clone()));
        new
    }
    /// Another replay.
    pub fn forget(&self) {
        *self.kept.borrow_mut() = Default::default();
    }
    /// Does `team` see this place then? Without the map nobody knows: no.
    pub fn lit(&self, r: &Replay, cover: &Cover, team: Team, t: f64, at: [f64; 2]) -> bool {
        cover.side() > 0 && self.of(r, cover, team, t).iter().any(|w| cover.sees(w, at.map(|v| v as f32)))
    }
}
