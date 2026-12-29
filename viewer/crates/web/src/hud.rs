//! The followed champion at the bottom of the picture, as the game shows its own: portrait, abilities, health, mana, items.
use crate::book::{words, Book};
use crate::dom::*;
use crate::pictures::Picture;
use crate::paint::{player_team, SLOTS};
use ovr_player::format::*;
use ovr_player::bar::{fit, OnBar};
use ovr_player::words::clock_left;
use ovr_player::{Deal, Replay};
use std::cell::RefCell;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

struct Key {
    e: HtmlElement,
    face: Picture,
    left: Words,
    /// One mark for each rank.
    rank: HtmlElement,
    /// In mana, where the champion has it.
    cost: Words,
}
struct Bar {
    now: HtmlElement,
    shield: HtmlElement,
    words: Words,
}
/// The cooldown an ability of this player is in, as far as is known: from when to when.
fn cooling(r: &Replay, p: u8, slot: usize, t: Ms, known: Ms, s: &ovr_player::Score) -> Option<(Ms, Ms)> {
    let all = &r.tables()?.players.get(p as usize)?.cooldowns;
    let had = all[..all.partition_point(|c| c.0 <= t)].iter().rev();
    let last = had.filter(|c| c.1 as usize == slot).find(|c| known == t || s.ready_at[slot.min(5)] == Some(c.2));
    last.filter(|c| c.2 > t).map(|c| (c.0, c.2))
}
fn done(from: Ms, to: Ms, t: Ms) -> String {
    format!("{:.3}", (t - from) as f64 / (to - from).max(1) as f64)
}

