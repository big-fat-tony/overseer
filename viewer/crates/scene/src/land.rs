//! The map in two steps, so that the ground is there soon: first everything with small pictures, in one file; then the finer levels of each
//! picture, in a file of its own, those in view before the others. A pack keeps the whole map in `terrain.ova` for viewers that know only that.
use crate::{Ground, Light, Material, Piece, Pixels, Stored, Terrain, Texture, Thing, check};
use std::ops::Range;
use serde::{Deserialize, Serialize};

/// The first file, with its version in the name; the others are in a folder of the same name. When a type of the map changes, this has to go up too.
pub const LAND: &str = "land-1";
/// The buildings alone, a small file: with it their models can be asked for before the map is here.
pub const THINGS: &str = "land-1/things";
/// Pictures in the first file are no larger than this.
pub const FIRST: u32 = 256;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Land {
    /// With pictures that lack their finest levels.
    pub terrain: Terrain,
    /// How many levels each picture lacks. They are in [`finer_file`], as a picture without the smaller levels.
    pub finer: Vec<u32>,
}
impl Stored for Land {
    const VERSION: u32 = 1;
}
impl Stored for Texture {
    const VERSION: u32 = 1;
}
impl Stored for Vec<Thing> {
    const VERSION: u32 = 1;
}
/// A file that lies elsewhere: a page has it in the browser's memory. What WebAssembly has once taken for a copy it never gives back.
pub trait Afar {
    fn size(&self) -> usize;
    /// Fills `to` with the bytes from `from` on; they are there.
    fn copy(&self, from: usize, to: &mut [u8]);
}
impl Afar for [u8] {
    fn size(&self) -> usize {
        self.len()
    }
    fn copy(&self, from: usize, to: &mut [u8]) {
        to.copy_from_slice(&self[from..][..to.len()]);
    }
}
/// A map without its vertices and indices, five sixths of the first file: those are still there, for the graphics card alone.
#[derive(Debug)]
pub struct Opened {
    pub land: Land,
    pub vertices: Range<usize>,
    pub indices: Range<usize>,
}
/// What lies in the file at `at`, until `to`.
fn some(file: &(impl Afar + ?Sized), at: usize, to: usize) -> Vec<u8> {
    let mut b = vec![0; to.min(file.size()).saturating_sub(at)];
    file.copy(at, &mut b);
    b
}
/// Opens [`LAND`], or `terrain.ova` if `whole`.
pub fn open(file: &(impl Afar + ?Sized), whole: bool) -> Result<Opened, String> {
    /// Enough for what stands before a list of bytes: its length, and in front of the first one the version, the patch and the look.
    const HEAD: usize = 4096;
    let bad = |e: postcard::Error| e.to_string();
    let bytes = |at: usize, b: &[u8]| -> Result<Range<usize>, String> {
        let (n, rest) = postcard::take_from_bytes::<usize>(b).map_err(bad)?;
        let from = at + b.len() - rest.len();
        from.checked_add(n).filter(|to| *to <= file.size()).map(|to| from..to).ok_or("the file is cut off".into())
    };
    let head = some(file, 0, HEAD);
    let begin = check(&head, if whole { Terrain::VERSION } else { Land::VERSION })?.start;
    let ((patch, look), rest) = postcard::take_from_bytes::<(String, String)>(&head[begin..]).map_err(bad)?;
    let vertices = bytes(head.len() - rest.len(), rest)?;
    let indices = bytes(vertices.end, &some(file, vertices.end, vertices.end + HEAD))?;
    let rest = some(file, indices.end, file.size());
    type Rest = (Vec<Material>, Vec<Texture>, Vec<Piece>, Light, Ground, Vec<Thing>);
    let ((materials, textures, pieces, light, ground, things), rest) = postcard::take_from_bytes::<Rest>(&rest).map_err(bad)?;
    let finer = if whole { vec![] } else { postcard::from_bytes(rest).map_err(bad)? };
    let terrain = Terrain { patch, look, vertices: vec![], indices: vec![], materials, textures, pieces, light, ground, things };
    Ok(Opened { land: Land { terrain, finer }, vertices, indices })
}
/// Opens such a file: its bytes go straight to where they stay.
pub fn open_finer(file: &(impl Afar + ?Sized)) -> Result<Texture, String> {
    let head = some(file, 0, 64);
    let begin = check(&head, Texture::VERSION)?.start;
    let ((width, height, pixels, levels, n), rest) = postcard::take_from_bytes::<(u32, u32, Pixels, u32, usize)>(&head[begin..]).map_err(|e| e.to_string())?;
    let from = head.len() - rest.len();
    let to = from.checked_add(n).filter(|to| *to <= file.size()).ok_or("the file is cut off")?;
    Ok(Texture { width, height, pixels, levels, data: some(file, from, to) })
}
/// Name of the file with the finer levels of a picture, without the ending.
pub fn finer_file(picture: usize) -> String {
    format!("{LAND}/{picture}")
}

