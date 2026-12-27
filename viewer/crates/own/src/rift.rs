//! The map, in our own low-poly look: flat faces with their light in their colours, walls as rock with trees on top. Its layout comes from
//! `open.rs`; lanes, river and bases are drawn by hand along the diagonals of the map.
mod open;

use open::OPEN;
use ovr_map::RiftMap;
use ovr_scene::{Ground, Light, Material, Piece, Terrain, TERRAIN_STRIDE};

type P2 = [f32; 2];
type P3 = [f32; 3];

/// Middle of the map: both bases and the river lie around it.
const MID: f32 = 7400.;
/// The picture goes on this far beyond the open ground, so that nobody sees the end of the world.
const LOW: f32 = -1500.;
const CELL: f32 = 100.;
const SIDE: usize = 179;
/// The ground is drawn in this many tiles on a side, those out of the picture are left out.
const TILES: usize = 6;
/// Height of a wall's edge.
const WALL: f32 = 130.;
/// Towards the light, and how much of a face's colour it leaves in the shade.
const SUN: P3 = [-0.42, 0.78, -0.46];
const SHADE: f32 = 0.62;

const LANES: [&[P2]; 3] = [
    &[[1300., 1700.], [1300., 10600.], [1900., 12300.], [2900., 13200.], [4400., 13550.], [13100., 13550.]],
    &[[1700., 1700.], [13100., 13100.]],
    &[[1700., 1300.], [10400., 1300.], [12300., 1900.], [13150., 2900.], [13550., 4400.], [13550., 13100.]],
];
const RIVER: &[P2] = &[[2300., 12500.], [3500., 11150.], [4600., 10250.], [5700., 9000.], [6600., 8300.], [MID, MID], [8200., 6500.], [9100., 5800.], [10200., 4550.], [11300., 3650.], [12500., 2300.]];
/// Where the great monsters live, beside the river.
const PITS: [P2; 2] = [[4950., 10450.], [9850., 4400.]];

const GRASS: P3 = [0.33, 0.47, 0.25];
const PATH: P3 = [0.60, 0.52, 0.37];
const WATER: P3 = [0.20, 0.47, 0.52];
const BANK: P3 = [0.47, 0.49, 0.36];
const STONE: P3 = [0.50, 0.51, 0.54];
const BLUE: P3 = [0.34, 0.46, 0.64];
const RED: P3 = [0.63, 0.38, 0.36];
const ROCK: P3 = [0.36, 0.35, 0.37];
const MOSS: P3 = [0.20, 0.32, 0.21];
const TRUNK: P3 = [0.31, 0.23, 0.18];
const LEAVES: [P3; 3] = [[0.17, 0.36, 0.23], [0.22, 0.42, 0.25], [0.29, 0.45, 0.22]];

/// The walls and the river for the small map.
pub fn map() -> RiftMap {
    let (low, high) = (-60, 14860);
    let mut walls = vec![vec![[low, low], [high, low], [high, high], [low, high]]];
    walls.extend(OPEN.iter().map(|o| o.to_vec()));
    // the river as one band, wider at the pits
    let wide = |p: &P2| if PITS.iter().any(|c| (p[0] - c[0]).hypot(p[1] - c[1]) < 900.) { 480. } else { 340. };
    let side = |k: f32| -> Vec<[i16; 2]> { RIVER.iter().map(|p| [(p[0] + k * wide(p)) as i16, (p[1] + k * wide(p)) as i16]).collect() };
    let water = side(1.).into_iter().chain(side(-1.).into_iter().rev()).collect();
    RiftMap { min: [low, low], max: [high, high], walls, brush: vec![], water: vec![water] }
}

