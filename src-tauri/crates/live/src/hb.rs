//! Champion health-bar colours (tools/vision/src/hb.py, the part live.py uses: `bar_team`) and the
//! Caitlyn / Thresh colour cue (tools/vision/src/ident.py `enemy_score`).

use super::image::{median_u8, Image};

pub const REF_H: f64 = 1440.0;

/// Team of a champion: the player (yellow bar), an ally (blue) or an enemy (red).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Team {
    Me,
    Ally,
    Enemy,
}

impl Team {
    /// the word the overlay format uses
    pub fn as_str(self) -> &'static str {
        match self {
            Team::Me => "self",
            Team::Ally => "ally",
            Team::Enemy => "enemy",
        }
    }

    /// the detector's class order (self, ally, enemy)
    pub fn from_class(c: usize) -> Team {
        match c {
            0 => Team::Me,
            1 => Team::Ally,
            _ => Team::Enemy,
        }
    }
}

impl serde::Serialize for Team {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

type Range = ([u8; 3], [u8; 3]);

/// Fill colours (HSV ranges) per team, in hb.py's order (self, ally, enemy).
pub const COLOURS: [(Team, &[Range]); 3] = [
    (Team::Me, &[([18, 110, 150], [34, 255, 255])]),
    (Team::Ally, &[([96, 110, 130], [112, 255, 255])]),
    (
        Team::Enemy,
        &[
            ([0, 120, 110], [7, 255, 255]),
            ([172, 120, 110], [180, 255, 255]),
        ],
    ),
];

fn count_in(hsv: &Image, ranges: &[Range]) -> usize {
    hsv.data
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|p| {
            ranges
                .iter()
                .any(|(lo, hi)| (0..3).all(|k| p[k] >= lo[k] && p[k] <= hi[k]))
        })
        .count()
}

/// Python's `int(x)`: truncation toward zero.
#[inline]
fn int(x: f64) -> i64 {
    x as i64
}

/// Re-reads the team from the health-bar colour at the top of a detector box (frame px, x0 y0 x1 y1).
pub fn bar_team(frame: &Image, b: &[f32; 4], default: Team) -> Team {
    let (h, w) = (frame.h, frame.w);
    let s = h as f64 / REF_H;
    let (x0, y0, x1) = (b[0] as i64, b[1] as i64, b[2] as i64);
    let band = frame.crop(
        0.max(x0 + int(28.0 * s)),
        0.max(y0 + int(5.0 * s)),
        (w as i64).min(x1),
        0.max(y0 + int(20.0 * s)),
    );
    if band.is_empty() {
        return default;
    }
    let hsv = band.hsv();
    let mut best = (Team::Me, 0usize);
    for (i, (team, ranges)) in COLOURS.iter().enumerate() {
        let n = count_in(&hsv, ranges);
        if i == 0 || n > best.1 {
            best = (*team, n);
        }
    }
    // blue also matches the mana bar just below the fill, so overriding to ally needs more pixels
    let need = if best.0 == Team::Ally { 300.0 } else { 40.0 } * s * s;
    if best.1 as f64 >= need {
        return best.0;
    }
    // near-empty bar: the level box keeps a dark team tint
    let lb = frame.crop(
        0.max(x0 + int(3.0 * s)),
        0.max(y0 + int(2.0 * s)),
        0.max(x0 + int(26.0 * s)),
        0.max(y0 + int(30.0 * s)),
    );
    if lb.is_empty() {
        return default;
    }
    let mut hues: Vec<u8> = lb
        .hsv()
        .data
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|p| p[1] > 90 && p[2] > 25 && p[2] < 150)
        .map(|p| p[0])
        .collect();
    if (hues.len() as f64) < 60.0 * s * s {
        return default;
    }
    let hue = median_u8(&mut hues);
    if (12.0..=35.0).contains(&hue) {
        Team::Me
    } else if hue <= 8.0 || hue >= 165.0 {
        Team::Enemy
    } else if (95.0..=125.0).contains(&hue) {
        Team::Ally
    } else {
        default
    }
}

/// ident.py `enemy_score` on a crop: > 0 Thresh-like (green / gold robe), < 0 Caitlyn-like (purple).
pub fn enemy_score(crop: &Image) -> f64 {
    let hsv = crop.hsv();
    let n = (crop.w * crop.h) as f64;
    let (mut g, mut p, mut gold) = (0usize, 0usize, 0usize);
    for px in hsv.data.as_chunks::<3>().0 {
        let (h, s, v) = (px[0], px[1], px[2]);
        if !(s > 80 && v > 60) {
            continue;
        }
        if (35..=85).contains(&h) {
            g += 1;
        }
        if (120..=160).contains(&h) {
            p += 1;
        }
        if (15..=34).contains(&h) {
            gold += 1;
        }
    }
    (g as f64 / n + 0.5 * (gold as f64 / n)) - 1.5 * (p as f64 / n)
}

/// live.py's crop for `enemy_score`: the box below the health bar. None when empty.
pub fn enemy_crop(frame: &Image, b: &[f32; 4]) -> Option<Image> {
    let s = frame.h as f64 / REF_H;
    let (x0, y0, x1, y1) = (b[0] as i64, b[1] as i64, b[2] as i64, b[3] as i64);
    let crop = frame.crop(0.max(x0), 0.max(y0 + int(40.0 * s)), x1, y1);
    (!crop.is_empty()).then_some(crop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar_frame(bgr: [u8; 3]) -> Image {
        let mut f = Image::filled(1920, 1080, 3, 20);
        // a box at (500, 300); its bar band is rows 303..315, columns 521..
        for y in 303..315 {
            for x in 521..640 {
                let i = (y * 1920 + x) * 3;
                f.data[i..i + 3].copy_from_slice(&bgr);
            }
        }
        f
    }

    #[test]
    fn the_bar_colour_sets_the_team() {
        let b = [500.0, 300.0, 640.0, 480.0];
        assert_eq!(
            bar_team(&bar_frame([40, 200, 230]), &b, Team::Enemy),
            Team::Me
        );
        assert_eq!(
            bar_team(&bar_frame([30, 30, 220]), &b, Team::Me),
            Team::Enemy
        );
        assert_eq!(
            bar_team(&Image::filled(1920, 1080, 3, 20), &b, Team::Ally),
            Team::Ally
        );
    }

    #[test]
    fn green_is_thresh_purple_is_caitlyn() {
        assert!(enemy_score(&Image::from_vec(1, 1, 3, vec![40, 200, 40])) > 0.0);
        assert!(enemy_score(&Image::from_vec(1, 1, 3, vec![200, 40, 140])) < 0.0);
    }
}
