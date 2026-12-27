//! Where the 3D picture is seen from: the game's own angle to begin with, free to pan, zoom and turn.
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

#[derive(Clone, Debug)]
pub struct Camera3 {
    pub at: [f32; 2],
    pub distance: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub follow: Option<u8>,
}
impl Default for Camera3 {
    fn default() -> Self {
        Camera3 { at: [7400., 7400.], distance: FARTHEST, pitch: 89f32.to_radians(), yaw: 0., follow: None }
    }
}
impl Camera3 {
    /// The game's angle and distance.
    pub fn as_in_game(&mut self) {
        (self.distance, self.pitch, self.yaw) = (FAR, PITCH.to_radians(), 0.);
    }
    pub fn whole_map(&mut self) {
        // (a little turned towards the viewer, so that it still looks like a landscape)
        *self = Camera3 { at: [7400., 7000.], distance: 20_500., pitch: 70f32.to_radians(), yaw: 0., follow: None };
    }
    pub fn far_away(&self) -> bool {
        self.distance > 3. * FAR
    }
    pub fn follow(&mut self, who: u8) {
        if self.far_away() {
            self.as_in_game();
        }
        self.follow = Some(who);
    }
    pub fn zoom(&mut self, by: f32) {
        self.distance = (self.distance / by).clamp(NEAREST, FARTHEST);
    }
    pub fn look_at(&mut self, at: [f32; 2]) {
        self.at = at.map(|v| v.clamp(LOW, HIGH));
    }
    /// The ground under the pointer goes with it. Ends following.
    pub fn pull(&mut self, from: [f32; 2], to: [f32; 2]) {
        self.follow = None;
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
    fn follows_from_far_with_the_games_angle() {
        let mut c = Camera3::default();
        c.whole_map();
        c.follow(4);
        assert!(c.distance == FAR && c.follow == Some(4));
        c.zoom(2.);
        c.follow(5);
        assert_eq!(c.distance, FAR / 2., "a zoom the user chose stays");
        c.pull([100., 0.], [0., 0.]);
        assert_eq!(c.follow, None);
    }
}