pub fn terrain() -> Terrain {
    let edge = Edge::new();
    let mut m = Mesh { tiles: vec![vec![]; TILES * TILES] };
    let grid: Vec<Corner> = (0..SIDE * SIDE).map(|i| Corner::new(i % SIDE, i / SIDE, &edge)).collect();
    for j in 0..SIDE - 1 {
        for i in 0..SIDE - 1 {
            let c = [(i, j), (i, j + 1), (i + 1, j + 1), (i + 1, j)].map(|(i, j)| grid[j * SIDE + i]);
            // the diagonal goes the other way in every second square, so that no direction shows
            let two = if (i + j) % 2 == 0 { [[c[0], c[1], c[2]], [c[0], c[2], c[3]]] } else { [[c[0], c[1], c[3]], [c[1], c[2], c[3]]] };
            two.into_iter().for_each(|t| m.split(t));
        }
    }
    trees(&edge, &mut m);
    m.beyond();
    let mut t = Terrain {
        look: "own".into(),
        materials: vec![Material::default()],
        light: Light {
            sun: [0.62, 0.58, 0.5],
            direction: SUN.map(|x| -x),
            sky: [0.62, 0.68, 0.78],
            horizon: [0.5, 0.5, 0.55],
            below: [0.32, 0.32, 0.34],
            ..Default::default()
        },
        ..Default::default()
    };
    for faces in m.tiles.iter().filter(|f| !f.is_empty()) {
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        let first = (t.vertices.len() / TERRAIN_STRIDE) as u32;
        for (p, n, c) in faces {
            for p in p {
                (0..3).for_each(|k| (low[k], high[k]) = (low[k].min(p[k]), high[k].max(p[k])));
                p.iter().for_each(|x| t.vertices.extend(x.to_le_bytes()));
                t.vertices.extend(n.map(|x| (x * 127.) as i8 as u8));
                t.vertices.extend([0]);
                t.vertices.extend(c.map(|x| (x.clamp(0., 1.) * 255.) as u8));
                t.vertices.extend([0; 9]);
            }
        }
        t.pieces.push(Piece { material: 0, baked: None, first, count: faces.len() as u32 * 3, low, high, layers: u8::MAX });
    }
    let corners = (t.vertices.len() / TERRAIN_STRIDE) as u32;
    t.indices = (0..corners).flat_map(u32::to_le_bytes).collect();
    // to stand on and to see over: the open ground everywhere, whoever leaps over a wall flies as high as before
    t.ground = Ground {
        low: [LOW; 2],
        cell: CELL,
        width: SIDE as u32,
        height: SIDE as u32,
        heights: (0..SIDE * SIDE).map(|i| floor([LOW + (i % SIDE) as f32 * CELL, LOW + (i / SIDE) as f32 * CELL])).collect(),
        cells: (0..SIDE * SIDE).map(|i| edge.at([LOW + ((i % SIDE) as f32 + 0.5) * CELL, LOW + ((i / SIDE) as f32 + 0.5) * CELL]).is_sign_positive() as u8).collect(),
    };
    t
}

