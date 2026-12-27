//! Go in or back off: the stretches of the lane in which one side was clearly stronger. Worked out beforehand, by the coach's tool.
use crate::Replay;
use ovr_format::*;

/// The lane as the coach sees it: from here until the first turret of the bottom lane falls, at the latest until then.
const FROM: Ms = 90_000;
const TO: Ms = 14 * 60_000;
/// The coach leaves out what is over within 2 s, and takes two with less than 1 s between them for one.
const LASTS: Ms = 3000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch<'a> {
    pub t: Ms,
    pub t1: Ms,
    /// Go in, else back off.
    pub go: bool,
    /// Good: done, Bad: the opposite, else neither.
    pub mark: Mark,
    /// Why, in numbers.
    pub why: &'a str,
}

impl Replay {
    /// By time. The helpers' own spans, or what the coach's tool "trade" says of the same.
    pub fn stretches(&self, me: u8) -> Vec<Stretch<'_>> {
        let made = self.helpers().filter(|h| h.me == Some(me)).into_iter().flat_map(|h| &h.spans);
        let mut out: Vec<Stretch> = made.filter_map(|s| Some(Stretch { t: s.t, t1: s.t1, go: go(&s.kind)?, mark: s.mark, why: &s.detail })).collect();
        if out.is_empty() && self.meta().is_some_and(|m| m.pov == Some(me)) {
            let told = self.coach().moments.iter().filter(|m| m.tool == "trade");
            out = told.filter_map(|m| Some(Stretch { t: m.t, t1: m.t1, go: go(&m.name)?, mark: m.mark, why: &m.detail })).collect();
        }
        out.sort_by_key(|s| s.t);
        out
    }
    /// Those that stand by `t`, as far as anybody can know then: not when one that goes on will end, nor what they made of it. One that has just
    /// begun may be over at once, and then it is none: it comes when it has lasted.
    pub fn stretches_until(&self, me: u8, t: Ms) -> Vec<Stretch<'_>> {
        let mut out = self.stretches(me);
        out.retain(|s| s.t + LASTS <= t);
        for s in out.iter_mut().filter(|s| t < s.t1) {
            (s.t1, s.mark) = (t + 1, Mark::None);
        }
        out
    }
    /// The time the strip covers.
    pub fn lane(&self) -> (Ms, Ms) {
        let falls = |e: &&Event| matches!(e.what, What::Building { kind: BuildingKind::Outer, lane: Lane::Bot, .. });
        let first = self.tables().and_then(|x| x.events.iter().find(falls)).map_or(TO, |e| e.t);
        (FROM, first.min(TO).min(self.end()).max(FROM + 1000))
    }
}
/// The spans' kinds, and the names the coach gives them.
fn go(name: &str) -> Option<bool> {
    match name {
        "go in" | "Good moment, you went in" | "Should have gone in" => Some(true),
        "back off" | "They are stronger here" | "They were stronger, but unseen" | "Should have backed off" => Some(false),
        _ => None,
    }
}
