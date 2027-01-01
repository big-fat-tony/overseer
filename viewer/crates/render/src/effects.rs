//! Draws the effects of a [`Stage`]: all sprites in one buffer and two draws, what lies on the ground before the plain shapes and what flies after
//! everybody. Their pictures are layers of one texture; one that is needed takes the place of the one that was not for longest.
use crate::eye::View;
use crate::packed::Packed;
use crate::room::Room;
use crate::sprites::{self, Corner, Heap, Skin};
use crate::{fill, pictures, pipes, Stats};
use ovr_scene::act::Matrix;
use ovr_scene::effects::{Dye, Effects, Sheets, SIDE};
use ovr_scene::stage::Stage;
use ovr_scene::{Ground, Pixels, Texture, MODEL_STRIDE};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// What takes light away leaves a share of what is behind it, the smaller the brighter it is itself. (Two stills of the game with Rengar's W over the same
/// ground: what was twice as bright before is so under it as well. Taken off as it is, it made dark ground black, with hard edges.)
const DARKER: wgpu::BlendComponent =
    wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::OneMinusSrc, operation: wgpu::BlendOperation::Add };

const LAYERS: usize = 256;
/// Pictures that go up in one frame at most.
const UP: usize = 24;
/// Farther away than this from what is seen nothing of an effect is.
const REACH: f32 = 700.;