/// How far a place is from the edge of the nearest wall: above 0 in the wall, below on open ground.
struct Edge(Vec<(P2, P2)>);
impl Edge {
    fn new() -> Edge {
        let line = |o: &&[[i16; 2]]| (0..o.len()).map(|i| (o[i].map(f32::from), o[(i + 1) % o.len()].map(f32::from))).collect::<Vec<_>>();
        Edge(OPEN.iter().flat_map(line).collect())
    }
    fn at(&self, p: P2) -> f32 {
        let (mut odd, mut near) = (false, f32::MAX);
        for (a, b) in &self.0 {
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                odd = !odd;
            }
            near = near.min(beside(p, *a, *b));
        }
        if odd { -near } else { near }
    }
}
/// Units from a place to a stretch from a to b.
fn beside(p: P2, a: P2, b: P2) -> f32 {
    let (d, e) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let k = ((d[0] * e[0] + d[1] * e[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-3)).clamp(0., 1.);
    (e[0] - d[0] * k).hypot(e[1] - d[1] * k)
}
/// From the middle of the river, whose banks come and go; its pits belong to it.
fn stream(p: P2) -> f32 {
    let pit = PITS.iter().map(|c| (p[0] - c[0]).hypot(p[1] - c[1]) - 130.).fold(f32::MAX, f32::min);
    (along(p, RIVER) + 90. * ((p[0] - p[1]) * 0.0031).sin() + 45. * ((p[0] - p[1]) * 0.0083 + 1.).sin()).min(pit)
}
fn along(p: P2, way: &[P2]) -> f32 {
    way.windows(2).map(|w| beside(p, w[0], w[1])).fold(f32::MAX, f32::min)
}
/// The same number 0-1 for the same place.
fn chance(x: i32, y: i32, which: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ which.wrapping_mul(0xc2b2_ae3d);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}
/// Slow hills and hollows, -1 to 1.
fn rolling(p: P2) -> f32 {
    ((p[0] * 0.0021).sin() + (p[1] * 0.0027 + 1.3).sin() + ((p[0] + p[1]) * 0.0013).cos()) / 3.
}
fn ease(a: f32, b: f32, x: f32) -> f32 {
    let k = ((x - a) / (b - a)).clamp(0., 1.);
    k * k * (3. - 2. * k)
}
fn mix(a: P3, b: P3, k: f32) -> P3 {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}
/// Height of the open ground: the river lies lower, the bases a step higher.
fn floor(p: P2) -> f32 {
    let river = 1. - ease(380., 720., stream(p));
    let base = 1. - ease(3500., 3800., home(p));
    base * 45. - river * 45. + rolling(p) * 10. * (1. - base)
}
/// How far from the nearer base.
fn home(p: P2) -> f32 {
    let d = |c: f32| (p[0] - c).hypot(p[1] - c);
    d(1200.).min(d(13600.))
}
fn paint(p: P2) -> P3 {
    let lane = LANES.iter().map(|l| along(p, l)).fold(f32::MAX, f32::min);
    let river = stream(p);
    let mut c = mix(GRASS, [0.27, 0.42, 0.24], rolling([p[0] * 3., p[1] * 3.]) * 0.5 + 0.5);
    c = mix(c, PATH, 1. - ease(260., 520., lane));
    c = mix(c, BANK, 1. - ease(560., 760., river));
    c = mix(c, WATER, 1. - ease(430., 560., river));
    let team = if p[0] + p[1] < 2. * MID { BLUE } else { RED };
    c = mix(c, mix(STONE, team, 0.35), 1. - ease(3300., 3900., home(p)));
    mix(c, team, 1. - ease(450., 700., home(p)))
}

/// A corner of the ground's net, a bit off its square so that no rows show.
#[derive(Clone, Copy)]
struct Corner {
    at: P2,
    edge: f32,
}
impl Corner {
    fn new(i: usize, j: usize, edge: &Edge) -> Corner {
        let off = |w: u32| (chance(i as i32, j as i32, w) - 0.5) * CELL * 0.5;
        let at = [LOW + i as f32 * CELL + off(1), LOW + j as f32 * CELL + off(2)];
        Corner { at, edge: edge.at(at) }
    }
    fn floor(&self) -> P3 {
        [self.at[0], floor(self.at), self.at[1]]
    }
    fn top(&self) -> P3 {
        let [x, z] = self.at;
        let rough = chance(x as i32, z as i32, 3) * 60. * ease(0., 150., self.edge);
        [x, WALL + floor(self.at) + self.edge.clamp(0., 500.) * 0.18 + rough, z]
    }
    /// Where the edge of the wall passes between the two.
    fn between(&self, o: &Corner) -> Corner {
        let k = self.edge / (self.edge - o.edge);
        Corner { at: [self.at[0] + (o.at[0] - self.at[0]) * k, self.at[1] + (o.at[1] - self.at[1]) * k], edge: 0. }
    }
}

type Face = ([P3; 3], P3, P3);
struct Mesh {
    tiles: Vec<Vec<Face>>,
}
impl Mesh {
    /// `out`: to which side it shows.
    fn face(&mut self, mut p: [P3; 3], out: P3, colour: P3) {
        let d = |a: P3, b: P3| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let (a, b) = (d(p[0], p[1]), d(p[0], p[2]));
        let mut n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if l < 1. {
            return;
        }
        n = n.map(|x| x / l);
        let dot = |a: P3, b: P3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        if dot(n, out) < 0. {
            p.swap(1, 2);
            n = n.map(|x| -x);
        }
        let mid = [(p[0][0] + p[1][0] + p[2][0]) / 3., (p[0][2] + p[1][2] + p[2][2]) / 3.];
        let light = SHADE + (1.22 - SHADE) * dot(n, SUN).max(0.) + (chance(mid[0] as i32, mid[1] as i32, 4) - 0.5) * 0.07;
        let tile = |x: f32| (((x - LOW) / (SIDE as f32 * CELL) * TILES as f32) as usize).min(TILES - 1);
        self.tiles[tile(mid[1]) * TILES + tile(mid[0])].push((p, n, colour.map(|c| c * light)));
    }
    /// A triangle of the net: ground, top of a wall, or both with the wall's face between them.
    fn split(&mut self, c: [Corner; 3]) {
        const UP: P3 = [0., 1., 0.];
        let up = c.iter().filter(|c| c.edge > 0.).count();
        let mid = |p: &[P3; 3]| [(p[0][0] + p[1][0] + p[2][0]) / 3., (p[0][2] + p[1][2] + p[2][2]) / 3.];
        let lay = |m: &mut Mesh, c: [Corner; 3], wall: bool| {
            let p = c.map(|c| if wall { c.top() } else { c.floor() });
            let at = mid(&p);
            let deep = c.iter().map(|c| c.edge).sum::<f32>() / 3.;
            // close to a wall the ground lies in its shade
            let colour = if wall { mix(ROCK, MOSS, ease(20., 110., deep)) } else { paint(at).map(|x| x * (0.8 + 0.2 * ease(0., 130., -deep))) };
            m.face(p, UP, colour);
        };
        if up == 0 || up == 3 {
            return lay(self, c, up == 3);
        }
        // the one that is alone on its side, and the two others
        let alone = (0..3).find(|i| (c[*i].edge > 0.) == (up == 1)).unwrap();
        let (a, b, d) = (c[alone], c[(alone + 1) % 3], c[(alone + 2) % 3]);
        let (e, f) = (a.between(&b), a.between(&d));
        lay(self, [a, e, f], up == 1);
        lay(self, [e, b, d], up == 2);
        lay(self, [e, d, f], up == 2);
        let to = if up == 1 { [b.at[0] - a.at[0], 0., b.at[1] - a.at[1]] } else { [a.at[0] - b.at[0], 0., a.at[1] - b.at[1]] };
        let (e0, e1, f0, f1) = (e.floor(), e.top(), f.floor(), f.top());
        let rock = ROCK.map(|x| x * (0.9 + 0.25 * chance(e.at[0] as i32, e.at[1] as i32, 5)));
        self.face([e0, e1, f1], to, rock);
        self.face([e0, f1, f0], to, rock);
    }
    /// Forest without trees, far around everything.
    fn beyond(&mut self) {
        const FAR: f32 = 26_000.;
        let (low, high, y) = (LOW + CELL, LOW + (SIDE - 2) as f32 * CELL, WALL + 70.);
        for [a, b, c, d] in [[-FAR, -FAR, FAR + high, low], [-FAR, high, FAR + high, FAR + high], [-FAR, low, low, high], [high, low, FAR + high, high]] {
            let p = [[a, y, b], [a, y, d], [c, y, d], [c, y, b]];
            let colour = mix(MOSS, LEAVES[0], 0.5).map(|c| c * 0.85);
            self.face([p[0], p[1], p[2]], [0., 1., 0.], colour);
            self.face([p[0], p[2], p[3]], [0., 1., 0.], colour);
        }
    }
    /// A cone of `sides` faces.
    fn cone(&mut self, at: P3, radius: f32, tall: f32, sides: usize, turn: f32, colour: P3) {
        let ring = |i: usize| {
            let (s, c) = (turn + i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            [at[0] + s * radius, at[1], at[2] + c * radius]
        };
        let top = [at[0], at[1] + tall, at[2]];
        for i in 0..sides {
            let (a, b) = (ring(i), ring(i + 1));
            self.face([a, b, top], [a[0] + b[0] - 2. * at[0], radius, a[2] + b[2] - 2. * at[2]], colour);
        }
    }
}

/// Trees where the walls are wide enough that none hides whoever stands behind; rocks nearer to the edge.
fn trees(edge: &Edge, m: &mut Mesh) {
    const APART: f32 = 175.;
    let n = (SIDE as f32 * CELL / APART) as i32;
    for (i, j) in (0..n * n).map(|k| (k % n, k / n)) {
        let r = |w: u32| chance(i, j, 10 + w);
        let at = [LOW + (i as f32 + 0.2 + 0.6 * r(0)) * APART, LOW + (j as f32 + 0.2 + 0.6 * r(1)) * APART];
        let deep = edge.at(at);
        let foot = [at[0], Corner { at, edge: deep }.top()[1] - 25., at[1]];
        let turn = r(2) * std::f32::consts::TAU;
        if deep > 105. && r(3) < 0.86 {
            let (wide, tall) = (62. + 34. * r(4), 135. + 85. * r(5));
            let green = LEAVES[(r(6) * 2.99) as usize];
            m.cone(foot, 13., 70., 4, turn, TRUNK);
            m.cone([foot[0], foot[1] + 38., foot[2]], wide, tall * 0.7, 6, turn, green);
            m.cone([foot[0], foot[1] + 38. + tall * 0.38, foot[2]], wide * 0.7, tall * 0.62, 6, turn + 0.5, green.map(|c| c * 1.12));
        } else if deep > 35. && r(3) < 0.5 {
            m.cone(foot, 36. + 30. * r(4), 50. + 45. * r(5), 5, turn, ROCK.map(|c| c * 1.18));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_fits_the_game() {
        let m = map();
        let wall = |x, y| ovr_map::inside(&m.walls, x, y);
        // places everybody knows: middle, both springs, the pits, mid lane's towers, and the four corners
        for p in [[7400., 7400.], [500., 500.], [14300., 14300.], [9866., 4414.], [5007., 10471.], [5800., 6400.], [8950., 8500.]] {
            assert!(!wall(p[0], p[1]), "{p:?} is open");
        }
        assert!(wall(14700., 200.) && wall(200., 14700.));
        assert_eq!(RiftMap::decode(&m.encode()).unwrap(), m);
    }
    #[test]
    fn a_whole_map() {
        let t = terrain();
        let corners = t.vertices.len() / TERRAIN_STRIDE;
        assert!(t.vertices.len().is_multiple_of(TERRAIN_STRIDE) && t.indices.len() == corners * 4);
        assert_eq!(t.pieces.iter().map(|p| p.count as usize).sum::<usize>(), corners);
        assert!((30_000..160_000).contains(&(corners / 3)), "{} faces", corners / 3);
        assert_eq!(t.ground.heights.len(), t.ground.cells.len());
        assert!(t.ground.at(7400., 7400.) < 0. && t.ground.at(1200., 1200.) > 30.);
        let open = t.ground.cells.iter().filter(|c| **c == 0).count() as f32 * CELL * CELL / 14800f32.powi(2);
        assert!((0.5..0.85).contains(&open), "{open} of it is open");
    }
}
