//! The same picture for the dodge trainer: a game that is only just happening, without bars and helpers.
use super::*;
use ovr_train::book::{book, teach, Shot};

/// How to draw it this time.
pub struct Live<'a> {
    /// What is played: drawn by these numbers.
    pub book: &'a [Shot],
    /// (player, slot) of spells whose way is not shown.
    pub bare: &'a [(u8, u8)],
    /// On the ground, besides what the game shows.
    pub shapes: Vec<Drawn>,
}
impl World {
    /// The skill shots there are, with this pack's numbers.
    pub fn book(&self) -> Vec<Shot> {
        book(&self.installed)
    }
    /// The patch of the pack's numbers: a round is played on it.
    pub fn patch(&self) -> &str {
        &self.installed.patch
    }
    /// The numbers of the skins there are of a champion with their chromas, the usual one first.
    pub fn skins(&self, champion: &str) -> Vec<u32> {
        let name = champion.to_lowercase();
        let mut all: Vec<u32> = self.index.champions.iter().filter(|c| c.0 == name).map(|c| c.1).chain(self.chromas_of(&name)).collect();
        all.sort_unstable();
        all.dedup();
        all
    }
    /// How what a champion shoots changes its speed, as it is drawn.
    pub fn gains(&self, champion: &str, p: &ovr_player::format::Projectile) -> Option<(f64, f64, f64)> {
        let a = &self.timings.of(&champion.to_lowercase())?.spell(&p.spell)?.area;
        let g = a.gains.filter(|g| g.0 != 0.)?;
        Some((a.speed?.into(), g.0.into(), g.1.into()))
    }
    /// Whether the team of `me` sees this place then.
    pub fn lit(&self, r: &Replay, me: u8, t: f64, at: [f64; 2]) -> bool {
        self.eyes.lit(r, &self.cover, player_team(me), t, at)
    }
    /// The numbers of the game's patch are still on their way.
    pub fn waits(&self) -> bool {
        self.patch.is_some()
    }
    /// Shots have no look of their own: only the pack has them.
    pub fn plain(&self) -> bool {
        self.pack.is_none()
    }
    /// True if there is more to come and the picture should be made again.
    pub fn draw_live(&mut self, r: &Replay, t: f64, camera: &Camera3, live: Live) -> bool {
        let more = self.tend(camera);
        let more = self.sparks.tend(&mut self.renderer, r, more, true) || more;
        // (nothing is dark; the brush opens around the wards, so that who walks into it is seen there)
        self.darken(r, t, Sight::All, Some(0));
        self.time_units(r, t);
        teach(&mut self.timings, live.book);
        let (renderer, own) = (&self.renderer, &self.own);
        // (the player is the first of blue)
        let colours = Colours::of(Some(0));
        let how = ovr_motion::Options {
            timings: &self.timings,
            index: &self.index,
            model: &|m| renderer.model(m).or_else(|| renderer.model(own.get(m)?.as_deref()?)),
            things: &self.things,
            ground: &|x, z| renderer.ground(x, z),
            view: None,
            follow: None,
            colours,
            bare: live.bare,
            lit: &|_, _| true,
        };
        let mut stage = ovr_motion::stage(r, t, &how);
        // (whoever plays knows of every turret how it stands: there is no dark here)
        ovr_motion::platings::broken(r, t, &|n| self.platings.health(r, &self.cover, None, n, t), &mut stage);
        let broke = |n: usize| self.platings.broke(r, &self.cover, None, n, t, ovr_motion::breaks::LONG);
        self.sparks.add(&self.renderer, r, t, &how, None, 0., &broke, &mut stage);
        self.show(r, stage, live.shapes, colours, camera, t);
        more || self.renderer.stats().waiting > 0
    }
    /// A real game as one of its players sees it, without bars and helpers.
    pub fn draw_as(&mut self, r: &Replay, t: f64, camera: &Camera3, me: u8, colours: Colours, shapes: Vec<Drawn>) -> bool {
        let more = self.tend(camera);
        let more = self.sparks.tend(&mut self.renderer, r, more, true) || more;
        let team = player_team(me);
        self.darken(r, t, Sight::Team(team), Some(me));
        self.time_units(r, t);
        let (renderer, own, eyes, cover) = (&self.renderer, &self.own, &self.eyes, &self.cover);
        let how = ovr_motion::Options {
            timings: &self.timings,
            index: &self.index,
            model: &|m| renderer.model(m).or_else(|| renderer.model(own.get(m)?.as_deref()?)),
            things: &self.things,
            ground: &|x, z| renderer.ground(x, z),
            view: Some(team),
            follow: None,
            colours,
            bare: &[],
            lit: &|t, at| eyes.lit(r, cover, team, t, at),
        };
        let mut stage = ovr_motion::stage(r, t, &how);
        self.sparks.add(&self.renderer, r, t, &how, Some(me), 0., &|_| vec![], &mut stage);
        self.show(r, stage, shapes, colours, camera, t);
        more || self.renderer.stats().waiting > 0
    }
    fn show(&mut self, r: &Replay, mut stage: Stage, shapes: Vec<Drawn>, colours: Colours, camera: &Camera3, t: f64) {
        stage.shapes.extend(shapes);
        self.sparks.clicks(&self.renderer, &std::mem::take(&mut self.clicked), t, &mut stage);
        if let Some(p) = &self.pack {
            want_actors(p, &stage, camera);
            want_things(p, &self.things, colours, camera);
        }
        self.stand_in(colours, r, t, &mut stage);
        let eye = self.eye(camera);
        self.renderer.draw(&stage, &eye);
        self.stage = stage;
        if std::mem::take(&mut self.fresh) {
            self.pack.iter().for_each(Pack::no_longer_idle);
        }
    }
    /// Every champion of the last picture could be drawn.
    pub fn all_there(&self) -> bool {
        self.stage.actors.iter().filter(|a| a.id < PLAYERS as u32).all(|a| self.renderer.has_model(&a.model))
    }
    /// Everything is lit, and the brush is closed until the next picture says where it is open.
    pub fn no_fog(&mut self) {
        self.renderer.set_vision(None, None, None);
        self.forget();
    }
    /// For a replay again: without the numbers that only the trainer has.
    pub fn as_before(&mut self) {
        self.timings = self.installed.clone();
        self.without_chromas();
        self.forget();
    }
}
