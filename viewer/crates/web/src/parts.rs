//! What the times on the card of the fight are made of: opened by a click on the card or with B, in the card's place. What it says is in
//! `ovr_player::parts`; the tooltips are in `tip`.
use crate::dom::*;
use crate::paint::player_team;
use crate::panel::ask;
use ovr_player::format::{Meta, Ms, Team};
use ovr_player::parts::{Bar, Column, Row, Shown, Wall};
use ovr_player::whatif::Click;
use ovr_player::Replay;
use web_sys::{Element, HtmlElement};

pub struct Parts {
    e: HtmlElement,
    open: bool,
    /// What stands there; None: words.
    was: Option<Shown>,
}
impl Parts {
    pub fn new(stage: &Element) -> Parts {
        let e = add(stage, "div", "ovr-parts");
        let _ = e.set_attribute("role", "region");
        let _ = e.set_attribute("aria-label", "What the fight is made of");
        Parts { e, open: false, was: None }
    }
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn show(&mut self, open: bool) {
        self.open = open;
        self.was = None;
        self.e.set_text_content(None);
        class(&self.e, "on", open);
    }
    /// Only what is new is written: while a moment lasts nothing moves.
    pub fn update(&mut self, r: &Replay, me: Option<u8>, t: Ms) {
        if !self.open {
            return;
        }
        // (somebody else is followed: theirs are not in the file)
        let older = r.lacks_parts(me);
        if !older && !r.has_parts(me) {
            return self.show(false);
        }
        let Some(m) = r.meta() else { return };
        let name = |p: u8| m.players.get(usize::from(p)).map_or(String::new(), |p| p.name.clone());
        let now = r.parts(me, t, &name);
        if self.was == now && self.e.child_element_count() > 0 {
            return;
        }
        // (the list keeps its place)
        let at = self.e.scroll_top();
        self.e.set_text_content(None);
        let head = add(&self.e, "div", "ovr-parts-head");
        text(&head, "b", "", now.as_ref().map_or(if older { "What the fight is made of" } else { "No fight at this moment" }, |s| s.title.as_str()));
        if now.as_ref().is_some_and(|s| !s.clicks.is_empty()) {
            let back = text(&head, "button", "ovr-parts-close", "As it was");
            let _ = back.set_attribute("type", "button");
            ask(&back, "asitwas");
        }
        let close = text(&head, "button", "ovr-parts-close", "Close");
        let _ = close.set_attribute("type", "button");
        ask(&close, "parts");
        tip(&close, "say Close (B)");
        match &now {
            Some(s) => {
                if !s.failed.is_empty() {
                    text(&self.e, "p", "ovr-parts-failed", &s.failed);
                }
                text(&self.e, "p", "ovr-parts-none", "If both sides go all in now.");
                let both = add(&self.e, "div", "ovr-parts-both");
                for (i, c) in s.sides.iter().enumerate() {
                    column(&add(&both, "div", ""), s, i, c, m, me);
                }
            }
            None if older => drop(text(&self.e, "p", "ovr-parts-none", "This game has no breakdown yet. Overseer makes the game again by itself once its new decoder is ready, if the replay is still on this PC. How far the decoder is: on the Review page.")),
            None => drop(text(&self.e, "p", "ovr-parts-none", "Nobody is near enough to fight. It fills again with the next fight.")),
        }
        self.e.set_scroll_top(at);
        self.was = now;
    }
}
fn who(parent: &Element, p: u8, m: &Meta, me: Option<u8>) {
    let kind = if me == Some(p) { "ovr-parts-you" } else if player_team(p) == Team::Blue { "ovr-of blue" } else { "ovr-of red" };
    text(parent, "span", kind, m.players.get(usize::from(p)).map_or("", |p| &p.name));
}
/// A click on it changes the fight, if somebody answers; it says so if it was clicked.
fn clicked(e: &HtmlElement, s: &Shown, c: Click) {
    if s.asks {
        ask(e, &format!("flip {}", c.words()));
        class(e, "changed", s.clicks.contains(&c));
    }
}
/// What a click can change is a button, for the keys too.
fn tag(s: &Shown) -> &'static str {
    if s.asks { "button" } else { "div" }
}
/// A line with its bar behind it: `part` of the whole width.
fn line(parent: &Element, tag: &str, kind: &str, part: f64, key: &str) -> HtmlElement {
    let e = add(parent, tag, &format!("ovr-parts-line {kind}"));
    let bar = add(&e, "i", "");
    style(&bar, "width", &format!("{:.1}%", 100. * part.clamp(0., 1.)));
    tip(&e, key);
    e
}
fn column(e: &Element, s: &Shown, side: usize, c: &Column, m: &Meta, me: Option<u8>) {
    named(e, "p", "ovr-parts-time", &s.times[side], m);
    text(e, "h3", "", "To get through");
    for w in &c.walls {
        wall(e, s, 1 - side, w, m, me);
    }
    text(e, "h3", "", "Damage until then");
    for r in &c.people {
        person(e, s, side, r, m, me);
    }
    if !c.without.is_empty() {
        let l = add(e, "p", "ovr-parts-idle");
        for (at, p, why) in &c.without {
            let x = add(&l, if s.asks { "button" } else { "span" }, "");
            clicked(&x, s, Click::Whole(*p));
            who(&x, *p, m, me);
            text(&x, "span", "", &format!(" {why}"));
            tip(&x, &format!("hits {} {side} {at}", s.t));
        }
    }
    let l = add(e, "p", "ovr-parts-sure");
    text(&l, "span", "", "With only what always hits: ");
    named(&l, "span", "", &c.sure, m);
    if c.cut > 0 {
        text(e, "p", "ovr-parts-sure", &format!("Exhaust takes {} of the damage", c.cut));
    }
}
fn person(e: &Element, s: &Shown, side: usize, r: &Row, m: &Meta, me: Option<u8>) {
    let most = f64::from(s.most);
    let l = line(e, tag(s), "who", f64::from(r.damage) / most, &format!("hits {} {side} {}", s.t, r.at));
    clicked(&l, s, Click::Whole(r.player));
    who(&l, r.player, m, me);
    text(&l, "b", "", &r.damage.to_string());
    for b in &r.blows {
        blow(e, s, side, r, b, most);
    }
    if let Some((damage, share)) = r.more {
        let l = line(e, "div", "maybe", f64::from(damage) / most, &format!("ontop {} {side} {}", s.t, r.at));
        text(&l, "span", "", &format!("~{share} % on top"));
        text(&l, "b", "", &damage.to_string());
    }
    if !r.idle.is_empty() {
        let l = add(e, "p", "ovr-parts-idle");
        text(&l, "span", "", "Not in time: ");
        for (n, (i, name)) in r.idle.iter().enumerate() {
            let comma = if n + 1 < r.idle.len() { "," } else { "" };
            let x = text(&l, if s.asks { "button" } else { "span" }, "", &format!("{name}{comma}"));
            clicked(&x, s, Click::Blow(r.player, *i));
            tip(&x, &format!("blow {} {side} {} {i}", s.t, r.at));
        }
    }
}
fn blow(e: &Element, s: &Shown, side: usize, r: &Row, b: &Bar, most: f64) {
    let l = line(e, tag(s), if b.sure { "sure" } else { "maybe" }, f64::from(b.damage) / most, &format!("blow {} {side} {} {}", s.t, r.at, b.at));
    clicked(&l, s, Click::Blow(r.player, b.at));
    text(&l, "span", "", &b.what);
    text(&l, "small", "", &b.says);
    text(&l, "b", "", &if b.damage > 0 { b.damage.to_string() } else { String::new() });
}
fn wall(e: &Element, s: &Shown, side: usize, w: &Wall, m: &Meta, me: Option<u8>) {
    let l = line(e, tag(s), "wall", f64::from(w.lost) / f64::from(w.whole.max(1)), &format!("wall {} {side} {}", s.t, w.at));
    clicked(&l, s, Click::Aim(w.player));
    who(&l, w.player, m, me);
    text(&l, "small", "", &w.says);
    text(&l, "b", "", &w.whole.to_string());
}
