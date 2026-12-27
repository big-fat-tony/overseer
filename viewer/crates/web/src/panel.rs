//! Everything around the map: score line, scoreboard, the coach's side, timeline and buttons. Built once per game, then only changed text and
//! pictures are touched.
use crate::dom::*;
use crate::hud::Hud;
use crate::icons;
use crate::paint::{player_team, Sight, SLOTS};
use ovr_player::format::*;
use ovr_player::{Clock, Replay, SPEEDS};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

/// What a click asks for; found on the element as data-do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Toggle,
    By(f64),
    Seek(f64),
    Jump(bool),
    Speed(f64),
    Follow(u8),
    ShowAll,
    Sight(Sight),
    Tool(String),
    About,
}
impl Ask {
    /// "seek 1000"
    pub fn parse(s: &str) -> Option<Ask> {
        let (what, rest) = s.split_once(' ').unwrap_or((s, ""));
        Some(match what {
            "toggle" => Ask::Toggle,
            "by" => Ask::By(rest.parse().ok()?),
            "seek" => Ask::Seek(rest.parse().ok()?),
            "jump" => Ask::Jump(rest == "on"),
            "speed" => Ask::Speed(rest.parse().ok()?),
            "follow" => Ask::Follow(rest.parse().ok()?),
            "all" => Ask::ShowAll,
            "sight" => Ask::Sight(match rest {
                "blue" => Sight::Team(Team::Blue),
                "red" => Sight::Team(Team::Red),
                _ => Sight::All,
            }),
            "tool" => Ask::Tool(rest.into()),
            "about" => Ask::About,
            _ => return None,
        })
    }
    /// What was asked for at `e` or around it.
    pub fn at(e: Option<web_sys::EventTarget>) -> Option<Ask> {
        let e: Element = e?.dyn_into().ok()?;
        Ask::parse(&e.closest("[data-do]").ok()??.get_attribute("data-do")?)
    }
}
pub fn ask(e: &HtmlElement, what: &str) {
    let _ = e.set_attribute("data-do", what);
}

struct Row {
    row: HtmlElement,
    level: Words,
    kda: Words,
    cs: Words,
    gold: Words,
    dead: Words,
    items: Vec<Picture>,
    spells: Vec<(HtmlElement, Words)>,
}
struct Listed {
    e: HtmlElement,
    t: Ms,
    tool: String,
}
pub struct Panel {
    root: HtmlElement,
    pub stage: HtmlElement,
    pub side: HtmlElement,
    pub mini: HtmlElement,
    hud: Hud,
    pub track: HtmlElement,
    marks: HtmlElement,
    done: HtmlElement,
    head: HtmlElement,
    there: HtmlElement,
    time: Words,
    total: Words,
    kills: [Words; 2],
    towers: [Words; 2],
    play: HtmlElement,
    playing: Option<bool>,
    speeds: Vec<(f64, HtmlElement)>,
    speed: Words,
    sights: Vec<(Sight, HtmlElement)>,
    all: HtmlElement,
    say: Words,
    note: Words,
    about: HtmlElement,
    rows: Vec<Row>,
    now: Words,
    why: Words,
    next: Words,
    did: Words,
    card: Option<HtmlElement>,
    list: Option<HtmlElement>,
    listed: Vec<Listed>,
    tools: Vec<(String, HtmlElement)>,
    /// The kind of moments shown; empty: all but the noisy ones.
    tool: String,
    current: Option<usize>,
    pub over_list: bool,
}

