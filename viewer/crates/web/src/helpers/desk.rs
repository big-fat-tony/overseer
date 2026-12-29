//! Where helpers put what they draw. Nothing is drawn at once: when all have spoken, the rules of `ovr_player::calm` say what goes where, what gets
//! fainter and what is left out. A helper only says how important a thing is (`Rank`).
use crate::over::{self, mark, words, Float, Kind, FONT};
use ovr_player::calm::{stand, strengths, Area, Place, Rank};
use ovr_player::places::{Note, Places};
use ovr_player::room::Room;
use ovr_scene::stage::{Drawn, Shape};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::Location;
use wasm_bindgen::JsValue;
use web_sys::CanvasRenderingContext2d as Ctx;

type Draw = Box<dyn Fn(&Ctx, [f64; 2]) -> Result<(), JsValue>>;
/// Words over one picture.
pub struct Desk {
    notes: RefCell<Vec<(Note, f64, Draw)>>,
    /// Health bars, and the panels.
    taken: RefCell<Vec<Room>>,
    /// Only what stands still: it must not move because a bar passes.
    standing: RefCell<Vec<Room>>,
    /// The bar and the name of the champion the camera follows: nothing that stands still may cover them.
    followed: Cell<Option<Room>>,
    /// Whom the next words are about.
    who: Cell<Option<u64>>,
    /// How many there are of each so far.
    same: RefCell<HashMap<u64, u32>>,
    pub page: [f64; 2],
    /// How big the fight is, 0-1 (`calm::busy`).
    pub busy: f64,
}
impl Desk {
    /// `panels`: what lies fixed over the picture.
    pub fn new(page: [f64; 2], panels: &[Room], busy: f64) -> Desk {
        Desk {
            notes: RefCell::default(),
            followed: Cell::default(),
            who: Cell::default(),
            same: RefCell::default(),
            taken: RefCell::new(panels.to_vec()),
            standing: RefCell::new(panels.to_vec()),
            page,
            busy,
        }
    }
    /// Nothing may be written here.
    pub fn take(&self, rooms: impl IntoIterator<Item = Room>) {
        self.taken.borrow_mut().extend(rooms);
    }
    pub fn follow(&self, bar: Room) {
        self.followed.set(Some(bar));
    }
    /// Whom or what the next words or box are about: `desk.of(unit).put(..)`. By that it is known again in the next picture and keeps its place. Needed
    /// where one line of code writes about several things at once.
    pub fn of(&self, who: impl Hash) -> &Desk {
        self.who.set(Some(hash(&who)));
        self
    }
    /// `s`: what it says, without its digits, which change.
    #[track_caller]
    fn id(&self, s: &str) -> u64 {
        let from = Location::caller();
        let from = (from.file(), from.line(), from.column());
        if let Some(who) = self.who.take() {
            return hash(&(from, who));
        }
        let kind = hash(&(from, s.chars().filter(|c| !c.is_ascii_digit()).collect::<String>()));
        hash(&kind)
    }
    /// A box of that size around a place, drawn by `draw` around the place it gets. `far`: so many pixels it may go up or down.
    #[track_caller]
    pub fn put(&self, rank: Rank, at: [f64; 2], size: [f64; 2], far: f64, alpha: f64, draw: impl Fn(&Ctx, [f64; 2]) -> Result<(), JsValue> + 'static) {
        let id = self.id("");
        self.add(Note { id, rank, at, size, far, rise: None, born: 0. }, alpha, draw);
    }
    fn add(&self, mut n: Note, alpha: f64, draw: impl Fn(&Ctx, [f64; 2]) -> Result<(), JsValue> + 'static) {
        // (two of the same, as two hits for as much at the same time: the first, the second)
        let mut all = self.same.borrow_mut();
        let nth = all.entry(n.id).or_default();
        *nth += 1;
        n.id = hash(&(n.id, *nth));
        if alpha > 0.02 {
            self.notes.borrow_mut().push((n, alpha.min(1.), Box::new(draw)));
        }
    }
    /// Words around a place.
    #[allow(clippy::too_many_arguments)]
    #[track_caller]
    pub fn say(&self, c: &Ctx, rank: Rank, s: impl Into<String>, at: [f64; 2], size: f64, colour: &'static str, alpha: f64) {
        let s = s.into();
        let (id, wide) = (self.id(&s), width(c, &s, size));
        self.add(Note { id, rank, at, size: [wide + 2., size], far: 3.5 * size, rise: None, born: 0. }, alpha, move |c, p| words(c, &s, p[0], p[1], size, colour));
    }
    /// A number over a head.
    pub fn float(&self, c: &Ctx, f: Float) {
        let Float { id, at, text, colour, size, alpha, rise, coin } = f;
        let beside = if coin { size } else { 0. };
        let wide = width(c, &text, size) + beside;
        self.add(Note { id: hash(&id), rank: Rank::Number, at, size: [wide + 2., size], far: 3.5 * size, rise: Some(rise), born: id.1.into() }, alpha, move |c, p| {
            if coin {
                over::coin(c, p[0] + (wide - size) / 2., p[1], size)?;
            }
            words(c, &text, p[0] - beside / 2., p[1], size, colour)
        });
    }
    /// Room for a panel that stands still. None: no room is left, so draw nothing.
    pub fn stand(&self, place: Place, size: [f64; 2]) -> Option<Room> {
        let r = stand(place, size, &self.standing.borrow(), self.followed.get(), self.page)?;
        self.standing.borrow_mut().push(r);
        self.take([r]);
        mark(Kind::Plate, || r);
        Some(r)
    }
    pub fn corner(&self, size: [f64; 2]) -> Option<Room> {
        self.stand(Place::Corner, size)
    }
    /// Only decides the places, at one of `Places::steps`.
    pub fn step(self, places: &mut Places, t: f64) {
        let plain: Vec<Note> = self.notes.into_inner().iter().map(|n| n.0).collect();
        places.step(t, &plain, &self.taken.into_inner(), self.page, self.busy);
    }
    /// Draws it all. `places`: as of the last step, `t`: the time in the game.
    pub fn draw(self, c: &Ctx, places: &mut Places, t: f64) -> Result<(), JsValue> {
        let notes = self.notes.into_inner();
        let plain: Vec<Note> = notes.iter().map(|n| n.0).collect();
        c.set_text_align("center");
        c.set_text_baseline("middle");
        let places = places.shown(t, &plain, &self.taken.into_inner(), self.page, self.busy);
        for ((n, alpha, draw), at) in notes.iter().zip(places) {
            if let Some(at) = at {
                c.set_global_alpha(*alpha);
                mark(Kind::At(n.id), || [n.at[0], n.at[1], at[0], at[1]]);
                draw(c, at)?;
            }
        }
        c.set_global_alpha(1.);
        Ok(())
    }
}
fn hash(x: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}
thread_local! {
    /// How wide words are, for one picture: many moments before it have the same (the font itself may arrive later).
    static WIDE: RefCell<HashMap<(u64, String), f64>> = RefCell::default();
}
/// A new picture begins.
pub fn measure_anew() {
    WIDE.with_borrow_mut(HashMap::clear);
}
pub fn font(c: &Ctx, size: f64) {
    c.set_font(&format!("700 {size}px {FONT}"));
}
/// How wide words of that size are. (It leaves the font as it is, or sets it.)
pub fn width(c: &Ctx, s: &str, size: f64) -> f64 {
    WIDE.with_borrow_mut(|all| {
        *all.entry((size.to_bits(), s.into())).or_insert_with(|| {
            font(c, size);
            c.measure_text(s).map_or(0., |m| m.width())
        })
    })
}

