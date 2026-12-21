//! League's camera as a tilted pinhole over the ground plane (tools/vision/src/camera.py).
//!
//! Ground coords (game units) are relative to the ground point under the screen centre: x to the
//! right, z "north". With pitch theta, focal length f (px) and distance D (units):
//! u = cx + f x / (D + z cos th), v = cy - f z sin th / (D + z cos th).

use std::path::Path;

use anyhow::{Context, Result};

#[derive(Clone, Debug)]
pub struct Camera {
    pub cx: f64,
    pub cy: f64,
    pub th: f64,
    pub f: f64,
    pub k: f64,
    pub d: f64,
    /// where a champion stands relative to its box (1440p px)
    pub feet_offset_1440p: (f64, f64),
    /// how much bigger than the attack range the game draws the range ring
    pub ring_radius_extra: f64,
    /// the ring in ground units is (range + extra) * ring_scale: the game's indicator was fitted at
    /// one px/unit (k_px_per_unit_1440p), ground positions at another (ground_k_px_per_unit_1440p,
    /// fitted to replay positions); the scale keeps the ring where the game draws it
    pub ring_scale: f64,
}

impl Camera {
    pub fn new(w: f64, h: f64, k_1440: f64, pitch_deg: f64, vfov_deg: f64) -> Self {
        let s = h / 1440.0;
        let f = (h / 2.0) / (vfov_deg.to_radians() / 2.0).tan();
        let k = k_1440 * s;
        Self {
            cx: w / 2.0,
            cy: h / 2.0,
            th: pitch_deg.to_radians(),
            f,
            k,
            d: f / k,
            feet_offset_1440p: (0.0, -30.0),
            ring_radius_extra: 0.0,
            ring_scale: 1.0,
        }
    }

    /// `Camera.load(path, w, h)`: the calibration file (camera_calib.json) for a w x h frame.
    pub fn load(path: &Path, w: f64, h: f64) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let p: serde_json::Value = serde_json::from_str(&text)?;
        let num =
            |k: &str| -> Result<f64> { p[k].as_f64().with_context(|| format!("camera: no {k}")) };
        let k_ring = num("k_px_per_unit_1440p")?;
        let k = p["ground_k_px_per_unit_1440p"].as_f64().unwrap_or(k_ring);
        let mut cam = Self::new(w, h, k, num("pitch_deg")?, num("vfov_deg")?);
        cam.ring_scale = k_ring / k;
        if let Some(a) = p["feet_offset_1440p"].as_array() {
            cam.feet_offset_1440p = (a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(-30.0));
        }
        if let Some(r) = p["ring_radius_extra"].as_f64() {
            cam.ring_radius_extra = r;
        }
        Ok(cam)
    }

    pub fn to_screen(&self, x: f64, z: f64) -> (f64, f64) {
        let den = self.d + z * self.th.cos();
        (
            self.cx + self.f * x / den,
            self.cy - self.f * z * self.th.sin() / den,
        )
    }

    pub fn to_ground(&self, u: f64, v: f64) -> (f64, f64) {
        let a = (u - self.cx) / self.f;
        let b = -(v - self.cy) / self.f;
        let z = b * self.d / (self.th.sin() - b * self.th.cos());
        let x = a * (self.d + z * self.th.cos());
        (x, z)
    }

    /// Screen polyline of a ground circle of radius r around screen point (u, v), as int32 points
    /// (numpy's astype(int32): truncated toward zero).
    pub fn circle(&self, u: f64, v: f64, r: f64, n: usize) -> Vec<(i32, i32)> {
        let (gx, gz) = self.to_ground(u, v);
        (0..n)
            .map(|i| {
                // np.linspace(0, 2 pi, n, endpoint=False)
                let t = i as f64 * (2.0 * std::f64::consts::PI / n as f64);
                let (su, sv) = self.to_screen(gx + r * t.cos(), gz + r * t.sin());
                (su as i32, sv as i32)
            })
            .collect()
    }

    /// Ground-contact screen point of a champion's box (x0, y0, x1, y1). The box is float32 (as
    /// the detector's numpy array is), so the sums stay float32 as numpy 2 keeps them.
    pub fn feet(&self, b: &[f32; 4]) -> (f32, f32) {
        let s = 2.0 * self.cy / 1440.0;
        (
            (b[0] + b[2]) / 2.0 + (self.feet_offset_1440p.0 * s) as f32,
            b[3] + (self.feet_offset_1440p.1 * s) as f32,
        )
    }

    /// Radius (units) of the ring the game draws for this attack range.
    pub fn ring_radius(&self, attack_range: f64) -> f64 {
        (attack_range + self.ring_radius_extra) * self.ring_scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_and_screen_round_trip() {
        let cam = Camera::new(1920.0, 1080.0, 0.93, 55.0, 35.0);
        let (x, z) = cam.to_ground(700.0, 300.0);
        let (u, v) = cam.to_screen(x, z);
        assert!((u - 700.0).abs() < 1e-9 && (v - 300.0).abs() < 1e-9);
        assert_eq!(cam.to_ground(960.0, 540.0), (0.0, 0.0));
    }

    #[test]
    fn the_calibration_file_loads() {
        let p =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/vision/camera_calib.json");
        let cam = Camera::load(&p, 1920.0, 1080.0).unwrap();
        // ground at the replay-fitted px/unit, rings as the game's indicator was fitted
        let k_ring = 0.8713 * 1080.0 / 1440.0;
        assert!((cam.ring_radius(600.0) * cam.k - 665.0 * k_ring).abs() < 1e-6);
        assert_eq!(cam.feet_offset_1440p, (-10.5, -30.2));
    }
}
