//! The files of a pack on their way here. All come at the same time, a few at once, and what is in view goes first; what is already here waits
//! to be taken over. See `World::tend`.
use crate::dom::{now, window};
use ovr_scene::numbers::Numbers;
use ovr_scene::bits::Unpacking;
use ovr_scene::chroma::Chroma;
use ovr_scene::land::{Afar, LAND, Opened, finer_file, open, open_finer};
use ovr_scene::{Index, Model, Stored, TIMINGS, TIMINGS_BEFORE, Texture, Thing, Timings, from_bytes};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, future_to_promise, spawn_local};
use web_sys::Response;

/// Files under way at the same time: as many as a browser has connections to one server.
const AT_ONCE: usize = 6;
/// Who goes first: the lower number. In view (this far from where the camera looks) it is the distance itself.
pub const VIEW: f32 = 3000.;
const GROUND: f32 = 1e5;
pub const CHAMPION: f32 = 2e5;
/// What will soon be needed.
pub const SOON: f32 = 3e5;
pub const LATER: f32 = 4e5;
const FAR_GROUND: f32 = 5e5;

/// Enough for a few games; nobody looks at more.
const MOST_MARKS: usize = 4000;
thread_local! {
    static MARKS: RefCell<Vec<(&'static str, String, f64)>> = const { RefCell::new(vec![]) };
}
/// Notes that a file was asked for, came, was unpacked or taken over: for `Viewer::loads`.
pub fn mark(what: &'static str, of: &str) {
    MARKS.with_borrow_mut(|m| {
        if m.len() < MOST_MARKS {
            m.push((what, of.into(), now()));
        }
    });
}
pub fn marks() -> Vec<(&'static str, String, f64)> {
    MARKS.with_borrow(Clone::clone)
}

fn words(e: JsValue) -> String {
    e.dyn_ref::<js_sys::Error>().map_or(format!("{e:?}"), |e| String::from(e.message()))
}
async fn buffer(url: &str) -> Result<js_sys::Uint8Array, String> {
    let r: Response = JsFuture::from(window().fetch_with_str(url)).await.map_err(words)?.dyn_into().map_err(words)?;
    if !r.ok() {
        return Err(format!("{url}: the server answered {}", r.status()));
    }
    // (in one piece: read bit by bit to count them, the map takes three times as long)
    let b = JsFuture::from(r.array_buffer().map_err(words)?).await.map_err(words)?;
    Ok(js_sys::Uint8Array::new(&b))
}
/// A file in the browser's memory, which takes it back when nobody needs it any more.
pub struct Outside(js_sys::Uint8Array);
impl Afar for Outside {
    fn size(&self) -> usize {
        self.0.length() as usize
    }
    fn copy(&self, from: usize, to: &mut [u8]) {
        self.0.subarray(from as u32, (from + to.len()) as u32).copy_to(to);
    }
}
pub async fn fetch(url: &str) -> Result<Vec<u8>, String> {
    Ok(buffer(url).await?.to_vec())
}
async fn laid_over(chroma: &str, model: &str) -> Result<Came, String> {
    let c = from_bytes::<Chroma>(&fetch(chroma).await?)?;
    let m = from_bytes::<Model>(&fetch(model).await?)?;
    Ok(Came::Model(Box::new(c.over(m)?)))
}
/// A file piece by piece as it comes; `each` says whether to go on.
pub async fn pieces(url: &str, mut each: impl FnMut(&[u8]) -> bool) -> Result<(), String> {
    let r: Response = JsFuture::from(window().fetch_with_str(url)).await.map_err(words)?.dyn_into().map_err(words)?;
    if !r.ok() {
        return Err(format!("the server answered {}", r.status()));
    }
    let reader: web_sys::ReadableStreamDefaultReader = r.body().ok_or("the answer is empty")?.get_reader().dyn_into().map_err(|_| "no reader")?;
    loop {
        let part = JsFuture::from(reader.read()).await.map_err(words)?;
        let Some(b) = js_sys::Reflect::get(&part, &"value".into()).ok().and_then(|v| v.dyn_into::<js_sys::Uint8Array>().ok()) else { return Ok(()) };
        if !each(&b.to_vec()) {
            let _ = reader.cancel();
            return Err("it was broken off".into());
        }
    }
}
/// Runs from now on, whether or not somebody waits for it yet.
pub fn ahead<T: 'static>(f: impl Future<Output = T> + 'static) -> impl Future<Output = T> {
    let done = Rc::new(RefCell::new(None));
    let to = done.clone();
    let p = future_to_promise(async move {
        let x = f.await;
        *to.borrow_mut() = Some(x);
        Ok(JsValue::UNDEFINED)
    });
    async move {
        let _ = JsFuture::from(p).await;
        done.take().expect("it is done")
    }
}

