//! What is under the pointer, in words. Everything comes from the replay or from Data Dragon; what neither knows is left out.
use crate::book::{number, words, Book};
use crate::dom::*;
use crate::paint::{nice, player_team, SLOTS};
use crate::panel::{event_words, tool_name};
use ovr_player::stats::Known;
use ovr_player::format::*;
use ovr_player::words::{less_by, place, plain, seconds, short, thousands, whole, with_key};
use ovr_player::{Colours, Replay};
use ovr_scene::numbers::{Share, Stat};
use web_sys::{Element, HtmlElement};

/// What the pointer is over. A `Key` stands on the page's elements as data-tip.
#[derive(Clone, Debug, PartialEq)]
pub enum Over {
    Key(String),
    Who(Who),
    /// A spell over a champion's bar: whose, which, and with the eyes of which team it stands there.
    Spell(u8, u8, Team),
    /// Its place in the tables.
    Building(usize),
    /// A place on the timeline.
    Time(f64),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub head: String,
    /// Right of the head: a price, a key.
    pub side: String,
    /// (class: "" words, "row" two columns with a tab between, "muted")
    pub lines: Vec<(&'static str, String)>,
}
impl Told {
    fn new(head: impl Into<String>, side: impl Into<String>) -> Told {
        Told { head: head.into(), side: side.into(), lines: vec![] }
    }
    fn say(&mut self, s: impl Into<String>) {
        self.lines.push(("", s.into()));
    }
    fn muted(&mut self, s: impl Into<String>) {
        self.lines.push(("muted", s.into()));
    }
    fn row(&mut self, name: &str, value: impl std::fmt::Display) {
        self.lines.push(("row", format!("{name}\t{value}")));
    }
}

/// The box itself. The pointer goes through it, so it never takes a click or a drag.
pub struct Tip {
    e: HtmlElement,
    was: Option<Told>,
}
impl Tip {
    pub fn new(root: &HtmlElement) -> Tip {
        let e = add(root, "div", "ovr-tip");
        let _ = e.set_attribute("role", "tooltip");
        Tip { e, was: None }
    }
    /// `at`: the pointer, in the page. Only written when the words change, so that it stays still while the game plays.
    pub fn show(&mut self, told: Option<Told>, at: [f64; 2], root: &Element, m: Option<&Meta>) {
        if told != self.was {
            class(&self.e, "on", told.is_some());
            if let Some(t) = &told {
                self.e.set_text_content(None);
                let words = |e: &Element, tag: &str, s: &str| match m {
                    Some(m) => named(e, tag, "", s, m),
                    None => text(e, tag, "", s),
                };
                let head = add(&self.e, "div", "ovr-tip-head");
                words(&head, "b", &t.head);
                if !t.side.is_empty() {
                    text(&head, "span", "", &t.side);
                }
                for (kind, l) in &t.lines {
                    let p = add(&self.e, "p", kind);
                    match l.split_once('\t') {
                        Some((a, b)) => {
                            text(&p, "span", "", a);
                            words(&p, "b", b);
                        }
                        None => {
                            words(&p, "span", l);
                        }
                    }
                }
            }
            self.was = told;
        }
        if self.was.is_none() {
            return;
        }
        let r = root.get_bounding_client_rect();
        let [x, y] = place([at[0] - r.left(), at[1] - r.top()], [self.e.offset_width() as f64, self.e.offset_height() as f64], [r.width(), r.height()]);
        style(&self.e, "transform", &format!("translate({}px, {}px)", x.round(), y.round()));
    }
}
/// Which of the coach's notes may be read although they are not over: `Replay::note_open`.
pub struct Notes {
    pub picked: Option<usize>,
    pub all: bool,
}
/// `team`: with whose eyes; what that team does not know is not told. `health`: of the n-th building, as far as they know.
#[allow(clippy::too_many_arguments)]
pub fn tell(over: &Over, r: &Replay, t: f64, team: Option<Team>, colours: Colours, book: &Book, notes: &Notes, health: &dyn Fn(usize) -> Option<i32>) -> Option<Told> {
    match over {
        Over::Key(k) => key(k, r, t, team, colours, book, notes),
        Over::Spell(p, k, team) => spell(*p, usize::from(*k), r, t.max(0.) as Ms, Some(*team), book),
        Over::Who(w) if (*w as usize) < PLAYERS => champion(*w as u8, r, t, team, book),
        Over::Who(w) => unit(*w, r, t, colours),
        Over::Building(i) => building(*i, r, t, team, colours, health(*i)),
        Over::Time(at) => Some(Told::new(clock(*at, false), "")),
    }
}
#[allow(clippy::too_many_arguments)]
fn key(k: &str, r: &Replay, t: f64, team: Option<Team>, colours: Colours, book: &Book, notes: &Notes) -> Option<Told> {
    let (what, rest) = k.split_once(' ').unwrap_or((k, ""));
    let mut n = rest.split(' ').map(|x| x.parse::<usize>().ok());
    let mut next = || n.next().flatten();
    let ms = t.max(0.) as Ms;
    match what {
        "say" => {
            // "Play (Space)": the key goes to the right
            let (head, side) = with_key(rest);
            Some(Told::new(head, side))
        }
        "blow" | "ontop" | "wall" | "hits" => {
            let (at, side, i) = (next()? as Ms, next()?, next()?);
            let name = |p: u8| r.meta().and_then(|m| m.players.get(usize::from(p))).map_or(String::new(), |p| p.name.clone());
            let (head, side, lines) = match what {
                "blow" => r.blow(at, side, i, next()?)?,
                "ontop" => ("On top on average".into(), String::new(), r.on_top(at, side, i)?),
                _ => r.wall(at, side, i, what == "wall").map(|(p, l)| (name(p), String::new(), l))?,
            };
            let mut out = Told::new(head, side);
            out.lines = lines.into_iter().map(|l| (if l.contains('\t') { "row" } else { "muted" }, l)).collect();
            Some(out)
        }
        "who" => champion(next()? as u8, r, t, team, book),
        "item" => {
            let (p, slot) = (next()? as u8, next()?);
            item(r.score_for(team, p, ms).items.get(slot).copied().flatten()?, r, book)
        }
        "ware" => item(next()? as u32, r, book),
        "spell" => spell(next()? as u8, next()?, r, ms, team, book),
        "passive" => {
            let c = book.champion(&r.meta()?.players.get(next()?)?.champion)?;
            let mut x = Told::new(words(&c, &["passive", "name"])?, "Passive");
            plain(&words(&c, &["passive", "description"]).unwrap_or_default()).into_iter().for_each(|l| x.say(l));
            Some(x)
        }
        "gold" => {
            let s = r.score_for(team, next()? as u8, ms);
            let mut x = Told::new("Gold to spend", s.purse.map(thousands).unwrap_or("not known".into()));
            if let Some(g) = s.gold {
                x.row("Earned in all", thousands(g));
                x.muted("With what it started with and what comes by itself.");
            }
            Some(x)
        }
        "cs" => {
            let p = next()?;
            let (cs, ms) = (r.score_for(team, p as u8, ms).cs, r.known_at(team, p as u8, ms));
            let mut x = Told::new("Creep score", cs.to_string());
            let own = r.tables()?.players.get(p)?;
            x.row("Minions and wards", own.minions.partition_point(|m| *m <= ms));
            x.row("From monsters", ovr_player::camps(&own.monsters, ms));
            if ms >= 60_000 {
                x.row("A minute", short((cs as f64 / (ms as f64 / 60_000.) * 10.).round() / 10.));
            }
            Some(x)
        }
        "kda" => {
            let s = r.score_for(team, next()? as u8, ms);
            let mut x = Told::new("Score", "");
            x.row("Kills", s.kills);
            x.row("Deaths", s.deaths);
            x.row("Assists", s.assists.map_or("not known".into(), |a| a.to_string()));
            Some(x)
        }
        "team" => {
            let first = next()? * 5;
            let us = if first == 0 { Team::Blue } else { Team::Red };
            let mut x = Told::new(colours.name(us), "");
            let all: Vec<_> = (first..first + 5).map(|p| r.score_for(team, p as u8, ms)).collect();
            x.row("Kills", all.iter().map(|s| s.kills).sum::<u32>());
            if let Some(g) = all.iter().map(|s| s.gold).sum::<Option<i32>>() {
                x.row("Gold earned", thousands(g));
            }
            let taken = |e: &&Event| matches!(&e.what, What::Epic { team, .. } if *team == Some(us));
            for (words, is) in [("Dragons", "dragon"), ("Voidgrubs", "grub"), ("Heralds", "herald"), ("Barons", "baron")] {
                let n = r.tables()?.events.iter().take_while(|e| e.t <= ms).filter(taken).filter(|e| matches!(&e.what, What::Epic { name, .. } if name.contains(is))).count();
                if n > 0 {
                    x.row(words, n);
                }
            }
            Some(x)
        }
        "mark" => {
            let e = r.tables()?.events.get(next()?)?;
            let mut x = Told::new(event_words(r, &e.what, colours), clock(e.t as f64, false));
            for l in extra(r, e) {
                x.muted(l);
            }
            Some(x)
        }
        "moment" => {
            let i = next()?;
            let whose = next().map(|p| p as u8);
            let m = r.coach(whose).moments.get(i)?;
            if !r.note_open(whose, ms, i, notes.picked, notes.all) {
                let mut x = Told::new("A note, still to come", clock(m.t1 as f64, false));
                x.muted("It opens then. A click goes to the start of its story");
                return Some(x);
            }
            let mut x = Told::new(&m.name, clock(m.t1 as f64, false));
            let of = r.meta().and_then(|m| m.players.get(usize::from(whose?))).map_or(String::new(), |p| format!(" for {}", p.name));
            x.muted(format!("Coach{of}: {}", tool_name(&m.tool)));
            if m.t / 1000 != m.t1 / 1000 {
                x.muted(format!("Begins at {}", clock(m.t as f64, false)));
            }
            if let Some(q) = &m.ask {
                x.say(q);
            }
            if !m.detail.is_empty() {
                x.say(&m.detail);
            }
            Some(x)
        }
        _ => None,
    }
}
/// What else is known of a kill: "Double kill", "First blood", "Bounty of 300 gold".
pub fn extra(r: &Replay, e: &Event) -> Vec<String> {
    let What::Kill { victim, killer, .. } = &e.what else { return vec![] };
    let mut v = vec![];
    let first = r.tables().and_then(|t| t.events.iter().find(|x| matches!(x.what, What::Kill { killer: Some(_), .. })));
    if killer.is_some() && first.is_some_and(|f| f.t == e.t) {
        v.push("First blood".into());
    }
    match killer.and_then(|k| r.streak(k, e.t)) {
        Some(2) => v.push("Double kill".into()),
        Some(3) => v.push("Triple kill".into()),
        Some(4) => v.push("Quadra kill".into()),
        Some(5) => v.push("Penta kill".into()),
        _ => {}
    }
    if let Some(b) = r.bounty(*victim, e.t) {
        v.push(format!("Bounty of {b} gold"));
    }
    v
}

fn item(id: u32, r: &Replay, book: &Book) -> Option<Told> {
    let Some(d) = book.item(id) else { return Some(Told::new(r.item_name(id).unwrap_or("Item without a name"), "")) };
    let price = number(&d, &["gold", "total"]).filter(|g| *g > 0.);
    let mut x = Told::new(words(&d, &["name"])?, price.map_or(String::new(), |g| format!("{} gold", thousands(g as i32))));
    plain(&words(&d, &["description"]).unwrap_or_default()).into_iter().for_each(|l| x.say(l));
    if let Some(s) = number(&d, &["gold", "sell"]).filter(|s| *s > 0.) {
        x.muted(format!("Sells for {} gold", thousands(s as i32)));
    }
    Some(x)
}
fn spell(p: u8, k: usize, r: &Replay, t: Ms, team: Option<Team>, book: &Book) -> Option<Told> {
    let who = r.meta()?.players.get(p as usize)?;
    let file = who.spells.get(k).map_or("", |s| s.as_str());
    let key = *SLOTS.get(k)?;
    let Some(d) = (if k < 4 { book.ability(&who.champion, k) } else { book.summoner(file) }) else {
        return (!file.is_empty()).then(|| Told::new(nice(file.trim_end_matches(".png")), key));
    };
    let mut x = Told::new(words(&d, &["name"])?, key);
    let rank = if k < 4 { r.rank(p, k as u8, r.known_at(team, p, t)) } else { None };
    let most = number(&d, &["maxrank"]).unwrap_or(0.) as usize;
    match rank {
        Some(0) => x.muted("Not learned yet"),
        Some(n) => x.row("Rank", if most > 0 { format!("{n} of {most}") } else { n.to_string() }),
        None => {}
    }
    // (of the rank it has; without one, of all of them)
    let of = |list: &str, all: &str| match rank.filter(|n| *n > 0) {
        Some(n) => number(&d, &[list, &(n - 1).to_string()]).filter(|v| *v > 0.).map(short),
        None => words(&d, &[all]).filter(|v| v != "0"),
    };
    let patch = &r.meta()?.patch;
    let stats = r.stats_for(team, p, t);
    let hasted = k < 4 && book.counted(patch, &who.champion, |a| Some(a.hasted[k])) == Some(true);
    let haste = stats.haste.filter(|h| hasted && *h > 0.);
    if let Some((c, h)) = rank.filter(|n| *n > 0).and_then(|n| number(&d, &["cooldown", &(n - 1).to_string()])).filter(|c| *c > 0.).zip(haste) {
        x.row("Cooldown", format!("{} s ({} s before {} haste)", short((c * 1000. / (100. + h)).round() / 10.), short(c), short(h.round())));
    } else if let Some(c) = of("cooldown", "cooldownBurn") {
        x.row(if k < 4 { "Cooldown before haste" } else { "Cooldown" }, format!("{c} s"));
    }
    if k < 4 {
        // "{{ abilityresourcename }}": what the champion uses
        let kind = words(&d, &["costType"]).unwrap_or_default();
        let unit = match kind.contains("abilityresourcename") {
            true => book.champion(&who.champion).and_then(|c| words(&c, &["partype"])).unwrap_or_default(),
            false => kind.trim().into(),
        };
        if let Some(c) = of("cost", "costBurn").filter(|_| !unit.is_empty() && !unit.contains("{{") && unit != "No Cost") {
            x.row("Cost", format!("{c} {unit}"));
        }
        if rank.and_then(|n| book.cost(&who.champion, k, n)).is_some_and(|c| r.too_little(team, p, k as u8, t, c)) {
            x.say(format!("Too little {}", unit.to_lowercase()));
        }
    }
    if let Some(ready) = r.score_for(team, p, t).ready_at[k].filter(|a| *a > t) {
        x.row("Ready in", format!("{}{}", if r.lacks("cooldowns") { "about " } else { "" }, seconds(ready - t)));
    }
    // (without a rank there is no number to say)
    let level = r.score_for(team, p, t).level;
    let counted = rank.filter(|n| *n > 0).zip(level).and_then(|(n, l)| {
        // (whoever is on the other side: only what everybody can read up)
        let own = r.has_stats() && team.is_none_or(|x| x == player_team(p));
        let pool = r.champions(t.into()).iter().find(|c| own && c.player == p).map_or([None; 2], |c| [c.hp_max, c.mana_max]);
        let text = words(&d, &["tooltip"])?;
        book.counted(patch, &who.champion, |a| a.say(k, &text, n.into(), l.max(1) as usize, |s, of| stat(&stats, pool, s, of)))
    });
    match counted {
        Some(said) => {
            whole(&said.words).into_iter().for_each(|l| x.say(l));
            if let Some(l) = less_by(&said.words) {
                x.muted(l);
            }
            if said.worked_out {
                x.muted("~ worked out from League's formula, not proven on real hits");
            }
            if said.missing {
                x.muted("Left out: what has a number that is not known here");
            }
        }
        None => plain(&words(&d, &["description"]).unwrap_or_default()).into_iter().for_each(|l| x.say(l)),
    }
    Some(x)
}
/// `pool`: the most health and mana.
fn stat(k: &Known, pool: [Option<i32>; 2], s: Stat, of: Share) -> Option<f64> {
    match (s, of) {
        (Stat::AbilityPower, Share::All) => k.ability_power,
        (Stat::Attack, Share::All) => Some(k.attack_base? + k.attack_bonus?),
        (Stat::Attack, Share::Base) => k.attack_base,
        (Stat::Attack, Share::Bonus) => k.attack_bonus,
        (Stat::Armor, Share::All) => k.armor,
        (Stat::MagicResist, Share::All) => k.magic_resist,
        (Stat::Haste, Share::All) => k.haste,
        (Stat::Lethality, Share::All) => k.lethality,
        (Stat::CritChance, Share::All) => k.crit_chance,
        (Stat::CritDamage, Share::All) => k.crit_damage,
        (Stat::AttackSpeed, Share::Bonus) => k.attack_speed,
        // (no champion has any by itself)
        (Stat::AbilityPower, Share::Bonus) => k.ability_power,
        (Stat::Health, Share::All) => pool[0].map(f64::from),
        (Stat::Mana, Share::All) => pool[1].map(f64::from),
        // (what came on top of the champion's own: not told apart)
        _ => None,
    }
}
fn champion(p: u8, r: &Replay, t: f64, team: Option<Team>, book: &Book) -> Option<Told> {
    let who = r.meta()?.players.get(p as usize)?;
    let s = r.score_for(team, p, t as Ms);
    let mut x = Told::new(&who.name, s.level.map_or(String::new(), |l| format!("Level {l}")));
    if let Some(n) = &who.summoner {
        x.muted(n);
    }
    if let Some([had, all]) = r.own(team, p, t as Ms).and_then(|b| b.level) {
        x.row("Next level in", format!("{} experience", thousands(all - had)));
    }
    let all = r.champions(t);
    let here = |c: &&ovr_player::ChampionNow| c.dead || r.seen_by(team, c, t as Ms);
    if !all.iter().any(|c| c.player == p && here(&c)) {
        let ago = t as Ms - r.known_at(team, p, t as Ms).min(t as Ms);
        x.say(if ago as f64 >= t.floor() { "Not seen yet".into() } else { format!("Out of sight for {}", seconds(ago)) });
    }
    if let Some(c) = all.iter().filter(here).find(|c| c.player == p) {
        if c.dead {
            x.say(c.back.map_or("Dead until the end".into(), |b| format!("Dead, back in {}", seconds((b as f64 - t).max(0.) as Ms))));
        } else if let (Some(h), Some(m)) = (c.hp, c.hp_max) {
            let shield = c.shield.filter(|s| *s > 0).map_or(String::new(), |s| format!(" + {s} shield"));
            x.row("Health", format!("{} / {}{shield}", thousands(h), thousands(m)));
        }
        if let (Some(n), Some(m)) = (c.mana, c.mana_max.filter(|m| *m > 0)) {
            let name = book.champion(&who.champion).and_then(|c| words(&c, &["partype"])).unwrap_or("Mana".into());
            x.row(&name, format!("{} / {}", thousands(n), thousands(m)));
        }
        let mut control: Vec<_> = c.control.clone();
        control.sort();
        control.dedup();
        if !control.is_empty() {
            x.row("Held by", control.join(", "));
        }
        if let Some((_, teleport)) = c.recall {
            x.say(if teleport { "Teleports" } else { "Recalls" });
        }
    }
    x.row("Kills, deaths, assists", s.kda().replace('/', " / "));
    x.row("Creep score", s.cs);
    if let Some(g) = s.gold {
        x.row("Gold earned", thousands(g));
    }
    Some(x)
}

/// As the game calls its monsters.
pub fn monster(name: &str) -> String {
    let n = name.to_lowercase();
    let known = match n.trim_start_matches("sru_") {
        "red" => "Red Brambleback",
        "blue" => "Blue Sentinel",
        "gromp" => "Gromp",
        "murkwolf" => "Greater Murk Wolf",
        "murkwolfmini" => "Murk Wolf",
        "razorbeak" => "Crimson Raptor",
        "razorbeakmini" => "Raptor",
        "krug" => "Ancient Krug",
        "krugmini" => "Krug",
        "krugminimini" => "Mini Krug",
        "crab" => "Rift Scuttler",
        "horde" | "grub" => "Voidgrub",
        "grubs" => "Voidgrubs",
        "riftherald" | "herald" => "Rift Herald",
        "baron" => "Baron Nashor",
        "dragon_air" => "Cloud Drake",
        "dragon_earth" => "Mountain Drake",
        "dragon_fire" => "Infernal Drake",
        "dragon_water" => "Ocean Drake",
        "dragon_hextech" => "Hextech Drake",
        "dragon_chemtech" => "Chemtech Drake",
        "dragon_elder" => "Elder Dragon",
        "plant_health" => "Honeyfruit",
        "plant_satchel" => "Blast Cone",
        "plant_vision" => "Scryer's Bloom",
        _ => return nice(name),
    };
    known.into()
}
fn unit(id: Who, r: &Replay, t: f64, colours: Colours) -> Option<Told> {
    use UnitKind::*;
    let u = r.units(t).find(|u| u.unit.id == id)?;
    let name = u.unit.name.as_deref().map(monster);
    let ward = matches!(u.unit.kind, WardTrinket | WardStealth | WardControl | WardFarsight);
    let head = match u.unit.kind {
        Melee => "Melee minion".into(),
        Caster => "Caster minion".into(),
        Siege => "Siege minion".into(),
        Super => "Super minion".into(),
        WardTrinket => "Stealth Ward (trinket)".into(),
        WardStealth => "Stealth Ward".into(),
        WardControl => "Control Ward".into(),
        WardFarsight => "Farsight Ward".into(),
        _ => name?,
    };
    let side = match u.unit.team {
        Team::Neutral => "",
        team => colours.name(team),
    };
    let mut x = Told::new(head, side);
    if let Some(p) = u.unit.owner.and_then(|o| r.meta()?.players.get(o as usize)) {
        x.row(if ward { "Placed by" } else { "Belongs to" }, &p.name);
    }
    if ward {
        x.row("Stands for", clock(t - u.unit.born as f64, false));
    }
    // (some things have a health of 1 or none that means nothing)
    if let (Some(h), Some(m)) = (u.hp, u.hp_max.filter(|m| *m > 1)) {
        x.row("Health", format!("{} / {}", thousands(h), thousands(m)));
    }
    Some(x)
}
fn building(i: usize, r: &Replay, t: f64, team: Option<Team>, colours: Colours, health: Option<i32>) -> Option<Told> {
    let b = r.buildings(t as Ms).nth(i)?;
    let (kind, lane) = crate::panel::building_words(b.building.kind, b.building.lane);
    let name = format!("{lane}{kind}");
    let head = name[..1].to_uppercase() + &name[1..];
    let mut x = Told::new(head, colours.name(b.building.team));
    if !b.standing {
        x.say("Destroyed");
        return Some(x);
    }
    if let (Some(h), Some(m)) = (health, b.building.hp_max) {
        x.row("Health", format!("{} / {}", thousands(h), thousands(m)));
    }
    let known = |w: Who| r.champions(t).iter().find(|c| Who::from(c.player) == w).is_none_or(|c| r.seen_by(team, c, t as Ms));
    if let Some(w) = b.target.filter(|w| known(*w)) {
        let at = r.meta().and_then(|m| m.players.get(w as usize)).map(|p| p.name.clone()).or_else(|| unit(w, r, t, colours).map(|u| u.head));
        if let Some(n) = at {
            x.row("Shoots at", n);
        }
    }
    Some(x)
}
/// "blue" or "red", for a row of the kill list.
pub fn side(p: u8) -> &'static str {
    if player_team(p) == Team::Blue { "blue" } else { "red" }
}