/// The first file, and the finer levels of the pictures that have some: (number of the picture, levels).
pub fn split(mut t: Terrain, most: u32) -> (Land, Vec<(usize, Texture)>) {
    let (mut finer, mut files) = (vec![0; t.textures.len()], vec![]);
    for (n, x) in t.textures.iter_mut().enumerate() {
        let k = (0..x.levels).find(|k| x.width.max(x.height) >> k <= most).unwrap_or(0);
        if k == 0 || !(x.width >> k << k == x.width && x.height >> k << k == x.height) {
            continue;
        }
        let bytes: usize = (0..k).map(|l| level_bytes(x, l)).sum();
        if bytes >= x.data.len() {
            continue; // cut off, or not packed as we think
        }
        let small = x.data.split_off(bytes);
        let small = Texture { width: x.width >> k, height: x.height >> k, levels: x.levels - k, data: small, ..*x };
        files.push((n, Texture { levels: k, ..std::mem::replace(x, small) }));
        finer[n] = k;
    }
    (Land { terrain: t, finer }, files)
}
fn level_bytes(t: &Texture, level: u32) -> usize {
    let [w, h] = [t.width, t.height].map(|x| (x >> level).max(1) as usize);
    match t.pixels {
        Pixels::Rgba8 => w * h * 4,
        Pixels::Bc1 => w.div_ceil(4) * h.div_ceil(4) * 8,
        Pixels::Bc3 | Pixels::Bc5 | Pixels::Bc7 => w.div_ceil(4) * h.div_ceil(4) * 16,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::to_bytes;
    #[test]
    fn named_by_its_version() {
        assert_eq!(LAND, format!("land-{}", Land::VERSION));
    }
    #[test]
    fn opened_piece_by_piece_it_is_the_same() {
        let picture = Texture { width: 4, height: 4, pixels: Pixels::Bc1, levels: 1, data: vec![1; 8] };
        let piece = Piece { material: 0, baked: None, first: 3, count: 6, low: [0.; 3], high: [9.; 3], layers: 1 };
        let ground = Ground { low: [1.; 2], cell: 5., width: 2, height: 1, heights: vec![3., 4.], cells: vec![1, 2] };
        let thing = Thing { model: "unit/x".into(), name: "X".into(), at: [1., 2., 3.], turn: 0.5, scale: 1. };
        for n in [0, 28, 28 * 1000] {
            let terrain = Terrain {
                patch: "16.24".into(),
                look: "base".into(),
                vertices: (0..n).map(|i| i as u8).collect(),
                indices: (0..n / 7).map(|i| i as u8 ^ 5).collect(),
                materials: vec![Material::default()],
                textures: vec![picture.clone()],
                pieces: vec![piece.clone()],
                light: Light { sun: [1., 2., 3.], ..Default::default() },
                ground: ground.clone(),
                things: vec![thing.clone()],
            };
            let land = Land { terrain: terrain.clone(), finer: vec![2] };
            for (file, whole) in [(to_bytes(&land), false), (to_bytes(&terrain), true)] {
                let o = open(&file[..], whole).unwrap();
                assert_eq!((&file[o.vertices], &file[o.indices]), (&terrain.vertices[..], &terrain.indices[..]));
                assert_eq!(o.land.finer, if whole { vec![] } else { vec![2] });
                assert_eq!(o.land.terrain, Terrain { vertices: vec![], indices: vec![], ..terrain.clone() });
                assert!((0..file.len()).step_by(1 + file.len() / 97).all(|n| open(&file[..n], whole).is_err()), "cut off");
            }
        }
        assert!(open(&to_bytes(&Land::default())[..], true).is_err(), "of another version");
        let file = to_bytes(&picture);
        assert_eq!(open_finer(&file[..]).unwrap(), picture);
        assert!((0..file.len()).all(|n| open_finer(&file[..n]).is_err()));
    }
    #[test]
    fn nothing_is_lost_on_the_way() {
        // 16 x 8: 64 bytes, then 16, 8, 8, 8
        let large = Texture { width: 16, height: 8, pixels: Pixels::Bc1, levels: 5, data: (0..104).collect() };
        let small = Texture { width: 4, height: 4, pixels: Pixels::Bc1, levels: 1, data: vec![1; 8] };
        let odd = Texture { width: 10, height: 6, pixels: Pixels::Rgba8, levels: 1, data: vec![1; 240] };
        let t = Terrain { textures: vec![large.clone(), small.clone(), odd.clone()], ..Default::default() };
        let (land, files) = split(t, 4);
        assert_eq!(land.finer, [2, 0, 0]);
        let (first, rest) = (&land.terrain.textures[0], &files[0].1);
        assert_eq!((first.width, first.height, first.levels, rest.width, rest.levels, files.len()), (4, 2, 3, 16, 2, 1));
        assert_eq!([rest.data.clone(), first.data.clone()].concat(), large.data);
        assert_eq!(land.terrain.textures[1..], [small, odd]);
    }
}
