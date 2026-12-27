//! The followed champion at the bottom of the picture, as the game shows its own: portrait, abilities, health, mana, items.
use crate::dom::*;
use crate::paint::SLOTS;
use ovr_player::format::*;
use ovr_player::Replay;
use web_sys::HtmlElement;

struct Key {
    e: HtmlElement,
    face: Picture,
    left: Words,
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
    dead: Words,
    keys: Vec<Key>,
    hp: Bar,
    mana: Bar,
    items: Vec<Picture>,
    kda: Words,
    cs: Words,
    gold: Words,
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
impl Hud {
    pub fn new(stage: &HtmlElement) -> Hud {
        let root = add(stage, "div", "ovr-hud");
        let face_e = add(&root, "div", "ovr-hud-face");
        let (level, dead) = (Words::new(add(&face_e, "b", "")), Words::new(add(&face_e, "i", "")));
        let mid = add(&root, "div", "ovr-hud-mid");
        let row = add(&mid, "div", "ovr-hud-keys");
        let keys = (0..6)
            .map(|k| {
                let e = add(&row, "div", if k < 4 { "ovr-key" } else { "ovr-key small" });
                text(&e, "u", "", SLOTS[k]);
                Key { face: Picture::new(e.clone()), left: Words::new(add(&e, "b", "")), e }
            })
            .collect();
        let (hp, mana) = (bar(&mid, "ovr-hud-bar"), bar(&mid, "ovr-hud-bar mana"));
        let list = add(&root, "div", "ovr-hud-items");
        let items = (0..7).map(|_| Picture::new(add(&list, "i", ""))).collect();
        let stats = add(&root, "div", "ovr-hud-stats");
        let kda = Words::new(add(&stats, "b", ""));
        let (cs, gold) = (Words::new(add(&stats, "div", "")), Words::new(add(&stats, "div", "")));
        Hud { face: Picture::new(face_e.clone()), root, face_e, level, dead, keys, hp, mana, items, kda, cs, gold }
    }
    /// `player` None: nobody is followed, nothing is shown.
    pub fn update(&self, r: &Replay, t: Ms, player: Option<u8>, icons: &str) {
        let who = player.and_then(|p| Some((p, r.meta()?, r.meta()?.players.get(p as usize)?)));
        class(&self.root, "on", who.is_some());
        let Some((p, m, who)) = who else { return };
        let pic = |kind: &str, file: &str| if m.icons.is_empty() || file.is_empty() { String::new() } else { format!("{icons}/{}/img/{kind}/{file}", m.icons) };
        let s = r.score(p, t);
        let all = r.champions(t as f64);
        let c = all.iter().find(|c| c.player == p);
        self.face.set(&pic("champion", &format!("{}.png", who.champion)), &who.name);
        self.level.set(&s.level.map_or("?".into(), |l| l.to_string()));
        let dead = c.is_some_and(|c| c.dead);
        class(&self.face_e, "dead", dead);
        self.dead.set(&c.filter(|c| c.dead).map_or(String::new(), |c| c.back.map_or("-".into(), |b| b.saturating_sub(t).div_ceil(1000).to_string())));
        self.hp.set(c.and_then(|c| c.hp).map(|h| if dead { 0 } else { h }), c.and_then(|c| c.hp_max), c.and_then(|c| c.shield).unwrap_or(0));
        self.mana.set(c.and_then(|c| c.mana), c.and_then(|c| c.mana_max), 0);
        let cooldowns = r.tables().and_then(|x| x.players.get(p as usize)).map_or(&[][..], |x| &x.cooldowns);
        let cooldowns = &cooldowns[..cooldowns.partition_point(|c| c.0 <= t)];
        let cast: Vec<u8> = r.casts(t as f64, 350).filter(|k| k.by == p && !k.stopped).map(|k| k.slot).collect();
        for (i, k) in self.keys.iter().enumerate() {
            let file = who.spells.get(i).map_or("", |s| s.as_str());
            k.face.set(&pic("spell", file), "");
            let last = cooldowns.iter().rev().find(|c| c.1 as usize == i).filter(|c| c.2 > t);
            class(&k.e, "cooling", last.is_some());
            class(&k.e, "cast", cast.contains(&(i as u8)));
            if let Some((from, _, to)) = last {
                style(&k.e, "--done", &format!("{:.3}", (t - from) as f64 / (to - from).max(1) as f64));
            }
            let left = last.map_or(0, |c| c.2 - t);
            k.left.set(&match left {
                _ if r.lacks("cooldowns") => "?".into(),
                0 => String::new(),
                1..1000 => format!("{:.1}", left as f64 / 1000.),
                _ => left.div_ceil(1000).to_string(),
            });
        }
        for (e, i) in self.items.iter().zip(&s.items) {
            e.unknown(r.lacks("items") || i.is_some() && m.icons.is_empty());
            e.set(&i.map_or(String::new(), |i| pic("item", &format!("{i}.png"))), "");
        }
        self.kda.set(&format!("{}/{}/{}", s.kills, s.deaths, s.assists));
        self.cs.set(&format!("{} CS", s.cs));
        self.gold.set(&s.gold.map_or("gold ?".into(), |g| format!("{g} gold")));
    }
}
