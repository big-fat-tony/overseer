//! The round as a piece of a replay, written anew for every picture: what the replay viewer needs to draw it with the champions, their walk, their casts
//! and the spells as in a game. The player is number 0, the enemies are 5 and up.
use crate::book::Shot;
use crate::game::{Game, Walker, STEP};
use crate::shot::Live;
use crate::{far, At};
use ovr_format::{Cast, Champion, Leg, Marks, Meta, Ms, Places, Player, PlayerTable, Point, Projectile, Segment, Steps, Tables, Team, Unit, UnitKind, Who, AROUND_MS, FLOWN_MS, PLACE_MS, PLAYERS, SEGMENT_MS, SLOT_PART};
use std::collections::VecDeque;

/// Enemies have these numbers.
pub const FIRST_FOE: usize = 5;
/// The player's Flash.
const FLASH_SLOT: u8 = 5;
/// So many places are foretold: what a walk looks ahead for its next foot.
const AHEAD: usize = 12;
const STEPS: usize = (SEGMENT_MS / PLACE_MS) as usize;
const _: () = assert!(PLACE_MS.is_multiple_of(STEP), "each place falls on a step of the round");

pub(crate) fn point(p: At) -> Point {
    p.map(|x| x.round().clamp(-32000., 32000.) as i16)
}
/// Which way from north to the east, in tenths of a degree.
pub(crate) fn turn(from: At, to: At) -> i32 {
    ((to[0] - from[0]).atan2(to[1] - from[1]).to_degrees() * 10.).round() as i32
}

/// Who plays, for the viewer's names and figures. `me`: Data Dragon's id and name, `skin`: its number.
pub fn meta(me: (&str, &str), skin: u32, g: &Game) -> Meta {
    let one = |c: &str, n: &str| Player { champion: c.into(), name: n.into(), ..Default::default() };
    let mut players = vec![Player::default(); PLAYERS];
    players[0] = Player { skin: Some(skin as u16), ..one(me.0, me.1) };
    for (p, f) in players[FIRST_FOE..].iter_mut().zip(&g.foes) {
        *p = one(f.champion, f.name);
    }
    // (longer than anybody plays)
    Meta { players, pov: Some(0), end: 24 * 3_600_000, ..Default::default() }
}
pub fn tables() -> Tables {
    // (their sizes are those of the first rank)
    Tables { players: vec![PlayerTable { level: Steps::new([(0, 1)]), ..Default::default() }; PLAYERS], ..Default::default() }
}

/// One champion's past.
#[derive(Default)]
pub(crate) struct Track {
    /// At each PLACE_MS since the start.
    places: Vec<At>,
    /// Which of them are a blink's end.
    jumps: Vec<usize>,
    look: VecDeque<(Ms, i32)>,
    walked: f64,
}
impl Track {
    /// Where somebody is at a step of the round. `jumped`: there from the last place on; `looks`: which way, if not the one they walk.
    pub(crate) fn note(&mut self, now: Ms, w: &Walker, jumped: bool, looks: Option<i32>) {
        let at = (now / PLACE_MS) as usize;
        if self.places.len() <= at {
            self.places.push(w.at);
            if now.is_multiple_of(SEGMENT_MS) {
                let last = &self.places[self.places.len().saturating_sub(STEPS + 1)..];
                self.walked += last.windows(2).map(|p| far(p[0], p[1])).filter(|d| *d < 150.).sum::<f64>();
            }
        }
        if jumped {
            // it is there from the last place on: shown at once, and not a moment too late
            self.places[at] = w.at;
            self.jumps.push(at);
        }
        match looks {
            Some(way) => self.looks(now, way),
            None if !w.stands() => self.looks(now, turn(w.at, w.to)),
            None => {}
        }
    }
    fn looks(&mut self, t: Ms, way: i32) {
        if self.look.back().is_none_or(|l| l.1 != way) {
            self.look.push_back((t, way));
            // (from three seconds before the segment on; more than enough)
            while self.look.len() > 400 {
                self.look.pop_front();
            }
        }
    }
    /// As a segment wants it, at `now` with the way it is on.
    pub(crate) fn champion(&self, now: Ms, w: &Walker) -> Champion {
        let first = (now / SEGMENT_MS) as usize * STEPS;
        let mut v: Vec<Point> = self.places.iter().skip(first).map(|p| point(*p)).collect();
        let (last, gone) = (self.places.last().copied().unwrap_or(w.at), now % PLACE_MS);
        // on a straight line from the last known place through where it is now
        let k = f64::from(PLACE_MS) / f64::from(gone.max(1));
        let left = PLACE_MS - gone;
        let next = if gone == 0 { w.after(left.into()) } else { [0, 1].map(|i| last[i] + (w.at[i] - last[i]) * k) };
        v.push(point(next));
        v.extend((1..AHEAD).map(|i| point(w.after(f64::from(left + i as Ms * PLACE_MS)))));
        v.truncate(STEPS + 1);
        let from = (now / SEGMENT_MS * SEGMENT_MS).saturating_sub(AROUND_MS);
        let old = self.look.iter().rev().find(|l| l.0 <= from).map(|l| (from, l.1));
        Champion {
            places: Places::new(&v),
            jumps: self.jumps.iter().filter(|j| **j >= first).map(|j| (*j - first) as u16).collect(),
            look: Steps::new(old.into_iter().chain(self.look.iter().filter(|l| l.0 > from).copied())),
            walked: self.walked as u32,
            ..Default::default()
        }
    }
}