/// The coach's tools, as people read them.
fn tool_name(t: &str) -> &str {
    match t {
        "review" => "Plan",
        "laners" => "Lane",
        "lasthits" => "Last hits",
        "spacing" => "Spacing",
        "ult" => "Ultimate",
        "dodge" => "Dodges",
        "dodge_spots" => "Bad spots",
        "ideas" => "Ideas",
        "qbounce" => "Q bounces",
        "trade" => "Trades",
        t => t,
    }
}
/// Hundreds a game: shown only when asked for.
fn noisy(tool: &str) -> bool {
    matches!(tool, "qbounce" | "lasthits")
}
fn mark_class(m: Mark) -> &'static str {
    match m {
        Mark::Good => "good",
        Mark::Bad => "bad",
        Mark::Unsure => "unsure",
        Mark::None => "plain",
    }
}
fn event_words(r: &Replay, w: &What) -> String {
    let name = |p: &u8| r.meta().and_then(|m| m.players.get(*p as usize)).map_or("?".into(), |p| p.name.clone());
    let side = |t: &Team| match t {
        Team::Blue => "Blue",
        Team::Red => "Red",
        Team::Neutral => "Nobody",
    };
    match w {
        What::Kill { victim, killer, assists } => {
            let by = killer.as_ref().map_or("No champion".into(), &name);
            let help = if assists.is_empty() { String::new() } else { format!(" (with {})", assists.iter().map(&name).collect::<Vec<_>>().join(", ")) };
            format!("{by} killed {}{help}", name(victim))
        }
        What::Epic { name, team, .. } => format!("{}: {}", team.as_ref().map_or("Not known who", side), name.replace('_', " ")),
        What::Building { kind, lane, team, .. } => {
            let what = match kind {
                BuildingKind::Outer => "outer tower",
                BuildingKind::Inner => "inner tower",
                BuildingKind::Inhibitor => "inhibitor tower",
                BuildingKind::Nexus => "nexus tower",
                BuildingKind::Crystal => "inhibitor",
                BuildingKind::Fountain => "fountain",
            };
            let lane = match lane {
                Lane::Top => "top ",
                Lane::Mid => "mid ",
                Lane::Bot => "bot ",
                Lane::Base => "",
            };
            format!("{} lost its {lane}{what}", side(team))
        }
    }
}
/// (class, the team it is good for)
fn event_class(w: &What) -> (&'static str, Option<Team>) {
    match w {
        What::Kill { victim, .. } => ("kill", Some(if *victim < 5 { Team::Red } else { Team::Blue })),
        What::Epic { team, .. } => ("epic", *team),
        What::Building { team, .. } => ("tower", Some(if *team == Team::Blue { Team::Red } else { Team::Blue })),
    }
}
fn side_class(t: Option<Team>) -> &'static str {
    match t {
        Some(Team::Blue) => "blue",
        Some(Team::Red) => "red",
        _ => "none",
    }
}

impl Panel {
    pub fn new(root: &HtmlElement, side: bool) -> Panel {
        class(root, "ovr", true);
        class(root, "ovr-slim", !side);
        root.set_tab_index(0);
        let stage = add(root, "div", "ovr-stage");
        let top = add(&stage, "div", "ovr-top");
        let team = |c: &str| {
            let e = add(&top, "span", &format!("ovr-team {c}"));
            (Words::new(add(&e, "b", "")), Words::new(add(&e, "small", "")))
        };
        let (kb, tb) = team("blue");
        let time = Words::new(text(&top, "span", "ovr-time", "0:00"));
        let (kr, tr) = team("red");
        let say = Words::new(add(&stage, "div", "ovr-say"));
        let note = Words::new(add(&stage, "div", "ovr-note"));
        let _ = note.element().set_attribute("role", "status");
        let hud = Hud::new(&stage);
        let mini = add(&stage, "div", "ovr-mini");
        let about = add(&stage, "div", "ovr-about");
        let side = add(root, "div", "ovr-side");

        let bar = add(root, "div", "ovr-bar");
        let track = add(&bar, "div", "ovr-track");
        for (k, v) in [("role", "slider"), ("aria-label", "Game time"), ("tabindex", "0"), ("aria-valuemin", "0")] {
            let _ = track.set_attribute(k, v);
        }
        let line = add(&track, "div", "ovr-line");
        let there = add(&line, "div", "ovr-there");
        let done = add(&line, "div", "ovr-done");
        let marks = add(&track, "div", "ovr-marks");
        let head = add(&track, "div", "ovr-head");
        let tools = add(&bar, "div", "ovr-tools");
        let button = |icon: &str, words: &str, what: &str| {
            let b = icon_button(&tools, icon, words);
            ask(&b, what);
            b
        };
        button(icons::PREVIOUS, "Previous moment (P)", "jump back");
        button(icons::BACK, "Back 10 seconds (Left)", "by -10000");
        button(icons::STEP_BACK, "A tenth of a second back (,)", "by -100");
        let play = button(icons::PLAY, "Play (Space)", "toggle");
        class(&play, "main", true);
        button(icons::STEP_FORWARD, "A tenth of a second on (.)", "by 100");
        button(icons::FORWARD, "On 10 seconds (Right)", "by 10000");
        button(icons::NEXT, "Next moment (N)", "jump on");
        let at = add(&tools, "span", "ovr-at");
        let total = Words::new(add(&at, "span", ""));
        let choices = add(&tools, "span", "ovr-seg");
        let _ = choices.set_attribute("aria-label", "Speed");
        let speeds = SPEEDS
            .iter()
            .map(|s| {
                let b = text(&choices, "button", "", &format!("{s}x"));
                let _ = b.set_attribute("type", "button");
                ask(&b, &format!("speed {s}"));
                (*s, b)
            })
            .collect();
        // (a speed that is on none of the buttons, set through the API)
        let speed = Words::new(add(&tools, "span", "ovr-odd"));
        let eyes = add(&tools, "span", "ovr-seg");
        let _ = eyes.set_attribute("aria-label", "Vision");
        let sights = [(Sight::All, "all", "All"), (Sight::Team(Team::Blue), "blue", "Blue"), (Sight::Team(Team::Red), "red", "Red")]
            .into_iter()
            .map(|(s, id, w)| {
                let b = add(&eyes, "button", "");
                if s == Sight::All {
                    b.set_inner_html(icons::EYE);
                }
                text(&b, "span", "", w);
                let _ = b.set_attribute("type", "button");
                b.set_title(&if s == Sight::All { "Show everything (V)".to_string() } else { format!("Only what {id} sees (V)") });
                ask(&b, &format!("sight {id}"));
                (s, b)
            })
            .collect();
        let all = button(icons::MAP, "Whole map (0)", "all");
        button(icons::INFO, "Keys, and what this replay does not know (I)", "about");
        Panel {
            root: root.clone(), stage, side, mini, hud, track, marks, done, head, there, time, total, kills: [kb, kr], towers: [tb, tr], play, playing: None, speeds, speed, sights, all,
            say, note, about, rows: vec![],
            now: Words::new(document().create_element("p").expect("p").unchecked_into()),
            why: Words::new(document().create_element("p").expect("p").unchecked_into()),
            next: Words::new(document().create_element("p").expect("p").unchecked_into()),
            did: Words::new(document().create_element("p").expect("p").unchecked_into()),
            card: None, list: None, listed: vec![], tools: vec![], tool: String::new(), current: None, over_list: false,
        }
    }

