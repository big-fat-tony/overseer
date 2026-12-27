//! Summoner's Rift as shapes: walls, brush and water as closed outlines, and the small file they travel in.
//!
//! The outlines of one kind are filled together with the EVEN-ODD rule, so an outline inside another is a hole. Draw water
//! first, then brush, then walls: water runs a little way under the walls beside it, so that no gap shows between them.
//! Turrets, inhibitors and the nexus are not walls here: they fall, the viewer draws them itself.
//!
//! The file (`.ovmap`): `OVMP`, version (u16, little endian), then numbers as LEB128, signed ones zigzag: min x y, max x y,
//! then for walls, brush and water the count of outlines, and per outline the count of points and each point as the
//! difference from the point before it (from `min` for the first of a kind, across outlines after that).

/// Map units, 0,0 = the blue base's corner, y up (the game's z).
pub type Point = [i16; 2];

const MAGIC: &[u8; 4] = b"OVMP";
const VERSION: u16 = 1;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RiftMap {
    pub min: Point,
    pub max: Point,
    pub walls: Vec<Vec<Point>>,
    pub brush: Vec<Vec<Point>>,
    pub water: Vec<Vec<Point>>,
}

impl RiftMap {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend(VERSION.to_le_bytes());
        for v in [self.min, self.max].concat() {
            put(&mut out, zigzag(v as i32));
        }
        for kind in [&self.walls, &self.brush, &self.water] {
            put(&mut out, kind.len() as u32);
            let mut last = self.min;
            for outline in kind {
                put(&mut out, outline.len() as u32);
                for p in outline {
                    put(&mut out, zigzag(p[0] as i32 - last[0] as i32));
                    put(&mut out, zigzag(p[1] as i32 - last[1] as i32));
                    last = *p;
                }
            }
        }
        out
    }

    pub fn decode(b: &[u8]) -> Result<RiftMap, String> {
        let rest = b.strip_prefix(MAGIC).ok_or("not a map file")?;
        let (version, rest) = rest.split_first_chunk::<2>().ok_or("the map file ends early")?;
        let version = u16::from_le_bytes(*version);
        if version != VERSION {
            return Err(format!("map file version {version}, this reader knows {VERSION}"));
        }
        let mut r = Reader(rest);
        let (min, max) = (r.point([0, 0])?, r.point([0, 0])?);
        let (walls, brush, water) = (r.outlines(min)?, r.outlines(min)?, r.outlines(min)?);
        if !r.0.is_empty() {
            return Err(format!("{} bytes too many in the map file", r.0.len()));
        }
        Ok(RiftMap { min, max, walls, brush, water })
    }
}

/// Is the place inside these outlines, by the even-odd rule?
pub fn inside(outlines: &[Vec<Point>], x: f32, y: f32) -> bool {
    let mut odd = false;
    for o in outlines {
        let Some(last) = o.last() else { continue };
        let mut a = last.map(f32::from);
        for b in o {
            let b = b.map(f32::from);
            if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                odd = !odd;
            }
            a = b;
        }
    }
    odd
}

fn zigzag(v: i32) -> u32 {
    ((v << 1) ^ (v >> 31)) as u32
}

fn put(out: &mut Vec<u8>, mut v: u32) {
    while v >= 128 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn number(&mut self) -> Result<u32, String> {
        let mut v = 0u64;
        for shift in (0..35).step_by(7) {
            let (&b, rest) = self.0.split_first().ok_or("the map file ends early")?;
            self.0 = rest;
            v |= ((b & 127) as u64) << shift;
            if b < 128 {
                return u32::try_from(v).map_err(|_| "a number in the map file is too large".into());
            }
        }
        Err("a number in the map file is too long".into())
    }

    fn coordinate(&mut self, last: i16) -> Result<i16, String> {
        let z = self.number()?;
        let delta = (z >> 1) as i64 ^ -((z & 1) as i64);
        i16::try_from(last as i64 + delta).map_err(|_| "a point in the map file is out of range".into())
    }

    fn point(&mut self, last: Point) -> Result<Point, String> {
        Ok([self.coordinate(last[0])?, self.coordinate(last[1])?])
    }

    /// A count of things of at least `size` bytes each: more than the bytes left can hold is an error, not an allocation.
    fn count(&mut self, size: usize) -> Result<usize, String> {
        let n = self.number()? as usize;
        if n > self.0.len() / size {
            return Err("the map file ends early".into());
        }
        Ok(n)
    }

    fn outlines(&mut self, mut last: Point) -> Result<Vec<Vec<Point>>, String> {
        let mut out = vec![];
        for _ in 0..self.count(1)? {
            let n = self.count(2)?;
            let mut outline = Vec::with_capacity(n);
            for _ in 0..n {
                last = self.point(last)?;
                outline.push(last);
            }
            out.push(outline);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> RiftMap {
        RiftMap {
            min: [-1, -71],
            max: [14749, 14729],
            walls: vec![vec![[-1, -71], [14749, -71], [14749, 14729], [-1, 14729]], vec![[100, 100], [900, 120], [500, 800]]],
            brush: vec![vec![], vec![[i16::MIN, i16::MAX], [i16::MAX, i16::MIN], [0, 0]]],
            water: vec![],
        }
    }

    #[test]
    fn roundtrip() {
        for m in [sample(), RiftMap::default()] {
            assert_eq!(RiftMap::decode(&m.encode()), Ok(m));
        }
    }

    #[test]
    fn broken_bytes_never_panic() {
        let good = sample().encode();
        for n in 0..good.len() {
            assert!(RiftMap::decode(&good[..n]).is_err(), "cut at {n}");
        }
        assert!(RiftMap::decode(&[&good[..], &[0]].concat()).is_err());
        for i in 0..good.len() {
            for v in 0..=255 {
                let mut b = good.clone();
                b[i] = v;
                let _ = RiftMap::decode(&b);
            }
        }
        let mut seed = 1u32;
        for _ in 0..20_000 {
            let mut b = good[..6].to_vec();
            for _ in 0..40 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                b.push((seed >> 24) as u8);
            }
            let _ = RiftMap::decode(&b);
        }
        // counts far larger than the file
        let huge = [&good[..6], &[0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0x0f]].concat();
        assert!(RiftMap::decode(&huge).is_err());
    }

    #[test]
    fn even_odd() {
        let walls = sample().walls;
        assert!(inside(&walls, 7000.0, 7000.0));
        assert!(!inside(&walls, 500.0, 300.0), "a hole");
        assert!(!inside(&walls, -50.0, 300.0));
        assert!(!inside(&[], 0.0, 0.0));
    }

    /// The real map is not in the repo: `OVMAP=<map11.ovmap> cargo test -p ovr-map -- --ignored`
    #[test]
    #[ignore = "needs a map made from the game, in OVMAP"]
    fn known_places() {
        let m = RiftMap::decode(&std::fs::read(std::env::var("OVMAP").unwrap()).unwrap()).unwrap();
        for (x, y, wall) in [(7400.0, 7400.0, false), (11300.0, 2900.0, true), (12114.0, 2349.0, false), (20.0, 14600.0, true)] {
            assert_eq!(inside(&m.walls, x, y), wall, "{x} {y}");
        }
        assert!(inside(&m.water, 9866.0, 4414.0), "the dragon pit");
        assert!(!inside(&m.water, 7400.0, 7400.0), "mid lane");
    }
}