/// Takes down a round while it goes on.
#[derive(Default)]
pub struct Film {
    tracks: Vec<Track>,
    blinks: usize,
}
impl Film {
    /// Lets the round go on, and takes it down.
    pub fn go_on(&mut self, g: &mut Game, ms: f64) -> Vec<crate::game::Event> {
        if self.tracks.is_empty() {
            self.tracks.resize_with(1 + g.foes.len(), Track::default);
            self.note(g);
        }
        let mut events = vec![];
        let mut left = ms;
        while left > 0. && !g.over() {
            // no farther than to the next place at once
            let some = left.min(f64::from(PLACE_MS - g.now() as Ms % PLACE_MS));
            left -= some;
            events.extend(g.go_on(some));
            self.note(g);
        }
        events
    }
    fn note(&mut self, g: &Game) {
        let now = g.now() as Ms;
        let blinked = g.blinks.len() > self.blinks;
        self.blinks = g.blinks.len();
        let walks = std::iter::once(&g.me).chain(g.foes.iter().map(|f| &f.walk));
        for (i, (k, w)) in self.tracks.iter_mut().zip(walks).enumerate() {
            let came = i.checked_sub(1).is_some_and(|f| g.foes[f].came.is_some_and(|c| c > 0 && (c.div_ceil(PLACE_MS) * PLACE_MS) == now));
            let cast = i.checked_sub(1).and_then(|f| g.under.iter().rev().find(|u| u.foe == f && now < u.live.goes as Ms));
            k.note(now, w, i == 0 && blinked || came, cast.map(|u| turn(u.live.from, u.live.to)));
        }
    }
    /// The segment the round is in, as far as it goes.
    pub fn segment(&self, g: &Game) -> Segment {
        let now = g.now() as Ms;
        let t0 = now / SEGMENT_MS * SEGMENT_MS;
        let mut champions = vec![Champion::default(); PLAYERS];
        let walks = std::iter::once((0, &g.me)).chain(g.foes.iter().enumerate().map(|(i, f)| (FIRST_FOE + i, &f.walk)));
        // (who has not come yet is nowhere)
        let here = |h: usize| h.checked_sub(FIRST_FOE).is_none_or(|i| g.foes[i].came.is_some());
        for ((h, w), k) in walks.zip(&self.tracks).filter(|x| here(x.0 .0)) {
            champions[h] = k.champion(now, w);
        }
        let all = || g.past.iter().map(|p| (&p.live, p.foe, p.hit)).chain(g.under.iter().map(|u| (&u.live, u.foe, None)));
        let mut casts: Vec<Cast> = all().filter(|(l, ..)| l.begins as Ms + AROUND_MS > t0).flat_map(|(l, f, _)| std::iter::once(cast(l, f)).chain(along(l, f))).collect();
        casts.sort_by_key(|c| c.t);
        for (t, to) in g.blinks.iter().filter(|b| b.0 + AROUND_MS > t0) {
            casts.push(Cast { by: 0, slot: FLASH_SLOT, t: *t, aim: Some(point(*to)), target: None, stopped: false, spell: "SummonerFlash".into(), windup: 0, total: 0, until: None });
        }
        let flies = |l: &Live| l.flies() && l.leaves() as Ms <= now && l.leaves() as Ms + FLOWN_MS > t0;
        let projectiles = all().filter(|(l, ..)| flies(l)).map(|(l, f, hit)| shot(l, f, hit)).collect();
        let units = g.wards.iter().enumerate().map(|(i, at)| ward((PLAYERS + i) as Who, *at)).collect();
        Segment { t0, champions, casts, projectiles, units, ..Default::default() }
    }
}
fn ward(id: Who, at: At) -> Unit {
    Unit {
        id,
        kind: UnitKind::WardControl,
        team: Team::Blue,
        name: None,
        owner: Some(0),
        born: 0,
        gone: None,
        killer: None,
        legs: vec![Leg { t: 0, speed: 0, path: vec![point(at)], dash: false }],
        hp: Steps::new([(0, 4)]),
        hp_max: Steps::new([(0, 4)]),
        strikes: Marks::default(),
        starts: Marks::default(),
        slots: vec![],
        windups: vec![],
        walked: 0,
        seen: Default::default(),
    }
}
pub(crate) fn cast(l: &Live, foe: usize) -> Cast {
    let windup = l.shot.cast.round() as u16;
    Cast {
        by: (FIRST_FOE + foe) as u8,
        slot: l.shot.slot,
        t: l.begins as Ms,
        aim: Some(point(l.to)),
        target: None,
        stopped: false,
        spell: l.shot.spell.clone(),
        windup,
        total: windup.max(250),
        until: None,
    }
}
/// What goes off together with it and has the look: as a replay has it, a cast of its own.
pub(crate) fn along(l: &Live, foe: usize) -> Option<Cast> {
    let (spell, windup) = l.shot.part.clone()?;
    let windup = windup.round() as u16;
    Some(Cast { slot: SLOT_PART, t: (l.goes as Ms).saturating_sub(windup.into()), spell, windup, total: windup, ..cast(l, foe) })
}
pub(crate) fn shot(l: &Live, foe: usize, hit: Option<f64>) -> Projectile {
    let Shot { slot, area, missile, .. } = &l.shot;
    Projectile {
        by: (FIRST_FOE + foe) as u8,
        slot: *slot,
        t: l.leaves() as Ms,
        from: point(l.from),
        to: point(l.to),
        speed: area.speed.unwrap_or(0.) as u16,
        end: Some(hit.unwrap_or(l.ends) as Ms),
        spell: missile.clone(),
    }
}