/// The four teammates in a row above the small map, as in the game: portrait, level, health, mana, and whether the ultimate is ready. Nothing else, as the game
/// does not say more there either.
pub struct Mates {
    root: HtmlElement,
    all: Vec<Mate>,
    /// Whose they are.
    of: Option<u8>,
}
struct Mate {
    e: HtmlElement,
    face: Picture,
    level: Words,
    dead: Words,
    ult: HtmlElement,
    hp: HtmlElement,
    mana: HtmlElement,
}
impl Mates {
    pub fn new(stage: &HtmlElement) -> Mates {
        let root = add(stage, "div", "ovr-mates");
        let one = |_| {
            let e = add(&root, "button", "");
            let _ = e.set_attribute("type", "button");
            let face = add(&e, "span", "ovr-mate-face");
            let line = |of: &str| add(&add(&e, "span", of), "i", "");
            let (hp, mana) = (line("ovr-mate-hp"), line("ovr-mate-mana"));
            Mate {
                face: Picture::face(face.clone(), ""),
                dead: Words::new(add(&face, "b", "")),
                level: Words::new(add(&e, "small", "")),
                ult: add(&e, "span", "ovr-mate-ult"),
                hp,
                mana,
                e,
            }
        };
        Mates { all: (0..4).map(one).collect(), root, of: None }
    }
    /// For another game: the same place there is somebody else.
    pub fn clear(&mut self) {
        self.of = None;
    }
    /// `of`: the one followed, else the player of the replay. True: they came or went.
    pub fn update(&mut self, r: &Replay, t: Ms, of: Option<u8>, team: Option<Team>, icons: &str) -> bool {
        let m = r.meta().filter(|m| m.players.len() == 10);
        // (the other team has no such row)
        let of = of.filter(|p| *p < 10 && m.is_some() && team.is_none_or(|x| x == player_team(*p)));
        let changed = self.of.is_some() != of.is_some();
        class(&self.root, "on", of.is_some());
        let whose = std::mem::replace(&mut self.of, of);
        let (Some(m), Some(of)) = (m, of) else { return changed };
        let champions = r.champions(t as f64);
        let part = |e: &HtmlElement, now: Option<i32>, full: Option<i32>| {
            let part = full.filter(|f| *f > 0).map_or(0., |f| f64::from(now.unwrap_or(0).max(0)) / f64::from(f));
            style(e, "width", &format!("{:.1}%", 100. * part.min(1.)));
        };
        for (p, x) in (of / 5 * 5..of / 5 * 5 + 5).filter(|p| *p != of).zip(&self.all) {
            let who = &m.players[p as usize];
            if whose != Some(of) {
                x.face.named(&who.name);
                x.face.set(&if m.icons.is_empty() { String::new() } else { format!("{icons}/{}/img/champion/{}.png", m.icons, who.champion) });
                let words = format!("Follow {} ({})", who.name, (p + 1) % 10);
                tip(&x.e, &format!("say {words}"));
                let _ = x.e.set_attribute("aria-label", &words);
                let _ = x.e.set_attribute("data-do", &format!("follow {p}"));
            }
            let c = champions.iter().find(|c| c.player == p);
            let (s, known) = (r.score_for(team, p, t), r.known_at(team, p, t));
            let dead = c.is_some_and(|c| c.dead);
            class(&x.e, "dead", dead);
            x.level.set(&s.level.map_or("?".into(), |l| l.to_string()));
            x.dead.set(&c.filter(|c| c.dead).map_or(String::new(), |c| c.back.map_or("-".into(), |b| b.saturating_sub(t).div_ceil(1000).to_string())));
            part(&x.hp, c.and_then(|c| c.hp).filter(|_| !dead), c.and_then(|c| c.hp_max));
            part(&x.mana, c.and_then(|c| c.mana), c.and_then(|c| c.mana_max));
            let waits = cooling(r, p, 3, t, known, &s);
            let has = r.rank(p, 3, known).is_some_and(|n| n > 0);
            class(&x.ult, "ready", has && waits.is_none());
            class(&x.ult, "cooling", has && waits.is_some());
            if let Some((from, to)) = waits {
                style(&x.ult, "--done", &done(from, to, t));
            }
        }
        changed
    }
}
pub struct Hud {
    root: HtmlElement,
    face: Picture,
    face_e: HtmlElement,
    level: Words,
    /// The way to the next level, a bow beside it.
    xp: HtmlElement,
    dead: Words,
    passive: Picture,
    channel: HtmlElement,
    channel_done: HtmlElement,
    channel_words: Words,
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
    /// In hand.
    gold: Words,
    /// (what is told there now, where)
    deals: (Vec<Deal>, HtmlElement),
}
/// Where the game's own files have it (UI.wad, `clientstates/gameplay/ux/lol/playerframe/uibase` and `playerinventory/uibase`): left, top, width and height on
/// a screen of 1600 x 1200, on which this bar begins at FROM.
fn put(e: HtmlElement, [x, y, w, h]: [i32; 4]) -> HtmlElement {
    const FROM: [i32; 2] = [312, 1030];
    for (k, v) in [("left", x - FROM[0]), ("top", y - FROM[1]), ("width", w), ("height", h)] {
        style(&e, k, &format!("calc({v} * var(--h))"));
    }
    e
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
        let part = |tag: &str, class: &str, place: [i32; 4]| put(add(&root, tag, class), place);
        part("div", "ovr-hud-plate", [470, 1040, 498, 160]);
        part("div", "ovr-hud-plate", [973, 1040, 227, 160]);
        let xp = part("div", "ovr-hud-xp", [325, 1040, 144, 144]);
        let face_e = part("div", "ovr-hud-face", [335, 1050, 124, 124]);
        let dead = Words::new(add(&face_e, "i", ""));
        let level = Words::new(part("b", "ovr-hud-level", [416, 1152, 32, 32]));
        let channel = add(&root, "div", "ovr-hud-channel");
        let channel_done = add(&channel, "i", "");
        let channel_words = Words::new(add(&channel, "b", ""));
        let on = add(&root, "div", "ovr-hud-boons");
        let more = Words::new(add(&on, "span", "more"));
        let lasting = (RefCell::default(), on);
        let passive = Picture::new(part("div", "ovr-key small", [489, 1054, 48, 48]));
        let keys = (0..6)
            .map(|k| {
                let at = k as i32;
                let e = if k < 4 { part("div", "ovr-key", [545 + 74 * at, 1054, 64, 64]) } else { part("div", "ovr-key small", [850 + 56 * (at - 4), 1054, 48, 48]) };
                text(&e, "u", "", SLOTS[k]);
                Key { face: Picture::new(e.clone()), left: Words::new(add(&e, "b", "")), rank: add(&e, "em", ""), cost: Words::new(add(&e, "small", "")), e }
            })
            .collect();
        let bar = |class: &str, y: i32| {
            let e = part("div", class, [491, y, 461, 18]);
            Bar { now: add(&e, "i", ""), shield: add(&e, "i", ""), words: Words::new(add(&e, "b", "")) }
        };
        let (hp, mana) = (bar("ovr-hud-bar", 1144), bar("ovr-hud-bar mana", 1166));
        let item = |i: i32| if i < 6 { [990 + 54 * (i % 3), 1052 + 52 * (i / 3), 46, 46] } else { [1155, 1057, 38, 38] };
        let items = (0..7).map(|i| Picture::new(part("i", "ovr-hud-item", item(i)))).collect();
        let purse = part("div", "ovr-hud-gold", [989, 1158, 158, 36]);
        purse.set_inner_html(crate::icons::COINS);
        let gold = Words::new(add(&purse, "span", ""));
        let deals = (vec![], add(&root, "div", "ovr-hud-deals"));
        Hud { deals, lasting, more, wide: RefCell::default(), passive, channel, channel_done, channel_words, face: Picture::new(face_e.clone()), root, face_e, level, xp, dead, keys, hp, mana, items, gold }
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
                let edge = match x.boon {
                    Some(Boon::Red) => "red",
                    Some(Boon::Blue) => "blue",
                    Some(Boon::Baron) => "baron",
                    Some(Boon::Elder) => "elder",
                    None => if x.bad { "foe" } else { "" },
                };
                let e = add(&self.lasting.1, "span", &format!("on lasts {edge}"));
                if let Some(file) = x.picture.filter(|_| !m.icons.is_empty()) {
                    Picture::new(add(&e, "i", "")).set(&format!("{icons}/{}/img/spell/{file}", m.icons));
                }
                let who = x.by.and_then(|p| m.players.get(usize::from(p))).map(|p| p.name.as_str());
                text(&e, "span", "", &if x.boon.is_some() { x.words.clone() } else { x.long() });
                let own = x.by == Some(p);
                if let Some(who) = who.filter(|_| !own) {
                    named(&e, "small", "", &format!("from {who}"), m);
                }
                let what = x.long();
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
            // (what was just bought stands at the right end of the same place, in a small window above it)
            let (row, bought) = (&self.lasting.1, &self.deals.1);
            let beside = bought.offset_width() > 0 && bought.offset_top() + bought.offset_height() > row.offset_top();
            let bought = if beside { wide(bought) + GAP } else { 0. };
            let room = wide(&self.lasting.1) + GAP - bought;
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
            format!("{}{who}{}", x.long(), x.left.map_or(String::new(), |ms| format!(", {}{} left", clock_left(ms.into()), if ms <= 59_000 { " s" } else { "" })))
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
        for (e, what) in [(self.hp.words.element(), "who"), (self.mana.words.element(), "who"), (self.gold.element(), "gold")] {
            tip(e, &format!("{what} {p}"));
        }
        self.level.set(&s.level.map_or("?".into(), |l| l.to_string()));
        let way = r.own(team, p, t).and_then(|b| b.level);
        class(&self.xp, "on", way.is_some());
        if let Some([had, all]) = way {
            style(&self.xp, "--had", &format!("{:.3}", f64::from(had) / f64::from(all.max(1))));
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
        self.tell_lasting(p, r.on_bar(team, p, t), m, icons);
        let cast: Vec<u8> = r.casts(t as f64, 350).filter(|k| k.by == p && !k.stopped && known == t).map(|k| k.slot).collect();
        for (i, k) in self.keys.iter().enumerate() {
            let file = who.spells.get(i).map_or("", |s| s.as_str());
            k.face.set(&pic("spell", file));
            tip(&k.e, &format!("spell {p} {i}"));
            style(&k.rank, "--n", &if i < 4 { r.rank(p, i as u8, known).unwrap_or(0) } else { 0 }.to_string());
            style(&k.rank, "--of", &if i < 4 { book.ranks(&who.champion, i).unwrap_or(0) } else { 0 }.to_string());
            let unlearned = i < 4 && r.rank(p, i as u8, known) == Some(0);
            class(&k.e, "unlearned", unlearned);
            let last = cooling(r, p, i, t, known, &s);
            class(&k.e, "cooling", last.is_some());
            let cost = r.rank(p, i as u8, known).filter(|_| i < 4).and_then(|n| book.cost(&who.champion, i, n));
            k.cost.set(&cost.map_or(String::new(), |c| c.round().to_string()));
            class(&k.e, "dry", cost.is_some_and(|c| r.too_little(team, p, i as u8, t, c)));
            class(&k.e, "cast", cast.contains(&(i as u8)));
            if let Some((from, to)) = last {
                style(&k.e, "--done", &done(from, to, t));
            }
            k.left.set(&if unlearned { String::new() } else { r.cooldown(last.map_or(0, |c| c.1 - t), true) });
        }
        for (slot, (e, i)) in self.items.iter().zip(&s.items).enumerate() {
            tip(e.element(), &format!("item {p} {slot}"));
            e.unknown(r.lacks("items") || i.is_some() && m.icons.is_empty());
            e.set(&i.map_or(String::new(), |i| pic("item", &format!("{i}.png"))));
        }
        self.gold.set(&s.purse.map_or("?".into(), |g| g.to_string()));
    }
}
