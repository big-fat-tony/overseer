//! Draws a [`Stage`] of ovr-scene: the map, whoever stands on it, and plain shapes. In a page on a canvas (WebGPU, WebGL2 where the browser
//! has none), natively into memory. It keeps nothing between two pictures but what was loaded.
//!
//! Colours are not taken to linear light on purpose, see shader.wgsl.
use glam::{Mat4, Vec3};
use ovr_scene::act::{self, Matrix};
use ovr_scene::land::Land;
use ovr_scene::stage::{Act, Actor, Eye, Stage};
use ovr_scene::{name_hash, Blend, Ground, Light, Model, Terrain, Texture, MODEL_STRIDE, TERRAIN_STRIDE};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use wgpu::util::DeviceExt;

mod effects;
pub use effects::small;
pub mod eye;
mod pictures;
mod pipes;
mod shapes;
#[doc(hidden)]
pub mod sprites;
use effects::Wearer;
use eye::View;
use pictures::{Job, Picture};
use pipes::{Kind, Pipes};
pub use wgpu;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Smooth edges: 4 or 1 samples a pixel.
    pub samples: u32,
    /// Side of the shadow picture; 0: no shadows.
    pub shadow: u32,
    /// Bytes of textures that go up in one frame at most.
    pub upload: usize,
    /// Leave WebGPU aside (to try the other way).
    pub only_webgl: bool,
    /// How bright the models are lit, against what the map's light says.
    pub look: Look,
}
impl Default for Options {
    fn default() -> Self {
        Options { samples: 4, shadow: 2048, upload: 8 << 20, only_webgl: false, look: Look::default() }
    }
}
/// What the game's files don't say, found by comparing with its pictures.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub model_sun: f32,
    pub model_sky: f32,
    pub rim: f32,
    /// 0 no shadow, 1 black.
    pub shadow: f32,
}
impl Default for Look {
    fn default() -> Self {
        Look { model_sun: 0.35, model_sky: 0.63, rim: 0.08, shadow: 0.35 }
    }
}
pub enum Target {
    #[cfg(target_arch = "wasm32")]
    Canvas(web_sys::HtmlCanvasElement),
    Window(wgpu::Instance, wgpu::Surface<'static>),
    /// Into memory, see [`Renderer::picture`].
    Memory,
}
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub draws: u32,
    pub triangles: u64,
    pub actors: u32,
    pub bones: u32,
    /// Making the commands, in milliseconds. What the graphics card needs is not known here.
    pub ms: f32,
    /// Bytes on the graphics card, as far as this crate made them.
    pub memory: usize,
    /// Bytes of textures still to go up.
    pub waiting: usize,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    view: [f32; 16],
    shadow: [f32; 16],
    eye: [f32; 4],
    ahead: [f32; 4],
    sun: [f32; 4],
    direction: [f32; 4],
    sky: [f32; 4],
    horizon: [f32; 4],
    below: [f32; 4],
    fog: [f32; 4],
    more: [f32; 4],
    vision: [f32; 4],
    screen: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    tint: [f32; 4],
    scroll: [f32; 2],
    cutoff: f32,
    sway: f32,
    unlit: f32,
    blend: f32,
    glow: f32,
    self_light: f32,
}
/// One copy of a model.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Copy1 {
    /// The first of its bones; the highest bit: it is light wherever it stands.
    bone: u32,
    colour: [f32; 4],
    edge: [f32; 4],
}
const _: () = assert!(size_of::<Copy1>() == pipes::COPY_STRIDE);
/// Uniforms of materials lie this far apart.
const APART: usize = 256;
/// Bones in one row of their texture (three texels each), as in the shader.
const ROW: usize = 512;

/// Materials with their textures.
struct Paint {
    pictures: Vec<Picture>,
    uniforms: wgpu::Buffer,
    all: Vec<Use>,
}
struct Use {
    texture: Option<u32>,
    glow: Option<u32>,
    clamp: [bool; 2],
    kind: Kind,
    /// Blades that open around who stands in them.
    brush: bool,
    group: wgpu::BindGroup,
}
struct Mesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    paint: Paint,
}
struct OnCard {
    mesh: Mesh,
    pieces: Vec<ovr_scene::Piece>,
}
struct Body {
    mesh: Mesh,
    /// Without its vertices and textures.
    model: Model,
    /// Radius of a ball around its feet, before the scale.
    reach: f32,
    /// Parts in the order they are drawn: solid ones first.
    order: Vec<usize>,
    /// On the graphics card.
    bytes: usize,
}
/// Copies of one model that show the same parts.
struct Batch {
    body: usize,
    shown: u128,
    copies: Range<u32>,
    ghost: bool,
    edge: bool,
}
struct Stood {
    id: u32,
    at: Vec3,
    radius: f32,
    height: f32,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: Option<(wgpu::Surface<'static>, wgpu::SurfaceConfiguration)>,
    memory: Option<wgpu::Texture>,
    options: Options,
    size: (u32, u32),
    pipes: Pipes,
    colour: Option<wgpu::TextureView>,
    /// None only until the size is known.
    depth: Option<wgpu::TextureView>,
    shadow: wgpu::TextureView,
    globals: wgpu::Buffer,
    bones: wgpu::Texture,
    copies: wgpu::Buffer,
    corners: wgpu::Buffer,
    /// The light and how open the brush is; whether there is any of them.
    vision: (wgpu::Texture, [bool; 2]),
    frame_groups: (wgpu::BindGroup, wgpu::BindGroup),
    white: wgpu::TextureView,
    light: Light,
    ground: Ground,
    land: Option<OnCard>,
    things: Vec<Actor>,
    thing_names: Vec<String>,
    bodies: Vec<Body>,
    names: HashMap<String, usize>,
    jobs: std::collections::VecDeque<Job>,
    sparks: effects::Sparks,
    stood: Vec<Stood>,
    /// Where the bones are that an effect goes with, from their axes to the map: (actor, [`name_hash`] of the bone).
    held: effects::Held,
    stats: Stats,
    made: usize,
    wrong: Arc<Mutex<Option<String>>>,
    gone: Arc<AtomicBool>,
    #[cfg(target_arch = "wasm32")]
    watch: Option<Watch>,
    backend: String,
}

/// What the graphics card complains about in a page, asked for now and then instead of listened to.
#[cfg(target_arch = "wasm32")]
struct Watch {
    scopes: Vec<wgpu::ErrorScopeGuard>,
    draws: u32,
}
#[cfg(target_arch = "wasm32")]
impl Watch {
    const EVERY: u32 = 30;
    fn open(device: &wgpu::Device) -> Vec<wgpu::ErrorScopeGuard> {
        [wgpu::ErrorFilter::Validation, wgpu::ErrorFilter::OutOfMemory, wgpu::ErrorFilter::Internal].map(|f| device.push_error_scope(f)).into()
    }
    fn new(device: &wgpu::Device) -> Watch {
        Watch { scopes: Self::open(device), draws: 0 }
    }
    fn look(&mut self, device: &wgpu::Device, wrong: &Arc<Mutex<Option<String>>>) {
        self.draws += 1;
        if self.draws % Self::EVERY != 1 {
            return;
        }
        // (the last one opened is closed first)
        while let Some(s) = self.scopes.pop() {
            let (got, keep) = (s.pop(), wrong.clone());
            wasm_bindgen_futures::spawn_local(async move {
                if let Some(e) = got.await {
                    keep.lock().unwrap().get_or_insert_with(|| e.to_string());
                }
            });
        }
        self.scopes = Self::open(device);
    }
}
#[cfg(target_arch = "wasm32")]
impl Drop for Watch {
    fn drop(&mut self) {
        while self.scopes.pop().is_some() {}
    }
}

/// In a page the card keeps everything until the garbage collector comes by, which knows nothing of how much that is: it is given back at once.
#[cfg(target_arch = "wasm32")]
impl Drop for Renderer {
    fn drop(&mut self) {
        self.watch = None;
        self.device.destroy();
    }
}

const LAND: usize = usize::MAX;

fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    return web_sys::window().and_then(|w| w.performance()).map_or(0., |p| p.now());
    #[cfg(not(target_arch = "wasm32"))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1e3
    }
}

