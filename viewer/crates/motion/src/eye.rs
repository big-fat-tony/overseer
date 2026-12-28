//! Where the 3D picture is seen from: the game's own angle to begin with, free to pan, zoom and turn. (Here and not in the page, so that its tests
//! run without a browser.)
use ovr_scene::stage::Eye;

/// The game's camera.
pub const PITCH: f32 = 56.;
pub const FOV: f32 = 40.;
/// How far the game's camera is from what it looks at when zoomed out in full, and how near it may come.
pub const FAR: f32 = 2100.;
const NEAREST: f32 = 500.;
const FARTHEST: f32 = 24_000.;
const LOW: f32 = -500.;
const HIGH: f32 = 15_300.;
/// Taken by the automatic camera again, or given another way to go, it glides there in this many ms of the clock on the wall. From farther than
/// `NEAR` it jumps: between two places that share nothing there is nothing to follow.
const GLIDE_MS: f64 = 350.;
const NEAR: f32 = 3000.;
/// How far keys and the edge of the picture move it in a second, from the game's own distance.
const PUSH: f32 = 3200.;

#[derive(Clone, Debug)]
pub struct Camera3 {
    pub at: [f32; 2],
    pub distance: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub follow: Option<u8>,
    /// The mouse took the camera away from the one followed.
    pub free: bool,
    glide: Option<Glide>,
}
/// On the way from one view to another: what is still missing, and since when.
#[derive(Clone, Copy, Debug)]
struct Glide {
    off: [f32; 2],
    pitch: f32,
    yaw: f32,
    since: f64,
}
/// Where it stood before somebody asked for another view.
#[derive(Clone, Copy, Debug)]
pub struct Stood([f32; 2], f32, f32, bool);
impl Default for Camera3 {
    fn default() -> Self {
        Camera3 { at: [7400., 7400.], distance: FARTHEST, pitch: 89f32.to_radians(), yaw: 0., follow: None, free: false, glide: None }
    }
}
impl Camera3 {
    /// The game's angle and distance.
    pub fn as_in_game(&mut self) {
        (self.distance, self.pitch, self.yaw) = (FAR, PITCH.to_radians(), 0.);
    }
    pub fn whole_map(&mut self) {
        // (a little turned towards the viewer, so that it still looks like a landscape)
        *self = Camera3 { at: [7400., 7000.], distance: 20_500., pitch: 70f32.to_radians(), yaw: 0., follow: None, free: false, glide: None };
    }
    pub fn far_away(&self) -> bool {
        self.distance > 3. * FAR
    }
    pub fn follow(&mut self, who: u8) {
        if self.far_away() {
            self.as_in_game();
        }
        (self.follow, self.free) = (Some(who), false);
    }
    /// To the one followed again, from the game's side.
    pub fn back(&mut self) {
        (self.free, self.pitch, self.yaw) = (false, PITCH.to_radians(), 0.);
    }
    /// The hand has it from here on, where it stands.
    pub fn take(&mut self, now: f64) {
        Stood(self.at, self.pitch, self.yaw, _) = self.stands(now);
        (self.free, self.glide) = (true, None);
    }
    pub fn stands(&mut self, now: f64) -> Stood {
        let c = self.shown(now).0;
        Stood(c.at, c.pitch, c.yaw, c.far_away())
    }
    /// Now at the new view: it glides there from the old one, if that is near.
    pub fn glide_from(&mut self, was: Stood, now: f64) {
        let off = [was.0[0] - self.at[0], was.0[1] - self.at[1]];
        let far = off[0].hypot(off[1]);
        let turn = (was.2 - self.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        let same = far < 1. && turn == 0. && was.1 == self.pitch;
        self.glide = (!same && far < NEAR && !was.3 && !self.far_away()).then_some(Glide { off, pitch: was.1 - self.pitch, yaw: turn, since: now });
    }
    pub fn no_glide(&mut self) {
        self.glide = None;
    }
    /// The view to draw. True: it is still on its way.
    pub fn shown(&mut self, now: f64) -> (Camera3, bool) {
        let mut c = self.clone();
        let k = self.glide.map_or(1., |g| ((now - g.since) / GLIDE_MS).clamp(0., 1.)) as f32;
        let Some(g) = self.glide.filter(|_| k < 1.) else {
            self.glide = None;
            return (c, false);
        };
        let left = 1. - k * k * (3. - 2. * k);
        c.at = [c.at[0] + left * g.off[0], c.at[1] + left * g.off[1]];
        (c.pitch, c.yaw) = (c.pitch + left * g.pitch, c.yaw + left * g.yaw);
        (c, true)
    }
    /// Keys or the edge of the picture: `way` to the right and up on the screen, for `ms`. Taken before.
    pub fn push(&mut self, way: [f32; 2], ms: f64) {
        let long = way[0].hypot(way[1]).max(1.);
        let by = PUSH * self.distance / FAR * (ms / 1000.) as f32 / long;
        let (s, c) = self.yaw.sin_cos();
        self.look_at([self.at[0] + by * (way[0] * c + way[1] * s), self.at[1] + by * (way[1] * c - way[0] * s)]);
    }
    pub fn zoom(&mut self, by: f32) {
        self.distance = (self.distance / by).clamp(NEAREST, FARTHEST);
    }
    pub fn look_at(&mut self, at: [f32; 2]) {
        self.at = at.map(|v| v.clamp(LOW, HIGH));
    }
    /// The ground under the pointer goes with it. The camera, taken before, stays there; who is followed stays too, for everything around the
    /// picture.
    pub fn pull(&mut self, from: [f32; 2], to: [f32; 2]) {
        self.look_at([self.at[0] + from[0] - to[0], self.at[1] + from[1] - to[1]]);
    }
    /// Radians.
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw = (self.yaw + yaw).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + pitch).clamp(0.3, 1.55);
    }
    pub fn eye(&self, height: f32) -> Eye {
        Eye { at: [self.at[0], height, self.at[1]], pitch: self.pitch, yaw: self.yaw, distance: self.distance, fov: FOV.to_radians() }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glides_back_and_stops_at_a_hand() {
        let mut c = Camera3 { at: [5000., 5000.], ..Default::default() };
        c.as_in_game();
        c.follow(1);
        c.turn(-0.5, 0.);
        let was = c.stands(0.);
        c.back();
        c.look_at([6000., 5000.]);
        c.glide_from(was, 1000.);
        let at = |c: &mut Camera3, now: f64| c.shown(now).0;
        let (a, b, e) = (at(&mut c, 1000.), at(&mut c, 1175.), at(&mut c.clone(), 1350.));
        assert!(a.at == [5000., 5000.] && (a.yaw + 0.5).abs() < 1e-4 && b.at == [5500., 5000.] && e.at == [6000., 5000.] && e.yaw == 0., "{a:?} {b:?} {e:?}");
        let mut taken = c.clone();
        taken.take(1175.);
        assert_eq!(at(&mut taken, 1300.).at, b.at, "stays where the hand took it");
        c.look_at([9000., 9000.]);
        c.glide_from(was, 1000.);
        assert_eq!(at(&mut c, 1000.).at, [9000., 9000.], "too far to glide");
    }
    #[test]
    fn is_pushed_as_the_picture_lies() {
        let mut c = Camera3 { at: [5000., 5000.], ..Default::default() };
        c.as_in_game();
        c.push([1., 0.], 100.);
        assert!(c.at == [5320., 5000.]);
        c.turn(std::f32::consts::FRAC_PI_2, 0.);
        c.push([0., 1.], 100.);
        assert!((c.at[0] - 5640.).abs() < 1. && (c.at[1] - 5000.).abs() < 1., "{:?}", c.at);
    }
    #[test]
    fn follows_from_far_with_the_games_angle() {
        let mut c = Camera3::default();
        c.whole_map();
        c.follow(4);
        assert!(c.distance == FAR && c.follow == Some(4));
        c.zoom(2.);
        c.follow(5);
        assert_eq!(c.distance, FAR / 2., "a zoom the user chose stays");
        c.take(0.);
        c.pull([100., 0.], [0., 0.]);
        assert!(c.follow == Some(5) && c.free, "the mouse has it");
        c.turn(1., 0.2);
        c.back();
        assert!(!c.free && c.follow == Some(5) && (c.yaw, c.pitch) == (0., PITCH.to_radians()) && c.distance == FAR / 2.);
    }
}
