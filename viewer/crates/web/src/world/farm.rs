//! The picture of last hitting: the trainer's own, with the replay's health bars and numbers over it.
use super::live::Live;
use super::*;
use crate::over::Chip;
use ovr_train::fight::FOE;
use ovr_train::harass::Spell;

/// What stands over the picture.
pub struct Over<'a> {
    pub painter: &'a mut Painter,
    pub helpers: &'a Switches,
    pub floor: Option<&'a ovr_map::Floor>,
    /// The enemy's spells, over its bar; none: they are not to be shown.
    pub spells: &'a [Spell],
}
/// Somebody the pointer can be on.
pub struct Target {
    pub id: Who,
    pub at: [f64; 2],
    /// Half as wide as it looks, and how high, in map units.
    pub half: f64,
    pub high: f64,
}
/// One that is not learned is dim and has no time. `icons`: Data Dragon's version; empty: there are no pictures.
fn chip(s: &Spell, painter: &Painter, icons: &str) -> Chip {
    let there = !icons.is_empty() && !s.icon.is_empty();
    Chip {
        of: (FOE as u8, s.slot),
        open: false,
        picture: if there { painter.pictures.get(&format!("{}/{icons}/img/spell/{}.png", painter.icons, s.icon)) } else { None },
        letter: ["Q", "W", "E", "R"][usize::from(s.slot).min(3)],
        says: if s.rank > 0 && s.left > 0. { format!("{:.0}", (s.left / 1000.).ceil()) } else { String::new() },
        dim: s.rank == 0,
        part: s.part,
    }
}
impl World {
    /// How fast everybody attacks, by the pack.
    pub fn installed(&self) -> &Timings {
        &self.installed
    }
    /// True if there is more to come and the picture should be made again.
    pub fn draw_farm(&mut self, r: &Replay, t: f64, camera: &Camera3, live: Live, over: Over) -> Result<bool, JsValue> {
        let more = self.draw_live(r, t, camera, live);
        let ratio = window().device_pixel_ratio();
        over.painter.fit(ratio);
        let size = (f64::from(over.painter.canvas.client_width()), f64::from(over.painter.canvas.client_height()), ratio);
        let icons = r.meta().map_or("", |m| &m.icons);
        let chips = |painter: &Painter, who: u8| if Who::from(who) == FOE { over.spells.iter().map(|s| chip(s, painter, icons)).collect() } else { vec![] };
        let numbers = Numbers {
            gold: Whose::Own,
            damage: Whose::Own,
            me: Some(0),
            kept: None,
            colours: Colours::of(Some(0)),
            helpers: over.helpers,
            panels: &[],
            floor: over.floor,
            resource: &|_| Resource::default(),
            chips: Some(&chips),
        };
        // (the game counts nobody's mana, so there is no line for it, not even that it isn't known)
        let mut champions = r.champions(t);
        champions.iter_mut().for_each(|c| (c.mana, c.mana_max) = (Some(0), Some(0)));
        let eye = self.eye(camera);
        let desk = self.overlay(r, t, &eye, &champions, Sight::All, &numbers, over.painter, size, (&[], None), None, 0.)?;
        desk.draw(over.painter.ctx(), &mut self.places, t)?;
        Ok(more)
    }
    /// Where a place on the ground is in the picture.
    pub fn pixel(&self, camera: &Camera3, [x, z]: [f64; 2]) -> Option<[f64; 2]> {
        let [x, z] = [x as f32, z as f32];
        let p = self.renderer.project(&self.eye(camera), [x, self.renderer.ground(x, z), z])?;
        Some(p.map(|v| f64::from(v) / window().device_pixel_ratio()))
    }
    /// How much of the ground one pixel of the page is.
    pub fn pixel_wide(&self, camera: &Camera3) -> f64 {
        pixel_size(&self.eye(camera), f64::from(self.canvas.client_height()))
    }
    /// Who is under the pointer: of several the one whose middle is nearest to it.
    pub fn pointed(&self, camera: &Camera3, p: [f64; 2], all: impl Iterator<Item = Target>) -> Option<Who> {
        let eye = self.eye(camera);
        let view = self.renderer.view(&eye);
        let ratio = window().device_pixel_ratio();
        let unit = pixel_size(&eye, f64::from(self.canvas.client_height()));
        let one = |x: Target| {
            let [a, b] = x.at.map(|v| v as f32);
            let low = self.renderer.ground(a, b);
            let [foot, head] = [0., x.high as f32].map(|up| view.pixel([a, low + up, b].into()).map(|p| p.map(|v| f64::from(v) / ratio)));
            let away = ovr_train::pointer::from_line(p, foot?, head?);
            (away <= x.half / unit).then_some((away, x.id))
        };
        all.filter_map(one).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
}