    /// For another game: everything that depends on it goes.
    pub fn clear(&mut self) {
        for e in [&self.side, &self.marks, &self.about] {
            e.set_text_content(None);
        }
        (self.card, self.list, self.current) = (None, None, None);
        self.rows.clear();
        self.listed.clear();
        self.tools.clear();
        self.tool.clear();
        self.say.set("");
    }
    pub fn note(&self, words: &str) {
        self.note.set(words);
        class(self.note.element(), "on", !words.is_empty());
    }
    pub fn toggle_about(&self) {
        let _ = self.about.class_list().toggle("on");
    }
    pub fn close_about(&self) {
        class(&self.about, "on", false);
    }

    /// Once meta, tables and coach have arrived.
    pub fn fill(&mut self, r: &Replay, icons: &str) {
        self.clear();
        let Some(m) = r.meta() else { return };
        let _ = self.track.set_attribute("aria-valuemax", &(m.end / 1000).to_string());
        self.scoreboard(r, m, icons);
        self.coach(r);
        self.timeline(r, m);
        self.tell_about(m);
    }
    fn scoreboard(&mut self, r: &Replay, m: &Meta, icons: &str) {
        let pic = |kind: &str, file: &str| if m.icons.is_empty() || file.is_empty() { String::new() } else { format!("{icons}/{}/img/{kind}/{file}", m.icons) };
        let board = add(&self.side, "div", "ovr-board");
        for (i, p) in m.players.iter().enumerate() {
            let team = if player_team(i as u8) == Team::Blue { "blue" } else { "red" };
            if i % 5 == 0 {
                let won = match m.winner {
                    Some(w) if w == player_team(i as u8) => ", won",
                    Some(_) => ", lost",
                    None => "",
                };
                text(&board, "div", &format!("ovr-side-name {team}"), &format!("{}{won}", if i == 0 { "Blue" } else { "Red" }));
            }
            let row = add(&board, "button", &format!("ovr-row {team}"));
            let _ = row.set_attribute("type", "button");
            row.set_title(&format!("Follow {} ({})", p.name, (i + 1) % 10));
            ask(&row, &format!("follow {i}"));
            class(&row, "you", m.pov == Some(i as u8));
            let face = add(&row, "span", "ovr-face");
            Picture::new(face.clone()).set(&pic("champion", &format!("{}.png", p.champion)), "");
            let dead = Words::new(add(&face, "b", "ovr-dead"));
            let level = Words::new(add(&face, "i", ""));
            let name = add(&row, "span", "ovr-name");
            text(&name, "b", "", &p.name);
            if let Some(s) = &p.summoner {
                text(&name, "small", "", s);
            }
            let (kda, cs, gold) = (Words::new(add(&row, "span", "ovr-kda")), Words::new(add(&row, "span", "ovr-num")), Words::new(add(&row, "span", "ovr-num gold")));
            let items = add(&row, "span", "ovr-items");
            let items = (0..7).map(|_| Picture::new(add(&items, "i", ""))).collect();
            let spells = add(&row, "span", "ovr-spells");
            let spells = (0..6)
                .map(|k| {
                    let e = add(&spells, "i", "");
                    let file = p.spells.get(k).map_or("", |s| s.as_str());
                    Picture::new(e.clone()).set(&pic("spell", file), &format!("{} {}", SLOTS[k], file.trim_end_matches(".png")));
                    let w = Words::new(add(&e, "b", ""));
                    (e, w)
                })
                .collect();
            self.rows.push(Row { row, level, kda, cs, gold, dead, items, spells });
        }
        let _ = r;
    }
    fn coach(&mut self, r: &Replay) {
        let c = r.coach();
        let e = add(&self.side, "div", "ovr-coach");
        if c.moments.is_empty() && c.plan.is_empty() {
            text(&e, "p", "ovr-none", "The coach has not looked at this game.");
            return;
        }
        if !c.plan.is_empty() {
            let card = add(&e, "div", "ovr-card");
            text(&card, "h3", "", "What to do now");
            self.now = Words::new(add(&card, "p", "ovr-now"));
            self.why = Words::new(add(&card, "p", "ovr-why"));
            self.next = Words::new(add(&card, "p", "ovr-next"));
            self.did = Words::new(add(&card, "p", "ovr-did"));
            self.card = Some(card);
        }
        let mut tools: Vec<(&str, usize)> = vec![];
        for m in &c.moments {
            match tools.iter_mut().find(|t| t.0 == m.tool) {
                Some(t) => t.1 += 1,
                None => tools.push((&m.tool, 1)),
            }
        }
        let chips = add(&e, "div", "ovr-chips");
        let main = c.moments.iter().filter(|m| !noisy(&m.tool)).count();
        for (id, words) in std::iter::once((String::new(), format!("Main {main}"))).chain(tools.iter().map(|(t, n)| (t.to_string(), format!("{} {n}", tool_name(t))))) {
            let b = text(&chips, "button", "", &words);
            let _ = b.set_attribute("type", "button");
            ask(&b, &format!("tool {id}"));
            self.tools.push((id, b));
        }
        let list = add(&e, "div", "ovr-list");
        for m in &c.moments {
            let b = add(&list, "button", &format!("ovr-moment {}", mark_class(m.mark)));
            let _ = b.set_attribute("type", "button");
            ask(&b, &format!("seek {}", m.t));
            text(&b, "span", "ovr-when", &clock(m.t as f64, false));
            let words = add(&b, "span", "");
            text(&words, "b", "", &m.name);
            if let Some(q) = &m.ask {
                text(&words, "em", "", q);
            }
            if !m.detail.is_empty() {
                text(&words, "small", "", &m.detail);
            }
            self.listed.push(Listed { e: b, t: m.t, tool: m.tool.clone() });
        }
        self.list = Some(list);
        self.set_tool("");
    }
    pub fn set_tool(&mut self, tool: &str) {
        self.tool = tool.into();
        for (id, b) in &self.tools {
            class(b, "on", id == tool);
        }
        for l in &self.listed {
            class(&l.e, "off", !Self::in_list(tool, &l.tool));
        }
        if let Some(i) = self.current.take() {
            class(&self.listed[i].e, "on", false);
        }
    }
    fn in_list(chosen: &str, tool: &str) -> bool {
        if chosen.is_empty() {
            !noisy(tool)
        } else {
            tool == chosen
        }
    }
    fn timeline(&self, r: &Replay, m: &Meta) {
        let put = |t: Ms, cls: &str, words: &str| {
            let e = add(&self.marks, "i", cls);
            style(&e, "left", &format!("{:.3}%", 100. * t as f64 / m.end.max(1) as f64));
            e.set_title(&format!("{} {words}", clock(t as f64, false)));
            // a little before it, to see it coming
            ask(&e, &format!("seek {}", t.saturating_sub(5000)));
        };
        for e in r.tables().map_or(&[][..], |t| &t.events) {
            let (kind, team) = event_class(&e.what);
            put(e.t, &format!("{kind} {}", side_class(team)), &event_words(r, &e.what));
        }
        for x in r.coach().moments.iter().filter(|x| !noisy(&x.tool)) {
            put(x.t, &format!("coach {}", mark_class(x.mark)), &x.name);
        }
    }
    fn tell_about(&self, m: &Meta) {
        let e = &self.about;
        text(e, "h3", "", "Keys");
        let keys = add(e, "dl", "");
        for (k, w) in [
            ("Space", "play, pause"),
            ("Left, Right", "10 seconds; with Shift 1 second"),
            (", .", "a tenth of a second"),
            ("Up, Down", "speed"),
            ("P, N", "moment before, next moment"),
            ("1 to 9, 0", "follow a champion; the same key again: whole map"),
            ("M", "whole map"),
            ("V", "vision: all, blue, red"),
            ("Home, End", "start, end"),
        ] {
            text(&keys, "dt", "", k);
            text(&keys, "dd", "", w);
        }
        text(e, "h3", "", "Not known in this replay");
        if m.missing.is_empty() {
            text(e, "p", "", "Nothing is missing that the viewer shows.");
        }
        let l = add(e, "dl", "");
        for x in &m.missing {
            text(&l, "dt", "", &x.what);
            text(&l, "dd", "", &x.why);
        }
        text(e, "p", "", "A question mark or a hatched bar: not known. A dashed ring: the place is not sure. Between two places read from the replay, a tenth of a second apart, things move in a straight line. Terrain that dragons change is not shown.");
        text(e, "p", "", &format!("Game {}, patch {}. Map, models and pictures are by Riot Games, from an installed League and Data Dragon; this viewer is not endorsed by Riot Games. The dark ground is worked out, not in the replay.", m.game, m.patch));
    }

