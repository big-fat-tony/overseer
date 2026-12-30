//! The effects of a pack: fetched for the skins of this game once the models are there, and handed to the renderer. A pack made before there were any
//! has no list of them; then, and until a file has come, shots stay plain streaks.
use crate::load::fetch;
use ovr_motion::alone::Needed;
use ovr_motion::breaks::breaks;
use ovr_motion::clicks::{clicks, Click};
use ovr_motion::effects::{effects, files, Looks, SHARED};
use ovr_player::calm::Rank;
use ovr_player::format::{Ms, PLAYERS};
use ovr_player::Replay;
use ovr_render::Renderer;
use ovr_scene::effects::{sheets, EffectList, Effects, Sheets, EARLIER, EFFECTS};
use ovr_scene::from_bytes;
use ovr_scene::stage::Stage;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use wasm_bindgen_futures::spawn_local;

/// Files under way at the same time.
const AT_ONCE: usize = 12;
/// Files that stay when the next game opens: two games and a bit.
const KEPT: usize = 40;
/// What the units of every game need.
const UNITS: [&str; 9] = [
    SHARED,
    "sru_orderminionranged",
    "sru_chaosminionranged",
    "turret",
    "turret_3",
    "sru_orderminionsiege",
    "sru_chaosminionsiege",
    "turretovergrowth",
    "turretovergrowth_2",
];