impl Renderer {
    pub async fn new(target: Target, size: (u32, u32), options: Options) -> Result<Renderer, String> {
        #[cfg(target_arch = "wasm32")]
        let target = match target {
            Target::Canvas(canvas) => {
                let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
                d.backends = if options.only_webgl { wgpu::Backends::GL } else { wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL };
                let instance = wgpu::util::new_instance_with_webgpu_detection(d).await;
                let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas)).map_err(|e| e.to_string())?;
                Target::Window(instance, surface)
            }
            t => t,
        };
        let (instance, surface) = match target {
            Target::Window(i, s) => (i, Some(s)),
            _ => (wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle()), None),
        };
        let wish = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface.as_ref(),
            ..Default::default()
        };
        let adapter = instance.request_adapter(&wish).await.map_err(|e| format!("no graphics card can be used: {e}"))?;
        let info = adapter.get_info();
        let limits = if info.backend == wgpu::Backend::Gl { wgpu::Limits::downlevel_webgl2_defaults() } else { wgpu::Limits::downlevel_defaults() };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("ovr-render"),
                required_features: adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC,
                required_limits: limits.using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        let wrong = Arc::new(Mutex::new(None));
        // (Safari and the web view of macOS never let go of a device that has had a listener, not even after it is destroyed: 14 MB for each closed viewer)
        let listen = info.backend != wgpu::Backend::BrowserWebGpu;
        if listen {
            let keep = wrong.clone();
            device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
                keep.lock().unwrap().get_or_insert_with(|| e.to_string());
            }));
        }
        #[cfg(target_arch = "wasm32")]
        let watch = (!listen).then(|| Watch::new(&device));
        let gone = Arc::new(AtomicBool::new(false));
        let tell = gone.clone();
        device.set_device_lost_callback(move |_, _| tell.store(true, Ordering::Relaxed));
        let (surface, format) = match surface {
            None => (None, wgpu::TextureFormat::Rgba8Unorm),
            Some(s) => {
                let mut c = s.get_default_config(&adapter, size.0.max(1), size.1.max(1)).ok_or("this graphics card can't draw on the canvas")?;
                let can = s.get_capabilities(&adapter).formats;
                c.format =
                    *can.iter().find(|f| f.remove_srgb_suffix() == **f && !f.has_depth_aspect() && f.block_copy_size(None) == Some(4)).unwrap_or(&c.format);
                s.configure(&device, &c);
                let f = c.format;
                (Some((s, c)), f)
            }
        };
        let samples = if options.samples >= 4 && adapter.get_texture_format_features(format).flags.sample_count_supported(4) { 4 } else { 1 };
        let options = Options { samples, ..options };
        let pipes = Pipes::new(&device, format, samples);

        let side = options.shadow.clamp(1, device.limits().max_texture_dimension_2d);
        let shadow = texture(&device, (side, side), pipes::SHADOW, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let globals = buffer(&device, size_of::<Globals>(), wgpu::BufferUsages::UNIFORM);
        let bones = bone_texture(&device, 16);
        let vision = vision_texture(&device, 1);
        queue.write_texture(vision.as_image_copy(), &[255, 0, 255, 0], row(4), vision.size());
        let white = texture(&device, (1, 1), wgpu::TextureFormat::Rgba8Unorm, 1, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        queue.write_texture(white.as_image_copy(), &[255; 4], row(4), white.size());
        let shadow = view(&shadow);
        let frame_groups = pipes.frame(&device, &globals, &view(&bones), &shadow, &view(&vision));
        let mut r = Renderer {
            surface,
            memory: None,
            options,
            size: (0, 0),
            colour: None,
            depth: None,
            shadow,
            globals,
            bones,
            copies: buffer(&device, size_of::<Copy1>() * 64, wgpu::BufferUsages::VERTEX),
            corners: buffer(&device, size_of::<shapes::Corner>() * 1024, wgpu::BufferUsages::VERTEX),
            vision: (vision, [false; 2]),
            frame_groups,
            white: view(&white),
            light: Light {
                sun: [0.6, 0.57, 0.5],
                direction: [0.35, -0.85, 0.4],
                sky: [0.6, 0.65, 0.75],
                horizon: [0.45, 0.45, 0.5],
                below: [0.3, 0.3, 0.32],
                ..Default::default()
            },
            ground: Ground::default(),
            land: None,
            things: vec![],
            thing_names: vec![],
            bodies: vec![],
            names: HashMap::new(),
            jobs: Default::default(),
            sparks: effects::Sparks::new(&device, &pipes, samples),
            stood: vec![],
            held: HashMap::new(),
            stats: Stats::default(),
            made: 0,
            wrong,
            gone,
            #[cfg(target_arch = "wasm32")]
            watch,
            backend: format!("{} ({:?})", info.name, info.backend),
            device,
            queue,
            pipes,
        };
        r.resize(size);
        Ok(r)
    }

    /// "Apple M5 Max (Metal)"
    pub fn backend(&self) -> &str {
        &self.backend
    }
    /// The graphics card still has what was loaded (WebGPU; WebGL tells the canvas).
    pub fn alive(&self) -> bool {
        !self.gone.load(Ordering::Relaxed)
    }
    /// The first thing the graphics card complained about since the last call.
    pub fn error(&self) -> Option<String> {
        self.wrong.lock().unwrap().take()
    }
    pub fn stats(&self) -> &Stats {
        &self.stats
    }
    pub fn size(&self) -> (u32, u32) {
        self.size
    }
    pub fn resize(&mut self, size: (u32, u32)) {
        let most = self.device.limits().max_texture_dimension_2d;
        let size = (size.0.clamp(1, most), size.1.clamp(1, most));
        if size == self.size {
            return;
        }
        self.size = size;
        let attach = wgpu::TextureUsages::RENDER_ATTACHMENT;
        if let Some((s, c)) = &mut self.surface {
            (c.width, c.height) = size;
            s.configure(&self.device, c);
        } else {
            self.memory = Some(texture(&self.device, size, self.pipes.format, 1, attach | wgpu::TextureUsages::COPY_SRC));
        }
        // (a web page would keep the old ones, megabytes each, until it next tidies up)
        self.colour.iter().chain(&self.depth).for_each(|v| v.texture().destroy());
        let n = self.options.samples;
        self.colour = (n > 1).then(|| view(&texture(&self.device, size, self.pipes.format, n, attach)));
        self.depth = Some(view(&texture(&self.device, size, pipes::DEPTH, n, attach)));
    }

    // -------------------------------------------------------------------------------------------- loading
    pub fn set_terrain(&mut self, t: Terrain) {
        self.set_land(Land { terrain: t, finer: vec![] });
    }
    /// The map with small pictures; [`Self::lacking`] says which finer ones to bring next.
    pub fn set_land(&mut self, mut land: Land) {
        let [v, i] = [std::mem::take(&mut land.terrain.vertices), std::mem::take(&mut land.terrain.indices)];
        self.set_land_from(land, [v.len(), i.len()], &|what, from, to| to.copy_from_slice(&[&v, &i][what][from..][..to.len()]));
    }
    /// The same with its vertices (0) and indices (1) lying elsewhere: so many bytes of each, and `copy` brings those from a place on.
    pub fn set_land_from(&mut self, Land { terrain: mut t, finer }: Land, bytes: [usize; 2], copy: &dyn Fn(usize, usize, &mut [u8])) {
        self.jobs.retain(|j| j.owner != LAND);
        let pieces: Vec<_> = std::mem::take(&mut t.pieces).into_iter().filter(|p| (p.material as usize) < t.materials.len()).collect();
        let paint = self.paint(LAND, &t.materials, std::mem::take(&mut t.textures), &finer, 1.);
        self.made += bytes[0] + bytes[1];
        let one = |what: usize, n: usize, usage| filled(&self.device, n, usage, &|from, to| copy(what, from, to));
        // (a draw needs whole vertices)
        let vertices = one(0, bytes[0] / TERRAIN_STRIDE * TERRAIN_STRIDE, wgpu::BufferUsages::VERTEX);
        let mesh = Mesh { vertices, indices: one(1, bytes[1], wgpu::BufferUsages::INDEX), paint };
        self.things = t
            .things
            .iter()
            .enumerate()
            .map(|(i, x)| Actor {
                id: 0x8000_0000 | i as u32,
                model: x.model.clone(),
                at: [x.at[0], x.at[2]],
                height: Some(x.at[1]),
                turn: x.turn,
                scale: x.scale,
                alpha: 1.,
                tint: [1.; 3],
                now: Act { clips: vec![name_hash("Idle1")], loops: true, ..Default::default() },
                ..Default::default()
            })
            .collect();
        self.thing_names = t.things.into_iter().map(|x| x.name).collect();
        self.light = t.light;
        self.ground = t.ground;
        self.land = Some(OnCard { mesh, pieces });
    }
    /// Pictures of the map that lack their finer levels, and how far from a place the nearest piece is that shows them.
    pub fn lacking(&self, at: [f32; 2]) -> Vec<(usize, f32)> {
        let Some(land) = &self.land else { return vec![] };
        let paint = &land.mesh.paint;
        let mut far = vec![f32::MAX; paint.pictures.len()];
        for p in &land.pieces {
            let d = [0, 2].map(|k| (p.low[k] - at[k / 2]).max(at[k / 2] - p.high[k]).max(0.));
            let u = &paint.all[p.material as usize];
            for n in [u.texture, u.glow].into_iter().flatten() {
                if let Some(f) = far.get_mut(n as usize) {
                    *f = f.min(d[0].hypot(d[1]));
                }
            }
        }
        far.into_iter().enumerate().filter(|(n, _)| paint.pictures[*n].lacks > 0).collect()
    }
    /// The finer levels of a picture of the map.
    pub fn add_finer(&mut self, picture: usize, t: Texture) {
        let Some(p) = self.land.as_mut().and_then(|l| l.mesh.paint.pictures.get_mut(picture)) else { return };
        self.made += t.data.len();
        self.jobs.extend(pictures::more(p, t, LAND, picture));
    }
    /// Shows or hides the map's own things (buildings, shop keepers) by the game's name of them.
    pub fn show_things(&mut self, shown: impl Fn(&str) -> bool) {
        self.things.iter_mut().zip(&self.thing_names).for_each(|(t, n)| t.alpha = f32::from(shown(n)));
    }
    /// Files of the models that the map's own things need.
    pub fn thing_models(&self) -> Vec<String> {
        let mut v: Vec<_> = self.things.iter().map(|t| t.model.clone()).collect();
        v.sort();
        v.dedup();
        v
    }
    /// Names of all that are loaded.
    pub fn models(&self) -> impl Iterator<Item = &str> {
        self.names.keys().map(String::as_str)
    }
    pub fn has_model(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }
    pub fn model(&self, name: &str) -> Option<&Model> {
        self.names.get(name).map(|&i| &self.bodies[i].model)
    }
    /// `name` as actors have it: "champion/jinx_4". A second one of the same name takes the place of the first.
    pub fn add_model(&mut self, name: &str, mut m: Model) {
        let i = self.names.get(name).copied().unwrap_or(self.bodies.len());
        self.jobs.retain(|j| j.owner != i);
        let before = self.made;
        m.parts.retain(|p| (p.material as usize) < m.materials.len());
        let paint = self.paint(i, &m.materials, std::mem::take(&mut m.textures), &[], m.self_light);
        let (vertices, indices) = (std::mem::take(&mut m.vertices), std::mem::take(&mut m.indices));
        let mesh = self.mesh(&vertices, &indices, MODEL_STRIDE, paint);
        let far = vertices
            .as_chunks::<MODEL_STRIDE>()
            .0
            .iter()
            .map(|v| Vec3::from(bytemuck::pod_read_unaligned::<[f32; 3]>(&v[..12])).length_squared())
            .fold(0., f32::max);
        let mut order: Vec<usize> = (0..m.parts.len()).filter(|i| m.parts[*i].count > 0).collect();
        order.sort_by_key(|&p| mesh.paint.all[m.parts[p].material as usize].kind);
        let body = Body { mesh, reach: far.sqrt() * if m.scale > 0. { m.scale } else { 1. }, model: m, order, bytes: self.made - before };
        if i < self.bodies.len() {
            self.made = self.made.saturating_sub(self.bodies[i].bytes);
            self.bodies[i] = body;
        } else {
            self.bodies.push(body);
            self.names.insert(name.into(), i);
        }
    }
    /// The effects of one file of the pack: "jinx_4".
    pub fn add_effects(&mut self, name: &str, e: ovr_scene::effects::Effects) {
        self.sparks.add(name, e);
    }
    /// Pictures of effects: they have to be there before the files that name them.
    pub fn add_effect_pictures(&mut self, s: ovr_scene::effects::Sheets) {
        self.sparks.add_sheets(s);
    }
    /// Leaves out the files of effects that `keep` does not want. `awaited`: a picture of a file that is still to be added.
    pub fn keep_effects(&mut self, keep: impl Fn(&str) -> bool, awaited: impl Fn(u64) -> bool) {
        self.sparks.keep(keep, awaited);
    }
    pub fn effects(&self, name: &str) -> Option<&ovr_scene::effects::Effects> {
        self.sparks.file(name)
    }
    /// Leaves out the models that `keep` does not want.
    pub fn keep_models(&mut self, keep: impl Fn(&str) -> bool) {
        let mut stay = vec![false; self.bodies.len()];
        self.names.retain(|n, i| {
            stay[*i] = keep(n);
            stay[*i]
        });
        // where each that stays goes: as many places on as there are before it
        let (mut n, mut to) = (0, vec![]);
        for &s in &stay {
            to.push(n);
            n += usize::from(s);
        }
        self.names.values_mut().for_each(|i| *i = to[*i]);
        self.jobs.retain(|j| j.owner == LAND || stay[j.owner]);
        self.jobs.iter_mut().filter(|j| j.owner != LAND).for_each(|j| j.owner = to[j.owner]);
        let mut there = stay.iter();
        self.bodies.retain(|b| {
            let s = there.next() == Some(&true);
            if !s {
                self.made = self.made.saturating_sub(b.bytes);
                // (a web page would give them back only when it next tidies up)
                b.mesh.paint.pictures.iter().for_each(|p| p.on_card.destroy());
                [&b.mesh.vertices, &b.mesh.indices, &b.mesh.paint.uniforms].into_iter().for_each(wgpu::Buffer::destroy);
            }
            s
        });
    }
    fn mesh(&mut self, vertices: &[u8], indices: &[u8], stride: usize, paint: Paint) -> Mesh {
        self.made += vertices.len() + indices.len();
        // a draw needs whole vertices and the card whole words
        let vertices = &vertices[..vertices.len() / stride * stride];
        let one = |contents: &[u8], usage| self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage });
        Mesh { vertices: one(vertices, wgpu::BufferUsages::VERTEX), indices: one(indices, wgpu::BufferUsages::INDEX), paint }
    }
    fn paint(&mut self, owner: usize, uses: &[ovr_scene::Material], textures: Vec<Texture>, finer: &[u32], self_light: f32) -> Paint {
        let mut raw = vec![0u8; APART * uses.len().max(1)];
        for (i, m) in uses.iter().enumerate() {
            let u = Uniform {
                tint: m.tint,
                scroll: m.scroll,
                cutoff: m.cutoff,
                sway: m.sway,
                unlit: f32::from(m.unlit),
                blend: match m.blend {
                    Blend::Solid => 0.,
                    Blend::Alpha => 1.,
                    Blend::Premultiplied => 2.,
                    Blend::Add => 3.,
                },
                glow: f32::from(m.glow.is_some()),
                self_light,
            };
            raw[i * APART..][..size_of::<Uniform>()].copy_from_slice(bytemuck::bytes_of(&u));
        }
        let usage = wgpu::BufferUsages::UNIFORM;
        let uniforms = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &raw, usage });
        let mut pictures = vec![];
        for (n, t) in textures.into_iter().enumerate() {
            self.made += t.data.len();
            let (p, job) = pictures::put(&self.device, &self.queue, t, owner, n, finer.get(n).copied().unwrap_or(0));
            pictures.push(p);
            self.jobs.extend(job);
        }
        let mut paint = Paint { pictures, uniforms, all: vec![] };
        for (i, m) in uses.iter().enumerate() {
            let kind = Kind::of(m);
            let group = self.group(&paint, i, m.texture, m.glow, m.clamp);
            paint.all.push(Use { texture: m.texture, glow: m.glow, clamp: m.clamp, kind, brush: m.sway > 0. && m.cutoff > 0., group });
        }
        paint
    }
    fn group(&self, p: &Paint, i: usize, texture: Option<u32>, glow: Option<u32>, clamp: [bool; 2]) -> wgpu::BindGroup {
        let one = |n: Option<u32>| match n.and_then(|n| p.pictures.get(n as usize)).filter(|t| t.ready < t.on_card.mip_level_count()) {
            Some(t) => t.on_card.create_view(&wgpu::TextureViewDescriptor { base_mip_level: t.ready, ..Default::default() }),
            None => self.white.clone(),
        };
        self.pipes.material(&self.device, &p.uniforms, (i * APART) as u64, size_of::<Uniform>() as u64, clamp, [&one(texture), &one(glow)])
    }
    /// Of the pictures at most about so many bytes go up with each frame from now on.
    pub fn upload_at_most(&mut self, bytes: usize) {
        self.options.upload = bytes;
    }
    /// Puts up some of the waiting textures; `draw` does it by itself. Gives how many bytes are left.
    pub fn load_some(&mut self, bytes: usize) -> usize {
        let mut left = bytes as i64;
        while left > 0 {
            let Some(mut job) = self.jobs.pop_front() else { break };
            let (owner, n) = (job.owner, job.picture);
            let paint = if owner == LAND { self.land.as_mut().map(|l| &mut l.mesh.paint) } else { self.bodies.get_mut(owner).map(|b| &mut b.mesh.paint) };
            let Some(paint) = paint else { continue };
            left -= job.some(&self.queue, &mut paint.pictures[n], left.min(4 << 20) as u32) as i64;
            if !job.done {
                self.jobs.push_front(job);
                continue;
            }
            // now all of it is there: look at the largest level
            let Some(paint) = (if owner == LAND { self.land.as_ref().map(|l| &l.mesh.paint) } else { self.bodies.get(owner).map(|b| &b.mesh.paint) }) else {
                continue;
            };
            let n = Some(n as u32);
            let new: Vec<_> = (paint.all.iter().enumerate())
                .filter(|(_, u)| u.texture == n || u.glow == n)
                .map(|(i, u)| (i, self.group(paint, i, u.texture, u.glow, u.clamp)))
                .collect();
            let paint = if owner == LAND { &mut self.land.as_mut().unwrap().mesh.paint } else { &mut self.bodies[owner].mesh.paint };
            new.into_iter().for_each(|(i, g)| paint.all[i].group = g);
        }
        self.waiting()
    }
    /// Bytes of textures that are still to go up.
    pub fn waiting(&self) -> usize {
        self.jobs.iter().map(Job::left).sum()
    }

    /// The square of the map that `set_vision` covers: its south west corner and its side.
    pub fn vision_area(&self) -> ([f32; 2], f32) {
        let g = &self.ground;
        (g.low, (g.width.max(g.height).max(1) as f32 * g.cell).max(1.))
    }
    /// What is seen of the map ([`Self::vision_area`]): a square of bytes from the south west corner, row by row to the north, 0 dark to 255 seen. None: all.
    /// `shown`: how light the ground is drawn there (`Cover::shown`), as `seen`. `open`: how open the brush is there, 255 the most. None: nowhere.
    pub fn set_vision(&mut self, seen: Option<&[u8]>, shown: Option<&[u8]>, open: Option<&[u8]>) {
        let side = seen.or(open).map_or(0, |s| s.len().isqrt()) as u32;
        self.vision.1 = [seen.is_some_and(|s| !s.is_empty()), open.is_some_and(|o| o.iter().any(|v| *v > 0))];
        if side == 0 {
            return;
        }
        if self.vision.0.width() != side {
            self.vision.0.destroy();
            self.vision.0 = vision_texture(&self.device, side);
            self.regroup();
        }
        let one = |from: Option<&[u8]>, i: usize, none: u8| from.and_then(|f| f.get(i)).copied().unwrap_or(none);
        let all: Vec<u8> = (0..(side * side) as usize).flat_map(|i| [one(seen, i, 255), one(open, i, 0), one(shown.or(seen), i, 255), 0]).collect();
        self.queue.write_texture(self.vision.0.as_image_copy(), &all, row(side * 4), self.vision.0.size());
    }
    fn regroup(&mut self) {
        self.frame_groups = self.pipes.frame(&self.device, &self.globals, &view(&self.bones), &self.shadow, &view(&self.vision.0));
    }

    // -------------------------------------------------------------------------------------------- questions
    pub fn view(&self, eye: &Eye) -> View {
        View::new(eye, self.size)
    }
    /// The pixel of a place on the map (x, y, z), for what the page draws itself. It may lie outside of the picture; None: behind the eye.
    pub fn project(&self, eye: &Eye, at: [f32; 3]) -> Option<[f32; 2]> {
        self.view(eye).pixel(at.into())
    }
    /// Height of the ground.
    pub fn ground(&self, x: f32, z: f32) -> f32 {
        self.ground.at(x, z)
    }
    /// The place on the ground under a pixel.
    pub fn unproject(&self, eye: &Eye, pixel: [f32; 2]) -> Option<[f32; 3]> {
        self.view(eye).ground(pixel, &self.ground)
    }
    /// Who of the last picture is under a pixel: the nearest one, by the size of its body.
    pub fn pick(&self, eye: &Eye, pixel: [f32; 2]) -> Option<u32> {
        let v = self.view(eye);
        let ray = v.ray(pixel);
        let hits = self.stood.iter().filter_map(|s| eye::hit(v.from, ray, s.at, s.radius, s.height).map(|t| (t, s.id)));
        hits.min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    /// Where the health bar of an actor floats; None: its model is not loaded.
    pub fn bar(&self, who: &Actor) -> Option<[f32; 3]> {
        self.model(&who.model).map(|m| act::bar_at(m, who, self.ground.at(who.at[0], who.at[1])))
    }

    /// How far above that point on the screen its lower edge is, in heights of the picture.
    pub fn bar_lift(&self, who: &Actor) -> f32 {
        self.model(&who.model).map_or(100., |m| m.size.bar_height * who.scale) * act::BAR_LIFT
    }

    // -------------------------------------------------------------------------------------------- drawing
    pub fn draw(&mut self, stage: &Stage, eye: &Eye) {
        let began = now_ms();
        #[cfg(target_arch = "wasm32")]
        if let Some(w) = &mut self.watch {
            w.look(&self.device, &self.wrong);
        }
        let waiting = self.load_some(self.options.upload);
        let v = self.view(eye);
        let mut stats = Stats { waiting, memory: self.made + self.pictures() + self.sparks.memory(), ..Default::default() };

        let (batches, edges, wearers) = self.stand(stage, &v, &mut stats);
        let mut corners = vec![];
        if self.land.is_some() {
            shapes::floor(&self.ground, v.from.y, &mut corners);
        }
        let floor = corners.len() as u32;
        stage.shapes.iter().filter(|d| shapes::on_ground(&d.shape)).for_each(|d| shapes::add(d, &self.ground, &v, &mut corners));
        let low = corners.len() as u32;
        stage.shapes.iter().filter(|d| !shapes::on_ground(&d.shape)).for_each(|d| shapes::add(d, &self.ground, &v, &mut corners));
        fill(&self.device, &self.queue, &mut self.corners, &corners);
        self.sparks.prepare(&self.device, &self.queue, stage, &v, &self.ground, (&wearers, &self.held));
        stats.waiting += self.sparks.waiting;
        self.tell(stage, eye, &v);

        let (picture, shown) = match &self.surface {
            None => (self.memory.clone(), None),
            Some((s, c)) => match s.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => (Some(t.texture.clone()), Some(t)),
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    s.configure(&self.device, c); // the next picture will do
                    (None, None)
                }
                _ => (None, None),
            },
        };
        let (Some(picture), Some(depth)) = (picture, &self.depth) else { return };
        let picture = view(&picture);
        let mut enc = self.device.create_command_encoder(&Default::default());
        if self.options.shadow > 0 {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipes.shadow);
            pass.set_bind_group(0, &self.frame_groups.1, &[]);
            batches.iter().filter(|b| !b.edge).for_each(|b| self.draw_batch(&mut pass, b, false, &mut stats));
        }
        {
            let clear = self.light.fog;
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("picture"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.colour.as_ref().unwrap_or(&picture),
                    depth_slice: None,
                    resolve_target: self.colour.as_ref().map(|_| &picture),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: clear[0] as f64, g: clear[1] as f64, b: clear[2] as f64, a: 1. }),
                        store: if self.colour.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.), store: wgpu::StoreOp::Discard }),
                    stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frame_groups.0, &[]);
            let draw_corners = |pass: &mut wgpu::RenderPass, r: Range<u32>, stats: &mut Stats| {
                if !r.is_empty() {
                    pass.set_pipeline(&self.pipes.shape);
                    pass.set_vertex_buffer(0, self.corners.slice(..));
                    stats.draws += 1;
                    stats.triangles += r.len() as u64 / 3;
                    pass.draw(r, 0..1);
                }
            };
            // (before the map: the edges of its leaves are mixed with what is there already)
            draw_corners(&mut pass, 0..floor, &mut stats);
            let (high, open) = self.draw_land(&mut pass, stage.layer, &v, &mut stats);
            self.sparks.draw(&mut pass, false, &mut stats);
            draw_corners(&mut pass, floor..low, &mut stats);
            batches.iter().filter(|b| !b.ghost).for_each(|b| self.draw_batch(&mut pass, b, true, &mut stats));
            // first only how far away they are, so that the inside of a ghost doesn't show through
            for b in batches.iter().filter(|b| b.ghost) {
                pass.set_pipeline(&self.pipes.depth);
                self.draw_batch(&mut pass, b, false, &mut stats);
                self.draw_batch(&mut pass, b, true, &mut stats);
            }
            self.draw_worn(&mut pass, &mut stats);
            for b in &edges {
                pass.set_stencil_reference(1);
                pass.set_pipeline(&self.pipes.mark);
                self.draw_batch(&mut pass, b, false, &mut stats);
                pass.set_pipeline(&self.pipes.edge);
                self.draw_batch(&mut pass, b, false, &mut stats);
            }
            if let Some(land) = &self.land {
                self.use_land(&mut pass, land);
                // (after everybody, who shows through them)
                open.into_iter().for_each(|r| self.draw_pieces(&mut pass, land, r, true, &mut stats));
                high.into_iter().for_each(|i| self.draw_pieces(&mut pass, land, i..i + 1, false, &mut stats));
            }
            self.sparks.draw(&mut pass, true, &mut stats);
            draw_corners(&mut pass, low..corners.len() as u32, &mut stats);
        }
        self.queue.submit([enc.finish()]);
        if let Some(t) = shown {
            self.queue.present(t);
        }
        stats.ms = (now_ms() - began) as f32;
        self.stats = stats;
    }

    /// Bytes of what is drawn into.
    fn pictures(&self) -> usize {
        let n = self.options.samples as usize;
        let own = self.size.0 as usize * self.size.1 as usize * 4 * (n + if n > 1 { n + 1 } else { 1 });
        own + (self.options.shadow as usize).pow(2) * 4
    }
    /// Poses everybody who is in the picture, and sorts them into batches.
    fn stand(&mut self, stage: &Stage, v: &View, stats: &mut Stats) -> (Vec<Batch>, Vec<Batch>, HashMap<u32, Wearer>) {
        let mut who: Vec<(bool, usize, u128, u32, &Actor)> = vec![];
        let mut bones: Vec<Matrix> = vec![];
        let wanted: HashSet<(u32, u32)> = stage.effects.iter().filter(|p| p.bone != 0).filter_map(|p| Some((p.worn?, p.bone))).collect();
        self.held.clear();
        self.stood.clear();
        self.things.iter_mut().for_each(|t| t.now.t = stage.seconds);
        for a in self.things.iter().chain(&stage.actors) {
            let Some(&i) = self.names.get(&a.model) else { continue };
            let b = &self.bodies[i];
            if a.alpha <= 0. || a.scale <= 0. {
                continue;
            }
            let place = act::placed(&b.model, a, self.ground.at(a.at[0], a.at[1]));
            let at = Vec3::new(place[3], place[7], place[11]);
            // arms and weapons reach out of the resting pose, and shadows come in from the side
            if !v.sees(at, b.reach * a.scale * 1.3 + 150.) {
                continue;
            }
            let posed = b.model.pose(a);
            let first = bones.len() as u32;
            b.model.skeleton.skin_on(&posed.pose, &place, &mut bones);
            if wanted.iter().any(|w| w.0 == a.id) {
                let at = b.model.skeleton.stand(&posed.pose);
                let named = b.model.skeleton.bones.iter().map(|x| (a.id, name_hash(&x.name)));
                self.held.extend(named.zip(&at).filter(|x| wanted.contains(&x.0)).map(|(k, m)| (k, ovr_scene::times(&place, m))));
            }
            if b.model.skeleton.bones.is_empty() {
                bones.push(place); // nothing but a rigid thing
            }
            let shown = posed.shown.iter().take(128).enumerate().fold(0u128, |s, (k, on)| s | (u128::from(*on) << k));
            self.stood.push(Stood { id: a.id, at, radius: b.model.size.radius.max(35.) * a.scale, height: b.model.size.tall.max(80.) * a.scale });
            who.push((a.alpha < 1., i, shown, first, a));
        }
        who.sort_by_key(|w| (w.0, w.1, w.2));
        (stats.actors, stats.bones) = (who.len() as u32, bones.len() as u32);
        let mut copies: Vec<Copy1> = vec![];
        let mut batches: Vec<Batch> = vec![];
        let mut edges = vec![];
        let dressed: HashSet<u32> = stage.effects.iter().filter_map(|p| p.worn).collect();
        let mut wearers = HashMap::new();
        for (ghost, body, shown, bone, a) in who {
            let n = copies.len() as u32;
            let [r, g, b] = a.tint;
            let edge = a.outline.map_or([0.; 4], |[r, g, b]| [r, g, b, (self.size.1 as f32 / 360.).max(1.5)]);
            let (bone, alpha) = (bone | u32::from(a.seen) << 31, a.alpha.min(1.));
            copies.push(Copy1 { bone, colour: [r, g, b, alpha], edge });
            if dressed.contains(&a.id) {
                wearers.insert(a.id, Wearer { body, shown, bone, alpha });
            }
            if a.outline.is_some() {
                edges.push(Batch { body, shown, copies: n..n + 1, ghost, edge: true });
            }
            match batches.last_mut() {
                Some(l) if !ghost && (l.ghost, l.body, l.shown) == (ghost, body, shown) => l.copies.end = n + 1,
                _ => batches.push(Batch { body, shown, copies: n..n + 1, ghost, edge: false }),
            }
        }
        fill(&self.device, &self.queue, &mut self.copies, &copies);
        let rows = bones.len().div_ceil(ROW);
        if rows as u32 > self.bones.height() {
            self.bones.destroy();
            self.bones = bone_texture(&self.device, (rows as u32).next_power_of_two());
            self.regroup();
        }
        if rows > 0 {
            bones.resize(rows * ROW, [0.; 12]);
            let size = wgpu::Extent3d { width: ROW as u32 * 3, height: rows as u32, depth_or_array_layers: 1 };
            self.queue.write_texture(self.bones.as_image_copy(), bytemuck::cast_slice(&bones), row(ROW as u32 * 48), size);
        }
        (batches, edges, wearers)
    }
    /// The layers of effects on bodies, over what the bodies are drawn with.
    fn draw_worn(&self, pass: &mut wgpu::RenderPass, stats: &mut Stats) {
        let mut from = 0;
        for layers in self.sparks.worn.chunk_by(|a, b| a.who.bone == b.who.bone) {
            let who = &layers[0].who;
            let body = &self.bodies[who.body];
            pass.set_vertex_buffer(0, body.mesh.vertices.slice(..));
            pass.set_index_buffer(body.mesh.indices.slice(..), wgpu::IndexFormat::Uint16);
            for &i in body.order.iter().filter(|&&i| i >= 128 || who.shown >> i & 1 == 1) {
                let part = &body.model.parts[i];
                let u = &body.mesh.paint.all[part.material as usize];
                if u.kind.blended() {
                    continue;
                }
                for r in effects::rows(layers, ovr_scene::name_hash(&part.name)) {
                    pass.set_pipeline(self.sparks.coat(u.kind.two_sided()));
                    self.sparks.dress(pass, from + r.start..from + r.end);
                    pass.set_bind_group(1, &u.group, &[]);
                    stats.draws += 1;
                    stats.triangles += (part.count / 3) as u64 * r.len() as u64;
                    pass.draw_indexed(part.first..part.first + part.count, 0, 0..r.len() as u32);
                }
            }
            from += layers.len();
        }
    }
    fn draw_batch(&self, pass: &mut wgpu::RenderPass, b: &Batch, paint: bool, stats: &mut Stats) {
        let body = &self.bodies[b.body];
        let from = b.copies.start as u64 * pipes::COPY_STRIDE as u64;
        pass.set_vertex_buffer(0, body.mesh.vertices.slice(..));
        pass.set_vertex_buffer(1, self.copies.slice(from..from + b.copies.len() as u64 * pipes::COPY_STRIDE as u64));
        pass.set_index_buffer(body.mesh.indices.slice(..), wgpu::IndexFormat::Uint16);
        let mut last = None;
        for &i in body.order.iter().filter(|&&i| i >= 128 || b.shown >> i & 1 == 1) {
            let part = &body.model.parts[i];
            let u = &body.mesh.paint.all[part.material as usize];
            if paint {
                let pipe = self.pipes.model(u.kind, b.ghost);
                if last != Some(pipe as *const _) {
                    pass.set_pipeline(pipe);
                    last = Some(pipe);
                }
                pass.set_bind_group(1, &u.group, &[]);
            } else if u.kind.blended() {
                continue; // glows and the like throw no shadow
            }
            stats.draws += 1;
            stats.triangles += (part.count / 3 * b.copies.len() as u32) as u64;
            pass.draw_indexed(part.first..part.first + part.count, 0, 0..b.copies.len() as u32);
        }
    }
    fn use_land(&self, pass: &mut wgpu::RenderPass, land: &OnCard) {
        pass.set_vertex_buffer(0, land.mesh.vertices.slice(..));
        pass.set_index_buffer(land.mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
    }
    /// Draws the map but for what hangs in the air and can be seen through: that comes after the actors, and is given back, farthest first.
    fn draw_land(&self, pass: &mut wgpu::RenderPass, layer: u8, v: &View, stats: &mut Stats) -> (Vec<usize>, Vec<Range<usize>>) {
        let Some(land) = &self.land else { return Default::default() };
        self.use_land(pass, land);
        let bit = 1u8.checked_shl(layer as u32).unwrap_or(1);
        let (mut high, mut open) = (vec![], vec![]);
        let mut draw = |pass: &mut wgpu::RenderPass, r: Range<usize>, stats: &mut Stats| {
            if self.vision.1[1] && land.mesh.paint.all[land.pieces[r.start].material as usize].brush {
                open.push(r.clone());
            }
            self.draw_pieces(pass, land, r, false, stats);
        };
        let mut run: Option<Range<usize>> = None;
        for (i, p) in land.pieces.iter().enumerate() {
            if p.layers & bit == 0 || !v.sees_box(p.low.into(), p.high.into()) {
                continue;
            }
            if land.mesh.paint.all[p.material as usize].kind.blended()
                && p.low[1] > self.ground.at((p.low[0] + p.high[0]) / 2., (p.low[2] + p.high[2]) / 2.) + 60.
            {
                high.push(i);
                continue;
            }
            run = match run {
                Some(r) if r.end == i && land.pieces[r.start].material == p.material && land.pieces[i - 1].first + land.pieces[i - 1].count == p.first => {
                    Some(r.start..i + 1)
                }
                r => {
                    r.into_iter().for_each(|r| draw(pass, r, stats));
                    Some(i..i + 1)
                }
            };
        }
        run.into_iter().for_each(|r| draw(pass, r, stats));
        let far = |i: &usize| (Vec3::from(land.pieces[*i].low) + Vec3::from(land.pieces[*i].high)).dot(v.ahead);
        high.sort_by(|a, b| far(b).total_cmp(&far(a)));
        (high, open)
    }
    /// Neighbours with the same material in one go. `open`: only the blades that somebody stands in, and else all but them.
    fn draw_pieces(&self, pass: &mut wgpu::RenderPass, land: &OnCard, r: Range<usize>, open: bool, stats: &mut Stats) {
        let (first, last) = (&land.pieces[r.start], &land.pieces[r.end - 1]);
        let u = &land.mesh.paint.all[first.material as usize];
        pass.set_pipeline(if open { &self.pipes.open } else { self.pipes.land(u.kind) });
        pass.set_bind_group(1, &u.group, &[]);
        let indices = first.first..last.first + last.count;
        stats.draws += 1;
        stats.triangles += indices.len() as u64 / 3;
        pass.draw_indexed(indices, 0, 0..1);
    }
    fn tell(&self, stage: &Stage, eye: &Eye, v: &View) {
        let (l, look) = (&self.light, &self.options.look);
        let down = Vec3::from(l.direction).try_normalize().unwrap_or(-Vec3::Y);
        let four = |[a, b, c]: [f32; 3], k: f32, w: f32| [a * k, b * k, c * k, w];
        let (shadow, texel) = shadow_view(eye.at.into(), eye.distance, down, self.options.shadow.max(1) as f32);
        let (low, whole) = self.vision_area();
        let x = Globals {
            view: v.matrix.to_cols_array(),
            shadow: shadow.to_cols_array(),
            eye: v.from.extend(stage.seconds).into(),
            ahead: v.ahead.extend(0.).into(),
            sun: four(l.sun, look.model_sun, 0.),
            direction: down.extend(if self.options.shadow > 0 { look.shadow } else { 0. }).into(),
            sky: four(l.sky, look.model_sky, 0.),
            horizon: four(l.horizon, look.model_sky, 0.),
            below: four(l.below, look.model_sky, 0.),
            fog: l.fog,
            more: [l.fog_from_to[0], l.fog_from_to[1], look.rim, texel],
            vision: [low[0], low[1], 1. / whole, f32::from(self.vision.1[0])],
            screen: [self.size.0 as f32, self.size.1 as f32, f32::from(self.vision.1[1]), 0.],
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&x));
    }

    /// Reads the last picture back, four bytes a pixel, row by row from the top. Only for [`Target::Memory`].
    #[cfg(not(target_arch = "wasm32"))]
    pub fn picture(&self) -> Option<Vec<u8>> {
        let t = self.memory.as_ref()?;
        let (w, h) = self.size;
        let wide = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let usage = wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ;
        let b = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (wide * h) as u64, usage, mapped_at_creation: false });
        let mut enc = self.device.create_command_encoder(&Default::default());
        let to = wgpu::TexelCopyBufferInfo { buffer: &b, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(wide), rows_per_image: None } };
        enc.copy_texture_to_buffer(t.as_image_copy(), to, t.size());
        self.queue.submit([enc.finish()]);
        b.map_async(wgpu::MapMode::Read, .., |_| ());
        self.wait();
        let data = b.get_mapped_range(..).ok()?;
        Some(data.chunks(wide as usize).flat_map(|r| &r[..w as usize * 4]).copied().collect())
    }
    /// Until the graphics card is done with everything.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait(&self) {
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }
}