pub enum Came {
    Packed(Outside),
    /// A part of the model is unpacked.
    Begun(Unpacking),
    Model(Box<Model>),
    /// Finer levels of a picture of the map.
    Finer(usize, Texture),
}
impl Came {
    /// Finer levels of the map, still packed.
    pub fn is_finer(&self, name: &str) -> bool {
        matches!(self, Came::Packed(_)) && finer_number(name).is_some()
    }
    /// Unpacks for as long as `more` says so.
    pub fn unpack(self, name: &str, more: impl FnMut() -> bool) -> Result<Came, String> {
        let begun = match self {
            Came::Packed(b) => match finer_number(name) {
                Some(n) => {
                    mark("unpacked", name);
                    return Ok(Came::Finer(n, open_finer(&b)?));
                }
                None => Unpacking::new(b.0.to_vec())?,
            },
            Came::Begun(u) => u,
            done => return Ok(done),
        };
        Ok(match begun.some(more)? {
            Ok(m) => {
                mark("unpacked", name);
                Came::Model(Box::new(m))
            }
            Err(rest) => Came::Begun(rest),
        })
    }
}
fn finer_number(name: &str) -> Option<usize> {
    name.strip_prefix(LAND)?.strip_prefix('/')?.parse().ok()
}

#[derive(Clone)]
pub struct Pack(Rc<RefCell<Inner>>);
struct Inner {
    address: String,
    index: Rc<Index>,
    /// The buildings, as soon as they are known.
    things: Rc<Vec<Thing>>,
    /// Nobody plays yet and nothing is drawn: files are unpacked as they come, however long it takes.
    idle: bool,
    under_way: usize,
    asked: HashSet<String>,
    /// Chromas, and the model that each is laid over.
    over: HashMap<String, String>,
    wanted: Vec<(f32, String)>,
    /// Pictures of the map that lack their finer levels, in the order of now.
    finer: Vec<(f32, usize)>,
    came: Vec<(f32, String, Result<Came, String>)>,
    map_came: bool,
}
/// What the numbers in the words about abilities are made of, in this patch, from the pack at this address. An older pack has none.
pub async fn numbers_of(address: String, patch: String) -> Result<Numbers, String> {
    let n = fetch(&format!("{address}/{}.ova", ovr_scene::numbers_of(&patch))).await.and_then(|b| Numbers::read(&b))?;
    if ovr_scene::short(&n.patch) == ovr_scene::short(&patch) { Ok(n) } else { Err(format!("it is of patch {}", n.patch)) }
}
impl Pack {
    pub fn new(address: String) -> Pack {
        Pack(Rc::new(RefCell::new(Inner {
            address,
            index: Rc::default(),
            things: Rc::default(),
            idle: true,
            under_way: 0,
            asked: HashSet::new(),
            over: HashMap::new(),
            wanted: vec![],
            finer: vec![],
            came: vec![],
            map_came: false,
        })))
    }
    pub fn address(&self) -> String {
        self.0.borrow().address.clone()
    }
    pub fn index(&self) -> Rc<Index> {
        self.0.borrow().index.clone()
    }
    pub fn set_index(&self, i: Rc<Index>) {
        self.0.borrow_mut().index = i;
    }
    pub fn things(&self) -> Rc<Vec<Thing>> {
        self.0.borrow().things.clone()
    }
    pub fn set_things(&self, t: Vec<Thing>) {
        self.0.borrow_mut().things = Rc::new(t);
    }
    /// The first picture is made: from now on nothing may take long.
    pub fn no_longer_idle(&self) {
        self.0.borrow_mut().idle = false;
    }
    /// A file that everything waits for.
    pub async fn get<T: serde::de::DeserializeOwned + Stored>(self, name: &'static str) -> Result<T, String> {
        let url = format!("{}/{name}.ova", self.0.borrow().address);
        mark("asked", name);
        let b = fetch(&url).await;
        mark("came", name);
        let x = b.and_then(|b| from_bytes::<T>(&b)).map_err(|e| format!("{name}: {e}"));
        mark("unpacked", name);
        x
    }
    /// The timings, of this version or else of the one before; and why not of this one.
    pub async fn timings(self) -> (Timings, Option<String>) {
        let mut why = None;
        for name in [TIMINGS, TIMINGS_BEFORE] {
            mark("asked", name);
            let url = format!("{}/{name}.ova", self.0.borrow().address);
            let b = fetch(&url).await;
            mark("came", name);
            match b.and_then(|b| Timings::read(&b)) {
                Ok(t) => {
                    mark("unpacked", name);
                    return (t, why);
                }
                Err(e) => why = why.or(Some(format!("{name}: {e}"))),
            }
        }
        (Timings::default(), why)
    }
    /// Those of the patch of an older game.
    pub async fn timings_of(self, patch: &str) -> Result<Timings, String> {
        let of = |name: String| format!("{}/{name}.ova", self.0.borrow().address);
        let (now, before) = (of(ovr_scene::timings_of(patch)), of(ovr_scene::timings_before_of(patch)));
        // (as with those of today: the pack may be older than the viewer)
        let mut t = match fetch(&now).await.and_then(|b| Timings::read(&b)) {
            Ok(t) => t,
            Err(e) => fetch(&before).await.and_then(|b| Timings::read(&b)).map_err(|_| e)?,
        };
        t.characters.sort_by(|a, b| a.name.cmp(&b.name));
        if t.are_of(patch) { Ok(t) } else { Err(format!("it is of patch {}", t.patch)) }
    }
    /// The ground, with small pictures if the pack has it so; else all of it at once, as older packs do. And the file, where most of it still is.
    pub async fn land(self) -> Result<(Opened, Outside), String> {
        for name in [LAND, "terrain"] {
            mark("asked", name);
            let url = format!("{}/{name}.ova", self.0.borrow().address);
            let b = match buffer(&url).await {
                Err(_) if name == LAND => continue,
                b => b,
            };
            self.0.borrow_mut().map_came = true;
            self.send();
            let file = Outside(b.map_err(|e| format!("{name}: {e}"))?);
            mark("came", name);
            let x = open(&file, name != LAND);
            mark("unpacked", name);
            match x {
                Err(_) if name == LAND => continue,
                x => return x.map(|x| (x, file)).map_err(|e| format!("{name}: {e}")),
            }
        }
        unreachable!("the last one returns")
    }
    /// The map is here, in memory at least.
    pub fn map_came(&self) -> bool {
        self.0.borrow().map_came
    }