#[derive(Default)]
struct Post {
    list: Option<HashSet<String>>,
    files: Vec<(String, Option<Effects>)>,
    sheets: Vec<(u64, Option<Sheets>)>,
    under_way: usize,
}
enum Ask {
    File(String),
    Sheets(u64),
}
#[derive(Default)]
pub struct Sparks {
    /// None: no pack.
    assets: Option<String>,
    /// The list was asked for.
    listed: bool,
    post: Rc<RefCell<Post>>,
    asked: HashSet<String>,
    to_ask: VecDeque<Ask>,
    /// Files of which not all pictures are there: they are not shown yet.
    parts: Vec<(String, Effects)>,
    /// Files of pictures: whether they are there already.
    sheets: HashMap<u64, bool>,
    /// The game that `needed` is of: its champions' files and how long it is.
    game: (Vec<String>, Ms),
    /// What belongs to nobody and is only in some games.
    needed: Needed,
    on: bool,
    /// For tests: on or off whatever the switch says.
    pub test: Option<bool>,
}
impl Sparks {
    pub fn new(assets: Option<String>) -> Sparks {
        Sparks { assets, ..Default::default() }
    }
    /// The list of what the pack has, the first time the switch is on.
    fn list(&mut self) {
        let Some(assets) = self.assets.as_ref().filter(|_| self.on && !self.listed) else { return };
        self.listed = true;
        let (post, urls) = (self.post.clone(), [EFFECTS, EARLIER].map(|l| format!("{assets}/{l}.ova")));
        post.borrow_mut().under_way += 1;
        spawn_local(async move {
            let mut list = Err(String::new());
            for url in &urls {
                list = fetch(url).await.and_then(|b| from_bytes::<EffectList>(&b));
                if list.is_ok() {
                    break;
                }
            }
            let mut p = post.borrow_mut();
            p.under_way -= 1;
            p.list = list.ok().map(|l| l.names.into_iter().collect());
        });
    }
    /// Files that are still to come.
    pub fn to_come(&self) -> usize {
        if self.on {
            self.to_ask.len() + self.parts.len() + self.post.borrow().under_way
        } else {
            0
        }
    }
    /// True while files are under way. `on`: what the switch says; nothing is fetched while it is off.
    pub fn tend(&mut self, renderer: &mut Renderer, r: &Replay, wait: bool, on: bool) -> bool {
        self.on = self.test.unwrap_or(on);
        self.list();
        let mut post = self.post.borrow_mut();
        for (n, s) in post.sheets.drain(..) {
            match s {
                Some(s) => {
                    renderer.add_effect_pictures(s);
                    self.sheets.insert(n, true);
                }
                // (lost: what needs them stays plain)
                None => {
                    self.sheets.remove(&n);
                    self.parts.retain(|p| !p.1.sheets.contains(&n));
                }
            }
        }
        for (name, e) in post.files.drain(..).filter_map(|(n, e)| Some((n, e?))).filter(|f| self.asked.contains(&f.0)) {
            for n in &e.sheets {
                if !self.sheets.contains_key(n) {
                    self.sheets.insert(*n, false);
                    self.to_ask.push_front(Ask::Sheets(*n));
                }
            }
            self.parts.push((name, e));
        }
        let whole = |e: &Effects| e.sheets.iter().all(|n| self.sheets.get(n) == Some(&true));
        while let Some(i) = self.parts.iter().position(|p| whole(&p.1)) {
            let (name, e) = self.parts.swap_remove(i);
            renderer.add_effects(&name, e);
        }
        let Some(list) = post.list.as_ref().filter(|_| !wait && self.on) else { return post.under_way > 0 || !self.parts.is_empty() };
        let own: Vec<String> = (0..PLAYERS as u8).filter_map(|h| files(r, h)?.into_iter().find(|f| list.contains(f))).collect();
        if self.game != (own.clone(), r.end()) {
            (self.game, self.needed) = ((own.clone(), r.end()), Needed::default());
        }
        self.needed.tend(r);
        let nobodys = UNITS.into_iter().chain(self.needed.files()).filter(|u| list.contains(*u)).map(String::from);
        let all: Vec<String> = own.into_iter().chain(nobodys).collect();
        if self.asked.len() > KEPT && all.iter().any(|f| !self.asked.contains(f)) {
            self.asked.retain(|f| all.contains(f));
            self.parts.retain(|p| all.contains(&p.0));
            renderer.keep_effects(|f| all.iter().any(|a| a == f), |id| self.parts.iter().any(|p| p.1.pictures.contains(&id)));
            let left: HashSet<u64> =
                all.iter().filter_map(|f| renderer.effects(f)).chain(self.parts.iter().map(|p| &p.1)).flat_map(|e| &e.sheets).copied().collect();
            self.sheets.retain(|n, _| left.contains(n));
        }
        for f in all {
            if !self.asked.contains(&f) {
                self.asked.insert(f.clone());
                self.to_ask.push_back(Ask::File(f));
            }
        }
        while post.under_way < AT_ONCE {
            let Some(ask) = self.to_ask.pop_front() else { break };
            post.under_way += 1;
            let post = self.post.clone();
            let assets = self.assets.as_deref().unwrap_or_default();
            let url = match &ask {
                Ask::File(name) => format!("{assets}/effect/{name}.ova"),
                Ask::Sheets(n) => format!("{assets}/{}.ova", sheets(*n)),
            };
            spawn_local(async move {
                let b = fetch(&url).await;
                let mut p = post.borrow_mut();
                p.under_way -= 1;
                match ask {
                    Ask::File(name) => p.files.push((name, b.and_then(|b| from_bytes(&b)).ok())),
                    Ask::Sheets(n) => p.sheets.push((n, b.and_then(|b| from_bytes(&b)).ok())),
                }
            });
        }
        post.under_way > 0 || !self.parts.is_empty()
    }
    /// Where the player clicked. With the switch off, or without the file, plain.
    pub fn clicks(&self, renderer: &Renderer, all: &[Click], t: f64, stage: &mut Stage) {
        clicks(renderer.effects(SHARED).filter(|_| self.on), all, t, &|x, z| renderer.ground(x, z), stage);
    }
    /// `busy`: see `calm::busy`. `broke`: see `ovr_motion::breaks`.
    #[allow(clippy::too_many_arguments)]
    pub fn add<'a>(
        &self,
        renderer: &Renderer,
        r: &'a Replay,
        t: f64,
        how: &ovr_motion::Options<'a>,
        me: Option<u8>,
        busy: f64,
        broke: &dyn Fn(usize) -> Vec<(&'static str, Ms)>,
        stage: &mut Stage,
    ) {
        if self.on {
            let looks = Looks { file: &|n| renderer.effects(n), me, others: Rank::Fight.left(busy) as f32 };
            effects(r, t, how, &looks, stage);
            breaks(r, t, how, &looks, broke, stage);
        }
    }
}