/// Where bones are, from their axes to the map: (actor, [`ovr_scene::name_hash`] of the bone).
pub type Held = HashMap<(u32, u32), Matrix>;
/// Somebody in the picture whom an effect can lie on.
#[derive(Clone, Copy)]
pub struct Wearer {
    pub body: usize,
    pub shown: u128,
    /// As in [`Skin`].
    pub bone: u32,
    pub alpha: f32,
}
/// One layer on a body.
pub struct Worn {
    pub who: Wearer,
    /// The parts of the body it lies on; none: on all that show.
    pub parts: Vec<u32>,
    /// Also where such a part is hidden.
    pub always: bool,
}
/// The layers of one body, by turns in a row with those that lie on this part of it: each row goes up in one draw, which mixes them in their order.
/// `shows`: the part is there itself.
pub fn rows(layers: &[Worn], part: u32, shows: bool) -> impl Iterator<Item = Range<usize>> + '_ {
    let on = move |w: &Worn| if shows { w.parts.is_empty() || w.parts.contains(&part) } else { w.always && w.parts.contains(&part) };
    let mut at = 0;
    layers.chunk_by(move |a, b| on(a) == on(b)).filter_map(move |c| {
        at += c.len();
        on(&c[0]).then(|| at - c.len()..at)
    })
}
pub struct Sparks {
    pipe: wgpu::RenderPipeline,
    /// The same for what takes light away.
    takes: wgpu::RenderPipeline,
    /// Layers on bodies, of one side and of both.
    coat: [wgpu::RenderPipeline; 2],
    skins: wgpu::Buffer,
    /// In the order of `skins`, those of one body next to each other.
    pub worn: Vec<Worn>,
    layout: wgpu::BindGroupLayout,
    group: Option<wgpu::BindGroup>,
    texture: Option<wgpu::Texture>,
    corners: wgpu::Buffer,
    /// Where the corners of what flies begin, in bytes.
    above: u64,
    order: wgpu::Buffer,
    /// Of the files; all that have one have the same.
    dye: Dye,
    dyes: wgpu::Buffer,
    files: HashMap<String, Effects>,
    pictures: HashMap<u64, Packed>,
    /// Which picture is in each layer, and when it was last needed.
    layers: Vec<(u64, u64)>,
    at: HashMap<u64, usize>,
    frame: u64,
    /// Of `order`: what lies, what flies, what takes light away.
    ranges: [Range<u32>; 3],
    chosen: Room,
    /// Pictures that did not go up with this frame and have to with the next.
    pub waiting: usize,
}
/// A picture at a quarter of its size, unpacked.
pub fn small(t: &Texture) -> Option<Vec<[u8; 4]>> {
    let n = (SIDE / 4) as usize;
    // (the levels before it are 16 and 4 times as large)
    let (bytes, before) = (n * n, 20 * n * n);
    let blocks = t.data.get(before..before + bytes).filter(|_| t.pixels == Pixels::Bc3 && t.width == SIDE && t.height == SIDE)?;
    let mut out = vec![[0; 4]; n * n];
    for (i, b) in blocks.as_chunks::<16>().0.iter().enumerate() {
        let mut four = [0; 64];
        bcdec_rs::bc3(b, &mut four, 16);
        for (k, p) in four.as_chunks::<4>().0.iter().enumerate() {
            out[(i / (n / 4) * 4 + k / 4) * n + i % (n / 4) * 4 + k % 4] = *p;
        }
    }
    Some(out)
}
impl Sparks {
    pub fn new(device: &wgpu::Device, pipes: &pipes::Pipes, samples: u32) -> Sparks {
        let (frame, format) = (pipes.frame_layout(), pipes.format);
        let module =
            |label, text: &str| device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(text.into()) });
        let shader = module("effects", concat!(include_str!("mixed.wgsl"), include_str!("effects.wgsl")));
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let picture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        };
        let dye = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let entries = [entry(0, picture), entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)), entry(2, dye)];
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("effects"), entries: &entries });
        let whole = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(frame), Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x2, 3 => Unorm16x4, 4 => Uint8x4, 5 => Unorm8x4];
        let buffers =
            [Some(wgpu::VertexBufferLayout { array_stride: size_of::<Corner>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attributes })];
        let blend = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let drawn = |blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("effects"),
                layout: Some(&whole),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("effect_v"), compilation_options: Default::default(), buffers: &buffers },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: pipes::DEPTH,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("effect_f"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let kept = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let (pipe, takes) = (drawn(blend), drawn(Some(wgpu::BlendState { color: DARKER, alpha: kept })));
        let on_body = module("coats", concat!(include_str!("shader.wgsl"), include_str!("mixed.wgsl"), include_str!("coat.wgsl")));
        let whole = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(frame), Some(pipes.material_layout()), Some(&layout)],
            immediate_size: 0,
        });
        let skin = wgpu::vertex_attr_array![5 => Uint32, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Unorm16x4, 10 => Uint8x4, 11 => Unorm8x4,
            12 => Float32x4, 13 => Float32x4];
        let buffers = [
            Some(wgpu::VertexBufferLayout { array_stride: MODEL_STRIDE as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &pipes::BODY }),
            Some(wgpu::VertexBufferLayout { array_stride: size_of::<Skin>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &skin }),
        ];
        let coat = [Some(wgpu::Face::Back), None].map(|cull_mode| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("coats"),
                layout: Some(&whole),
                vertex: wgpu::VertexState { module: &on_body, entry_point: Some("coat_v"), compilation_options: Default::default(), buffers: &buffers },
                primitive: wgpu::PrimitiveState { front_face: wgpu::FrontFace::Cw, cull_mode, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: pipes::DEPTH,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    // (the same places as the body's, worked out by another shader)
                    bias: wgpu::DepthBiasState { constant: -2, slope_scale: 0., clamp: 0. },
                }),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &on_body,
                    entry_point: Some("coat_f"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        let skins = crate::buffer(device, size_of::<Skin>() * 16, wgpu::BufferUsages::VERTEX);
        let corners = crate::buffer(device, size_of::<Corner>() * 1024, wgpu::BufferUsages::VERTEX);
        let order = crate::buffer(device, 4096, wgpu::BufferUsages::INDEX);
        let dyes = crate::buffer(device, size_of::<Dye>(), wgpu::BufferUsages::UNIFORM);
        Sparks {
            pipe,
            takes,
            coat,
            skins,
            worn: vec![],
            layout,
            group: None,
            texture: None,
            corners,
            order,
            dye: Dye::default(),
            dyes,
            above: 0,
            files: HashMap::new(),
            pictures: HashMap::new(),
            layers: vec![],
            at: HashMap::new(),
            frame: 0,
            ranges: [0..0, 0..0, 0..0],
            chosen: Room::default(),
            waiting: 0,
        }
    }
    /// One whose pictures are not all there is left out: its shots stay plain streaks, where it would show nothing.
    pub fn add(&mut self, name: &str, mut e: Effects) {
        if e.whole(|id| self.pictures.contains_key(&id)) {
            if e.dye != Dye::default() {
                self.dye = e.dye;
            }
            e.measure(|id| small(&self.pictures.get(&id)?.whole()));
            self.files.insert(name.into(), e);
        }
    }
    pub fn add_sheets(&mut self, s: Sheets) {
        self.pictures.extend(s.all.into_iter().map(|s| (s.id, Packed::of(s.whole()))));
    }
    /// Leaves out all other files, and the pictures that only those need. `awaited`: a picture of a file that is still to be added.
    pub fn keep(&mut self, keep: impl Fn(&str) -> bool, awaited: impl Fn(u64) -> bool) {
        self.files.retain(|n, _| keep(n));
        let needed: HashSet<u64> = self.files.values().flat_map(|f| &f.pictures).copied().collect();
        self.pictures.retain(|id, _| needed.contains(id) || awaited(*id));
    }
    pub fn file(&self, name: &str) -> Option<&Effects> {
        self.files.get(name)
    }
    /// Room for the pictures; only made when there is something to put into it.
    fn room(&mut self, device: &wgpu::Device) {
        let blocks = device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
        let t = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("effects"),
            size: wgpu::Extent3d { width: SIDE, height: SIDE, depth_or_array_layers: LAYERS as u32 },
            mip_level_count: levels(blocks),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: if blocks { wgpu::TextureFormat::Bc3RgbaUnorm } else { wgpu::TextureFormat::Rgba8Unorm },
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let repeat = wgpu::AddressMode::Repeat;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: repeat,
            address_mode_v: repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let view = t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let entries = [
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
            wgpu::BindGroupEntry { binding: 2, resource: self.dyes.as_entire_binding() },
        ];
        self.group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.layout, entries: &entries }));
        self.texture = Some(t);
        self.layers = vec![(0, 0); LAYERS];
    }
    /// Bytes on the graphics card.
    pub fn memory(&self) -> usize {
        let each = self.texture.as_ref().map_or(0, |t| if t.format() == wgpu::TextureFormat::Rgba8Unorm { 4 } else { 1 });
        LAYERS * (SIDE * SIDE) as usize * each * 4 / 3
    }
    /// Works out all sprites and layers on bodies and puts them up. `who`: everybody in the picture who wears something, and where the
    /// bones are that some of it goes with: without its bone it is where it says.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        (stage, about): (&Stage, [f32; 2]),
        view: &View,
        ground: &Ground,
        (who, held): (&HashMap<u32, Wearer>, &Held),
    ) {
        self.ranges = [0..0, 0..0, 0..0];
        self.worn.clear();
        self.waiting = 0;
        self.frame += 1;
        if stage.effects.is_empty() {
            return;
        }
        if self.texture.is_none() {
            self.room(device);
        }
        let Some(texture) = &self.texture else { return };
        let (layers, at, now, waiting, pictures) = (&mut self.layers, &mut self.at, self.frame, &mut self.waiting, &self.pictures);
        let mut left = UP;
        let mut out = <[Heap; 3]>::default();
        let mut dressed: Vec<((u32, usize), (Worn, Skin))> = vec![];
        for turn in self.chosen.turns(&stage.effects, about) {
            let p = &stage.effects[turn];
            let Some(f) = self.files.get(&p.file) else { continue };
            if !view.sees(p.at.into(), REACH) && !view.sees(p.from.into(), REACH) {
                continue;
            }
            if !self.chosen.takes(turn, p, out.iter().map(Heap::triangles).sum()) {
                continue;
            }
            out.iter_mut().for_each(|h| h.turn = turn);
            let mut layer = |n: u16| {
                let id = *f.pictures.get(n as usize)?;
                if let Some(&i) = at.get(&id) {
                    layers[i].1 = now;
                    return Some(i as u8);
                }
                let picture = pictures.get(&id)?;
                if left == 0 {
                    *waiting += 1;
                    return None;
                }
                let i = (0..LAYERS).min_by_key(|i| layers[*i].1).filter(|i| layers[*i].1 < now)?;
                left -= 1;
                at.remove(&layers[i].0);
                at.insert(id, i);
                layers[i] = (id, now);
                up(queue, texture, i as u32, &picture.whole());
                Some(i as u8)
            };
            match p.worn.filter(|_| p.bone != 0).and_then(|w| held.get(&(w, p.bone))) {
                Some(bone) => sprites::add_on(p, bone, f, &mut layer, view, ground, &mut out),
                None => sprites::add(p, f, &mut layer, view, ground, &mut out),
            }
            if let Some(who) = p.worn.filter(|_| !f.coats.is_empty()).and_then(|w| who.get(&w)) {
                let mut new = vec![];
                sprites::coats(p, f, (who.bone, who.alpha), &mut layer, (view, ground), &mut new);
                for (i, skin) in new {
                    dressed.push(((who.bone, turn), (Worn { who: *who, parts: f.coats[i].parts.clone(), always: f.coats[i].always }, skin)));
                }
            }
        }
        dressed.sort_by_key(|d| d.0);
        let (worn, skins): (Vec<_>, Vec<_>) = dressed.into_iter().map(|d| d.1).unzip();
        self.worn = worn;
        let [mut all, above, taken] = out;
        // (behind the corners of what lies)
        all.order = all.sorted();
        let low = all.order.len() as u32;
        let from = all.corners.len() as u32;
        all.corners.extend_from_slice(&taken.corners);
        all.order.extend(taken.sorted().iter().map(|i| i + from));
        let both = all.order.len() as u32;
        self.above = (all.corners.len() * size_of::<Corner>()) as u64;
        all.corners.extend_from_slice(&above.corners);
        all.order.extend(above.sorted());
        self.ranges = [0..low, both..all.order.len() as u32, low..both];
        fill(device, queue, &mut self.corners, &all.corners);
        fill(device, queue, &mut self.order, &all.order);
        fill(device, queue, &mut self.skins, &skins);
        queue.write_buffer(&self.dyes, 0, bytemuck::bytes_of(&self.dye));
    }
    /// What these layers on a body are drawn with, but for the way of drawing.
    pub fn dress(&self, pass: &mut wgpu::RenderPass, r: Range<usize>) {
        let each = size_of::<Skin>() as u64;
        pass.set_vertex_buffer(1, self.skins.slice(r.start as u64 * each..r.end as u64 * each));
        if let Some(group) = &self.group {
            pass.set_bind_group(2, group, &[]);
        }
    }
    pub fn coat(&self, two_sided: bool) -> &wgpu::RenderPipeline {
        &self.coat[usize::from(two_sided)]
    }
    pub fn draw(&self, pass: &mut wgpu::RenderPass, flies: bool, stats: &mut Stats) {
        let Some(group) = &self.group else { return };
        // (what takes light away comes first: the light that lies there as well shines over it)
        let all: &[(usize, &wgpu::RenderPipeline)] = if flies { &[(1, &self.pipe)] } else { &[(sprites::TAKEN, &self.takes), (0, &self.pipe)] };
        for (n, pipe) in all.iter().filter(|x| !self.ranges[x.0].is_empty()) {
            let r = self.ranges[*n].clone();
            pass.set_pipeline(pipe);
            pass.set_bind_group(1, group, &[]);
            pass.set_vertex_buffer(0, self.corners.slice(if flies { self.above } else { 0 }..));
            stats.draws += 1;
            stats.triangles += r.len() as u64 / 3;
            pass.set_index_buffer(self.order.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(r, 0, 0..1);
        }
    }
}
/// Down to 4 pixels where the pictures are in blocks.
fn levels(blocks: bool) -> u32 {
    SIDE.ilog2() + 1 - if blocks { 2 } else { 0 }
}
fn up(queue: &wgpu::Queue, to: &wgpu::Texture, layer: u32, t: &Texture) {
    let blocks = to.format() != wgpu::TextureFormat::Rgba8Unorm;
    let own;
    let t = if blocks {
        t
    } else {
        own = pictures::plain(t);
        &own
    };
    if t.width != SIDE || t.height != SIDE || blocks != (t.pixels == Pixels::Bc3) {
        return;
    }
    let mut from = 0;
    for i in 0..to.mip_level_count().min(t.levels) {
        let side = SIDE >> i;
        let (row, rows) = if blocks { (side.div_ceil(4) * 16, side.div_ceil(4)) } else { (side * 4, side) };
        let Some(data) = t.data.get(from..from + (row * rows) as usize) else { return };
        from += data.len();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: to, mip_level: i, origin: wgpu::Origin3d { x: 0, y: 0, z: layer }, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn layer(parts: &[u32]) -> Worn {
        Worn { who: Wearer { body: 0, shown: 1, bone: 0, alpha: 1. }, parts: parts.to_vec(), always: false }
    }
    #[test]
    fn what_takes_light_leaves_a_share_and_never_black_edges() {
        let of = |f, dark: f32| match f {
            wgpu::BlendFactor::Zero => 0.,
            wgpu::BlendFactor::One => 1.,
            wgpu::BlendFactor::OneMinusSrc => 1. - dark,
            f => panic!("{f:?}"),
        };
        let left = |dark: f32, behind: f32| match (DARKER.operation, dark * of(DARKER.src_factor, dark), behind * of(DARKER.dst_factor, dark)) {
            (wgpu::BlendOperation::Add, a, b) => a + b,
            (_, a, b) => b - a,
        };
        assert_eq!([left(0.5, 0.2), left(0.5, 0.8), left(0., 0.8), left(1., 0.8)], [0.1, 0.4, 0.8, 0.]);
    }
    #[test]
    fn layers_on_the_same_part_go_up_together() {
        let all = [layer(&[]), layer(&[7]), layer(&[7, 8])];
        let of = |from: usize, part| rows(&all[from..], part, true).map(|r| (r.start, r.end)).collect::<Vec<_>>();
        assert_eq!(of(0, 7), [(0, 3)]);
        assert_eq!(of(0, 8), [(0, 1), (2, 3)]);
        assert_eq!(of(1, 9), []);
    }
    #[test]
    fn on_a_hidden_part_lies_only_what_stands_for_it() {
        let all = [layer(&[]), layer(&[7]), Worn { always: true, ..layer(&[7]) }, Worn { always: true, ..layer(&[]) }];
        let of = |part, shows| rows(&all, part, shows).map(|r| (r.start, r.end)).collect::<Vec<_>>();
        assert_eq!([of(7, true), of(7, false), of(8, false)], [vec![(0, 4)], vec![(2, 3)], vec![]]);
    }
}