    // ------------------------------------------------------------------------------------ while it plays
    /// Cheap, for every frame.
    pub fn tick(&mut self, c: &Clock, loaded: Ms) {
        let share = |t: f64| format!("{:.3}%", 100. * t / c.end().max(1.));
        style(&self.head, "left", &share(c.t()));
        style(&self.done, "width", &share(c.t()));
        style(&self.there, "width", &share(loaded as f64));
        self.time.set(&clock(c.t(), !c.playing()));
        self.total.set(&format!("{} / {}", clock(c.t(), false), clock(c.end(), false)));
        if self.playing != Some(c.playing()) {
            self.playing = Some(c.playing());
            self.play.set_inner_html(if c.playing() { icons::PAUSE } else { icons::PLAY });
            let words = if c.playing() { "Pause (Space)" } else { "Play (Space)" };
            self.play.set_title(words);
            let _ = self.play.set_attribute("aria-label", words);
        }
    }
    pub fn choices(&self, speed: f64, sight: Sight, follow: Option<u8>) {
        let press = |b: &HtmlElement, on: bool| {
            class(b, "on", on);
            let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
        };
        for (s, b) in &self.speeds {
            press(b, *s == speed);
        }
        self.speed.set(&if SPEEDS.contains(&speed) { String::new() } else { format!("{speed}x") });
        for (s, b) in &self.sights {
            press(b, *s == sight);
        }
        for (i, r) in self.rows.iter().enumerate() {
            press(&r.row, follow == Some(i as u8));
        }
        press(&self.all, follow.is_none());
    }
    /// The words, a few times a second.
    pub fn update(&mut self, r: &Replay, t: Ms, follow: Option<u8>, icons: &str) {
        self.hud.update(r, t, follow, icons);
        let Some(m) = r.meta() else { return };
        let _ = self.track.set_attribute("aria-valuenow", &(t / 1000).to_string());
        let _ = self.track.set_attribute("aria-valuetext", &clock(t as f64, false));
        let scores: Vec<_> = (0..self.rows.len() as u8).map(|h| r.score(h, t)).collect();
        let champions = r.champions(t as f64);
        for (h, (row, s)) in self.rows.iter().zip(&scores).enumerate() {
            row.kda.set(&format!("{}/{}/{}", s.kills, s.deaths, s.assists));
            row.cs.set(&s.cs.to_string());
            row.gold.set(&s.gold.map_or("?".into(), |g| if g < 1000 { g.to_string() } else { format!("{:.1}k", g as f64 / 1000.) }));
            row.level.set(&s.level.map_or("?".into(), |l| l.to_string()));
            let c = champions.iter().find(|c| c.player as usize == h);
            let dead = c.is_some_and(|c| c.dead);
            class(&row.row, "dead", dead);
            row.dead.set(&c.filter(|c| c.dead).map_or(String::new(), |c| c.back.map_or("-".into(), |b| (b.saturating_sub(t)).div_ceil(1000).to_string())));
            let (no_items, no_cooldowns) = (r.lacks("items"), r.lacks("cooldowns"));
            for (p, i) in row.items.iter().zip(&s.items) {
                p.unknown(no_items || i.is_some() && m.icons.is_empty());
                match i {
                    Some(i) if !m.icons.is_empty() => p.set(&format!("{icons}/{}/img/item/{i}.png", m.icons), r.item_name(*i).unwrap_or("Item without a name")),
                    _ => p.set("", ""),
                }
            }
            for ((e, w), ready) in row.spells.iter().zip(&s.ready_at) {
                let left = ready.map_or(0, |x| x.saturating_sub(t));
                class(e, "cooling", left > 0);
                w.set(&if no_cooldowns { "?".into() } else if left == 0 { String::new() } else { left.div_ceil(1000).to_string() });
            }
        }
        for (team, first) in [(Team::Blue, 0), (Team::Red, 5)] {
            let k = first / 5;
            self.kills[k].set(&scores.iter().skip(first).take(5).map(|s| s.kills).sum::<u32>().to_string());
            // (its own towers that are gone went to the other side)
            let down = r.buildings(t).filter(|b| b.building.team != team && !matches!(b.building.kind, BuildingKind::Crystal | BuildingKind::Fountain) && !b.standing).count();
            let gold: Option<i32> = scores.iter().skip(first).take(5).map(|s| s.gold).sum();
            let gold = gold.map_or("gold ?".into(), |g| format!("{:.1}k", g as f64 / 1000.));
            self.towers[k].set(&format!("{gold}, {down} {}", if down == 1 { "tower" } else { "towers" }));
        }
        let say: Vec<&str> = r.draws(t).filter(|d| d.shape == Shape::Say).map(|d| d.text.as_str()).collect();
        self.say.set(&say.join("\n"));
        class(self.say.element(), "on", !say.is_empty());
        if let Some(card) = &self.card {
            let a = r.advice(t);
            self.now.set(a.map_or("No advice for this moment.", |a| &a.now));
            self.why.set(a.map_or("", |a| &a.why));
            self.next.set(&a.and_then(|a| a.next.as_ref()).map_or(String::new(), |n| format!("{} {}", clock(n.0 as f64, false), n.1)));
            self.did.set(&a.and_then(|a| a.did.as_ref()).map_or(String::new(), |d| format!("Did: {d}")));
            for (m, c) in [(Mark::Good, "good"), (Mark::Bad, "bad"), (Mark::Unsure, "unsure")] {
                class(card, c, a.is_some_and(|a| a.mark == m));
            }
        }
        self.light_up(t);
    }
    /// The moment it is at, or the last one before it.
    fn light_up(&mut self, t: Ms) {
        let on = self.listed.iter().enumerate().take_while(|(_, l)| l.t <= t).filter(|(_, l)| Self::in_list(&self.tool, &l.tool)).last().map(|x| x.0);
        if on == self.current {
            return;
        }
        if let Some(i) = self.current {
            class(&self.listed[i].e, "on", false);
        }
        self.current = on;
        let (Some(i), Some(list)) = (on, &self.list) else { return };
        let e = &self.listed[i].e;
        class(e, "on", true);
        if !self.over_list {
            list.set_scroll_top(e.offset_top() - list.offset_top() - list.client_height() / 3);
        }
    }
    /// Start of the moment before or after `t`, of those in the list; without a coach: of the events.
    pub fn neighbour(&self, r: &Replay, t: f64, on: bool) -> Option<f64> {
        let listed: Vec<f64> = self.listed.iter().filter(|l| Self::in_list(&self.tool, &l.tool)).map(|l| l.t as f64).collect();
        let all = if listed.is_empty() { r.tables()?.events.iter().map(|e| e.t as f64).collect() } else { listed };
        if on {
            all.into_iter().find(|x| *x > t + 1.)
        } else {
            // (while it plays, "back" must not stay at the moment that just began)
            all.into_iter().rev().find(|x| *x < t - 1500.)
        }
    }
    pub fn root(&self) -> &HtmlElement {
        &self.root
    }
}
/// For pages: what happened at `e`.
pub fn event_for_page(r: &Replay, e: &Event) -> (f64, &'static str, String) {
    (e.t as f64 / 1000., event_class(&e.what).0, event_words(r, &e.what))
}
