//! Miss Fortune's Q: the cone behind the first target, the bounce to a champion that is on offer, and where the last one went.
//! What it says is in `ovr_player::bounce`.
use super::{Ground, Helper, Now, Paper};
use crate::over::words;
use ovr_player::bounce::Word;
use ovr_player::calm::Rank;
use ovr_player::format::Went;
use ovr_player::Replay;
use ovr_scene::stage::{Drawn, Shape};
use std::f32::consts::PI;
use wasm_bindgen::JsValue;

const ID: &str = "q-bounce";
pub const LIST: &[Helper] = &[Helper {
    id: ID,
    group: "Spells and dodging",
    name: "Miss Fortune's Q bounce",
    tip: "Gold: Q the marked minion now and it bounces to that champion, going by where everybody your team sees stands and walks at this moment. If they turn it can still miss. Orange: the ground where the bounce looks for somebody, the darker part first. After a Q the line shows where it went. Green: a champion, white: something else, red: nobody",
    on: false,
}];
/// Whether this game has any use for a switch.
pub fn there(id: &str, r: &Replay) -> bool {
    id != ID || r.bounces().is_some()
}

/// The watcher's colours.
const ORANGE: [f32; 3] = [1., 0.63, 0.2];
const GOLD: [f32; 3] = [1., 0.85, 0.2];
const GREEN: [f32; 3] = [0.20, 0.79, 0.54];
const RED: [f32; 3] = [0.94, 0.35, 0.39];
const WHITE: [f32; 3] = [0.93, 0.93, 0.93];
const GOLD_WORDS: &str = "#ffd933";

fn flat(p: [f64; 2]) -> [f32; 2] {
    p.map(|x| x as f32)
}
fn lies(shape: Shape, [r, g, b]: [f32; 3], alpha: f32) -> Drawn {
    Drawn { shape, colour: [r, g, b, alpha], glows: false, lit: 0. }
}
/// The cones behind `at`, seen from `from`: the first one darker, the short wide one as light as the second, a line where they end.
fn cone(n: &Now, from: [f64; 2], at: [f64; 2], out: &mut Vec<Drawn>) {
    let Some(rule) = n.replay.bounces().map(|b| &b.rule) else { return };
    let [(first, long), (second, _), (wide, short)] = rule.cones[..] else { return };
    let turn = (at[0] - from[0]).atan2(at[1] - from[1]) as f32;
    let fan = |from: f32, to: f32, half: u16| Shape::Fan { at: flat(at), from, to, turn, angle: f32::from(half).to_radians(), body: f32::from(rule.champion) };
    let (long, short) = (f32::from(long), f32::from(short));
    out.push(lies(fan(0., short, wide), ORANGE, 0.2));
    out.push(lies(fan(short, long, second), ORANGE, 0.2));
    // (over the others: 0.42 in all)
    out.push(lies(fan(0., long, first), ORANGE, 0.275));
    out.push(lies(fan(long - 5., long, second), ORANGE, 0.8));
}
/// A line to somebody, and a ring around them once it is there.
fn line(from: [f64; 2], to: [f64; 2], c: [f32; 3], there: bool, out: &mut Vec<Drawn>) {
    out.push(lies(Shape::Band { from: flat(from), to: flat(to), half: 4.5 }, c, 0.95));
    if there {
        out.push(lies(Shape::Disc { at: flat(to), radius: 70., inner: 6. / 7., turn: 0., angle: PI }, c, 1.));
    }
}

pub fn shapes(n: &Now, out: &mut Ground) {
    let Some(me) = n.me.filter(|_| n.on.on(ID)) else { return };
    if let Some(s) = n.replay.bounced(me, n.t) {
        cone(n, s.from, s.at, out.at(Rank::Danger));
        if let Some((to, went, there)) = s.to {
            let c = match went {
                Went::Champion(_) => GREEN,
                Went::Other => WHITE,
                Went::Nowhere => RED,
            };
            line(s.at, to, c, there, out.at(Rank::Danger));
        }
    } else if let Some(o) = n.replay.bounce(me, n.t) {
        cone(n, o.from, o.at, out.at(Rank::Danger));
        // (which minion now, as with last hits: fainter than their rings it would be taken for another)
        let out = out.at(Rank::LastHit);
        line(o.at, o.to, GOLD, true, out);
        // the one to shoot
        out.push(lies(Shape::Disc { at: flat(o.at), radius: 58., inner: 0.8, turn: 0., angle: PI }, GOLD, 1.));
    }
}

pub fn write(n: &Now, p: &Paper) -> Result<(), JsValue> {
    let Some(me) = n.me.filter(|_| n.on.on(ID)) else { return Ok(()) };
    let name = |h: u8| n.replay.meta().and_then(|m| m.players.get(h as usize)).map_or("a champion", |p| p.name.as_str());
    let offer = n.replay.bounce(me, n.t);
    let (rank, says, colour) = if let Some(o) = offer {
        if let Some([x, y]) = (p.pixel)(o.at, 0.) {
            // (on that minion or not at all: beside it, it would name another)
            let size = 20. * p.k;
            p.desk.put(Rank::LastHit, [x, y + 6. * p.k], [size, size], 0.6 * size, 1., move |c, [x, y]| words(c, "Q", x, y, size, GOLD_WORDS));
        }
        (Rank::Danger, format!("Q the marked minion: bounces to {}", name(o.champion)), GOLD_WORDS)
    } else {
        match n.replay.bounce_word(me, n.t) {
            Some(Word::Hit(h)) => (Rank::Fight, format!("Q bounce hit {}", name(h)), "#33c98a"),
            Some(Word::Elsewhere) => (Rank::Fight, "Q did not bounce to them".into(), GOLD_WORDS),
            Some(Word::Missed) => (Rank::Fight, "Q bounce missed".into(), "#f05963"),
            None => return Ok(()),
        }
    };
    if let Some([x, y]) = n.replay.whereabouts(me.into(), n.t).and_then(|at| (p.pixel)(at, 0.)) {
        p.say(rank, says, [x, y + 80. * p.k], 15., colour);
    }
    Ok(())
}
