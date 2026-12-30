//! The ways of drawing: one pipeline for every kind of material, and what they read.
use ovr_scene::{Blend, Material, MODEL_STRIDE, TERRAIN_STRIDE};
use wgpu::{BindingType, ShaderStages};

pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
pub const SHADOW: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const COPY_STRIDE: usize = 36;
pub const BODY: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Float16x2, 3 => Uint8x4, 4 => Unorm8x4];

/// In the order in which they are drawn: solid, with holes, with soft edges, blended; and each of them from one side or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Kind(u8);
impl Kind {
    pub fn of(m: &Material) -> Kind {
        let how = match m.blend {
            Blend::Solid if m.cutoff <= 0. => 0,
            Blend::Solid => 2,
            // soft edges of something solid
            Blend::Alpha if m.cutoff > 0. => 4,
            _ => 6,
        };
        Kind(how + u8::from(m.two_sided))
    }
    pub fn blended(self) -> bool {
        self.0 >= 6
    }
    pub fn two_sided(self) -> bool {
        self.0 % 2 == 1
    }
}

pub struct Pipes {
    pub format: wgpu::TextureFormat,
    frame: wgpu::BindGroupLayout,
    /// Without the shadow, for making it.
    bare: wgpu::BindGroupLayout,
    material: wgpu::BindGroupLayout,
    samplers: [wgpu::Sampler; 4],
    compare: wgpu::Sampler,
    land: Vec<wgpu::RenderPipeline>,
    model: Vec<wgpu::RenderPipeline>,
    ghost: Vec<wgpu::RenderPipeline>,
    /// Brush that somebody stands in.
    pub open: wgpu::RenderPipeline,
    pub shadow: wgpu::RenderPipeline,
    pub depth: wgpu::RenderPipeline,
    pub mark: wgpu::RenderPipeline,
    pub edge: wgpu::RenderPipeline,
    pub shape: wgpu::RenderPipeline,
}

struct How<'a> {
    vertex: &'a str,
    /// None: only depth.
    fragment: Option<&'a str>,
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    material: bool,
    both_sides: bool,
    write_depth: bool,
    compare: wgpu::CompareFunction,
    /// Nearer by this much, for what lies flat on something else.
    bias: i32,
    /// (compare, on pass)
    stencil: Option<(wgpu::CompareFunction, wgpu::StencilOperation)>,
}
impl Default for How<'_> {
    fn default() -> Self {
        let compare = wgpu::CompareFunction::LessEqual;
        How { vertex: "", fragment: None, buffers: &[], material: false, both_sides: true, write_depth: true, compare, bias: 0, stencil: None }
    }
}

