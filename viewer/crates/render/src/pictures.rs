//! Textures on the graphics card. The small levels go up at once, the large ones piece by piece, so that the page goes on.
use ovr_scene::{Pixels, Texture};
use std::borrow::Cow;

/// Levels up to this size go up at once.
const SMALL: u32 = 64;

pub struct Picture {
    pub on_card: wgpu::Texture,
    /// Levels from this one on can be used; `levels` of it: none yet.
    pub ready: u32,
    /// So many of the finest levels are still to be brought, see [`more`].
    pub lacks: u32,
}
struct Level {
    from: usize,
    /// In rows of blocks, and bytes of one.
    rows: u32,
    row: u32,
    size: [u32; 2],
}
/// What is still to go up.
pub struct Job {
    pub owner: usize,
    pub picture: usize,
    data: Vec<u8>,
    levels: Vec<Level>,
    /// The first of them is this one of the picture.
    first: u32,
    /// Next: this level, from this row of blocks on.
    at: (u32, u32),
    block: u32,
    pub done: bool,
}
/// (pixels a block, bytes a block)
fn block(p: Pixels) -> (u32, u32) {
    match p {
        Pixels::Bc1 => (4, 8),
        Pixels::Bc3 | Pixels::Bc5 | Pixels::Bc7 => (4, 16),
        Pixels::Rgba8 => (1, 4),
    }
}
fn layout(t: &Texture) -> Vec<Level> {
    let (b, bytes) = block(t.pixels);
    let mut from = 0;
    let mut out = vec![];
    for i in 0..t.levels.max(1).min(32 - t.width.max(t.height).max(1).leading_zeros()) {
        let size = [(t.width >> i).max(1), (t.height >> i).max(1)];
        let (row, rows) = (size[0].div_ceil(b) * bytes, size[1].div_ceil(b));
        if from + (row * rows) as usize > t.data.len() {
            break;
        }
        out.push(Level { from, rows, row, size });
        from += (row * rows) as usize;
    }
    out
}
/// To plain colours, for graphics cards that can't read the blocks.
pub fn plain(t: &Texture) -> Texture {
    if t.pixels == Pixels::Rgba8 {
        return t.clone();
    }
    let bytes = block(t.pixels).1 as usize;
    let mut data = vec![];
    let levels = layout(t);
    for l in &levels {
        let [w, h] = l.size.map(|x| x as usize);
        let (start, mut four) = (data.len(), [0u8; 64]);
        data.resize(start + w * h * 4, 255);
        for (i, b) in t.data[l.from..][..(l.row * l.rows) as usize].chunks_exact(bytes).enumerate() {
            match t.pixels {
                Pixels::Bc1 => bcdec_rs::bc1(b, &mut four, 16),
                Pixels::Bc3 => bcdec_rs::bc3(b, &mut four, 16),
                Pixels::Bc7 => bcdec_rs::bc7(b, &mut four, 16),
                Pixels::Bc5 => {
                    let mut two = [0u8; 32];
                    bcdec_rs::bc5(b, &mut two, 8, false);
                    four = std::array::from_fn(|k| [two[k / 4 * 2], two[k / 4 * 2 + 1], 0, 255][k % 4]);
                }
                Pixels::Rgba8 => unreachable!(),
            }
            let across = w.div_ceil(4);
            let (bx, by) = (i % across * 4, i / across * 4);
            for y in by..(by + 4).min(h) {
                let n = (w - bx).min(4) * 4;
                data[start + (y * w + bx) * 4..][..n].copy_from_slice(&four[(y - by) * 16..][..n]);
            }
        }
    }
    Texture { pixels: Pixels::Rgba8, levels: levels.len() as u32, data, ..*t }
}
/// Adds the smaller levels, each from the one above; for plain colours with only one.
fn with_levels(mut t: Texture) -> Texture {
    if t.pixels != Pixels::Rgba8 || t.levels > 1 || t.width.max(t.height) < 2 || t.data.len() < (t.width * t.height * 4) as usize {
        return t;
    }
    t.data.truncate((t.width * t.height * 4) as usize);
    let (mut w, mut h, mut from) = (t.width as usize, t.height as usize, 0);
    while w.max(h) > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let p = |dx: usize, dy: usize| t.data[from + (((y * 2 + dy).min(h - 1)) * w + (x * 2 + dx).min(w - 1)) * 4 + c] as u32;
                    let v = (p(0, 0) + p(1, 0) + p(0, 1) + p(1, 1) + 2) / 4;
                    t.data.push(v as u8);
                }
            }
        }
        from += w * h * 4;
        (w, h) = (nw, nh);
        t.levels += 1;
    }
    t
}

