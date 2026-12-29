//! "My view": the camera goes where the player's own did while they played. It is worked out in `ovr_mouse::Mine`; here is only what the page has to
//! hand over and what it says meanwhile. All of it goes in pieces of a few milliseconds a picture: the page never stands still for it.
use crate::helpers::Switches;
use ovr_mouse::view::Order;
use ovr_mouse::{Game, Mine, Pieces, Place, Track, EVERY};
use ovr_player::format::Ms;
use ovr_player::Replay;
use std::rc::Rc;

/// (the game's scroll speed, units a second), learned from a recording and kept for the next one.
const KEPT: &str = "ovr-scroll";

#[derive(Default)]
pub enum MyView {
    /// It is not all there yet.
    #[default]
    Not,
    Reads(Reads),
    Works(Pieces<Result<Mine, &'static str>>),
    Here(Box<Mine>),
    /// Why there is none.
    Never(&'static str),
}
/// Out of the replay and the map: where everybody was, and how high the ground is.
pub struct Reads {
    who: [u8; 5],
    places: Vec<[[f64; 2]; 5]>,
    heights: Vec<f32>,
}
/// The ground is asked for so far apart, so many times each way.
const APART: f64 = 60.;
const WIDE: usize = 252;

impl MyView {
    pub fn at(&self, t: f64) -> Option<Place> {
        self.mine()?.at(t)
    }
    pub fn mine(&self) -> Option<&Mine> {
        if let MyView::Here(m) = self { Some(m) } else { None }
    }
    pub fn done(&self) -> bool {
        matches!(self, MyView::Here(_) | MyView::Never(_))
    }
    /// Goes on with it while there is time.
    pub fn go(&mut self, r: &Replay, track: &Rc<Track>, ground: impl Fn(f32, f32) -> f32, time_left: impl Fn() -> bool) {
        let Some(orders) = &r.orders else {
            *self = MyView::Never("not in this game: its clicks were not decoded");
            return;
        };
        match self {
            MyView::Not => {
                let first = orders.player - orders.player % 5;
                let mut others = (first..first + 5).filter(|p| *p != orders.player);
                let who = std::array::from_fn(|i| if i == 0 { orders.player } else { others.next().unwrap_or(orders.player) });
                *self = MyView::Reads(Reads { who, places: vec![], heights: vec![] });
            }
            MyView::Reads(x) => {
                let long = (f64::from(r.end()) / 1000. / EVERY) as usize;
                while x.heights.len() < WIDE * WIDE && time_left() {
                    let row = x.heights.len() / WIDE;
                    x.heights.extend((0..WIDE).map(|i| ground((i as f64 * APART) as f32, (row as f64 * APART) as f32)));
                }
                while x.places.len() < long && time_left() {
                    // (who is not there just now is where they were)
                    let mut at = x.places.last().copied().unwrap_or_default();
                    for c in r.champions(x.places.len() as f64 * EVERY * 1000.) {
                        if let Some(k) = x.who.iter().position(|w| *w == c.player) {
                            at[k] = c.at;
                        }
                    }
                    x.places.push(at);
                }
                if x.places.len() < long || x.heights.len() < WIDE * WIDE {
                    return;
                }
                let mut t: Ms = 0;
                let one = |o: &(Ms, [i16; 2])| {
                    t += o.0;
                    Order { t: f64::from(t) / 1000., at: o.1.map(f64::from) }
                };
                let heights = std::mem::take(&mut x.heights);
                let ground = move |p: [f64; 2]| {
                    let [i, j] = p.map(|v| (v / APART).round().clamp(0., (WIDE - 1) as f64) as usize);
                    f64::from(heights[j * WIDE + i])
                };
                let game = Game { orders: orders.to.iter().map(one).collect(), places: std::mem::take(&mut x.places), ground: Box::new(ground) };
                *self = MyView::Works(Mine::of(track.clone(), game, hint(track)));
            }
            MyView::Works(x) => match x.go(time_left) {
                Some(Ok(m)) => {
                    if let (Some((setting, speed)), Some(s)) = (m.learned(), Switches::storage()) {
                        let _ = s.set_item(KEPT, &format!("{setting} {speed:.0}"));
                    }
                    *self = MyView::Here(Box::new(m));
                }
                Some(Err(why)) => *self = MyView::Never(why),
                None => {}
            },
            MyView::Here(_) | MyView::Never(_) => {}
        }
    }
}
/// What another recording with the same scroll speed said.
fn hint(track: &Track) -> Option<f64> {
    let kept = Switches::storage()?.get_item(KEPT).ok()??;
    let (setting, speed) = kept.split_once(' ')?;
    if Some(setting.parse().ok()?) == track.setting(ovr_mouse::format::Setting::ScrollSpeed) { speed.parse().ok() } else { None }
}