impl Pipes {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, samples: u32) -> Pipes {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let (v, f) = (ShaderStages::VERTEX, ShaderStages::FRAGMENT);
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let picture = |filterable| BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let uniform = BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let sampler = BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let depth_picture =
            BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let group = |entries: &[_]| device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries });
        let bare = group(&[entry(0, v | f, uniform), entry(1, v, picture(false))]);
        let frame = group(&[
            entry(0, v | f, uniform),
            entry(1, v, picture(false)),
            entry(2, f, depth_picture),
            entry(3, f, BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
            entry(4, f, picture(true)),
            entry(5, f, sampler),
        ]);
        let material = group(&[entry(0, v | f, uniform), entry(1, f, picture(true)), entry(2, f, sampler), entry(3, f, picture(true))]);

        let ground = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Unorm8x4, 3 => Float32x2];
        let ground = [Some(wgpu::VertexBufferLayout { array_stride: TERRAIN_STRIDE as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &ground })];
        let copy = wgpu::vertex_attr_array![5 => Uint32, 6 => Float32x4, 7 => Float32x4];
        let body = [
            Some(wgpu::VertexBufferLayout { array_stride: MODEL_STRIDE as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &BODY }),
            Some(wgpu::VertexBufferLayout { array_stride: COPY_STRIDE as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &copy }),
        ];
        let corner = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4];
        let corner = [Some(wgpu::VertexBufferLayout { array_stride: 52, step_mode: wgpu::VertexStepMode::Vertex, attributes: &corner })];

        let make = |h: How, shadow: bool| {
            let groups = [Some(if shadow { &bare } else { &frame }), Some(&material)];
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &groups[..if h.material { 2 } else { 1 }],
                immediate_size: 0,
            });
            let face = h.stencil.map_or(wgpu::StencilFaceState::IGNORE, |(compare, pass_op)| wgpu::StencilFaceState {
                compare,
                fail_op: wgpu::StencilOperation::Keep,
                depth_fail_op: pass_op,
                pass_op,
            });
            let target = |write_mask| [Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask })];
            let targets = target(if h.fragment.is_some() { wgpu::ColorWrites::ALL } else { wgpu::ColorWrites::empty() });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(h.vertex),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(h.vertex), compilation_options: Default::default(), buffers: h.buffers },
                primitive: wgpu::PrimitiveState {
                    front_face: wgpu::FrontFace::Cw,
                    cull_mode: (!h.both_sides).then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: if shadow { SHADOW } else { DEPTH },
                    depth_write_enabled: Some(h.write_depth),
                    depth_compare: Some(h.compare),
                    stencil: wgpu::StencilState { front: face, back: face, read_mask: 0xff, write_mask: 0xff },
                    bias: wgpu::DepthBiasState { constant: h.bias, slope_scale: h.bias as f32, clamp: 0. },
                }),
                multisample: wgpu::MultisampleState { count: if shadow { 1 } else { samples }, ..Default::default() },
                // a pass with a picture needs one in the pipeline too, also where only the depth counts
                fragment: (!shadow).then(|| wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(h.fragment.unwrap_or("nothing_f")),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let kinds = |vertex, [full, cut]: [&'static str; 2], buffers, ghost: bool| {
            let one = |k: u8| {
                let blended = k >= 6;
                make(
                    How {
                        vertex,
                        fragment: Some(if k / 2 == 1 || k / 2 == 2 { cut } else { full }),
                        buffers,
                        material: true,
                        both_sides: k % 2 == 1,
                        write_depth: !blended && !ghost,
                        bias: if blended && vertex == "ground_v" { -2 } else { 0 },
                        ..Default::default()
                    },
                    false,
                )
            };
            (0..8).map(one).collect::<Vec<_>>()
        };
        let models = ["model_f", "model_cut_f"];
        let plain = |vertex| How { vertex, buffers: &body, ..Default::default() };
        let sampler = |u: bool, v: bool| {
            let mode = |c| if c { wgpu::AddressMode::ClampToEdge } else { wgpu::AddressMode::Repeat };
            device.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: mode(u),
                address_mode_v: mode(v),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: 4,
                ..Default::default()
            })
        };
        let compare = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let always = wgpu::CompareFunction::Always;
        Pipes {
            format,
            land: kinds("ground_v", ["ground_f", "ground_cut_f"], &ground, false),
            model: kinds("model_v", models, &body, false),
            ghost: kinds("model_v", models, &body, true),
            open: make(
                How { vertex: "ground_v", fragment: Some("ground_open_f"), buffers: &ground, material: true, write_depth: false, ..Default::default() },
                false,
            ),
            shadow: make(How { bias: 2, ..plain("shadow_v") }, true),
            depth: make(plain("depth_v"), false),
            mark: make(How { write_depth: false, compare: always, stencil: Some((always, wgpu::StencilOperation::Replace)), ..plain("depth_v") }, false),
            edge: make(
                How {
                    fragment: Some("edge_f"),
                    write_depth: false,
                    stencil: Some((wgpu::CompareFunction::NotEqual, wgpu::StencilOperation::Keep)),
                    ..plain("edge_v")
                },
                false,
            ),
            shape: make(How { vertex: "shape_v", fragment: Some("shape_f"), buffers: &corner, write_depth: false, ..Default::default() }, false),
            samplers: [sampler(false, false), sampler(true, false), sampler(false, true), sampler(true, true)],
            compare,
            frame,
            bare,
            material,
        }
    }
    pub fn frame_layout(&self) -> &wgpu::BindGroupLayout {
        &self.frame
    }
    pub fn material_layout(&self) -> &wgpu::BindGroupLayout {
        &self.material
    }
    pub fn land(&self, k: Kind) -> &wgpu::RenderPipeline {
        &self.land[k.0 as usize]
    }
    pub fn model(&self, k: Kind, ghost: bool) -> &wgpu::RenderPipeline {
        let all = if ghost { &self.ghost } else { &self.model };
        &all[k.0 as usize]
    }
    /// What all draws read; and the same without the shadow.
    pub fn frame(
        &self,
        device: &wgpu::Device,
        globals: &wgpu::Buffer,
        bones: &wgpu::TextureView,
        shadow: &wgpu::TextureView,
        vision: &wgpu::TextureView,
    ) -> (wgpu::BindGroup, wgpu::BindGroup) {
        use wgpu::BindingResource::{Sampler, TextureView};
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let few = [entry(0, globals.as_entire_binding()), entry(1, TextureView(bones))];
        let more = [entry(2, TextureView(shadow)), entry(3, Sampler(&self.compare)), entry(4, TextureView(vision)), entry(5, Sampler(&self.samplers[3]))];
        let group = |layout, entries: &[_]| device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries });
        (group(&self.frame, &[&few[..], &more[..]].concat()), group(&self.bare, &few))
    }
    /// `pictures`: its own and the glow.
    pub fn material(
        &self,
        device: &wgpu::Device,
        uniforms: &wgpu::Buffer,
        offset: u64,
        size: u64,
        clamp: [bool; 2],
        pictures: [&wgpu::TextureView; 2],
    ) -> wgpu::BindGroup {
        use wgpu::BindingResource::{Sampler, TextureView};
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let uniform = wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: uniforms, offset, size: wgpu::BufferSize::new(size) });
        let sampler = &self.samplers[usize::from(clamp[0]) + 2 * usize::from(clamp[1])];
        let [own, glow] = pictures.map(TextureView);
        let entries = [entry(0, uniform), entry(1, own), entry(2, Sampler(sampler)), entry(3, glow)];
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.material, entries: &entries })
    }
}
