//! Which part of the map is on screen.

/// The playable square of Summoner's Rift, as Data Dragon's map picture has it.
pub const MIN: f64 = -120.;
pub const MAX: f64 = 14_870.;
const CLOSEST: f64 = 1.2;

#[derive(Clone, Debug)]
pub struct Camera {
    /// map units in the middle of the screen
    x: f64,
    y: f64,
    /// pixels per map unit
    scale: f64,
    /// screen in pixels
    w: f64,
    h: f64,
    pub follow: Option<u8>,
}
impl Default for Camera {
    fn default() -> Self {
        let m = (MIN + MAX) / 2.;
        Camera { x: m, y: m, scale: 0.05, w: 1., h: 1., follow: None }
    }
}
impl Camera {
    pub fn scale(&self) -> f64 {
        self.scale
    }
    pub fn middle(&self) -> [f64; 2] {
        [self.x, self.y]
    }
    /// The scale that shows the whole map.
    fn whole(&self) -> f64 {
        self.w.min(self.h) / (MAX - MIN)
    }
    /// The whole map stays whole when the window changes; a closer look keeps its scale.
    pub fn resize(&mut self, w: f64, h: f64) {
        let was_whole = self.scale <= self.whole() * 1.001 || self.w <= 1.;
        (self.w, self.h) = (w.max(1.), h.max(1.));
        if was_whole {
            self.scale = self.whole();
        }
        self.hold();
    }
    pub fn show_all(&mut self) {
        self.follow = None;
        self.scale = self.whole();
        self.hold();
    }
    pub fn to_screen(&self, p: [f64; 2]) -> [f64; 2] {
        [(p[0] - self.x) * self.scale + self.w / 2., self.h / 2. - (p[1] - self.y) * self.scale]
    }
    pub fn to_map(&self, s: [f64; 2]) -> [f64; 2] {
        [(s[0] - self.w / 2.) / self.scale + self.x, (self.h / 2. - s[1]) / self.scale + self.y]
    }
    /// The place under the pointer stays there. While following, it zooms on the one followed.
    pub fn zoom(&mut self, by: f64, at: [f64; 2]) {
        let p = self.to_map(at);
        self.scale = (self.scale * by).clamp(self.whole(), CLOSEST);
        if self.follow.is_none() {
            let q = self.to_map(at);
            self.x += p[0] - q[0];
            self.y += p[1] - q[1];
        }
        self.hold();
    }
    /// Dragged by the user: that ends following.
    pub fn drag(&mut self, dx: f64, dy: f64) {
        self.follow = None;
        self.x -= dx / self.scale;
        self.y += dy / self.scale;
        self.hold();
    }
    pub fn look_at(&mut self, p: [f64; 2]) {
        [self.x, self.y] = p;
        self.hold();
    }
    /// So that `units` of the map fit across the shorter side.
    pub fn show_width(&mut self, units: f64) {
        self.scale = (self.w.min(self.h) / units.max(1.)).clamp(self.whole(), CLOSEST);
        self.hold();
    }
    /// The map never leaves the screen: where it is smaller than the screen it is in the middle.
    fn hold(&mut self) {
        let keep = |v: f64, size: f64| {
            let half = size / self.scale / 2.;
            if 2. * half >= MAX - MIN {
                (MIN + MAX) / 2.
            } else {
                v.clamp(MIN + half, MAX - half)
            }
        };
        (self.x, self.y) = (keep(self.x, self.w), keep(self.y, self.h));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
    }
    #[test]
    fn whole_map_and_back() {
        let mut c = Camera::default();
        c.resize(1000., 600.);
        assert!(near(c.to_screen([MIN, MIN]), [200., 600.]) && near(c.to_screen([MAX, MAX]), [800., 0.]));
        assert!(near(c.to_map(c.to_screen([1234., 9876.])), [1234., 9876.]));
        c.resize(600., 900.);
        assert!(near(c.to_screen([MIN, MAX]), [0., 150.]), "still whole after a resize");
    }
    #[test]
    fn zoom_keeps_the_place_under_the_pointer() {
        let mut c = Camera::default();
        c.resize(800., 800.);
        let p = c.to_map([500., 300.]);
        c.zoom(4., [500., 300.]);
        assert!(near(c.to_map([500., 300.]), p));
        c.zoom(1e-9, [0., 0.]);
        assert!(near(c.to_screen([MIN, MIN]), [0., 800.]), "never smaller than the whole map, and in place again");
        c.zoom(1e9, [0., 0.]);
        assert_eq!(c.scale(), CLOSEST);
    }
    #[test]
    fn drag_ends_following() {
        let mut c = Camera::default();
        c.resize(800., 800.);
        c.show_width(3000.);
        c.follow = Some(3);
        let p = c.to_map([400., 400.]);
        c.drag(10., -20.);
        assert!(c.follow.is_none() && near(c.to_map([410., 380.]), p));
    }
}