/// The sun's view of what the eye looks at, and the size of a texel of its picture. It moves in whole texels, else the edges would crawl.
fn shadow_view(at: Vec3, distance: f32, down: Vec3, side: f32) -> (Mat4, f32) {
    // from the game's camera one sees 1.5 times its distance across, and more at the top
    let half = distance * 1.05;
    let right = Vec3::Y.cross(down).try_normalize().unwrap_or(Vec3::X);
    let up = down.cross(right);
    let step = half * 2. / side;
    let snap = |x: f32| (x / step).round() * step;
    let (x, y, z) = (snap(right.dot(at)), snap(up.dot(at)), down.dot(at));
    let deep = 2. * half + 1000.;
    let m = Mat4::from_cols((right / half).extend(-x / half), (up / half).extend(-y / half), (down / deep).extend(0.5 - z / deep), glam::Vec4::W).transpose();
    (m, 1. / side)
}
fn buffer(device: &wgpu::Device, size: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: None, size: size as u64, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}
/// A buffer whose content comes in pieces (`copy`: from which byte on, into what), so that not all of it is in memory once more on its way.
fn filled(device: &wgpu::Device, size: usize, usage: wgpu::BufferUsages, copy: &dyn Fn(usize, &mut [u8])) -> wgpu::Buffer {
    const PIECE: usize = 1 << 20;
    // (the card counts whole words)
    let whole = size.next_multiple_of(4);
    let b = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: whole as u64, usage, mapped_at_creation: whole > 0 });
    let mut piece = vec![0; whole.min(PIECE)];
    for from in (0..whole).step_by(PIECE) {
        let to = whole.min(from + PIECE);
        let piece = &mut piece[..to - from];
        piece.fill(0);
        copy(from, &mut piece[..size.min(to) - from]);
        let mut there = b.get_mapped_range_mut(from as u64..to as u64).expect("it was made to be written to");
        there.slice(..).copy_from_slice(piece);
    }
    if whole > 0 {
        b.unmap();
    }
    b
}
/// Writes it all, into a larger buffer if this one is too small.
fn fill<T: bytemuck::Pod>(device: &wgpu::Device, queue: &wgpu::Queue, b: &mut wgpu::Buffer, data: &[T]) {
    let data: &[u8] = bytemuck::cast_slice(data);
    if data.len() as u64 > b.size() {
        *b = buffer(device, data.len().next_power_of_two(), b.usage());
    }
    if !data.is_empty() {
        queue.write_buffer(b, 0, data);
    }
}
fn view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&Default::default())
}
fn row(bytes: u32) -> wgpu::TexelCopyBufferLayout {
    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes), rows_per_image: None }
}
fn texture(device: &wgpu::Device, (width, height): (u32, u32), format: wgpu::TextureFormat, samples: u32, usage: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}
const FILLED: wgpu::TextureUsages = wgpu::TextureUsages::TEXTURE_BINDING.union(wgpu::TextureUsages::COPY_DST);
fn bone_texture(device: &wgpu::Device, rows: u32) -> wgpu::Texture {
    texture(device, (ROW as u32 * 3, rows), wgpu::TextureFormat::Rgba32Float, 1, FILLED)
}
fn vision_texture(device: &wgpu::Device, side: u32) -> wgpu::Texture {
    texture(device, (side, side), wgpu::TextureFormat::Rgba8Unorm, 1, FILLED)
}