/// Makes room on the card, puts up what is small, and says what is left to do. `clear`: 1 x 1 white if the texture is broken.
/// `lacks`: so many finer levels come later.
pub fn put(device: &wgpu::Device, queue: &wgpu::Queue, t: Texture, owner: usize, picture: usize, lacks: u32) -> (Picture, Option<Job>) {
    use wgpu::TextureFormat::*;
    let most = device.limits().max_texture_dimension_2d;
    let blocks = device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) && t.width.is_multiple_of(4) && t.height.is_multiple_of(4);
    let mut t: Cow<Texture> = if blocks || t.pixels == Pixels::Rgba8 { Cow::Owned(t) } else { Cow::Owned(plain(&t)) };
    if t.pixels == Pixels::Rgba8 && t.levels <= 1 && lacks == 0 {
        t = Cow::Owned(with_levels(t.into_owned()));
    }
    let mut levels = layout(&t);
    // (too large for this card in full: the small one stays)
    let mut lacks = if t.width.max(t.height).checked_shl(lacks).is_some_and(|x| x <= most) { lacks } else { 0 };
    if levels.is_empty() || t.width.max(t.height) > most {
        t = Cow::Owned(Texture { width: 1, height: 1, pixels: Pixels::Rgba8, levels: 1, data: vec![255; 4] });
        (levels, lacks) = (layout(&t), 0);
    }
    let t = t.into_owned();
    let on_card = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: t.width << lacks, height: t.height << lacks, depth_or_array_layers: 1 },
        mip_level_count: levels.len() as u32 + lacks,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: match t.pixels {
            Pixels::Bc1 => Bc1RgbaUnorm,
            Pixels::Bc3 => Bc3RgbaUnorm,
            Pixels::Bc5 => Bc5RgUnorm,
            Pixels::Bc7 => Bc7RgbaUnorm,
            Pixels::Rgba8 => Rgba8Unorm,
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut job = Job::new(owner, picture, t, levels, lacks);
    let mut p = Picture { on_card, ready: job.levels.len() as u32 + lacks, lacks };
    while !job.done && job.levels[job.at.0 as usize].size.iter().all(|&s| s <= SMALL) {
        job.some(queue, &mut p, u32::MAX);
    }
    (p, (!job.done).then_some(job))
}
/// The finer levels that `put` was told of. None: they do not fit.
pub fn more(p: &mut Picture, t: Texture, owner: usize, picture: usize) -> Option<Job> {
    let lacks = std::mem::take(&mut p.lacks);
    let t = if p.on_card.format() == wgpu::TextureFormat::Rgba8Unorm { plain(&t) } else { t };
    let levels = layout(&t);
    (lacks > 0 && levels.len() as u32 == lacks && [t.width, t.height] == [p.on_card.width(), p.on_card.height()]).then(|| Job::new(owner, picture, t, levels, 0))
}
impl Job {
    fn new(owner: usize, picture: usize, t: Texture, levels: Vec<Level>, first: u32) -> Job {
        Job { owner, picture, data: t.data, block: block(t.pixels).0, first, at: (levels.len() as u32 - 1, 0), levels, done: false }
    }
    pub fn left(&self) -> usize {
        // the larger levels come first in the data
        let l = &self.levels[self.at.0 as usize];
        l.from + ((l.rows - self.at.1) * l.row) as usize
    }
    /// Puts up a level, or some rows of it, of at most about this many bytes; gives how many it was.
    pub fn some(&mut self, queue: &wgpu::Queue, p: &mut Picture, bytes: u32) -> usize {
        let (i, row) = self.at;
        let l = &self.levels[i as usize];
        let rows = (bytes / l.row).clamp(1, l.rows - row);
        // the card counts whole blocks, also where the level is smaller than one
        let up = |x: u32| x.div_ceil(self.block) * self.block;
        let whole = if self.block > 1 { [up(l.size[0]), up(l.rows * self.block)] } else { l.size };
        let high = (rows * self.block).min(whole[1] - row * self.block);
        let n = (rows * l.row) as usize;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &p.on_card,
                mip_level: self.first + i,
                origin: wgpu::Origin3d { x: 0, y: row * self.block, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &self.data[l.from + (row * l.row) as usize..][..n],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(l.row), rows_per_image: None },
            wgpu::Extent3d { width: whole[0], height: high, depth_or_array_layers: 1 },
        );
        if row + rows == l.rows {
            p.ready = self.first + i;
            self.done = i == 0;
            self.at = (i.saturating_sub(1), 0);
        } else {
            self.at.1 += rows;
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn levels_lie_one_after_the_other() {
        let t = Texture { width: 16, height: 8, pixels: Pixels::Bc1, levels: 5, data: vec![0; 64 + 16 + 8 + 8 + 8] };
        let l = layout(&t);
        assert_eq!(l.iter().map(|l| (l.from, l.row * l.rows)).collect::<Vec<_>>(), [(0, 64), (64, 16), (80, 8), (88, 8), (96, 8)]);
        assert_eq!(layout(&Texture { data: vec![0; 70], ..t }).len(), 1); // cut off: what is whole
    }
    #[test]
    fn blocks_to_colours() {
        // one colour, 5:6:5 red, all pixels take the first
        let red = [0x00, 0xf8, 0x00, 0xf8, 0, 0, 0, 0];
        let t = Texture { width: 6, height: 4, pixels: Pixels::Bc1, levels: 1, data: [red, red].concat() };
        let p = plain(&t);
        assert_eq!((p.data.len(), p.pixels), (96, Pixels::Rgba8));
        assert!(p.data.chunks(4).all(|c| c == [255, 0, 0, 255]));
        // red and green ends without any steps between
        let b5 = [200, 200, 0, 0, 0, 0, 0, 0, 90, 90, 0, 0, 0, 0, 0, 0];
        let p = plain(&Texture { width: 4, height: 4, pixels: Pixels::Bc5, levels: 1, data: b5.to_vec() });
        assert!(p.data.chunks(4).all(|c| c == [200, 90, 0, 255]));
    }
    #[test]
    fn makes_smaller_levels() {
        let t = with_levels(Texture { width: 4, height: 2, pixels: Pixels::Rgba8, levels: 1, data: (0..32).map(|i| i / 4 * 10).collect() });
        assert_eq!(t.levels, 3);
        assert_eq!(layout(&t).len(), 3);
        assert_eq!(t.data[32], (10 + 40 + 50) / 4);
    }
    #[test]
    fn a_lean_sheet_is_drawn_with_the_same_pixels() {
        let picture = Texture { width: 4, height: 4, pixels: Pixels::Bc1, levels: 1, data: vec![0, 0xf8, 31, 0, 0b1110_0100, 0b0001_1011, 0, 0xff] };
        let whole = ovr_scene::effects::Sheet { id: 1, picture: picture.clone() }.whole();
        assert_eq!((whole.pixels, plain(&whole)), (Pixels::Bc3, plain(&picture)));
    }
}