/// These check that the replay viewer reads what is written here as it is meant.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{tests::{quiet, round}, Mode, Settings};
    use crate::shot::tests::named;
    use crate::lane::MIDDLE;
    use ovr_format::Section;
    use ovr_player::Replay;

    fn replay(g: &Game) -> Replay {
        let mut r = Replay::default();
        r.take(Section::Meta(meta(("Ashe", "Ashe"), 0, g)));
        r.take(Section::Tables(tables()));
        r
    }
    fn show(r: &mut Replay, f: &Film, g: &Game) {
        r.take(Section::Segment(f.segment(g)));
    }
    fn at(r: &Replay, h: u8, t: f64) -> At {
        r.champions(t).iter().find(|c| c.player == h).unwrap().at
    }

    #[test]
    fn everybody_is_where_they_are_at_every_moment() {
        let mut g = round(Mode::Practice(8), &["ball", "slow", "blast"], 3);
        let (mut r, mut f) = (replay(&g), Film::default());
        for i in 0..500 {
            if i % 9 == 0 {
                let (s, c) = f64::from(i).sin_cos();
                g.go([MIDDLE[0] + 500. * s, MIDDLE[1] + 500. * c]);
            }
            f.go_on(&mut g, 16.7);
            if i % 7 == 0 {
                show(&mut r, &f, &g);
                assert!(far(at(&r, 0, g.now()), g.me.at) < 2.);
                for (j, x) in g.foes.iter().enumerate() {
                    assert!(far(at(&r, (5 + j) as u8, g.now()), x.walk.at) < 2.);
                }
                assert_eq!(r.champions(g.now()).len(), 4);
            }
        }
    }
    #[test]
    fn wards_stand_in_the_brushes() {
        let brush = [MIDDLE[0] + 700., MIDDLE[1] - 900.];
        let mut g = quiet(round(Mode::Survive, &["ball"], 3)).with_brush(&[brush]);
        let (mut r, mut f) = (replay(&g), Film::default());
        for _ in 0..3 {
            f.go_on(&mut g, 7000.);
            show(&mut r, &f, &g);
            let v: Vec<_> = r.units(g.now()).map(|u| (u.unit.kind, u.unit.team, u.at)).collect();
            assert_eq!(v, [(UnitKind::WardControl, Team::Blue, brush)]);
        }
    }
    #[test]
    fn what_has_the_look_of_a_beam_goes_off_with_it() {
        let beam = Shot { part: Some(("flashmis".into(), 500.)), ..named("flash") };
        let mut g = Game::new(&Settings { mode: Mode::Practice(1), speed: 350., middle: MIDDLE, shots: vec![beam], seed: 3 }, Box::new(|_, _| true));
        let (mut r, mut f) = (replay(&g), Film::default());
        while g.under.is_empty() {
            f.go_on(&mut g, 17.);
        }
        f.go_on(&mut g, 600.);
        show(&mut r, &f, &g);
        let goes = g.under[0].live.goes as Ms;
        let parts: Vec<_> = r.cast_parts(goes.into(), 3000).map(|c| (c.spell.as_str(), c.t, c.windup)).collect();
        assert_eq!(parts, [("flashmis", goes - 500, 500)]);
        assert!(r.casts(goes.into(), 3000).all(|c| c.spell == "flash"), "it is no spell of its own");
    }
    #[test]
    fn who_comes_later_is_not_there_before() {
        let mut g = quiet(round(Mode::Survive, &["ball", "blast"], 3));
        let (mut r, mut f) = (replay(&g), Film::default());
        let mut seen = 0;
        while seen < 40 {
            // (in long steps until then)
            let ms = if g.now() < 11_900. { 90. } else { 7. };
            f.go_on(&mut g, ms);
            show(&mut r, &f, &g);
            let there = r.champions(g.now()).iter().find(|c| c.player == 6).map(|c| c.at);
            assert_eq!(there.is_some(), g.level() > 1, "at {}", g.now());
            if let Some(p) = there {
                assert!(far(p, g.foes[1].walk.at) < 3., "{p:?} {:?} at {}", g.foes[1].walk.at, g.now());
                seen += 1;
            }
        }
    }
    #[test]
    fn what_flies_is_where_it_hits() {
        let mut g = round(Mode::Practice(5), &["ball", "hook"], 3);
        let (mut r, mut f, mut n) = (replay(&g), Film::default(), 0);
        for _ in 0..600 {
            f.go_on(&mut g, 16.7);
            let flying: Vec<At> = g.under.iter().filter_map(|u| u.live.at(g.now())).collect();
            if !flying.is_empty() {
                show(&mut r, &f, &g);
                let shots: Vec<At> = r.shots(g.now()).map(|s| s.at).collect();
                assert!(flying.iter().all(|p| shots.iter().any(|q| far(*p, *q) < 6.)), "{flying:?} {shots:?}");
                n += 1;
            }
        }
        assert!(n > 50);
    }
    #[test]
    fn a_shot_that_hit_is_gone() {
        let mut g = round(Mode::Practice(1), &["ball"], 3);
        let (mut r, mut f) = (replay(&g), Film::default());
        while g.tally.hit == 0 {
            f.go_on(&mut g, 10.);
        }
        f.go_on(&mut g, 20.);
        show(&mut r, &f, &g);
        assert_eq!(r.shots(g.now()).count(), 0);
        assert_eq!(r.casts(g.now(), 3000).count(), 1);
    }
    #[test]
    fn a_blink_shows_at_once() {
        let mut g = round(Mode::Practice(1), &[], 3);
        let (mut r, mut f) = (replay(&g), Film::default());
        f.go_on(&mut g, 1230.);
        g.flash([MIDDLE[0] + 900., MIDDLE[1]]);
        f.go_on(&mut g, 5.);
        for _ in 0..30 {
            show(&mut r, &f, &g);
            assert!(far(at(&r, 0, g.now()), [MIDDLE[0] + 400., MIDDLE[1]]) < 2.);
            f.go_on(&mut g, 10.);
        }
    }
    #[test]
    fn goes_on_over_the_border_of_segments() {
        let mut g = round(Mode::Practice(3), &["ball", "blast"], 3);
        let (mut r, mut f) = (replay(&g), Film::default());
        f.go_on(&mut g, 29_500.);
        for i in 0..60 {
            g.go([MIDDLE[0] + 60. * f64::from(i), MIDDLE[1]]);
            f.go_on(&mut g, 16.);
            show(&mut r, &f, &g);
            assert!(far(at(&r, 0, g.now()), g.me.at) < 2., "at {}", g.now());
        }
        let v = r.casts(g.now(), 3000).count();
        assert_eq!(v, g.past.iter().map(|p| &p.live).chain(g.under.iter().map(|u| &u.live)).filter(|l| l.begins + 3000. > g.now()).count());
        assert!(v > 0);
    }
    #[test]
    fn names_who_plays() {
        let g = round(Mode::Practice(1), &["ball", "blast"], 3);
        let m = meta(("MissFortune", "Miss Fortune"), 7, &g);
        assert_eq!((m.players[0].name.as_str(), m.players[5].champion.as_str(), m.players[6].champion.as_str()), ("Miss Fortune", "Lux", "Brand"));
        assert_eq!((m.players.len(), m.pov, m.players[0].skin), (10, Some(0), Some(7)));
    }
}
