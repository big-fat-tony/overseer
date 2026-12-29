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

impl RiftMap {
    /// The middle of every brush; of one that is bent around its middle, the middle of its widest part at that height.
    pub fn brush_middles(&self) -> Vec<[f64; 2]> {
        let middle = |o: &Vec<Point>| {
            let n = o.len().max(1) as f64;
            let m = [0, 1].map(|k| o.iter().map(|p| f64::from(p[k])).sum::<f64>() / n);
            if inside(std::slice::from_ref(o), m[0] as f32, m[1] as f32) {
                return Some(m);
            }
            // where its edges cross that height, from left to right: it lies between each two
            let edges = o.iter().zip(o.iter().cycle().skip(1)).map(|(a, b)| (a.map(f64::from), b.map(f64::from)));
            let mut x: Vec<f64> = edges.filter(|(a, b)| (a[1] > m[1]) != (b[1] > m[1])).map(|(a, b)| a[0] + (m[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])).collect();
            x.sort_by(f64::total_cmp);
            let widest = x.as_chunks::<2>().0.iter().max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))?;
            Some([(widest[0] + widest[1]) / 2., m[1]])
        };
        self.brush.iter().filter_map(middle).collect()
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

/// The walls as squares, to ask often.
pub struct Floor {
    min: [f64; 2],
    size: [usize; 2],
    wall: Vec<bool>,
}
/// Units a square is wide.
const SQUARE: f64 = 20.;
impl Floor {
    pub fn new(m: &RiftMap) -> Floor {
        let min = m.min.map(f64::from);
        let size = [0, 1].map(|i| ((m.max[i] as f64 - min[i]) / SQUARE).ceil().max(0.) as usize);
        let mut rows = vec![vec![]; size[1]];
        for o in &m.walls {
            let Some(last) = o.last() else { continue };
            let mut a = last.map(f64::from);
            for b in o.iter().map(|b| b.map(f64::from)) {
                // the rows whose middle it crosses, and where: as in `inside`
                // (a corner on a row's very middle belongs to the edge above it only, there too)
                let row = |y: f64| ((y - min[1]) / SQUARE - 0.5).ceil().clamp(0., size[1] as f64) as usize;
                for (j, r) in rows.iter_mut().enumerate().take(row(a[1].max(b[1]))).skip(row(a[1].min(b[1]))) {
                    let y = min[1] + (j as f64 + 0.5) * SQUARE;
                    if (a[1] > y) != (b[1] > y) {
                        r.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                    }
                }
                a = b;
            }
        }
        let wall = |r: Vec<f64>| (0..size[0]).map(move |i| r.iter().filter(|x| **x > min[0] + (i as f64 + 0.5) * SQUARE).count() % 2 == 1).collect::<Vec<_>>();
        Floor { min, size, wall: rows.into_iter().flat_map(wall).collect() }
    }
    /// Is there a wall, or no map any more?
    pub fn wall(&self, p: [f64; 2]) -> bool {
        let [i, j] = [0, 1].map(|k| ((p[k] - self.min[k]) / SQUARE).floor());
        i < 0. || j < 0. || i >= self.size[0] as f64 || j >= self.size[1] as f64 || self.wall[j as usize * self.size[0] + i as usize]
    }
    /// No wall on the straight way from a to b. (`a` itself may lie in one: places are some units off.)
    pub fn open(&self, a: [f64; 2], b: [f64; 2]) -> bool {
        let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / SQUARE).ceil().max(1.);
        (1..=n as usize).all(|i| !self.wall([0, 1].map(|k| a[k] + (b[k] - a[k]) * i as f64 / n)))
    }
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
    fn a_bent_brush_has_a_middle_too() {
        let square = vec![[0, 0], [100, 0], [100, 100], [0, 100]];
        // (open to the right, its lower arm the longer one)
        let bent = vec![[0, 0], [400, 0], [400, 50], [60, 50], [60, 350], [200, 350], [200, 400], [0, 400]];
        let m = RiftMap { min: [0, 0], max: [500, 500], walls: vec![], brush: vec![square, bent.clone(), vec![]], water: vec![] };
        let at = m.brush_middles();
        assert_eq!(at, [[50., 50.], [30., 200.]]);
        assert!(inside(&[bent], 30., 200.));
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
    fn a_corner_on_the_middle_of_a_row() {
        // corners at 10, 50 and 90: the middles of the rows 0, 2 and 4, beside edges that go on up, turn back and lie flat
        let walls = vec![vec![[20, 10], [150, 50], [90, 90], [60, 50], [40, 90], [5, 50]], vec![[100, 10], [180, 10], [180, 30], [100, 50]]];
        let m = RiftMap { max: [200, 100], walls, ..RiftMap::default() };
        let f = Floor::new(&m);
        for (i, wall) in f.wall.iter().enumerate() {
            let [x, y] = [i % f.size[0], i / f.size[0]].map(|k| (k as f32 + 0.5) * SQUARE as f32);
            assert_eq!(*wall, inside(&m.walls, x, y), "at {x} {y}");
        }
        assert!(f.wall.contains(&true) && f.wall.contains(&false));
    }
    #[test]
    fn even_odd() {
        let walls = sample().walls;
        assert!(inside(&walls, 7000.0, 7000.0));
        assert!(!inside(&walls, 500.0, 300.0), "a hole");
        assert!(!inside(&walls, -50.0, 300.0));
        assert!(!inside(&[], 0.0, 0.0));
    }

    #[test]
    fn squares_are_as_the_outlines() {
        let m = sample();
        let f = Floor::new(&m);
        for (x, y) in (0..700).map(|i| (i as f64 * 21.3 + 9., (i * 37 % 700) as f64 * 21. + 9.)) {
            let middle = [0, 1].map(|k| f.min[k] + (([x, y][k] - f.min[k]) / SQUARE).floor() * SQUARE + SQUARE / 2.);
            assert_eq!(f.wall([x, y]), inside(&m.walls, middle[0] as f32, middle[1] as f32) || x > m.max[0] as f64 || y > m.max[1] as f64, "{x} {y}");
        }
        // (in the hole)
        assert!(f.open([450., 300.], [550., 300.]) && !f.open([500., 300.], [500., 7000.]));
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
