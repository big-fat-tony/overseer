//! `trodden OUT.png GAME.ovr...`: where the open ground of the map is, learnt from where champions walked in decoded replays (the shapes in
//! `rift/open.rs` come from this and from nothing else). Prints those shapes; the picture shows the steps and the shapes over them.
use ovr_format::{Reader, Section, PLACE_MS};

const CELL: f32 = 80.;
const N: usize = 190;
type Grid = Vec<f32>;

fn main() {
    let mut a = std::env::args().skip(1);
    let out = a.next().expect("OUT.png GAME.ovr...");
    let mut steps: Grid = vec![0.; N * N];
    let mut games = 0;
    for f in a {
        let mut r = Reader::default();
        r.push(&std::fs::read(&f).unwrap());
        games += 1;
        // every champion counts once a visit, so that nobody's waiting makes a place of it
        let mut last = [usize::MAX; 10];
        while let Some(s) = r.next().unwrap() {
            let Section::Segment(s) = s else { continue };
            for (h, c) in s.champions.iter().enumerate() {
                let p: Vec<[f32; 2]> = c.places.rows().iter().map(|p| [p[0] as f32, p[1] as f32]).collect();
                for i in 1..p.len() {
                    let ms = s.t0 + i as u32 * PLACE_MS;
                    let far = (p[i][0] - p[i - 1][0]).hypot(p[i][1] - p[i - 1][1]);
                    let flies = c.dashes.iter().any(|d| d.0 <= ms + 200 && ms < d.1 + 200);
                    let unsure = c.unsure.iter().any(|u| (u.0 as usize) <= i && i <= u.1 as usize) || c.jumps.iter().any(|j| (*j as usize).abs_diff(i) < 3);
                    if !(3. ..70.).contains(&far) || flies || unsure {
                        continue;
                    }
                    let (x, y) = ((p[i][0] / CELL) as usize, (p[i][1] / CELL) as usize);
                    if x < N && y < N && last[h] != y * N + x {
                        last[h] = y * N + x;
                        steps[y * N + x] += 1.;
                    }
                }
            }
        }
    }
    let total: f32 = steps.iter().sum();
    let open = steps.iter().filter(|s| **s >= 2.).count();
    eprintln!("{games} games, {total} steps into squares, {open} of {} squares trodden twice", N * N);
    // a square is as open as the squares around it: single leaps over a wall vanish, corners get round
    let mut open: Grid = steps.iter().map(|s| (s / ENOUGH).min(1.)).collect();
    for _ in 0..2 {
        open = blur(&open);
    }
    let shapes: Vec<Vec<[f32; 2]>> = outlines(&open, 0.42).into_iter().map(|o| simple(&o, 38.)).filter(|o| o.len() > 2 && area(o).abs() > 95_000.).collect();
    println!("// {games} games, {total} steps\npub const OPEN: &[&[[i16; 2]]] = &[");
    for o in &shapes {
        let points: Vec<String> = o.iter().map(|p| format!("[{:.0}, {:.0}]", p[0], p[1])).collect();
        println!("    &[{}],", points.join(", "));
    }
    println!("];");
    eprintln!("{} shapes, {} points", shapes.len(), shapes.iter().map(Vec::len).sum::<usize>());

    const K: usize = 5;
    let mut b = vec![0u8; N * N * K * K * 3];
    let mut put = |x: usize, y: usize, c: [u8; 3]| {
        if x < N * K && y < N * K {
            b[((N * K - 1 - y) * N * K + x) * 3..][..3].copy_from_slice(&c);
        }
    };
    for y in 0..N * K {
        for x in 0..N * K {
            let s = steps[y / K * N + x / K];
            let v = if s < 1. { 0 } else { (40. + 25. * s.ln()).min(200.) as u8 };
            put(x, y, [v; 3]);
        }
    }
    for o in &shapes {
        for (i, p) in o.iter().enumerate() {
            let q = o[(i + 1) % o.len()];
            for k in 0..400 {
                let at = |j: usize| ((p[j] + (q[j] - p[j]) * k as f32 / 400.) / CELL * K as f32) as usize;
                put(at(0), at(1), [255, 80, 40]);
            }
        }
    }
    let mut e = png::Encoder::new(std::fs::File::create(out).unwrap(), (N * K) as u32, (N * K) as u32);
    e.set_color(png::ColorType::Rgb);
    e.write_header().unwrap().write_image_data(&b).unwrap();
}
/// Visits that make a square open ground.
const ENOUGH: f32 = 14.;

