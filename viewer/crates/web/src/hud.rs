//! The followed champion at the bottom of the picture, as the game shows its own: portrait, abilities, health, mana, items.
use crate::book::{words, Book};
use crate::dom::*;
use crate::pictures::Picture;
use crate::paint::SLOTS;
use ovr_player::format::*;
use ovr_player::bar::{fit, OnBar};
use ovr_player::words::clock_left;
use ovr_player::{Deal, Replay};
use std::cell::RefCell;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

const BOONS: [(Boon, &str, &str, &str); 4] = [
    (Boon::Red, "red", "Red buff", "Red"),
    (Boon::Blue, "blue", "Blue buff", "Blue"),
    (Boon::Baron, "baron", "Hand of Baron", "Baron"),
    (Boon::Elder, "elder", "Elder Dragon's buff", "Elder"),
];
struct Key {
    e: HtmlElement,
    face: Picture,
    left: Words,
    /// One mark for each rank.
    rank: HtmlElement,
}
struct Bar {
    now: HtmlElement,
    shield: HtmlElement,
    words: Words,
}
pub struct Hud {
    root: HtmlElement,
    face: Picture,
    face_e: HtmlElement,
    level: Words,
    /// The way to the next level, a thin line beside it.
    xp: (HtmlElement, HtmlElement),
    dead: Words,
    passive: Picture,
    channel: HtmlElement,
    channel_done: HtmlElement,
    channel_words: Words,
    boons: Vec<Words>,
    /// (the effects that last there now, where)
    lasting: (RefCell<Vec<(OnBar, Words)>>, HtmlElement),
    /// "+3": those there is no room for.
    more: Words,
    /// (room in the row, how wide each is): measured anew when either changes, not in every picture.
    wide: RefCell<(f64, Vec<f64>)>,
    keys: Vec<Key>,
    hp: Bar,
    mana: Bar,
    items: Vec<Picture>,
    kda: Words,
    cs: Words,
    gold: Words,
    /// (what is told there now, where)
    deals: (Vec<Deal>, HtmlElement),
}
fn bar(parent: &HtmlElement, class: &str) -> Bar {
    let e = add(parent, "div", class);
    Bar { now: add(&e, "i", ""), shield: add(&e, "i", ""), words: Words::new(add(&e, "b", "")) }
}
impl Bar {
    fn set(&self, now: Option<i32>, full: Option<i32>, shield: i32) {
        let (n, f) = (now.unwrap_or(0).max(0), full.unwrap_or(0));
        let all = f.max(n + shield).max(1) as f64;
        style(&self.now, "width", &format!("{:.1}%", 100. * n as f64 / all));
        style(&self.shield, "left", &format!("{:.1}%", 100. * n as f64 / all));
        style(&self.shield, "width", &format!("{:.1}%", 100. * shield as f64 / all));
        self.words.set(&match (now, full) {
            (Some(n), Some(f)) => format!("{n} / {f}{}", if shield > 0 { format!(" (+{shield})") } else { String::new() }),
            _ => "not known".into(),
        });
    }
}
/// "Conqueror x7"
fn counted(x: &OnBar) -> String {
    if x.count > 1 {
        format!("{} x{}", x.words, x.count)
    } else {
        x.words.clone()
    }
}
/// "Bought 2"
fn deal_words(d: &Deal) -> String {
    let what = if d.sold { "Sold" } else { "Bought" };
    if d.count > 1 {
        format!("{what} {}", d.count)
    } else {
        what.into()
    }
}
pub fn item_picture(r: &Replay, icons: &str, item: u32) -> String {
    r.meta().filter(|m| !m.icons.is_empty()).map_or(String::new(), |m| format!("{icons}/{}/img/item/{item}.png", m.icons))
}
impl Hud {
    pub fn new(stage: &HtmlElement) -> Hud {
        let root = add(stage, "div", "ovr-hud");
        let face_e = add(&root, "div", "ovr-hud-face");
        let (level, dead) = (Words::new(add(&face_e, "b", "")), Words::new(add(&face_e, "i", "")));
        let line = add(&face_e, "div", "ovr-hud-xp");
        let xp = (line.clone(), add(&line, "u", ""));
        let mid = add(&root, "div", "ovr-hud-mid");
        let channel = add(&mid, "div", "ovr-hud-channel");
        let channel_done = add(&channel, "i", "");
        let channel_words = Words::new(add(&channel, "b", ""));
        let on = add(&mid, "div", "ovr-hud-boons");
        let boons = BOONS
            .iter()
            .map(|b| {
                let e = add(&on, "span", b.1);
                tip(&e, &format!("say {}, and how long it lasts", b.2));
                Words::new(e)
            })
            .collect();
        let more = Words::new(add(&on, "span", "more"));
        let lasting = (RefCell::default(), on);
        let row = add(&mid, "div", "ovr-hud-keys");
        let passive = Picture::new(add(&row, "div", "ovr-key small"));
        let keys = (0..6)
            .map(|k| {
                let e = add(&row, "div", if k < 4 { "ovr-key" } else { "ovr-key small" });
                text(&e, "u", "", SLOTS[k]);
                Key { face: Picture::new(e.clone()), left: Words::new(add(&e, "b", "")), rank: add(&e, "em", ""), e }
            })
            .collect();
        let (hp, mana) = (bar(&mid, "ovr-hud-bar"), bar(&mid, "ovr-hud-bar mana"));
        let list = add(&root, "div", "ovr-hud-items");
        let items = (0..7).map(|_| Picture::new(add(&list, "i", ""))).collect();
        let stats = add(&root, "div", "ovr-hud-stats");
        let kda = Words::new(add(&stats, "b", ""));
        let (cs, gold) = (Words::new(add(&stats, "div", "")), Words::new(add(&stats, "div", "")));
        let deals = (vec![], add(&root, "div", "ovr-hud-deals"));
        Hud { deals, boons, lasting, more, wide: RefCell::default(), passive, channel, channel_done, channel_words, face: Picture::new(face_e.clone()), root, face_e, level, xp, dead, keys, hp, mana, items, kda, cs, gold }
    }
    /// What the followed one just bought or sold, the newest below.
    pub fn tell_deals(&mut self, r: &Replay, now: &[Deal], icons: &str) {
        if self.deals.0 == now {
            return;
        }
        self.deals.1.set_text_content(None);
        for d in now {
            let row = add(&self.deals.1, "div", if d.sold { "sold" } else { "" });
            tip(&row, &format!("ware {}", d.item));
            Picture::new(add(&row, "i", "")).set(&item_picture(r, icons, d.item));
            let words = add(&row, "span", "");
            text(&words, "b", "", r.item_name(d.item).unwrap_or("Item without a name"));
            text(&words, "small", "", &deal_words(d));
        }
        self.deals.0 = now.to_vec();
    }
    /// "Ignite from Zed 4": built anew only when one comes or goes.
    fn tell_lasting(&self, p: u8, now: Vec<OnBar>, m: &Meta, icons: &str) {
        let mut was = self.lasting.0.borrow_mut();
        let same = |a: &OnBar, b: &OnBar| (&a.words, a.by, a.bad, a.count) == (&b.words, b.by, b.bad, b.count);
        if was.len() != now.len() || !was.iter().zip(&now).all(|(a, b)| same(&a.0, b)) {
            self.wide.borrow_mut().1.clear();
            was.drain(..).for_each(|x| x.1.element().parent_element().into_iter().for_each(|e| e.remove()));
            for x in now {
                let e = add(&self.lasting.1, "span", if x.bad { "on lasts foe" } else { "on lasts" });
                if let Some(file) = x.picture.filter(|_| !m.icons.is_empty()) {
                    Picture::new(add(&e, "i", "")).set(&format!("{icons}/{}/img/spell/{file}", m.icons));
                }
                let who = x.by.and_then(|p| m.players.get(usize::from(p))).map(|p| p.name.as_str());
                text(&e, "span", "", &counted(&x));
                let own = x.by == Some(p);
                if let Some(who) = who.filter(|_| !own) {
                    named(&e, "small", "", &format!("from {who}"), m);
                }
                let what = counted(&x);
                let whose = match who {
                    _ if own => ", their own".into(),
                    Some(who) => format!(", from {who}"),
                    // (Baron and towers are nobody who hides, and what helps comes from the own team)
                    None if x.unit || !x.bad => String::new(),
                    None => ", from somebody who was not in sight".into(),
                };
                tip(&e, &format!("say {what}{whose}"));
                let left = Words::new(add(&e, "b", ""));
                was.push((x, left));
            }
        } else {
            was.iter_mut().zip(now).for_each(|(a, b)| a.0 = b);
        }
        was.iter().for_each(|(x, w)| w.set(&x.left.map_or(String::new(), |ms| clock_left(ms.into()))));
        self.one_row(p, &was, m);
    }
    /// What does not fit in the row goes into the tip of "+3".
    fn one_row(&self, p: u8, all: &[(OnBar, Words)], m: &Meta) {
        const GAP: f64 = 6.;
        const MORE: f64 = 34.;
        let chips: Vec<HtmlElement> = all.iter().filter_map(|x| x.1.element().parent_element()).map(|e| e.unchecked_into()).collect();
        let mut n = 0;
        if !all.is_empty() {
            let wide = |e: &HtmlElement| f64::from(e.offset_width());
            let boons: f64 = self.boons.iter().map(|b| wide(b.element())).filter(|w| *w > 0.).map(|w| w + GAP).sum();
            let room = wide(&self.lasting.1) + GAP - boons;
            let mut was = self.wide.borrow_mut();
            if was.0 != room || was.1.len() != all.len() {
                // (all of them have to be there to be measured; nothing is drawn in between)
                chips.iter().for_each(|e| class(e, "out", false));
                *was = (room, chips.iter().map(|e| wide(e) + GAP).collect());
            }
            n = fit(&was.1, room, MORE + GAP);
        }
        chips[..n].iter().for_each(|e| class(e, "out", false));
        chips[n..].iter().for_each(|e| class(e, "out", true));
        let more = self.more.element();
        class(more, "on", n < all.len());
        self.more.set(&format!("+{}", all.len() - n));
        let one = |x: &OnBar| {
            let who = x.by.filter(|w| *w != p).and_then(|p| m.players.get(usize::from(p))).map_or(String::new(), |p| format!(" from {}", p.name));
            format!("{}{who}{}", counted(x), x.left.map_or(String::new(), |ms| format!(", {}{} left", clock_left(ms.into()), if ms <= 59_000 { " s" } else { "" })))
        };
        tip(more, &format!("say {}", all[n..].iter().map(|x| one(&x.0)).collect::<Vec<_>>().join("; ")));
    }
    /// `player` None: nobody is followed, nothing is shown.
    /// `team`: with whose eyes.
    pub fn update(&self, r: &Replay, t: Ms, player: Option<u8>, team: Option<Team>, icons: &str, book: &Book) {
        let who = player.and_then(|p| Some((p, r.meta()?, r.meta()?.players.get(p as usize)?)));
        class(&self.root, "on", who.is_some());
        let Some((p, m, who)) = who else { return };
        let pic = |kind: &str, file: &str| if m.icons.is_empty() || file.is_empty() { String::new() } else { format!("{icons}/{}/img/{kind}/{file}", m.icons) };
        let s = r.score_for(team, p, t);
        let all = r.champions(t as f64);
        // (one out of sight has no health to show)
        let c = all.iter().find(|c| c.player == p && (c.dead || r.seen_by(team, c, t)));
        let known = r.known_at(team, p, t);
        self.face.named(&who.name);
        self.face.set(&pic("champion", &format!("{}.png", who.champion)));
        tip(&self.face_e, &format!("who {p}"));
        self.passive.set(&book.champion(&who.champion).and_then(|c| words(&c, &["passive", "image", "full"])).map_or(String::new(), |f| pic("passive", &f)));
        tip(self.passive.element(), &format!("passive {p}"));
        for (e, what) in [(self.hp.words.element(), "who"), (self.mana.words.element(), "who"), (self.kda.element(), "kda"), (self.cs.element(), "cs"), (self.gold.element(), "gold")] {
            tip(e, &format!("{what} {p}"));
        }
        self.level.set(&s.level.map_or("?".into(), |l| l.to_string()));
        let way = r.own(team, p, t).and_then(|b| b.level);
        class(&self.xp.0, "on", way.is_some());
        if let Some([had, all]) = way {
            style(&self.xp.1, "width", &format!("{:.1}%", 100. * f64::from(had) / f64::from(all.max(1))));
        }
        let dead = c.is_some_and(|c| c.dead);
        class(&self.face_e, "dead", dead);
        self.dead.set(&c.filter(|c| c.dead).map_or(String::new(), |c| c.back.map_or("-".into(), |b| b.saturating_sub(t).div_ceil(1000).to_string())));
        self.hp.set(c.and_then(|c| c.hp).map(|h| if dead { 0 } else { h }), c.and_then(|c| c.hp_max), c.and_then(|c| c.shield).unwrap_or(0));
        self.mana.set(c.and_then(|c| c.mana), c.and_then(|c| c.mana_max), 0);
        let channel = c.filter(|c| !c.dead).and_then(|c| c.recall);
        class(&self.channel, "on", channel.is_some());
        if let Some((done, teleport)) = channel {
            style(&self.channel_done, "width", &format!("{:.1}%", 100. * done.clamp(0., 1.)));
            self.channel_words.set(if teleport { "Teleport" } else { "Recall" });
        }
        for (w, b) in self.boons.iter().zip(&BOONS) {
            let left = r.boons(p, t).filter(|x| x.0 == b.0 && !dead && known == t).map(|x| x.1).max();
            class(w.element(), "on", left.is_some());
            if let Some(l) = left {
                w.set(&format!("{} {}", b.3, clock_left(l as f64)));
            }
        }
        self.tell_lasting(p, r.on_bar(team, p, t), m, icons);
        let cooldowns = r.tables().and_then(|x| x.players.get(p as usize)).map_or(&[][..], |x| &x.cooldowns);
        let cooldowns: Vec<_> = cooldowns[..cooldowns.partition_point(|c| c.0 <= t)].iter().filter(|c| known == t || s.ready_at[c.1.min(5) as usize] == Some(c.2)).collect();
        let cast: Vec<u8> = r.casts(t as f64, 350).filter(|k| k.by == p && !k.stopped && known == t).map(|k| k.slot).collect();
        for (i, k) in self.keys.iter().enumerate() {
            let file = who.spells.get(i).map_or("", |s| s.as_str());
            k.face.set(&pic("spell", file));
            tip(&k.e, &format!("spell {p} {i}"));
            style(&k.rank, "width", &format!("{}px", 7 * if i < 4 { r.rank(p, i as u8, known).unwrap_or(0) } else { 0 }));
            let unlearned = i < 4 && r.rank(p, i as u8, known) == Some(0);
            class(&k.e, "unlearned", unlearned);
            let last = cooldowns.iter().rev().find(|c| c.1 as usize == i).filter(|c| c.2 > t);
            class(&k.e, "cooling", last.is_some());
            let cost = r.rank(p, i as u8, known).filter(|_| i < 4).and_then(|n| book.cost(&who.champion, i, n));
            class(&k.e, "dry", cost.is_some_and(|c| r.too_little(team, p, i as u8, t, c)));
            class(&k.e, "cast", cast.contains(&(i as u8)));
            if let Some(&&(from, _, to)) = last {
                style(&k.e, "--done", &format!("{:.3}", (t - from) as f64 / (to - from).max(1) as f64));
            }
            k.left.set(&if unlearned { String::new() } else { r.cooldown(last.map_or(0, |c| c.2 - t), true) });
        }
        for (slot, (e, i)) in self.items.iter().zip(&s.items).enumerate() {
            tip(e.element(), &format!("item {p} {slot}"));
            e.unknown(r.lacks("items") || i.is_some() && m.icons.is_empty());
            e.set(&i.map_or(String::new(), |i| pic("item", &format!("{i}.png"))));
        }
        self.kda.set(&s.kda());
        self.cs.set(&format!("{} CS", s.cs));
        self.gold.set(&s.purse.map_or("gold ?".into(), |g| format!("{g} gold")));
    }
}