    /// Asks for a model, or lets one that is still to be asked for go earlier.
    pub fn want(&self, model: &str, rank: f32) {
        let mut i = self.0.borrow_mut();
        if model.is_empty() || i.asked.contains(model) {
            return;
        }
        match i.wanted.iter_mut().find(|w| w.1 == model) {
            Some(w) => w.0 = w.0.min(rank),
            None => i.wanted.push((rank, model.into())),
        }
    }
    /// This file is a chroma, for this model.
    pub fn lay_over(&self, chroma: &str, model: &str) {
        self.0.borrow_mut().over.insert(chroma.into(), model.into());
    }
    /// Pictures of the map that lack their finer levels, and how far away they are. `near`: the camera is not high above the map.
    pub fn want_finer(&self, list: &[(usize, f32)], near: bool) {
        let mut i = self.0.borrow_mut();
        let i = &mut *i;
        let rank = |d: f32| if near && d < VIEW { GROUND + d } else { FAR_GROUND + d };
        i.finer.clear();
        i.finer.extend(list.iter().filter(|(n, _)| !i.asked.contains(&finer_file(*n))).map(|&(n, d)| (rank(d), n)));
    }
    /// Lets go what `keep` does not want: it would have to be asked for again.
    pub fn keep(&self, keep: impl Fn(&str) -> bool) {
        let mut i = self.0.borrow_mut();
        i.asked.retain(|n| keep(n));
        i.wanted.retain(|w| keep(&w.1));
        i.came.retain(|c| keep(&c.1));
    }
    /// Asks for more, if there is room.
    pub fn send(&self) {
        loop {
            let mut i = self.0.borrow_mut();
            if i.under_way >= AT_ONCE {
                return;
            }
            let least = |v: &mut dyn Iterator<Item = f32>| v.enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
            // (until the map is here, only what is in the first picture with it: they share the way)
            let all = i.map_came;
            let (model, ground) = (least(&mut i.wanted.iter().map(|w| w.0)).filter(|m| all || m.1 < VIEW), least(&mut i.finer.iter().map(|w| w.0)));
            let (rank, name) = match (model, ground) {
                (Some(m), g) if g.is_none_or(|g| m.1 <= g.1) => i.wanted.swap_remove(m.0),
                (_, Some(g)) => {
                    let (rank, n) = i.finer.swap_remove(g.0);
                    (rank, finer_file(n))
                }
                _ => return,
            };
            i.asked.insert(name.clone());
            i.under_way += 1;
            let url = format!("{}/{name}.ova", i.address);
            let under = i.over.get(&name).map(|m| format!("{}/{m}.ova", i.address));
            drop(i);
            mark("asked", &name);
            let pack = self.clone();
            spawn_local(async move {
                let mut x = match under {
                    Some(under) => laid_over(&url, &under).await,
                    None => buffer(&url).await.map(|b| Came::Packed(Outside(b))),
                };
                mark("came", &name);
                if pack.0.borrow().idle {
                    x = x.and_then(|x| x.unpack(&name, || true));
                }
                {
                    let mut i = pack.0.borrow_mut();
                    i.under_way -= 1;
                    // (let go meanwhile)
                    if i.asked.contains(&name) {
                        i.came.push((rank, name, x));
                    }
                }
                pack.send();
            });
        }
    }
    /// The next one to take over.
    pub fn next(&self) -> Option<(f32, String, Result<Came, String>)> {
        let mut i = self.0.borrow_mut();
        let n = (0..i.came.len()).min_by(|&a, &b| i.came[a].0.total_cmp(&i.came[b].0))?;
        Some(i.came.swap_remove(n))
    }
    pub fn back(&self, one: (f32, String, Result<Came, String>)) {
        self.0.borrow_mut().came.push(one);
    }
    /// Something is still to come or to be taken over.
    pub fn busy(&self) -> bool {
        let i = self.0.borrow();
        i.under_way > 0 || !i.came.is_empty() || !i.wanted.is_empty() || !i.finer.is_empty()
    }
}
pub async fn pause(ms: i32) {
    let wait = js_sys::Promise::new(&mut |done, _| drop(window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms)));
    let _ = JsFuture::from(wait).await;
}