/// Places all over a shape, close enough to tell whether any of it is in the picture.
fn places(s: &Shape) -> Vec<[f32; 2]> {
    let mix = |a: [f32; 2], b: [f32; 2]| -> Vec<[f32; 2]> {
        (0..=16).map(|i| i as f32 / 16.).map(|k| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]).collect()
    };
    let round = |at: [f32; 2], all: &[f32]| {
        let turns = (0..32).map(|i| (i as f32 * std::f32::consts::TAU / 32.).sin_cos());
        turns.flat_map(|(s, c)| all.iter().map(move |r| [at[0] + r * c, at[1] + r * s])).collect()
    };
    match *s {
        Shape::Disc { at, radius, inner, .. } if inner > 0.9 => round(at, &[radius]),
        Shape::Ring { at, radius, .. } => round(at, &[radius]),
        Shape::Disc { at, radius, .. } | Shape::Fan { at, to: radius, .. } => round(at, &[0., radius / 3., radius * 2. / 3., radius]),
        Shape::Band { from, to, .. } => mix(from, to),
        Shape::Piece { from, to } => [mix(from[0], to[0]), mix(from[1], to[1])].concat(),
        Shape::Bolt { at, tail, .. } => mix([at[0], at[2]], [tail[0], tail[2]]),
        Shape::Beam { from, to, .. } => mix([from[0], from[2]], [to[0], to[2]]),
    }
}

