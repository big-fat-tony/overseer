//! Chromas of the pack: which there are, and putting one on. A chroma is a file that lies over the model of its skin, and most packs have only the list of them.
use super::World;
use crate::load::Pack;
use ovr_scene::chroma::{Chromas, Listed, CHROMAS};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen_futures::spawn_local;

/// What the names of their files begin with.
const OF_THEM: &str = "chroma/";
/// Models that belong to somebody in a game, and go when nobody has them any more.
pub(super) fn worn(model: &str) -> bool {
    model.starts_with("champion/") || model.starts_with(OF_THEM)
}
/// The list, as soon as it is here; packs without chromas have none.
pub(super) type List = Rc<RefCell<Option<Chromas>>>;

impl World {
    /// Asks for the list, once; `news` is set when it has come.
    pub fn open_chromas(&self, news: &Rc<Cell<bool>>) {
        let Some(p) = self.pack.clone().filter(|_| self.chromas.borrow().is_none()) else { return };
        let (to, news) = (self.chromas.clone(), news.clone());
        *to.borrow_mut() = Some(Chromas::default());
        spawn_local(async move {
            if let Ok(l) = Pack::get::<Chromas>(p, CHROMAS).await {
                *to.borrow_mut() = Some(l);
                news.set(true);
            }
        });
    }
    /// A chroma that could be put on: the pack has the model of its skin.
    pub fn chroma(&self, champion: &str, skin: u32) -> Option<Listed> {
        let l = self.chromas.borrow().as_ref()?.find(champion, skin)?.clone();
        self.has_skin(&l.champion, l.of).then_some(l)
    }
    pub(super) fn chromas_of(&self, champion: &str) -> Vec<u32> {
        let list = self.chromas.borrow();
        let all = list.iter().flat_map(|l| &l.all).filter(|c| c.champion == champion && self.has_skin(champion, c.of));
        all.map(|c| c.skin).collect()
    }
    fn has_skin(&self, champion: &str, skin: u32) -> bool {
        self.index.champions.iter().any(|c| c.0 == champion && c.1 == skin)
    }
    /// Its file is in the pack now: from here on it is a skin like others, and its model comes when somebody has it on.
    pub fn put_on(&mut self, c: &Listed) {
        let Some(p) = &self.pack else { return };
        if self.has_skin(&c.champion, c.skin) {
            return;
        }
        let Some(under) = self.index.champion(&c.champion, c.of).map(String::from) else { return };
        p.lay_over(&c.file, &under);
        let i = Rc::make_mut(&mut self.index);
        i.champions.push((c.champion.clone(), c.skin, c.file.clone()));
        i.champions.sort();
        p.set_index(self.index.clone());
    }
    /// Its file is there, but no model came out of it.
    pub fn misfit(&self, c: &Listed) -> bool {
        self.failed.contains(&c.file)
    }
    /// It may be tried again.
    pub fn forgive(&mut self, c: &Listed) {
        self.failed.remove(&c.file);
        self.pack.iter().for_each(|p| p.keep(|n| n != c.file));
    }
    /// The index as the pack has it: the next one to use this world may not know them.
    pub(super) fn without_chromas(&mut self) {
        if self.index.champions.iter().any(|c| c.2.starts_with(OF_THEM)) {
            Rc::make_mut(&mut self.index).champions.retain(|c| !c.2.starts_with(OF_THEM));
            self.pack.iter().for_each(|p| p.set_index(self.index.clone()));
        }
        self.failed.retain(|f| !f.starts_with(OF_THEM));
    }
}
