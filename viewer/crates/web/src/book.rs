//! What Data Dragon says about items, abilities and summoner spells of the game's patch. Fetched once per patch, straight from Riot's own address;
//! without it the tooltips have only what the replay knows.
use crate::dom::*;
use ovr_player::Ware;
use ovr_scene::numbers::{Abilities, Numbers};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::Response;

#[derive(Default)]
struct Pages {
    /// ".../cdn/16.24.1"
    of: String,
    items: JsValue,
    summoners: JsValue,
    champions: Vec<(String, JsValue)>,
    /// Those that were asked for: a game asks thousands of times for the same hundred.
    wares: HashMap<u32, Option<Ware>>,
}
#[derive(Clone, Default)]
pub struct Book(Rc<RefCell<Pages>>, Rc<RefCell<Numbers>>);

fn at(v: &JsValue, path: &[&str]) -> JsValue {
    path.iter().fold(v.clone(), |v, k| js_sys::Reflect::get(&v, &(*k).into()).unwrap_or(JsValue::UNDEFINED))
}
pub fn words(v: &JsValue, path: &[&str]) -> Option<String> {
    at(v, path).as_string().filter(|s| !s.is_empty())
}
pub fn number(v: &JsValue, path: &[&str]) -> Option<f64> {
    at(v, path).as_f64()
}
async fn json(url: &str) -> Result<JsValue, JsValue> {
    let r: Response = JsFuture::from(window().fetch_with_str(url)).await?.dyn_into()?;
    if !r.ok() {
        return Err(format!("{url}: {}", r.status()).into());
    }
    JsFuture::from(r.json()?).await
}

impl Book {
    /// Asks for what a game needs. `dirty` is set when something arrives.
    pub fn open(&self, of: &str, champions: impl Iterator<Item = String>, dirty: &Rc<Cell<bool>>) {
        let mut want: Vec<(String, String)> = champions.map(|c| (format!("champion/{c}"), c)).collect();
        {
            let mut p = self.0.borrow_mut();
            if p.of != of {
                *p = Pages { of: of.into(), ..Default::default() };
                want.extend([("item".into(), "item".into()), ("summoner".into(), "summoner".into())]);
            }
            want.retain(|w| !p.champions.iter().any(|c| c.0 == w.1));
        }
        for (file, name) in want {
            let (book, dirty, of) = (self.0.clone(), dirty.clone(), of.to_string());
            spawn_local(async move {
                match json(&format!("{of}/data/en_US/{file}.json")).await {
                    Ok(v) => {
                        let mut p = book.borrow_mut();
                        // (another patch was opened meanwhile)
                        if p.of == of {
                            match name.as_str() {
                                "item" => p.items = at(&v, &["data"]),
                                "summoner" => p.summoners = at(&v, &["data"]),
                                _ => p.champions.push((name.clone(), at(&v, &["data", &name]))),
                            }
                            dirty.set(true);
                        }
                    }
                    Err(e) => log(&e),
                }
            });
        }
    }
    /// The formulas of a patch, once the pack has given them.
    pub fn count_with(&self, n: Numbers) {
        *self.1.borrow_mut() = n;
    }
    pub fn has_numbers(&self, patch: &str) -> bool {
        ovr_scene::short(&self.1.borrow().patch) == ovr_scene::short(patch)
    }
    /// What `f` makes of a champion's formulas; None: there are none for this patch.
    pub fn counted<T>(&self, patch: &str, champion: &str, f: impl FnOnce(&Abilities) -> Option<T>) -> Option<T> {
        f(self.1.borrow().abilities(champion).filter(|_| self.has_numbers(patch))?)
    }
    pub fn item(&self, id: u32) -> Option<JsValue> {
        let v = at(&self.0.borrow().items, &[&id.to_string()]);
        v.is_object().then_some(v)
    }
    /// Whether the items have arrived.
    pub fn has_items(&self) -> bool {
        self.0.borrow().items.is_object()
    }
    pub fn ware(&self, id: u32) -> Option<Ware> {
        if let Some(w) = self.0.borrow().wares.get(&id) {
            return *w;
        }
        let w = self.look_up(id);
        if self.has_items() {
            self.0.borrow_mut().wares.insert(id, w);
        }
        w
    }
    fn look_up(&self, id: u32) -> Option<Ware> {
        let d = self.item(id)?;
        let gold = |k: &str| number(&d, &["gold", k]).unwrap_or(0.) > 0.;
        let yes = |path: &[&str]| at(&d, path).as_bool();
        // (most items have no such list)
        let list = |k: &str| at(&d, &[k]).dyn_into::<js_sys::Array>().unwrap_or_default();
        let shop = yes(&["gold", "purchasable"]) == Some(true) && yes(&["inStore"]) != Some(false) && yes(&["hideFromAll"]) != Some(true);
        // (what boots become later is a reward)
        let boots = list("tags").includes(&"Boots".into(), 0);
        Some(Ware {
            bought: shop && gold("base"),
            sells: gold("sell"),
            consumed: yes(&["consumed"]) == Some(true),
            finished: list("from").length() > 0 && (boots || list("into").length() == 0),
            free: !gold("total"),
        })
    }
    pub fn champion(&self, id: &str) -> Option<JsValue> {
        self.0.borrow().champions.iter().find(|c| c.0 == id).map(|c| c.1.clone())
    }
    /// The name of a skin by its number.
    pub fn skin(&self, champion: &str, skin: u32) -> Option<String> {
        let all: js_sys::Array = at(&self.champion(champion)?, &["skins"]).dyn_into().ok()?;
        let one = all.iter().find(|s| number(s, &["num"]) == Some(skin.into()))?;
        words(&one, &["name"])
    }
    /// Q W E R: 0-3
    pub fn ability(&self, champion: &str, k: usize) -> Option<JsValue> {
        let v = at(&self.champion(champion)?, &["spells", &k.to_string()]);
        v.is_object().then_some(v)
    }
    /// What a press of this ability costs at this rank; None: not known, or not paid from the bar below the health.
    pub fn cost(&self, champion: &str, k: usize, rank: u8) -> Option<f64> {
        let (d, bar) = (self.ability(champion, k)?, words(&self.champion(champion)?, &["partype"])?);
        let paid = ovr_player::bar::paid_from_bar(&words(&d, &["costType"])?, &bar);
        number(&d, &["cost", &rank.checked_sub(1)?.to_string()]).filter(|c| paid && *c > 0.)
    }
    /// How often it can be learned.
    pub fn ranks(&self, champion: &str, k: usize) -> Option<u8> {
        number(&self.ability(champion, k)?, &["maxrank"]).map(|n| n as u8)
    }
    /// By its picture: "SummonerFlash.png"
    pub fn summoner(&self, file: &str) -> Option<JsValue> {
        let v = at(&self.0.borrow().summoners, &[file.trim_end_matches(".png")]);
        v.is_object().then_some(v)
    }
}