/// Shapes on the ground, by importance.
#[derive(Default)]
pub struct Ground([Vec<Drawn>; Rank::ALL.len()]);
/// The strongest a line, and an area, of the later ranks gets, and how thick such a line is of what it asked for.
const LINE: f32 = 0.6;
const FILL: f32 = 0.22;
const THIN: f32 = 0.7;
impl Ground {
    /// Where to put shapes of that importance.
    pub fn at(&mut self, rank: Rank) -> &mut Vec<Drawn> {
        &mut self.0[rank as usize]
    }
    /// Everything as it is to be drawn, the most important last and so on top. `there`: whether a place on the ground is in the picture.
    pub fn settle(self, busy: f64, there: impl Fn([f32; 2]) -> bool) -> Vec<Drawn> {
        let mut all: Vec<(Rank, Drawn)> = Rank::ALL.into_iter().zip(self.0).rev().flat_map(|(r, v)| v.into_iter().map(move |d| (r, d))).collect();
        for (_, d) in all.iter_mut().filter(|(r, _)| !r.first()) {
            let line = match &mut d.shape {
                Shape::Disc { inner, .. } if *inner > 0.9 => {
                    *inner = 1. - (1. - *inner) * THIN;
                    true
                }
                Shape::Ring { wide, .. } => {
                    *wide *= THIN;
                    true
                }
                Shape::Disc { .. } => false,
                Shape::Band { half, .. } => *half < 12.,
                Shape::Fan { from, to, .. } => *to - *from < 12.,
                _ => true,
            };
            d.colour[3] = d.colour[3].min(if line { LINE } else { FILL });
        }
        let area = |(rank, d): &(Rank, Drawn)| {
            let (at, edges) = match d.shape {
                Shape::Disc { at, radius, inner, .. } => (at.map(f64::from), Some([(radius * inner) as f64, radius as f64])),
                Shape::Ring { at, radius, wide, .. } => (at.map(f64::from), Some([(radius - wide) as f64, radius as f64])),
                _ => ([0.; 2], None),
            };
            Area { rank: *rank, at, edges, alpha: d.colour[3] as f64, there: places(&d.shape).into_iter().any(&there) }
        };
        let strong = strengths(&all.iter().map(area).collect::<Vec<_>>(), busy);
        for ((_, d), s) in all.iter_mut().zip(strong) {
            d.colour[3] *= s as f32;
        }
        all.into_iter().map(|(_, d)| d).filter(|d| d.colour[3] > 0.02).collect()
    }
}
