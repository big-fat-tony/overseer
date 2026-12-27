//! The map in two steps, so that the ground is there soon: first everything with small pictures, in one file; then the finer levels of each
//! picture, in a file of its own, those in view before the others. A pack keeps the whole map in `terrain.ova` for viewers that know only that.
use crate::{Pixels, Stored, Terrain, Texture, Thing};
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
    #[test]
    fn named_by_its_version() {
        assert_eq!(LAND, format!("land-{}", Land::VERSION));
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
