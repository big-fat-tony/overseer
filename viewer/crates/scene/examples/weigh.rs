//! What files of a pack are made of, in KB: `cargo run --release -p ovr-scene --example weigh -- terrain.ova champion/x_0.ova ...`
use ovr_scene::{Model, Terrain, Texture, from_bytes};
use std::collections::BTreeMap;

fn pictures(all: &[Texture]) {
    let mut by: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for t in all {
        let e = by.entry(format!("{:4} x {:4} {:?}, {} levels", t.width, t.height, t.pixels, t.levels)).or_default();
        *e = (e.0 + 1, e.1 + t.data.len());
    }
    by.iter().for_each(|(k, (n, b))| println!("  {n:4} pictures {k}: {}", b / 1000));
}
fn main() {
    for path in std::env::args().skip(1) {
        let b = std::fs::read(&path).expect("a file");
        let began = std::time::Instant::now();
        println!("{path}: {}", b.len() / 1000);
        if let Ok(t) = from_bytes::<Terrain>(&b) {
            println!(
                "  unpacked in {:.1} ms; vertices {}, indices {}, {} pieces, {} materials, {} things, {} heights",
                began.elapsed().as_secs_f64() * 1e3,
                t.vertices.len() / 1000,
                t.indices.len() / 1000,
                t.pieces.len(),
                t.materials.len(),
                t.things.len(),
                t.ground.heights.len()
            );
            let of = |f: &dyn Fn(&ovr_scene::Piece) -> bool| t.pieces.iter().filter(|p| f(p)).map(|p| p.count as usize * 4 / 1000).sum::<usize>();
            println!(
                "  indices of pieces that are always there {}, only in the usual map {}, only after dragons {}",
                of(&|p| p.layers == 127 || p.layers == 255),
                of(&|p| p.layers == 1),
                of(&|p| p.layers & 1 == 0)
            );
            let mut seen = std::collections::HashSet::new();
            let one = t.vertices.as_chunks::<{ ovr_scene::TERRAIN_STRIDE }>().0.iter().filter(|v| seen.insert(**v)).count();
            println!("  {} vertices, {one} different ones", t.vertices.len() / ovr_scene::TERRAIN_STRIDE);
            for (at, name) in [([2000f32, 2000f32], "a base"), ([12500., 2500.], "the bottom lane"), ([7400., 7400.], "the middle")] {
                let near = |p: &ovr_scene::Piece| {
                    [0, 2].iter().map(|&k| (p.low[k] - at[k / 2]).max(at[k / 2] - p.high[k]).max(0.).powi(2)).sum::<f32>().sqrt() < 3000.
                };
                println!("  indices around {name}: {}", of(&|p| p.layers & 1 == 1 && near(p)));
            }
            pictures(&t.textures);
        } else {
            let m = from_bytes::<Model>(&b).expect("a model or the map");
            let tracks: usize = m.animations.iter().map(|a| a.tracks.len()).sum();
            println!(
                "  unpacked in {:.1} ms; vertices {}, indices {}, {} animations with {tracks} tracks",
                began.elapsed().as_secs_f64() * 1e3,
                m.vertices.len() / 1000,
                m.indices.len() / 1000,
                m.animations.len()
            );
            pictures(&m.textures);
        }
    }
}
