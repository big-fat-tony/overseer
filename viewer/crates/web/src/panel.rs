//! Everything around the map: score line, scoreboard, the coach's side, timeline and buttons. Built once per game, then only changed text and
//! pictures are touched.
use crate::book::Book;
use crate::dom::*;
use crate::pictures::Picture;
use crate::helpers::{mouse, Menu};
use crate::hud::{item_picture, Hud};
use crate::icons;
use crate::paint::{nice, player_team, Sight, SLOTS};
use crate::parts::Parts;
use ovr_player::format::*;
use ovr_player::goal::{Set, GOALS};
use ovr_player::jumps::{self, landing, Jump};
use ovr_player::kinds::{self, noisy, Chosen};
use ovr_player::matchup::{thousands, Between, Lane as Role, Matchup, Part};
use ovr_player::room::{lies_on, Room};
use ovr_player::start::{Start, STEPS};
use ovr_player::whatif::Click;
use ovr_player::{deals, fresh, Clock, Colours, Deal, Replay, SPEEDS};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlSelectElement};

/// What a click asks for; found on the element as data-do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Toggle,
    By(f64),
    Seek(f64),
    /// To the start of a note of the list.
    Note(usize),
    /// To one of the uses or deaths in the list.
    Use(usize),
    Jump(bool),
    /// Only the moments of the goal, from the first that went wrong.
    Goal,
    Speed(f64),
    Sound,
    Follow(u8),
    ShowAll,
    Sight(Sight),
    Tool(String),
    About,
    /// The scoreboard over the picture.
    Board,
    Side,
    /// The menu of overlays, one of its switches, and all: off, or as usual.
    Helpers,
    Overlays(bool),
    Areas(ovr_motion::Areas),
    Helper(String),
    /// What the card of the fight is made of, open or closed.
    Parts,
    /// The five lanes side by side, below the own one.
    Lanes,
    /// The fight with one thing changed, and as it was.
    Flip(Click),
    AsItWas,
    /// Back to the one followed, or the next way to follow.
    Camera,
    /// One's own, for the switch that leaves out what is for higher ones; None: the one the page knows.
    Rank(Option<u8>),
}
/// Whose numbers float over the 3D picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    Nobody,
    /// The one that is followed; if nobody is, the player the coach speaks to.
    Own,
    All,
}
impl Whose {
    pub fn words(self) -> &'static str {
        match self {
            Whose::Own => "own",
            Whose::All => "all",
            Whose::Nobody => "off",
        }
    }
    pub fn of(words: &str) -> Option<Whose> {
        [Whose::Own, Whose::All, Whose::Nobody].into_iter().find(|w| w.words() == words)
    }
}
/// The part of the height of a picture that the followed champion's own bar covers at its bottom.
pub fn covered(w: i32, h: i32) -> f64 {
    use ovr_player::shown::{corner, BAR, LARGEST};
    let one = corner(LARGEST, [f64::from(w), f64::from(h)]).one;
    (BAR[1] * one / f64::from(h.max(1))).min(0.45)
}
/// How the one followed is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Nobody is followed.
    Nobody,
    Smart,
    /// As the player's own was.
    Mine,
    /// Always in the middle.
    Locked,
    /// The mouse has the camera.
    Free,
}
impl Hold {
    pub fn word(self) -> &'static str {
        match self {
            Hold::Smart => "smart",
            Hold::Mine => "my view",
            Hold::Locked => "locked",
            Hold::Free => "free",
            Hold::Nobody => "off",
        }
    }
}
impl Ask {
    /// "seek 1000"
    pub fn parse(s: &str) -> Option<Ask> {
        let (what, rest) = s.split_once(' ').unwrap_or((s, ""));
        Some(match what {
            "toggle" => Ask::Toggle,
            "by" => Ask::By(rest.parse().ok()?),
            "seek" => Ask::Seek(rest.parse().ok()?),
            "note" => Ask::Note(rest.parse().ok()?),
            "use" => Ask::Use(rest.parse().ok()?),
            "jump" => Ask::Jump(rest == "on"),
            "goal" => Ask::Goal,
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
            "board" => Ask::Board,
            "sound" => Ask::Sound,
            "side" => Ask::Side,
            "camera" => Ask::Camera,
            "helpers" => Ask::Helpers,
            "overlays" => Ask::Overlays(rest == "usual"),
            "areas" => Ask::Areas(crate::helpers::areas_of(rest)?),
            "parts" => Ask::Parts,
            "lanes" => Ask::Lanes,
            "flip" => Ask::Flip(Click::parse(rest)?),
            "asitwas" => Ask::AsItWas,
            "helper" => Ask::Helper(rest.into()),
            "rank" if rest == "page" => Ask::Rank(None),
            "rank" => Ask::Rank(Some(rest.parse().ok()?)),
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
/// So much room three notes of two lines need.
const THREE_NOTES: f64 = 186.;
/// The lanes stay open for the next game, and need not lie over the advice.
fn high() -> bool {
    window().inner_height().ok().and_then(|h| h.as_f64()).is_some_and(|h| h > 900.)
}
const EARNED: &str = "Who earned more so far, spent or not. The real gold from the replay, in the game nobody sees the enemies' gold";
/// One role in the lanes side by side: blue on the left, red on the right.
struct LaneRow {
    e: HtmlElement,
    halves: [Half; 2],
    between: Words,
}
struct Half {
    e: HtmlElement,
    face: Picture,
    purse: Words,
    items: Vec<Picture>,
}
impl LaneRow {
    fn new(to: &HtmlElement) -> LaneRow {
        let e = add(to, "div", "ovr-pair");
        let half = |team: &str| {
            let h = add(&e, "span", &format!("ovr-half {team}"));
            let face = Picture::new(add(&h, "i", "ovr-face"));
            let purse = Words::new(add(&h, "b", ""));
            let items = (0..7).map(|_| Picture::new(add(&h, "i", "ovr-ware"))).collect();
            Half { e: h, face, purse, items }
        };
        let blue = half("blue");
        let between = Words::new(add(&e, "b", "ovr-between"));
        let halves = [blue, half("red")];
        LaneRow { e, halves, between }
    }
}
struct Listed {
    e: HtmlElement,
    t: Ms,
    t1: Ms,
    tool: String,
    name: String,
    mark: Mark,
    /// For the rank that is set; the others are never shown.
    heard: bool,
    /// Its words can be read.
    open: bool,
}
pub struct Panel {
    /// Hides and shows the side; None if the page wants none.
    fold: Option<HtmlElement>,
    root: HtmlElement,
    pub stage: HtmlElement,
    pub menu: Menu,
    pub mouse: mouse::Frame,
    pub parts: Parts,
    pub side: HtmlElement,
    pub mini: HtmlElement,
    hud: Hud,
    mates: crate::hud::Mates,
    /// The timeline and the buttons, over the lower edge of the picture.
    pub bar: HtmlElement,
    pub track: HtmlElement,
    marks: HtmlElement,
    done: HtmlElement,
    head: HtmlElement,
    there: HtmlElement,
    time: Words,
    total: Words,
    kills: [Words; 2],
    /// How often the followed one killed, died and helped, and its creep score.
    own: [(HtmlElement, Words); 2],
    /// In the list of players, under each team's name.
    towers: Vec<Words>,
    play: HtmlElement,
    playing: Option<bool>,
    speeds: Vec<(f64, HtmlElement)>,
    speed: Words,
    of_sound: Words,
    /// The button and the slider.
    sound: (HtmlElement, web_sys::HtmlInputElement),
    sights: Vec<(Sight, HtmlElement, Words)>,
    /// The heads of the two teams in the list of players, and how the game ended for each.
    heads: Vec<(Team, &'static str, Words)>,
    /// Which side has which colour and name.
    colours: Colours,
    all: HtmlElement,
    camera: (HtmlElement, Words),
    /// Beside "my view": how much there is behind it just now.
    pub view: &'static str,
    /// Over the picture while the mouse has the camera.
    back: (HtmlElement, Words),
    /// (of what is told in the last seconds; where)
    feed: (Vec<usize>, HtmlElement),
    /// Everything bought and sold, by time; None: Data Dragon's items are not here yet.
    deals: Option<Vec<Deal>>,
    /// (what is told of the others, where)
    deals_told: (Vec<Deal>, HtmlElement),
    /// Each line of the news on the picture: where it is, and whether a champion's bar lies under it.
    told: Vec<(Element, Room, bool)>,
    camps: Words,
    say: Words,
    note: Words,
    about: HtmlElement,
    /// The scoreboard, over the picture, and its button.
    board: (HtmlElement, HtmlElement),
    rows: Vec<Row>,
    now: Words,
    why: Words,
    /// How many of them to count on.
    count: Words,
    next: Words,
    did: Words,
    card: Option<HtmlElement>,
    /// Says whose notes these are while somebody else than the file's own player is followed.
    whose: Option<HtmlElement>,
    /// Everything of the coach, its marks on the timeline, and whom its words are for.
    words: Option<HtmlElement>,
    word_marks: Vec<HtmlElement>,
    to: Option<u8>,
    /// What the words were made for: `Replay::heard`.
    made: (Option<u8>, Option<u8>, Option<&'static str>),
    /// (what it says, where): the followed player against the one of the same lane.
    lane: (Option<Matchup>, Option<HtmlElement>),
    lanes: Vec<LaneRow>,
    /// It stays so for the next game.
    pub lanes_open: bool,
    /// Where to start in one's own game.
    start: Option<Start>,
    /// It asks to follow a player.
    asks: bool,
    /// Whose eyes keep them from the page.
    kept: Option<Team>,
    list: Option<HtmlElement>,
    listed: Vec<Listed>,
    tools: Vec<(String, HtmlElement)>,
    /// The moments shown.
    chosen: Chosen,
    /// The uses of an ability, or the deaths, that the list has instead.
    jump: Option<Jump>,
    /// All there are (of whom, with whose eyes, as far as the game was there), and the buttons of the list.
    uses: Uses,
    times: Option<Times>,
    steps: Option<Steps>,
    /// What to work on, and where it stands how it goes.
    goal: Option<Aim>,
    current: Option<usize>,
    /// The note the reader pressed.
    pub picked: Option<usize>,
    /// The switch over the list, and whether the reader wants every note open.
    all_switch: Option<HtmlElement>,
    pub all_notes: bool,
    pub over_list: bool,
    /// Width and height of the list when it was last looked at.
    list_size: [i32; 2],
}

/// What to work on, and how it goes in this game.
struct Aim {
    set: Set,
    goes: Words,
    /// In a few words.
    brief: Words,
    /// This game has notes of it.
    here: bool,
}
/// What one player did, for the list to go through.
#[derive(Default)]
struct Uses {
    /// Of whom, with whose eyes, and as far as the game was there.
    key: Option<(u8, Option<Team>, (Ms, u32))>,
    /// The champion.
    name: String,
    /// (what, "Q", when)
    all: Vec<(Jump, String, Vec<Ms>)>,
    /// The rest of the game is still on its way.
    more: bool,
}
/// The list of their times.
struct Times {
    e: HtmlElement,
    each: Vec<HtmlElement>,
    /// The one that a jump came to last.
    on: Option<usize>,
    /// The height it had when that was brought into view.
    tall: i32,
    /// "Next" or "previous" was asked for: into view with it, also under the pointer.
    bring: bool,
}
/// Below the tools: one kind of their notes, the way from one to the next, and how far one is.
struct Steps {
    kind: HtmlSelectElement,
    place: Words,
}

/// The coach's tools, as people read them.
pub fn tool_name(t: &str) -> &str {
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
/// See `tip::tell`.
fn moment_tip(i: usize, to: Option<u8>) -> String {
    to.map_or(format!("moment {i}"), |p| format!("moment {i} {p}"))
}
/// Hundreds a game: shown only when asked for.
fn mark_class(m: Mark) -> &'static str {
    match m {
        Mark::Good => "good",
        Mark::Bad => "bad",
        Mark::Unsure => "unsure",
        Mark::None => "plain",
    }
}
/// ("inner tower", "bot ")
pub fn building_words(kind: BuildingKind, lane: Lane) -> (&'static str, &'static str) {
    let what = match kind {
        BuildingKind::Outer => "outer tower",
        BuildingKind::Inner => "inner tower",
        BuildingKind::Inhibitor => "inhibitor tower",
        BuildingKind::Nexus => "nexus tower",
        BuildingKind::Crystal => "inhibitor",
        BuildingKind::Core => "nexus",
        BuildingKind::Fountain => "fountain",
    };
    let lane = match lane {
        Lane::Top => "top ",
        Lane::Mid => "mid ",
        Lane::Bot => "bot ",
        Lane::Base => "",
    };
    (what, lane)
}
pub fn event_words(r: &Replay, w: &What, colours: Colours) -> String {
    let name = |p: &u8| r.meta().and_then(|m| m.players.get(*p as usize)).map_or("?".into(), |p| p.name.clone());
    let side = |t: &Team| colours.name(*t);
    match w {
        What::Kill { victim, killer, assists } => {
            let by = killer.as_ref().map_or("No champion".into(), name);
            let help = if assists.is_empty() { String::new() } else { format!(" (with {})", assists.iter().map(&name).collect::<Vec<_>>().join(", ")) };
            format!("{by} killed {}{help}", name(victim))
        }
        What::Epic { name, team, .. } => format!("{}: {}", team.as_ref().map_or("Not known who", side), crate::tip::monster(name)),
        What::Building { kind, lane, team, .. } => {
            let (what, lane) = building_words(*kind, *lane);
            format!("{} lost {} {lane}{what}", side(team), colours.whose())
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
/// The one step to look at first in this game: a click goes to its first note that went wrong.
fn start_here(parent: &HtmlElement, s: &Start) {
    let (name, what) = STEPS[s.step];
    let e = add(parent, "button", "ovr-start");
    let _ = e.set_attribute("type", "button");
    text(&e, "h3", "", &format!("Start here: {name}"));
    text(&e, "span", "", what);
    let from = if s.newest { "Nothing went wrong often in this game: the newest step for your rank".into() } else { format!("From this whole game: {} bad, {} good", s.bad, s.good) };
    text(&e, "small", "", &from);
    // (a low window has room for the name only)
    let go = if let Some(i) = s.first {
        ask(&e, &format!("note {i}"));
        " Click: to the first that went wrong"
    } else {
        ""
    };
    class(&e, "still", s.first.is_none());
    tip(&e, &format!("say {what} {from}.{go}"));
}
fn side_class(t: Option<Team>) -> &'static str {
    match t {
        Some(Team::Blue) => "blue",
        Some(Team::Red) => "red",
        _ => "none",
    }
}

impl Panel {
    pub fn new(root: &HtmlElement, has_side: bool) -> Panel {
        class(root, "ovr", true);
        class(root, "ovr-slim", !has_side);
        root.set_tab_index(0);
        let stage = add(root, "div", "ovr-stage");
        let top = add(&stage, "div", "ovr-top");
        let score = |class: &str, icon: &str| {
            let e = add(&top, "span", class);
            e.set_inner_html(icon);
            e
        };
        let both = score("ovr-kills", icons::SWORDS);
        let kills = ["blue", "red"].map(|c| {
            let e = add(&both, "b", &format!("ovr-team {c}"));
            tip(&e, if c == "blue" { "team 0" } else { "team 1" });
            Words::new(e)
        });
        let own = [("ovr-own-kda", icons::SWORD), ("ovr-own-cs", icons::AXE)].map(|(class, icon)| {
            let e = score(class, icon);
            (e.clone(), Words::new(add(&e, "b", "")))
        });
        let time = Words::new(add(&score("ovr-time", icons::CLOCK), "b", ""));
        let camps = Words::new(add(&stage, "div", "ovr-camps"));
        tip(camps.element(), "say When the next dragon, voidgrubs, herald and Baron come");
        let column = add(&stage, "div", "ovr-feed");
        let feed = (vec![], add(&column, "div", ""));
        let deals_told = (vec![], add(&column, "div", ""));
        let say = Words::new(add(&stage, "div", "ovr-say"));
        let note = Words::new(add(&stage, "div", "ovr-note"));
        let _ = note.element().set_attribute("role", "status");
        let hud = Hud::new(&stage);
        let mini = add(&stage, "div", "ovr-mini");
        let mates = crate::hud::Mates::new(&stage);
        let mouse = mouse::Frame::new(&stage);
        let board = add(&stage, "div", "ovr-board");
        let about = add(&stage, "div", "ovr-about");
        let menu = Menu::new(&stage);
        let parts = Parts::new(&stage);
        let side = add(root, "div", "ovr-side");
        let fold = has_side.then(|| {
            let b = icon_button(&stage, icons::SIDE_CLOSE, "");
            class(&b, "ovr-fold", true);
            ask(&b, "side");
            b
        });

        let bar = add(&stage, "div", "ovr-bar");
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
                tip(&b, &format!("say Speed {s}x (Up, Down)"));
                (*s, b)
            })
            .collect();
        // (a speed that is on none of the buttons, set through the API)
        let speed = Words::new(add(&tools, "span", "ovr-odd"));
        let sound = button(icons::LOUD, "Sound of attacks and abilities, on or off", "sound");
        let loud: web_sys::HtmlInputElement = add(&tools, "input", "ovr-loud").unchecked_into();
        for (k, v) in [("type", "range"), ("min", "0"), ("max", "100"), ("step", "1"), ("aria-label", "Volume")] {
            let _ = loud.set_attribute(k, v);
        }
        let of_sound = Words::new(add(&bar, "div", "ovr-of-sound"));
        let _ = of_sound.element().set_attribute("role", "status");
        let eyes = add(&tools, "span", "ovr-seg");
        let _ = eyes.set_attribute("aria-label", "Vision");
        let sights = [(Sight::All, "all", "All"), (Sight::Team(Team::Blue), "blue", "Blue"), (Sight::Team(Team::Red), "red", "Red")]
            .into_iter()
            .map(|(s, id, w)| {
                let b = add(&eyes, "button", "");
                if s == Sight::All {
                    b.set_inner_html(icons::EYE);
                }
                let w = Words::new(text(&b, "span", "", w));
                let _ = b.set_attribute("type", "button");
                tip(&b, &if s == Sight::All { "say Show everything (V)".to_string() } else { format!("say Only what {id} sees (V)") });
                ask(&b, &format!("sight {id}"));
                (s, b, w)
            })
            .collect();
        let table = button(icons::TABLE, "Scoreboard (Tab: hold it, or press it once)", "board");
        let camera = icon_button(&tools, icons::VIDEO, "Camera: smart, as yours was while you played (if your mouse was saved), or locked on the champion; after moving it yourself, back to the one followed (C)");
        class(&camera, "ovr-numbers", true);
        ask(&camera, "camera");
        let camera = (camera.clone(), Words::new(add(&camera, "span", "")));
        let back = text(&stage, "button", "ovr-back", "");
        back.set_inner_html(icons::VIDEO);
        let _ = back.set_attribute("type", "button");
        ask(&back, "camera");
        let back = (back.clone(), Words::new(add(&back, "span", "")));
        let all = button(icons::MAP, "Whole map (M)", "all");
        button(icons::INFO, "Keys, and what this replay does not know (I)", "about");
        Panel {
            root: root.clone(), fold, stage, menu, mouse, parts, side, mini, hud, mates, bar, track, marks, done, head, there, time, total, kills, own, towers: vec![], play, playing: None, speeds, speed, of_sound, sound: (sound, loud), sights, heads: vec![], colours: Colours::default(), all, camera, view: "", back,
            say, note, about, board: (board, table), feed, deals: None, deals_told, told: vec![], camps, rows: vec![], lanes: vec![], lanes_open: false,
            now: Words::new(document().create_element("p").expect("p").unchecked_into()),
            why: Words::new(document().create_element("p").expect("p").unchecked_into()),
            count: Words::new(document().create_element("p").expect("p").unchecked_into()),
            next: Words::new(document().create_element("p").expect("p").unchecked_into()),
            did: Words::new(document().create_element("p").expect("p").unchecked_into()),
            card: None, whose: None, words: None, word_marks: vec![], to: None, made: (None, None, None), lane: (None, None), asks: false, kept: None, list: None, listed: vec![], tools: vec![], chosen: Chosen::default(), jump: None, uses: Uses::default(), times: None, steps: None, goal: None, start: None, current: None, picked: None, all_switch: None, all_notes: false, over_list: false, list_size: [0; 2],
        }
    }

    /// For another game: everything that depends on it goes.
    pub fn clear(&mut self) {
        for e in [&self.side, &self.marks, &self.about, &self.board.0] {
            e.set_text_content(None);
        }
        self.clear_words();
        self.rows.clear();
        self.heads.clear();
        self.towers.clear();
        self.lane = (None, None);
        self.lanes.clear();
        // (in a low window they lie over the advice: not in the next game too)
        self.lanes_open &= high();
        self.chosen = Chosen::default();
        self.jump = None;
        self.say.set("");
        self.camps.set("");
        self.deals = None;
        self.deals_told.0.clear();
        self.deals_told.1.set_text_content(None);
        self.feed.0.clear();
        self.feed.1.set_text_content(None);
        self.mates.clear();
    }
    fn clear_words(&mut self) {
        self.words.take().into_iter().chain(self.word_marks.drain(..)).for_each(|e| e.remove());
        (self.card, self.whose, self.list, self.all_switch, self.current, self.picked) = (None, None, None, None, None, None);
        self.listed.clear();
        self.tools.clear();
        self.steps = None;
        self.times = None;
        self.uses.key = None;
        self.goal = None;
    }
    /// Where something fixed lies over the picture, in pixels of the picture: small map, what was told, the followed champion, open menus.
    pub fn rooms(&mut self) -> Vec<Room> {
        const FIXED: &str = ".ovr-top, .ovr-camps, .ovr-told, .ovr-say, .ovr-note, .ovr-hud, .ovr-hud-channel.on, .ovr-hud-boons .on, .ovr-hud-deals > div, .ovr-back.on, .ovr-mini, .ovr-mates.on, .ovr-mouse, .ovr-overlays, .ovr-menu, .ovr-about, .ovr-parts, .ovr-board, .ovr-bar.on, .ovr-fold";
        self.told = self.placed(".ovr-told").into_iter().map(|(e, r)| (e.clone(), r, e.class_list().contains("under"))).collect();
        self.rooms_of(FIXED)
    }
    /// The news lets the names, bars and spells of champions (`bars`) show through where it lies on them.
    pub fn make_way(&mut self, bars: &[Room]) {
        for (e, room, was) in &mut self.told {
            let on = lies_on(room, bars, *was);
            if on != *was {
                class(e, "under", on);
                *was = on;
            }
        }
    }
    fn rooms_of(&self, which: &str) -> Vec<Room> {
        self.placed(which).into_iter().map(|x| x.1).collect()
    }
    fn placed(&self, which: &str) -> Vec<(Element, Room)> {
        let Ok(list) = self.stage.query_selector_all(which) else { return vec![] };
        let o = self.stage.get_bounding_client_rect();
        let all = (0..list.length()).filter_map(|i| list.item(i)?.dyn_into::<Element>().ok()).map(|e| (e.get_bounding_client_rect(), e));
        all.filter(|(r, _)| r.width() > 0. && r.height() > 0.).map(|(r, e)| (e, [r.left() - o.left(), r.top() - o.top(), r.right() - o.left(), r.bottom() - o.top()])).collect()
    }
    pub fn note(&self, words: &str) {
        self.note.set(words);
        class(self.note.element(), "on", !words.is_empty());
    }
    pub fn toggle_about(&self) {
        let _ = self.about.class_list().toggle("on");
    }
    /// What lies low in the picture moves up for it.
    pub fn show_bar(&self, on: bool) {
        class(&self.bar, "on", on);
        style(&self.stage, "--lift", &format!("{}px", if on { self.bar.offset_height() } else { 0 }));
        // (a button that is gone must not be pressed by the next key)
        if !on && document().active_element().is_some_and(|e| self.bar.contains(Some(&e))) {
            let _ = self.root.focus();
        }
    }
    /// What moves so, in pixels of the picture: small map, own bar.
    pub fn moving(&self) -> [Vec<Room>; 2] {
        [".ovr-mini, .ovr-mates.on", ".ovr-hud"].map(|e| self.rooms_of(e))
    }
    /// The small map as large and on the side as in the player's own game.
    pub fn show_corner(&self, scale: i32, left: bool) {
        let size = [f64::from(self.stage.client_width()), f64::from(self.stage.client_height())];
        let c = ovr_player::shown::corner(scale, size);
        for (k, v) in [("--mini", c.map), ("--mate", c.mate), ("--h", c.one)] {
            style(&self.stage, k, &format!("{v:.3}px"));
        }
        class(&self.stage, "ovr-left", left);
    }
    pub fn show_board(&self, on: bool) {
        class(&self.board.0, "on", on);
        class(&self.board.1, "on", on);
    }
    /// The notes beside the picture, open or closed; closed, the picture has their room.
    pub fn show_side(&self, open: bool) {
        let Some(b) = &self.fold else { return };
        class(&self.root, "ovr-slim", !open);
        b.set_inner_html(if open { icons::SIDE_CLOSE } else { icons::SIDE_OPEN });
        let words = if open { "Hide the coach's notes (S)" } else { "Show the coach's notes (S)" };
        tip(b, &format!("say {words}"));
        for (k, v) in [("aria-label", words), ("aria-expanded", if open { "true" } else { "false" })] {
            let _ = b.set_attribute(k, v);
        }
        if !open && document().active_element().is_some_and(|e| self.side.contains(Some(&e))) {
            let _ = self.root.focus();
        }
    }
    /// False: it was not open.
    pub fn close_about(&self) -> bool {
        let open = self.about.class_list().contains("on");
        class(&self.about, "on", false);
        open
    }

    /// Once meta, tables and coach have arrived.
    pub fn fill(&mut self, r: &Replay, icons: &str) {
        self.clear();
        let Some(m) = r.meta() else { return };
        let _ = self.track.set_attribute("aria-valuemax", &(m.end / 1000).to_string());
        self.scoreboard(r, m, icons);
        self.timeline(r, m);
        self.coach(r, None);
        self.tell_about(m);
    }
    fn scoreboard(&mut self, r: &Replay, m: &Meta, icons: &str) {
        let pic = |kind: &str, file: &str| if m.icons.is_empty() || file.is_empty() { String::new() } else { format!("{icons}/{}/img/{kind}/{file}", m.icons) };
        let board = self.board.0.clone();
        for (i, p) in m.players.iter().enumerate() {
            let team = if player_team(i as u8) == Team::Blue { "blue" } else { "red" };
            if i % 5 == 0 {
                let won = match m.winner {
                    Some(w) if w == player_team(i as u8) => ", won",
                    Some(_) => ", lost",
                    None => "",
                };
                let side = player_team(i as u8);
                let name = add(&board, "div", &format!("ovr-side-name {team}"));
                let head = Words::new(add(&name, "span", ""));
                self.towers.push(Words::new(add(&name, "small", "")));
                head.set(&format!("{}{won}", self.colours.name(side)));
                self.heads.push((side, won, head));
            }
            let row = add(&board, "button", &format!("ovr-row {team}"));
            let _ = row.set_attribute("type", "button");
            let _ = row.set_attribute("aria-label", &format!("Follow {} ({})", p.name, (i + 1) % 10));
            tip(&row, &format!("who {i}"));
            ask(&row, &format!("follow {i}"));
            class(&row, "you", self.colours.you(m.pov) == Some(i as u8));
            let face = add(&row, "span", "ovr-face");
            Picture::face(face.clone(), &p.name).set(&pic("champion", &format!("{}.png", p.champion)));
            let dead = Words::new(add(&face, "b", "ovr-dead"));
            let level = Words::new(add(&face, "i", ""));
            let name = add(&row, "span", "ovr-name");
            text(&name, "b", "", &p.name);
            if let Some(s) = &p.summoner {
                text(&name, "small", "", s);
            }
            let (kda, cs, gold) = (Words::new(add(&row, "span", "ovr-kda")), Words::new(add(&row, "span", "ovr-num")), Words::new(add(&row, "span", "ovr-num gold")));
            for (w, what) in [(&kda, "kda"), (&cs, "cs"), (&gold, "gold")] {
                tip(w.element(), &format!("{what} {i}"));
            }
            let items = add(&row, "span", "ovr-items");
            let items = (0..7)
                .map(|slot| {
                    let e = add(&items, "i", "");
                    tip(&e, &format!("item {i} {slot}"));
                    Picture::new(e)
                })
                .collect();
            let spells = add(&row, "span", "ovr-spells");
            let spells = (0..6)
                .map(|k| {
                    let e = add(&spells, "i", "");
                    let file = p.spells.get(k).map_or("", |s| s.as_str());
                    Picture::new(e.clone()).set(&pic("spell", file));
                    tip(&e, &format!("spell {i} {k}"));
                    let w = Words::new(add(&e, "b", ""));
                    (e, w)
                })
                .collect();
            self.rows.push(Row { row, level, kda, cs, gold, dead, items, spells });
        }
        let _ = r;
        let lane = add(&self.side, "div", "ovr-lane");
        let own = add(&lane, "button", "ovr-own");
        let _ = own.set_attribute("type", "button");
        self.lane = (None, Some(own));
        let lanes = add(&lane, "div", "ovr-lanes");
        self.lanes = (0..5).map(|_| LaneRow::new(&lanes)).collect();
    }
    /// Level, creep score and gold against the one of the same lane.
    fn tell_lane(&mut self, m: &Meta, now: Option<Matchup>) {
        let (was, Some(e)) = &mut self.lane else { return };
        // (how long ago changes only by whole seconds)
        let same = |a: &Matchup, b: &Matchup| (a.foe, a.level_and_cs(), a.gold_words(), a.age()) == (b.foe, b.level_and_cs(), b.gold_words(), b.age());
        if was.is_some() == now.is_some() && was.iter().zip(&now).all(|(a, b)| same(a, b)) {
            return;
        }
        e.set_text_content(None);
        if let Some(x) = &now {
            let part = |line: &HtmlElement, (words, ahead): &Part| drop(text(line, "b", ahead.map_or("", |a| if a { "ahead" } else { "behind" }), words));
            let gold = x.gold_words();
            // (a low window shows one line without how long ago, and without the gold of two against two)
            let age = Some(x.age()).filter(|a| !a.is_empty()).map_or(String::new(), |a| format!(" ({a})"));
            let mut say = format!("say Level and creep score as your team last saw them{age}. ");
            if !gold.is_empty() {
                let all: Vec<_> = gold.iter().map(|p| p.0.as_str()).collect();
                say += &format!("{}: the real gold from the replay, in the game nobody sees the enemies' gold", all.join(", "));
            }
            tip(e, &say);
            let line = add(e, "p", "");
            named(&line, "span", "", &format!("Against {}", m.players.get(usize::from(x.foe)).map_or("", |p| &p.name)), m);
            x.level_and_cs().iter().for_each(|p| part(&line, p));
            if let Some((words, ahead)) = gold.first() {
                text(&line, "b", ahead.map_or("low", |a| if a { "low ahead" } else { "low behind" }), words);
            }
            // (with the lanes open the own gold stands in its row: there is room for two against two)
            if let Some((words, ahead)) = gold.get(1) {
                text(&line, "b", if *ahead == Some(true) { "low two ahead" } else { "low two behind" }, words);
            }
            text(&line, "small", "", &x.age());
            add(&line, "i", "").set_inner_html(icons::DOWN);
            if !gold.is_empty() {
                let line = add(e, "p", "");
                gold.iter().for_each(|p| part(&line, p));
                text(&line, "small", "", "not known in the game");
            }
        }
        *was = now;
    }
    /// Every role: what the scoreboard does not say of the two, and who earned more; a click on the own lane opens it. The rows stay, so that a tip does too.
    fn tell_lanes(&mut self, r: &Replay, m: &Meta, now: &[Role], team: Option<Team>, icons: &str) {
        let Some(own) = &self.lane.1 else { return };
        class(own, "still", now.is_empty());
        class(own, "open", self.lanes_open && !now.is_empty());
        let _ = if now.is_empty() { own.remove_attribute("data-do") } else { own.set_attribute("data-do", "lanes") };
        let _ = own.set_attribute("aria-expanded", if self.lanes_open { "true" } else { "false" });
        let now = if self.lanes_open { now } else { &[] };
        for (i, row) in self.lanes.iter().enumerate() {
            let l = now.get(i);
            class(&row.e, "on", l.is_some());
            let Some(l) = l else { continue };
            class(&row.e, "mine", l.mine);
            for (half, s) in row.halves.iter().zip([&l.blue, &l.red]) {
                let Some(who) = m.players.get(usize::from(s.player)) else { continue };
                class(&half.e, "old", s.old);
                class(&half.e, "dark", team.is_some_and(|e| e != player_team(s.player)));
                half.face.named(&who.name);
                half.face.set(&if m.icons.is_empty() { String::new() } else { format!("{icons}/{}/img/champion/{}.png", m.icons, who.champion) });
                tip(half.face.element(), &format!("who {}", s.player));
                half.purse.set(&s.purse.map_or(String::new(), thousands));
                tip(half.purse.element(), &format!("gold {}", s.player));
                for (k, p) in half.items.iter().enumerate() {
                    let item = s.items.get(k);
                    class(p.element(), "on", item.is_some());
                    if let Some(item) = item {
                        p.set(&item_picture(r, icons, *item));
                        tip(p.element(), &format!("ware {item}"));
                    }
                }
            }
            let (side, words, say) = match &l.between {
                Between::Gold(None) => ("", "even", EARNED),
                Between::Gold(Some((team, gold))) => (if *team == Team::Blue { "blue" } else { "red" }, gold.as_str(), EARNED),
                Between::Seen(ago) => ("seen", ago.as_str(), "When your team last saw them. The items are from then"),
            };
            let e = row.between.element();
            ["blue", "red", "seen"].iter().for_each(|c| class(e, c, *c == side));
            tip(e, &format!("say {}: {say}", l.role));
            row.between.set(words);
        }
        let Some(lane) = own.parent_element().filter(|_| !now.is_empty()) else { return };
        let tall = |e: &Element| e.get_bounding_client_rect().height();
        let over = lane.class_list().contains("over");
        // (the list as it is, or would be, with the lanes above it: so the answer does not change by itself)
        let room = self.side.query_selector(".ovr-list:not(.off)").ok().flatten().map(|l| tall(&l) - if over { 20. * now.len() as f64 } else { 0. });
        class(&lane, "over", !high() || room.is_some_and(|r| r < THREE_NOTES));
    }
    /// The coach's words for whoever is followed, or whose there are.
    fn coach(&mut self, r: &Replay, follow: Option<u8>) {
        let jump = self.jump;
        self.notes(r, follow);
        // (the uses and deaths are there without a word of the coach too)
        if let (None, Some(e)) = (&self.steps, self.words.clone()) {
            self.steps_row(&e);
        }
        self.jump = jump;
        self.filter();
    }
    fn steps_row(&mut self, e: &HtmlElement) -> HtmlElement {
        let row = add(e, "div", "ovr-steps");
        let kind: HtmlSelectElement = add(&row, "select", "").unchecked_into();
        let _ = kind.set_attribute("aria-label", "What to go through");
        for (icon, words, what) in [(icons::PREVIOUS, "The one before (P)", "jump back"), (icons::NEXT, "The next one (N)", "jump on")] {
            ask(&icon_button(&row, icon, words), what);
        }
        self.steps = Some(Steps { kind, place: Words::new(add(&row, "span", "ovr-place")) });
        self.times = Some(Times { e: add(e, "div", "ovr-list ovr-times off"), each: vec![], on: None, tall: 0, bring: false });
        row
    }
    fn notes(&mut self, r: &Replay, follow: Option<u8>) {
        self.clear_words();
        self.to = r.spoken_to(follow);
        self.made = r.heard(follow);
        self.start = r.start_here(follow);
        self.asks = r.ask_whom(follow);
        self.kept = r.kept_from(follow);
        let (c, to) = (r.coach(follow), self.to);
        let about = r.meta().cloned().unwrap_or_default();
        let e = add(&self.side, "div", "ovr-coach");
        self.words = Some(e.clone());
        let name = |p: u8| r.meta().and_then(|m| m.players.get(usize::from(p))).map(|p| p.name.as_str());
        if let Some(name) = to.and_then(name) {
            let whose = add(&e, "div", "ovr-whose");
            named(&whose, "b", "", &format!("Notes for {name}"), &about);
            self.whose = Some(whose);
        }
        if let (Some(whose), Some((of, name))) = (&self.whose, r.meta().and_then(|m| m.pov).and_then(|p| Some((p, name(p)?)))) {
            let b = text(whose, "button", "", &format!("Back to {name}"));
            let _ = b.set_attribute("type", "button");
            ask(&b, &format!("follow {of}"));
        }
        if let Some(team) = self.kept {
            text(&e, "p", "ovr-none", &format!("{}.", crate::helpers::eyes(team, self.colours)));
            return;
        }
        let why = r.no_words(follow);
        if self.asks {
            text(&e, "p", "ovr-none", "The coach has words for each of the ten: follow a player to read theirs.");
            return;
        }
        if c.moments.is_empty() && c.plan.is_empty() {
            let own = || r.meta().and_then(|m| m.missing.iter().find(|x| x.what == "the coach's words")).map(|x| x.why.as_str());
            let why = Some(why).filter(|w| !w.is_empty()).or_else(own);
            text(&e, "p", "ovr-none", &why.map_or("The coach has not looked at this game.".into(), |w| format!("Nothing from the coach: {w}.")));
            if to.is_none() && follow.is_none() {
                text(&e, "p", "ovr-none", "Follow a champion (click it, press 1 to 9 or 0, or choose it on the scoreboard, Tab): ranges, last hits and skill shots are there for whoever you follow.");
            }
            return;
        }
        if c.plan.is_empty() && !why.is_empty() {
            text(&e, "p", "ovr-none", &format!("No word on what to do now: {why}."));
        }
        let to_come = r.still_to_come(follow);
        if let Some(words) = &to_come {
            text(&e, "p", "ovr-none", words);
        }
        if let Some(words) = r.all_because(follow).or(r.no_notes(follow)) {
            text(&e, "p", "ovr-none", words);
        }
        if let Some(s) = r.goal(follow) {
            let g = &GOALS[s.goal];
            let b = add(&e, "button", "ovr-goal");
            let _ = b.set_attribute("type", "button");
            ask(&b, "goal");
            text(&b, "h3", "", "Work on this");
            text(&b, "b", "", g.name);
            text(&b, "span", "", g.cue);
            text(&b, "small", "", &s.target());
            // (the last is for low windows)
            self.goal = Some(Aim { set: s, goes: Words::new(add(&b, "em", "")), brief: Words::new(add(&b, "i", "")), here: false });
        } else if let Some(s) = &self.start {
            start_here(&e, s);
        }
        if !c.plan.is_empty() && to_come.is_none() {
            let card = add(&e, "div", "ovr-card");
            text(&card, "h3", "", "What to do now");
            self.now = Words::new(add(&card, "p", "ovr-now"));
            self.count = Words::new(add(&card, "p", "ovr-count"));
            self.why = Words::new(add(&card, "p", "ovr-why"));
            self.next = Words::new(add(&card, "p", "ovr-next"));
            self.did = Words::new(add(&card, "p", "ovr-did"));
            self.card = Some(card);
        }
        let mut tools: Vec<(&str, usize)> = vec![];
        let heard = || c.moments.iter().enumerate().filter(|(i, _)| r.hears(follow, *i)).map(|x| x.1);
        for m in heard() {
            match tools.iter_mut().find(|t| t.0 == m.tool) {
                Some(t) => t.1 += 1,
                None => tools.push((&m.tool, 1)),
            }
        }
        let chips = add(&e, "div", "ovr-chips");
        let main = heard().filter(|m| !noisy(&m.tool)).count();
        for (id, words) in std::iter::once((String::new(), format!("Main {main}"))).chain(tools.iter().map(|(t, n)| (t.to_string(), format!("{} {n}", tool_name(t))))) {
            let b = text(&chips, "button", "", &words);
            let _ = b.set_attribute("type", "button");
            ask(&b, &format!("tool {id}"));
            tip(&b, &if id.is_empty() { "say All moments but the many small ones".to_string() } else { format!("say Only {}", tool_name(&id)) });
            self.tools.push((id, b));
        }
        if !c.moments.is_empty() {
            let row = self.steps_row(&e);
            let h = &crate::helpers::ALL_NOTES;
            let b = add(&row, "button", "ovr-all");
            let _ = b.set_attribute("aria-label", h.name);
            // (a low window has room for the short one)
            text(&b, "span", "ovr-long", h.name);
            text(&b, "span", "ovr-short", "All notes");
            let _ = b.set_attribute("type", "button");
            let _ = b.set_attribute("role", "switch");
            ask(&b, &format!("helper {}", h.id));
            tip(&b, &format!("say {}", h.tip));
            self.all_switch = Some(b);
        }
        let list = add(&e, "div", "ovr-list");
        let mut listed = vec![];
        // (those for higher ranks stand hidden: a note goes by its place among all)
        for i in r.notes_in_order(follow).into_iter().chain((0..c.moments.len()).filter(|i| !r.hears(follow, *i))) {
            let (m, heard) = (&c.moments[i], r.hears(follow, i));
            let b = add(&list, "button", &format!("ovr-moment shut {}", mark_class(m.mark)));
            let _ = b.set_attribute("type", "button");
            ask(&b, &format!("note {i}"));
            tip(&b, &moment_tip(i, to));
            // (the time it opens at, which the list goes by; its story begins sooner)
            text(&b, "span", "ovr-when", &clock(m.t1 as f64, false));
            let words = add(&b, "span", "");
            named(&words, "b", "", &m.name, &about);
            if let Some(q) = &m.ask {
                named(&words, "em", "", q, &about);
            }
            if !m.detail.is_empty() {
                named(&words, "small", "", &m.detail, &about);
            }
            listed.push((i, Listed { e: b, t: m.t, t1: m.t1, tool: m.tool.clone(), name: m.name.clone(), mark: m.mark, heard, open: false }));
        }
        // (by their number, wherever they stand)
        listed.sort_by_key(|x| x.0);
        self.listed = listed.into_iter().map(|x| x.1).collect();
        self.list = Some(list);
        for (i, x) in c.moments.iter().enumerate().filter(|(i, x)| !noisy(&x.tool) && r.hears(follow, *i)) {
            self.word_marks.push(self.mark(r.end(), x.t, &format!("coach {}", mark_class(x.mark)), &moment_tip(i, to)));
        }
        // (what was chosen stays, if there is any for this player)
        let was = std::mem::take(&mut self.chosen);
        let here = self.goal.as_ref().is_some_and(|g| self.first_note(&g.set).is_some());
        if let Some(g) = &mut self.goal {
            g.here = here;
            if let Ok(Some(b)) = g.goes.element().closest(".ovr-goal") {
                class(&b, "still", !here);
                let _ = b.set_attribute("aria-disabled", if here { "false" } else { "true" });
            }
        }
        if here && was.goal == self.goal.as_ref().map(|g| g.set.goal) {
            return self.show_goal();
        }
        let tool = self.tools.iter().any(|t| t.0 == was.tool);
        self.set_tool(if tool { &was.tool } else { "" });
        if tool {
            self.set_kind(&was.kind);
        }
    }
    pub fn set_tool(&mut self, tool: &str) {
        self.choose(Chosen { tool: tool.into(), ..Default::default() });
    }
    /// Only the moments of the goal.
    fn show_goal(&mut self) {
        let goal = self.goal.as_ref().map(|g| g.set.goal);
        self.choose(Chosen { goal, ..Default::default() });
    }
    fn first_note(&self, s: &Set) -> Option<Ms> {
        s.first(self.listed.iter().filter(|l| l.heard).map(|l| (l.name.as_str(), l.mark, l.t)))
    }
    /// The same; where the first that went wrong begins. None: this game has none, and the list stays as it is.
    pub fn first_of_goal(&mut self) -> Option<f64> {
        let t = self.first_note(&self.goal.as_ref()?.set)?;
        self.show_goal();
        Some(t.into())
    }
    fn choose(&mut self, chosen: Chosen) {
        self.chosen = chosen;
        self.jump = None;
        self.fill_kinds();
        self.filter();
    }
    /// What the reader can go through: the kinds of notes, and what the player did.
    fn fill_kinds(&self) {
        let Some(s) = &self.steps else { return };
        s.kind.set_text_content(None);
        let option = |to: &Element, name: &str, words: &str| {
            let _ = text(to, "option", "", words).set_attribute("value", name);
        };
        let names: Vec<&str> = self.shown().map(|l| l.name.as_str()).collect();
        option(&s.kind, "", &if names.is_empty() { "Every event".into() } else { format!("All kinds ({})", names.len()) });
        let group = |label: &str| {
            let g = add(&s.kind, "optgroup", "");
            let _ = g.set_attribute("label", label);
            g
        };
        if !self.uses.all.is_empty() {
            let of = group(&self.uses.name);
            for (j, name, all) in &self.uses.all {
                option(&of, &j.id(), &format!("Every {name} ({})", all.len()));
            }
        }
        if !names.is_empty() {
            let of = group("Notes");
            for (name, n) in kinds::kinds(names.into_iter()) {
                option(&of, name, &format!("{name} ({n})"));
            }
        }
        s.kind.set_value(&self.jump.map_or(self.chosen.kind.clone(), Jump::id));
    }
    /// Of the one followed, else of the file's own player.
    fn find_uses(&mut self, r: &Replay, m: &Meta, follow: Option<u8>) {
        let key = follow.or(m.pov).map(|p| (p, r.looking(), (r.loaded(), r.sights())));
        // (a list that is open would close)
        let held = self.steps.as_ref().is_some_and(|s| document().active_element().is_some_and(|e| s.kind.is_same_node(Some(&e))));
        if key == self.uses.key || held {
            return;
        }
        let who = key.and_then(|k| m.players.get(usize::from(k.0)));
        let mut all = key.map_or(vec![], |k| r.jumps(k.0));
        // (what was chosen stays, also where there is none of it)
        if let Some(j) = self.jump.filter(|j| !all.iter().any(|x| x.0 == *j)) {
            all.push((j, vec![]));
        }
        let name = |j| match j {
            Jump::Death => "death".into(),
            Jump::Cast(k @ 0..=3) => SLOTS[usize::from(k)].into(),
            Jump::Cast(k) => {
                let file = who.and_then(|w| w.spells.get(usize::from(k))).map_or("", |s| s.trim_end_matches(".png").trim_start_matches("Summoner"));
                if file.is_empty() { SLOTS[usize::from(k)].into() } else { nice(file) }
            }
        };
        self.uses = Uses { key, name: who.map_or(String::new(), |w| w.name.clone()), all: all.into_iter().map(|(j, t)| (j, name(j), t)).collect(), more: r.loaded() < r.end() };
        self.fill_kinds();
        self.fill_times();
    }
    /// When what was chosen happened.
    fn used(&self) -> Option<&[Ms]> {
        self.uses.all.iter().find(|u| Some(u.0) == self.jump).map(|u| &u.2[..])
    }
    fn fill_times(&mut self) {
        let all = self.used().unwrap_or(&[]).to_vec();
        let Some(l) = &mut self.times else { return };
        l.e.set_text_content(None);
        l.on = None;
        l.each = all.iter().enumerate().map(|(i, t)| {
            let b = text(&l.e, "button", "", &clock(f64::from(*t), false));
            let _ = b.set_attribute("type", "button");
            ask(&b, &format!("use {i}"));
            b
        }).collect();
    }
    /// Lights up the one that a jump came to last.
    fn light_time(&mut self, t: Ms) {
        let on = self.used().and_then(|all| jumps::place(all, f64::from(t)).checked_sub(1));
        let Some(l) = self.times.as_mut() else { return };
        let was = std::mem::replace(&mut l.tall, l.e.client_height());
        let bring = std::mem::take(&mut l.bring);
        if l.on == on && l.tall == was && !bring {
            return;
        }
        for (i, lit) in [(l.on, false), (on, true)] {
            if let Some(b) = i.and_then(|i| l.each.get(i)) {
                class(b, "on", lit);
            }
        }
        l.on = on;
        if bring || !self.over_list {
            let b = on.and_then(|i| l.each.get(i));
            l.e.set_scroll_top(b.map_or(0, |b| b.offset_top() - l.e.offset_top() - l.e.client_height() / 3));
        }
    }
    /// One kind of what the tool has to say; if there is none of it, all. Or what the player did.
    pub fn set_kind(&mut self, kind: &str) {
        self.jump = Jump::parse(kind);
        if self.jump.is_none() {
            self.chosen.kind.clear();
            if self.shown().any(|l| l.name == kind) {
                self.chosen.kind = kind.into();
            }
        }
        if let Some(s) = &self.steps {
            s.kind.set_value(&self.jump.map_or(self.chosen.kind.clone(), Jump::id));
        }
        self.fill_times();
        self.filter();
    }
    /// Which moments the list has: the tool and the kind, as `take_up` wants them.
    pub fn choice(&self) -> [String; 2] {
        [self.chosen.tool.clone(), self.jump.map_or(self.chosen.kind.clone(), Jump::id)]
    }
    /// The same again in another viewer; a tool that this game does not have changes nothing.
    pub fn take_up(&mut self, [tool, kind]: [&str; 2]) {
        if tool.is_empty() || self.tools.iter().any(|t| t.0 == tool) {
            self.set_tool(tool);
            self.set_kind(kind);
        }
    }
    /// The notes in the list.
    fn shown(&self) -> impl Iterator<Item = &Listed> {
        self.listed.iter().filter(|l| l.heard && self.chosen.shows(&l.tool, &l.name, l.mark))
    }
    /// Where the notes of the list begin; without any: the events.
    fn starts(&self, r: &Replay) -> Vec<Ms> {
        let listed: Vec<Ms> = self.shown().map(|l| l.t).collect();
        if listed.is_empty() { r.tables().map_or(vec![], |t| t.events.iter().map(|e| e.t).collect()) } else { listed }
    }
    fn filter(&mut self) {
        let notes = self.jump.is_none();
        for (id, b) in &self.tools {
            class(b, "on", notes && self.chosen.goal.is_none() && *id == self.chosen.tool);
        }
        if let Some(Ok(Some(b))) = self.goal.as_ref().map(|g| g.goes.element().closest(".ovr-goal")) {
            let _ = b.set_attribute("aria-pressed", if notes && self.chosen.goal.is_some() { "true" } else { "false" });
        }
        self.list.iter().chain(&self.all_switch).for_each(|e| class(e, "off", !notes));
        if let Some(l) = &self.times {
            class(&l.e, "off", notes);
        }
        for l in &self.listed {
            class(&l.e, "off", !l.heard || !self.chosen.shows(&l.tool, &l.name, l.mark));
        }
        if let Some(i) = self.current.take() {
            class(&self.listed[i].e, "on", false);
        }
    }
    /// On the timeline.
    fn mark(&self, end: Ms, t: Ms, cls: &str, what: &str) -> HtmlElement {
        let e = add(&self.marks, "i", cls);
        style(&e, "left", &format!("{:.3}%", 100. * t as f64 / end.max(1) as f64));
        tip(&e, what);
        // a little before it, to see it coming
        ask(&e, &format!("seek {}", t.saturating_sub(5000)));
        e
    }
    fn timeline(&self, r: &Replay, m: &Meta) {
        for (i, e) in r.tables().map_or(&[][..], |t| &t.events).iter().enumerate() {
            let (kind, team) = event_class(&e.what);
            self.mark(m.end, e.t, &format!("{kind} {}", side_class(team)), &format!("mark {i}"));
        }
    }
    fn tell_about(&self, m: &Meta) {
        let e = &self.about;
        text(e, "h3", "", "Keys");
        let keys = add(e, "dl", "");
        for (k, w) in [
            ("Mouse low in the picture", "timeline and buttons"),
            ("Space", "play, pause"),
            ("Left, Right", "10 seconds; with Shift 1 second"),
            (", .", "a tenth of a second"),
            ("Up, Down", "speed"),
            ("P, N", "the one before, the next one, of what the list on the right goes through: notes, uses of an ability or deaths"),
            ("Tab", "scoreboard: while it is held, or until the next short press; Shift + Tab goes through the buttons"),
            ("1 to 9, 0", "follow a champion; the same key again: whole map"),
            ("S", "hide or show the coach's notes"),
            ("M", "whole map"),
            ("C", "smart camera, my view or locked; after moving it yourself: back to it"),
            ("Alt + arrows", "move the camera; so do dragging, the wheel, the left, right and upper edge of the picture and the small map"),
            ("V", "vision: all, blue, red"),
            ("H", "overlays: ranges, dodging, last hits and more, each with its switch"),
            ("B", "what the times on the card of the fight are made of; so does a click on the card"),
            ("G, D", "gold and damage numbers, on or off"),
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
        self.time.set(&clock(c.t(), false));
        self.total.set(&format!("{} / {}", clock(c.t(), !c.playing()), clock(c.end(), false)));
        if self.playing != Some(c.playing()) {
            self.playing = Some(c.playing());
            self.play.set_inner_html(if c.playing() { icons::PAUSE } else { icons::PLAY });
            let words = if c.playing() { "Pause (Space)" } else { "Play (Space)" };
            tip(&self.play, &format!("say {words}"));
            let _ = self.play.set_attribute("aria-label", words);
        }
    }
    /// One line below the slider, or none.
    pub fn say_sound(&self, words: &str) {
        self.of_sound.set(words);
    }
    pub fn show_sound(&self, on: bool, loud: f64) {
        let (b, slider) = &self.sound;
        if let Some(old) = b.query_selector("svg").ok().flatten() {
            old.set_outer_html(if on { icons::LOUD } else { icons::SILENT });
        }
        let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
        class(b, "on", on);
        slider.set_value(&format!("{:.0}", if on { loud * 100. } else { 0. }));
    }
    pub fn choices(&self, speed: f64, sight: Sight, follow: Option<u8>, hold: Hold, smart: bool, overlays: [bool; 3]) {
        // (`smart`: what it would be without the hand)
        let press = |b: &HtmlElement, on: bool| {
            class(b, "on", on);
            let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
        };
        for (s, b) in &self.speeds {
            press(b, *s == speed);
        }
        self.speed.set(&if SPEEDS.contains(&speed) { String::new() } else { format!("{speed}x") });
        for (s, b, _) in &self.sights {
            press(b, *s == sight);
        }
        for (i, r) in self.rows.iter().enumerate() {
            press(&r.row, follow == Some(i as u8));
        }
        press(&self.all, follow.is_none());
        press(&self.camera.0, matches!(hold, Hold::Smart | Hold::Mine));
        self.camera.1.set(if hold == Hold::Mine { self.view } else { hold.word() });
        class(&self.back.0, "on", hold == Hold::Free);
        self.back.1.set(if smart { "Smart camera (C)" } else { "Back to the champion (C)" });
        for (name, on) in ["ovr-no-news", "ovr-no-times", "ovr-no-marks"].iter().zip(overlays) {
            class(&self.stage, name, !on);
        }
    }
    /// Gives the sides their colours and names. The style sheet turns the colours of the whole page at once. Tells whether they were others before.
    fn dress(&mut self, colours: Colours, pov: Option<u8>) -> bool {
        if colours == self.colours {
            return false;
        }
        self.colours = colours;
        class(&self.root, "ovr-turned", colours.turned());
        let _ = self.root.style().set_property("--o-you", colours.own());
        for (i, row) in self.rows.iter().enumerate() {
            class(&row.row, "you", colours.you(pov) == Some(i as u8));
        }
        for (team, won, head) in &self.heads {
            head.set(&format!("{}{won}", colours.name(*team)));
        }
        for (sight, b, w) in &self.sights {
            if let Sight::Team(team) = sight {
                let name = colours.name(*team);
                w.set(name);
                tip(b, &format!("say Only what {} (V)", if name == "Allies" || name == "Enemies" { format!("the {} see", name.to_lowercase()) } else { format!("{} sees", name.to_lowercase()) }));
            }
        }
        // (what was told is written anew, with the other names)
        self.feed.0.clear();
        self.feed.1.set_text_content(None);
        true
    }
    /// The words, a few times a second. `since`: where the last jump in time went.
    /// `now`: who is followed; `follow`: who is, or was last, for the whole map keeps their words.
    /// `team`: with whose eyes; what that team does not know is not written.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, r: &Replay, t: Ms, since: Ms, [now, follow]: [Option<u8>; 2], colours: Colours, team: Option<Team>, icons: &str, book: &Book) {
        self.hud.update(r, t, now, team, icons, book);
        self.mates.update(r, t, follow.or(r.meta().and_then(|m| m.pov)), team, icons);
        let Some(m) = r.meta() else { return };
        let turned = self.dress(colours, m.pov);
        let _ = self.track.set_attribute("aria-valuenow", &(t / 1000).to_string());
        let _ = self.track.set_attribute("aria-valuetext", &clock(t as f64, false));
        let scores: Vec<_> = (0..self.rows.len() as u8).map(|h| r.score_for(team, h, t)).collect();
        let champions = r.champions(t as f64);
        for (h, (row, s)) in self.rows.iter().zip(&scores).enumerate() {
            row.kda.set(&s.kda());
            row.cs.set(&s.cs.to_string());
            row.gold.set(&s.gold.map_or("?".into(), |g| if g < 1000 { g.to_string() } else { format!("{:.1}k", g as f64 / 1000.) }));
            row.level.set(&s.level.map_or("?".into(), |l| l.to_string()));
            let c = champions.iter().find(|c| c.player as usize == h);
            let dead = c.is_some_and(|c| c.dead);
            class(&row.row, "dead", dead);
            row.dead.set(&c.filter(|c| c.dead).map_or(String::new(), |c| c.back.map_or("-".into(), |b| (b.saturating_sub(t)).div_ceil(1000).to_string())));
            let no_items = r.lacks("items");
            for (p, i) in row.items.iter().zip(&s.items) {
                p.unknown(no_items || i.is_some() && m.icons.is_empty());
                match i {
                    Some(i) if !m.icons.is_empty() => p.set(&format!("{icons}/{}/img/item/{i}.png", m.icons)),
                    _ => p.set(""),
                }
            }
            for ((e, w), ready) in row.spells.iter().zip(&s.ready_at) {
                let left = ready.map_or(0, |x| x.saturating_sub(t));
                class(e, "cooling", left > 0);
                w.set(&r.cooldown(left, false));
            }
        }
        for (team, first) in [(Team::Blue, 0), (Team::Red, 5)] {
            let k = first / 5;
            self.kills[k].set(&scores.iter().skip(first).take(5).map(|s| s.kills).sum::<u32>().to_string());
            // (its own towers that are gone went to the other side)
            let down = r.buildings(t).filter(|b| b.building.team != team && !matches!(b.building.kind, BuildingKind::Crystal | BuildingKind::Fountain) && !b.standing).count();
            let gold: Option<i32> = scores.iter().skip(first).take(5).map(|s| s.gold).sum();
            let gold = gold.map_or("gold ?".into(), |g| format!("{:.1}k", g as f64 / 1000.));
            if let Some(w) = self.towers.get(k) {
                w.set(&format!("{gold}, {down} {}", if down == 1 { "tower" } else { "towers" }));
            }
        }
        let me = follow.and_then(|p| Some((p, scores.get(p as usize)?)));
        for ((e, w), (what, words)) in self.own.iter().zip([("kda", me.map(|m| m.1.kda())), ("cs", me.map(|m| m.1.cs.to_string()))]) {
            class(e, "on", me.is_some());
            w.set(&words.unwrap_or_default());
            if let Some((p, _)) = me {
                tip(e, &format!("{what} {p}"));
            }
        }
        // (the words of the others come last in the file)
        if turned || r.heard(follow) != self.made || r.goal(follow) != self.goal.as_ref().map(|g| g.set) || r.start_here(follow) != self.start || r.ask_whom(follow) != self.asks || r.kept_from(follow) != self.kept {
            self.coach(r, follow);
        }
        self.find_uses(r, m, follow);
        if let Some(e) = &self.whose {
            class(e, "on", follow.is_some() && follow != m.pov);
        }
        let say: Vec<&str> = r.draws(follow, t).filter(|d| d.shape == Shape::Say).map(|d| d.text.as_str()).collect();
        self.say.set_named(&say.join("\n"), m);
        class(self.say.element(), "on", !say.is_empty());
        if let Some(card) = &self.card {
            class(card, "off", r.silent(follow, t));
            let a = r.advice(follow, t);
            self.now.set_named(a.map_or("No advice for this moment.", |a| &a.now), m);
            let count = r.assume_words(follow, t);
            self.count.set_named(count.as_ref().map_or("", |c| &c.0), m);
            class(self.count.element(), "more", count.as_ref().is_some_and(|c| c.1));
            // (whole here too: a low window cuts it off)
            if let Some((words, _)) = &count {
                tip(self.count.element(), &format!("say {words}. Your side against those to count on: their two in the lane, and who is near or could be here within 8 seconds, as far as your team has seen"));
            }
            self.why.set_named(a.map_or("", |a| &a.why), m);
            self.next.set_named(&a.and_then(|a| a.next.as_ref()).map_or(String::new(), |n| format!("{} {}", clock(n.0 as f64, false), n.1)), m);
            self.did.set_named(&a.and_then(|a| a.did.as_ref()).map_or(String::new(), |d| format!("Before: {d}")), m);
            for (m, c) in [(Mark::Good, "good"), (Mark::Bad, "bad"), (Mark::Unsure, "unsure")] {
                class(self.did.element(), c, a.is_some_and(|a| a.mark == m));
            }
        }
        self.light_up(r, t, follow);
        self.tell_lane(m, r.matchup(follow, t));
        self.tell_lanes(r, m, &if self.lane.1.is_some() { r.lanes(follow, t) } else { vec![] }, team, icons);
        self.tell_events(r, m, t, icons);
        self.tell_deals(r, m, [since, t], now, team, icons, book);
        self.camps.set(&coming(r, t));
        class(self.camps.element(), "on", r.shown().is_some());
    }
    /// Kills, big monsters and towers of the last seconds, the newest below.
    fn tell_events(&mut self, r: &Replay, m: &Meta, t: Ms, icons: &str) {
        let colours = self.colours;
        let events = r.tables().map_or(&[][..], |x| &x.events);
        let to = events.partition_point(|e| e.t <= t);
        let from = events.partition_point(|e| e.t + TOLD_MS <= t).max(to.saturating_sub(5));
        let now: Vec<usize> = (from..to).collect();
        if now == self.feed.0 {
            return;
        }
        self.feed.1.set_text_content(None);
        for i in &now {
            let e = &events[*i];
            let row = add(&self.feed.1, "div", &format!("ovr-told {}", side_class(event_class(&e.what).1)));
            tip(&row, &format!("mark {i}"));
            let face = |p: u8| {
                let f = add(&row, "i", crate::tip::side(p));
                if let Some(x) = m.players.get(p as usize).filter(|_| !m.icons.is_empty()) {
                    Picture::face(f, &x.name).set(&format!("{icons}/{}/img/champion/{}.png", m.icons, x.champion));
                }
            };
            let killer = match &e.what {
                What::Kill { killer, .. } | What::Epic { killer, .. } | What::Building { killer, .. } => *killer,
            };
            killer.into_iter().for_each(&face);
            let words = add(&row, "span", "");
            named(&words, "b", "", &event_words(r, &e.what, colours), m);
            let more = crate::tip::extra(r, e);
            if !more.is_empty() {
                named(&words, "small", "", &more.join(", "), m);
            }
            if let What::Kill { victim, .. } = &e.what {
                face(*victim);
            }
        }
        self.feed.0 = now;
    }
    /// Everything the followed one buys and sells, at its bars; of the others only finished items, below the kills.
    #[allow(clippy::too_many_arguments)]
    fn tell_deals(&mut self, r: &Replay, m: &Meta, [since, t]: [Ms; 2], follow: Option<u8>, team: Option<Team>, icons: &str, book: &Book) {
        if self.deals.is_none() && book.has_items() && !r.lacks("items") {
            let mut all: Vec<Deal> = r.tables().map_or(&[][..], |x| &x.players).iter().enumerate().flat_map(|(h, p)| deals(h as u8, &p.items, |i| book.ware(i))).collect();
            all.sort_by_key(|d| d.t);
            self.deals = Some(all);
        }
        // (nobody sees the others buy)
        let now: Vec<Deal> = fresh(self.deals.as_deref().unwrap_or(&[]), since, t, TOLD_MS).iter().filter(|d| r.known_at(team, d.player, d.t) == d.t).copied().collect();
        let last = |own: bool| -> Vec<Deal> {
            let v: Vec<Deal> = now.iter().filter(|d| if own { follow == Some(d.player) } else { follow != Some(d.player) && d.finished && !d.sold }).copied().collect();
            v[v.len().saturating_sub(5)..].to_vec()
        };
        self.hud.tell_deals(r, &last(true), icons);
        let others = last(false);
        if others == self.deals_told.0 {
            return;
        }
        self.deals_told.1.set_text_content(None);
        for d in &others {
            let Some(p) = m.players.get(d.player as usize) else { continue };
            let side = crate::tip::side(d.player);
            let row = add(&self.deals_told.1, "div", &format!("ovr-told {side}"));
            tip(&row, &format!("ware {}", d.item));
            let face = Picture::face(add(&row, "i", side), &p.name);
            if !m.icons.is_empty() {
                face.set(&format!("{icons}/{}/img/champion/{}.png", m.icons, p.champion));
            }
            named(&row, "span", "", &format!("{} bought {}", p.name, r.item_name(d.item).unwrap_or("an item")), m);
            Picture::new(add(&row, "i", "item")).set(&item_picture(r, icons, d.item));
        }
        self.deals_told.0 = others;
    }
    /// The last note that is over: one that still runs would say how it ends.
    fn light_up(&mut self, r: &Replay, t: Ms, follow: Option<u8>) {
        let on = r.note_at(follow, t, self.picked, |m| self.chosen.shows(&m.tool, &m.name, m.mark)).filter(|&i| i < self.listed.len());
        self.picked = self.picked.filter(|_| on == self.picked);
        if let Some(b) = &self.all_switch {
            let _ = b.set_attribute("aria-checked", if self.all_notes { "true" } else { "false" });
        }
        if let Some(Aim { set: s, goes, brief, here }) = &self.goal {
            let (mark, words, few) = r.goes(follow, s, t);
            goes.set(&words);
            brief.set(&few);
            for w in [goes, brief] {
                let _ = w.element().set_attribute("class", mark_class(mark));
            }
            // (a low window has room for the name and the count only)
            if let Ok(Some(b)) = goes.element().closest(".ovr-goal") {
                let end = if words.ends_with('.') { "" } else { "." };
                let click = if *here { " Click: only its moments, from the first that went wrong" } else { "" };
                let g = &GOALS[s.goal];
                tip(&b, &format!("say Work on this: {}. {} {} {words}{end}{click}", g.name, g.cue, s.target()));
            }
        }
        if let Some(s) = &self.steps {
            let (n, all) = match self.used() {
                Some(all) => (jumps::place(all, f64::from(t)), all.len()),
                None => {
                    let all = self.starts(r);
                    (kinds::place(&all, f64::from(t)), all.len())
                }
            };
            let more = if self.jump.is_some() && self.uses.more { "..." } else { "" };
            s.place.set(&if n == 0 && all > 0 { format!("{all}{more} to come") } else { format!("{n} of {all}{more}") });
        }
        self.light_time(t);
        let mut turned = 0;
        for (i, l) in self.listed.iter_mut().enumerate() {
            let open = r.note_open(follow, t, i, self.picked, self.all_notes);
            if open != l.open {
                class(&l.e, "shut", !open);
                (l.open, turned) = (open, turned + 1);
            }
        }
        // (another size puts the lines elsewhere, and a list that was not shown forgets where it stood)
        let size = self.list.as_ref().map_or([0; 2], |l| [l.client_width(), l.client_height()]);
        let was = std::mem::replace(&mut self.list_size, size);
        if on == self.current {
            // (many at once: the switch)
            if turned > 1 && !self.over_list || size != was && size[1] > 0 && (size[0] != was[0] || was[1] == 0 || !self.over_list) {
                self.show_current();
            }
            return;
        }
        if let Some(i) = self.current {
            class(&self.listed[i].e, "on", false);
        }
        self.current = on;
        let Some(i) = on else {
            if let Some(list) = self.list.as_ref().filter(|_| !self.over_list) {
                list.set_scroll_top(0);
            }
            return;
        };
        class(&self.listed[i].e, "on", true);
        if !self.over_list {
            self.show_current();
        }
    }
    fn show_current(&self) {
        if let (Some(i), Some(list)) = (self.current, &self.list) {
            let place = |e: &Element| Some(e.clone().unchecked_into::<HtmlElement>()).filter(|e| e.offset_height() > 0).map(|e| [e.offset_top() - list.offset_top(), e.offset_height()]);
            let e: &Element = &self.listed[i].e;
            let before = std::iter::successors(e.previous_element_sibling(), Element::previous_element_sibling).filter_map(|e| Some(place(&e)?[0]));
            if let Some(at) = place(e) {
                list.set_scroll_top(kinds::scroll(at, before, list.client_height()));
            }
        }
    }
    /// Start of the moment before or after `t`, of those in the list; without a coach: of the events.
    pub fn neighbour(&self, r: &Replay, t: f64, on: bool) -> Option<f64> {
        match self.used() {
            Some(all) => jumps::step(all, t, on).map(|i| landing(all[i])),
            None => kinds::step(&self.starts(r), t, on),
        }.map(f64::from)
    }
    /// The time that "next" or "previous" goes to comes into view.
    pub fn bring(&mut self) {
        if let Some(l) = &mut self.times {
            l.bring = true;
        }
    }
    /// Where a jump to one of the uses in the list lands.
    pub fn landing(&self, i: usize) -> Option<f64> {
        Some(landing(*self.used()?.get(i)?).into())
    }
    /// When the moment of the list that begins at `t` is over.
    pub fn until(&self, t: f64) -> Option<f64> {
        if self.jump.is_some() {
            return Some(t + 2. * f64::from(jumps::LEAD));
        }
        self.shown().find(|l| f64::from(l.t) == t).map(|l| f64::from(l.t1))
    }
    /// Whom the words are for that stand there.
    pub fn speaks_to(&self) -> Option<u8> {
        self.to
    }
    pub fn root(&self) -> &HtmlElement {
        &self.root
    }
}
/// So long an event stays in the list at the edge.
const TOLD_MS: Ms = 7000;
/// "Dragon 2:31   Baron Nashor is up"
fn coming(r: &Replay, t: Ms) -> String {
    let Some(s) = r.shown() else { return String::new() };
    let one = |dragons: bool| -> Option<String> {
        let big = |c: &&Camp| if dragons { c.name.starts_with("dragon") } else { ["baron", "herald", "grubs"].contains(&c.name.as_str()) };
        let mut of = s.camps.iter().filter(big).peekable();
        let mut now = None;
        while let Some(c) = of.next_if(|c| c.up <= t) {
            now = Some(c);
        }
        let next = of.next();
        // (a herald that nobody killed leaves shortly before Baron comes, should the file not say when)
        let left = |c: &Camp| c.cleared.is_none() && next.is_some_and(|n| n.up < t + 60_000);
        if let Some(c) = now.filter(|c| c.cleared.is_none_or(|x| x > t) && !left(c)) {
            return Some(format!("{} {} up", crate::tip::monster(&c.name), if c.name == "grubs" { "are" } else { "is" }));
        }
        // which dragon comes is not told before it is there
        let (name, at) = match next {
            Some(n) => (if dragons { "Dragon".into() } else { crate::tip::monster(&n.name) }, n.up),
            None => (if dragons { "Dragon".into() } else { crate::tip::monster(&now?.name) }, now?.next.filter(|n| *n > t)?),
        };
        Some(format!("{name} in {}", clock((at - t).div_ceil(1000) as f64 * 1000., false)))
    };
    [one(true), one(false)].into_iter().flatten().collect::<Vec<_>>().join("     ")
}
/// For pages: what happened at `e`.
pub fn event_for_page(r: &Replay, e: &Event, colours: Colours) -> (f64, &'static str, String) {
    (e.t as f64 / 1000., event_class(&e.what).0, event_words(r, &e.what, colours))
}