fn blur(g: &Grid) -> Grid {
    let at = |x: i32, y: i32| if x < 0 || y < 0 || x >= N as i32 || y >= N as i32 { 0. } else { g[y as usize * N + x as usize] };
    let row = |x: i32, y: i32| at(x - 1, y) + 2. * at(x, y) + at(x + 1, y);
    (0..(N * N) as i32).map(|i| (i % N as i32, i / N as i32)).map(|(x, y)| (row(x, y - 1) + 2. * row(x, y) + row(x, y + 1)) / 16.).collect()
}
/// Closed lines where the grid passes `level` (marching squares).
fn outlines(g: &Grid, level: f32) -> Vec<Vec<[f32; 2]>> {
    use std::collections::HashMap;
    let v = |x: usize, y: usize| g[y * N + x] - level;
    let mut next: HashMap<(usize, usize, bool), (usize, usize, bool)> = HashMap::new();
    for y in 0..N - 1 {
        for x in 0..N - 1 {
            let c = [v(x, y), v(x + 1, y), v(x + 1, y + 1), v(x, y + 1)].map(|k| k > 0.);
            // the sides: south, east, north, west; (x, y, goes to the east)
            let side = [(x, y, true), (x + 1, y, false), (x, y + 1, true), (x, y, false)];
            // from where the open ground begins to where it ends, going around
            let enter: Vec<usize> = (0..4).filter(|i| !c[*i] && c[(i + 1) % 4]).collect();
            for i in enter {
                let j = (1..4).map(|k| (i + k) % 4).find(|j| c[*j] && !c[(j + 1) % 4]).unwrap();
                next.insert(side[j], side[i]);
            }
        }
    }
    let point = |e: (usize, usize, bool)| {
        let (a, b) = (v(e.0, e.1), if e.2 { v(e.0 + 1, e.1) } else { v(e.0, e.1 + 1) });
        let k = a / (a - b);
        let (x, y) = if e.2 { (e.0 as f32 + k, e.1 as f32) } else { (e.0 as f32, e.1 as f32 + k) };
        [(x + 0.5) * CELL, (y + 0.5) * CELL]
    };
    let mut all = vec![];
    while let Some(first) = next.keys().min().copied() {
        let (mut o, mut at) = (vec![], first);
        while let Some(to) = next.remove(&at) {
            o.push(point(at));
            at = to;
        }
        all.push(o);
    }
    all
}
fn area(o: &[[f32; 2]]) -> f32 {
    (0..o.len()).map(|i| (o[i], o[(i + 1) % o.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f32>() / 2.
}
/// Leaves out the points that lie within `off` of the line without them (Douglas-Peucker).
fn simple(o: &[[f32; 2]], off: f32) -> Vec<[f32; 2]> {
    fn half(o: &[[f32; 2]], off: f32, out: &mut Vec<[f32; 2]>) {
        let (a, b) = (o[0], o[o.len() - 1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-3);
        let d = |p: &[f32; 2]| ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])).abs() / l;
        let far = (1..o.len() - 1).max_by(|i, j| d(&o[*i]).total_cmp(&d(&o[*j])));
        match far.filter(|i| d(&o[*i]) > off) {
            Some(i) => {
                half(&o[..=i], off, out);
                half(&o[i..], off, out);
            }
            None => out.push(a),
        }
    }
    let far = (0..o.len()).max_by(|i, j| { let d = |k: usize| (o[k][0] - o[0][0]).hypot(o[k][1] - o[0][1]); d(*i).total_cmp(&d(*j)) }).unwrap_or(0);
    if far == 0 {
        return vec![];
    }
    let mut out = vec![];
    half(&o[..=far], off, &mut out);
    let mut rest = o[far..].to_vec();
    rest.push(o[0]);
    half(&rest, off, &mut out);
    out
}
