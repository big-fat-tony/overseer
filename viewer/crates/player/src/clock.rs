//! Game time while playing.
pub const SPEEDS: [f64; 7] = [0.25, 0.5, 1., 2., 4., 8., 16.];

#[derive(Clone, Debug)]
pub struct Clock {
    /// milliseconds of game time
    t: f64,
    end: f64,
    speed: f64,
    playing: bool,
}
impl Default for Clock {
    fn default() -> Self {
        Clock { t: 0., end: 0., speed: 1., playing: false }
    }
}
impl Clock {
    pub fn set_end(&mut self, end: f64) {
        self.end = end.max(0.);
        self.t = self.t.min(self.end);
    }
    pub fn t(&self) -> f64 {
        self.t
    }
    pub fn end(&self) -> f64 {
        self.end
    }
    pub fn playing(&self) -> bool {
        self.playing
    }
    pub fn speed(&self) -> f64 {
        self.speed
    }
    /// From the end it starts over.
    pub fn play(&mut self) {
        if self.t >= self.end {
            self.t = 0.;
        }
        self.playing = self.end > 0.;
    }
    pub fn pause(&mut self) {
        self.playing = false;
    }
    pub fn seek(&mut self, t: f64) {
        if t.is_finite() {
            self.t = t.clamp(0., self.end);
        }
    }
    /// Any speed from 0.1 to 32; others are ignored.
    pub fn set_speed(&mut self, s: f64) {
        if (0.1..=32.).contains(&s) {
            self.speed = s;
        }
    }
    /// The next faster or slower one of SPEEDS.
    pub fn shift_speed(&mut self, faster: bool) {
        let s = if faster { SPEEDS.iter().find(|s| **s > self.speed + 1e-9) } else { SPEEDS.iter().rev().find(|s| **s < self.speed - 1e-9) };
        self.speed = *s.unwrap_or(&self.speed);
    }
    /// `real` milliseconds went by; time stops at `loaded`, what has arrived of the game. True if it waits for more.
    pub fn tick(&mut self, real: f64, loaded: f64) -> bool {
        if !self.playing || real <= 0. {
            return false;
        }
        // (a tab in the background gets no frames: the game must not run away meanwhile)
        let want = self.t + real.min(250.) * self.speed;
        let wall = loaded.min(self.end).max(self.t);
        self.t = want.min(wall);
        if self.t >= self.end {
            self.playing = false;
        }
        want > wall && wall < self.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn clock() -> Clock {
        let mut c = Clock::default();
        c.set_end(10_000.);
        c
    }
    #[test]
    fn plays_and_stops() {
        let mut c = clock();
        assert!(!c.tick(100., 1e9) && c.t() == 0.);
        c.play();
        c.set_speed(2.);
        assert!(!c.tick(100., 1e9) && c.t() == 200.);
        c.seek(9_950.);
        c.tick(100., 1e9);
        assert!(c.t() == 10_000. && !c.playing());
        c.play();
        assert!(c.t() == 0. && c.playing());
        c.tick(60_000., 1e9);
        assert_eq!(c.t(), 500., "a long gap between frames counts as a short one");
    }
    #[test]
    fn waits_for_the_download() {
        let mut c = clock();
        c.play();
        assert!(c.tick(200., 50.) && c.t() == 50. && c.playing());
        assert!(!c.tick(200., 1e9) && c.t() == 250.);
        // sought past what is there: stays there and waits
        c.seek(8_000.);
        assert!(c.tick(200., 1_000.) && c.t() == 8_000.);
    }
    #[test]
    fn seeks_and_speeds_stay_in_range() {
        let mut c = clock();
        c.seek(-5.);
        assert_eq!(c.t(), 0.);
        c.seek(1e9);
        assert_eq!(c.t(), 10_000.);
        c.seek(f64::NAN);
        assert_eq!(c.t(), 10_000.);
        c.set_speed(0.);
        assert_eq!(c.speed(), 1.);
        for _ in 0..20 {
            c.shift_speed(true)
        }
        assert_eq!(c.speed(), 16.);
        c.set_speed(3.);
        c.shift_speed(false);
        assert_eq!(c.speed(), 2.);
    }
}
