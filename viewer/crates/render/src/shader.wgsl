// Everything the viewer draws. Colours are mixed as they lie in the files, without going to linear light, because the game does so too.
struct Globals {
    view: mat4x4f,
    shadow: mat4x4f,
    // where the eye is; seconds
    eye: vec4f,
    // to where it looks
    ahead: vec4f,
    sun: vec4f,
    // to where it shines; how dark a shadow is
    direction: vec4f,
    sky: vec4f,
    horizon: vec4f,
    below: vec4f,
    fog: vec4f,
    // heights from which and to which there is more fog; rim light of the models; size of a texel of the shadow
    more: vec4f,
    // vision: south west corner, one over the size of the map, 1 if there is any
    vision: vec4f,
    // width and height in pixels; 1 if any brush is open
    screen: vec4f,
}
struct Material {
    tint: vec4f,
    scroll: vec2f,
    cutoff: f32,
    sway: f32,
    unlit: f32,
    // 0 solid, 1 alpha, 2 premultiplied, 3 added
    blend: f32,
    glow: f32,
    self_light: f32,
}
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var bones: texture_2d<f32>;
@group(0) @binding(2) var shadows: texture_depth_2d;
@group(0) @binding(3) var compare: sampler_comparison;
@group(0) @binding(4) var seen: texture_2d<f32>;
@group(0) @binding(5) var smooth_clamp: sampler;

@group(1) @binding(0) var<uniform> m: Material;
@group(1) @binding(1) var picture: texture_2d<f32>;
@group(1) @binding(2) var picture_sampler: sampler;
@group(1) @binding(3) var glow: texture_2d<f32>;

fn blended(c: vec3f, a: f32) -> vec4f {
    // one blending for all: colour + (1 - alpha) * what is there
    if m.blend == 0.0 { return vec4f(c, 1.0); }
    if m.blend == 1.0 { return vec4f(c * a, a); }
    if m.blend == 2.0 { return vec4f(c, a); }
    return vec4f(c * a, 0.0);
}
fn fogged(c: vec3f, height: f32) -> vec3f {
    let span = g.more.y - g.more.x;
    if span == 0.0 { return c; }
    return mix(c, g.fog.rgb, clamp((height - g.more.x) / span, 0.0, 1.0) * g.fog.a);
}

// ---------------------------------------------------------------------------------------------- the map
struct GroundOut {
    @invariant @builtin(position) clip: vec4f,
    @location(0) at: vec3f,
    @location(1) colour: vec3f,
    @location(2) uv: vec2f,
}
@vertex fn ground_v(@location(0) at: vec3f, @location(1) normal: vec4f, @location(2) colour: vec4f, @location(3) uv: vec2f) -> GroundOut {
    var o: GroundOut;
    let t = g.eye.w * 1.6 + at.x * 0.006 + at.z * 0.004;
    // the alpha of the vertex is no opacity: it says how much this one moves
    let p = at + vec3f(sin(t) + 0.4 * sin(t * 2.3), 0.0, 0.6 * cos(t * 0.8)) * (m.sway * colour.a * 0.7);
    o.clip = g.view * vec4f(p, 1.0);
    o.at = p;
    o.colour = colour.rgb;
    o.uv = uv + m.scroll * g.eye.w;
    return o;
}
fn lit_by_sun(at: vec3f) -> f32 {
    let p = g.shadow * vec4f(at, 1.0);
    let uv = vec2f(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    let z = p.z - 0.0015;
    let d = g.more.w * 1.2;
    var s = 0.0;
    for (var i = -1; i <= 1; i++) {
        for (var j = -1; j <= 1; j++) {
            s += textureSampleCompareLevel(shadows, compare, uv + vec2f(f32(i), f32(j)) * d, z);
        }
    }
    let inside = all(uv > vec2f(0.0)) && all(uv < vec2f(1.0)) && p.z < 1.0;
    return select(1.0, s / 9.0, inside);
}
// How much of the ground there is seen: 1 all of it, and everywhere without one team's eyes.
fn light(at: vec2f) -> f32 {
    return select(1.0, textureSampleLevel(seen, smooth_clamp, (at - g.vision.xy) * g.vision.z, 0.0).r, g.vision.w > 0.0);
}
// The same as the ground shows it: the light ends more softly, and a little further away.
fn shown(at: vec2f) -> f32 {
    return textureSampleLevel(seen, smooth_clamp, (at - g.vision.xy) * g.vision.z, 0.0).b;
}
// What lies far beyond the map, as hills and sky, is never dark: so light it is there, measured as the dark is.
fn beyond(at: vec2f) -> f32 {
    let uv = (at - g.vision.xy) * g.vision.z;
    let out = max(abs(uv.x - 0.5), abs(uv.y - 0.5)) - 0.5;
    return 0.55 * smoothstep(300.0, 1500.0, out / g.vision.z);
}
// How open the brush is there: 1 beside who stands in it.
fn opened(at: vec2f) -> f32 {
    return select(0.0, textureSampleLevel(seen, smooth_clamp, (at - g.vision.xy) * g.vision.z, 0.0).g, g.screen.z > 0.0);
}
const CLOSED: f32 = 0.02;
// What is out of sight is darker, and bluer: the ground, and what stands on it without being seen. `a`: how solid it is.
fn dark(c: vec3f, at: vec3f, a: f32) -> vec3f {
    if g.vision.w == 0.0 { return c; }
    // measured in the game's pictures, at 15 moments of a game: high rocks stay a little lighter
    let kept = mix(0.35, 0.43, smoothstep(150.0, 300.0, at.y));
    // (what only adds light gets no colour of the dark, and what has its opacity in it already as much as it is solid)
    let blue = vec3f(0.009, 0.0075, 0.057) * select(select(1.0, a, m.blend == 2.0), 0.0, m.blend == 3.0);
    return mix(c * kept + blue, c, max(shown(at.xz), beyond(at.xz)));
}
fn ground_colour(i: GroundOut, t: vec4f) -> vec4f {
    // the light is painted into the pictures of the map
    var c = t.rgb * m.tint.rgb * i.colour * (1.0 - g.direction.w * (1.0 - lit_by_sun(i.at)));
    let a = t.a * m.tint.a;
    if m.glow > 0.0 { c += textureSample(glow, picture_sampler, i.uv).rgb; }
    c = fogged(c, i.at.y);
    return blended(dark(c, i.at, a), a);
}
@fragment fn ground_f(i: GroundOut) -> @location(0) vec4f {
    return ground_colour(i, textureSample(picture, picture_sampler, i.uv));
}
@fragment fn ground_cut_f(i: GroundOut) -> @location(0) vec4f {
    let t = textureSample(picture, picture_sampler, i.uv);
    let c = ground_colour(i, t);
    if t.a * m.tint.a < m.cutoff || (m.sway > 0.0 && opened(i.at.xz) > CLOSED) { discard; }
    return c;
}
// Blades around who stands in them: what is behind them shows through.
@fragment fn ground_open_f(i: GroundOut) -> @location(0) vec4f {
    let t = textureSample(picture, picture_sampler, i.uv);
    let c = ground_colour(i, t);
    let o = opened(i.at.xz);
    if t.a * m.tint.a < m.cutoff * 0.5 || o <= CLOSED { discard; }
    let soft = smoothstep(m.cutoff * 0.5, m.cutoff * 1.5, t.a * m.tint.a);
    let a = soft * mix(1.0, 0.35, o);
    return vec4f(c.rgb * a, a);
}
fn sky_light(n: vec3f) -> vec3f {
    return mix(g.horizon.rgb, select(g.below.rgb, g.sky.rgb, n.y > 0.0), abs(n.y));
}

// ---------------------------------------------------------------------------------------------- models
struct ModelIn {
    @location(0) at: vec3f,
    @location(1) normal: vec4f,
    @location(2) uv: vec2f,
    @location(3) bones: vec4u,
    @location(4) weights: vec4f,
    @location(5) first: u32,
    @location(6) colour: vec4f,
    @location(7) edge: vec4f,
}
struct ModelOut {
    @invariant @builtin(position) clip: vec4f,
    @location(0) at: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) colour: vec4f,
    // 1: seen, so it is light wherever it stands
    @location(4) @interpolate(flat, either) seen: u32,
}
const ROW = 512u;
fn bone(i: u32) -> mat3x4f {
    let x = i32((i % ROW) * 3u);
    let y = i32(i / ROW);
    return mat3x4f(textureLoad(bones, vec2i(x, y), 0), textureLoad(bones, vec2i(x + 1, y), 0), textureLoad(bones, vec2i(x + 2, y), 0));
}
fn skinned(v: ModelIn) -> mat3x4f {
    let first = v.first & 0x7fffffffu;
    return bone(first + v.bones.x) * v.weights.x + bone(first + v.bones.y) * v.weights.y
        + bone(first + v.bones.z) * v.weights.z + bone(first + v.bones.w) * v.weights.w;
}
@vertex fn model_v(v: ModelIn) -> ModelOut {
    let s = skinned(v);
    var o: ModelOut;
    o.at = vec4f(v.at, 1.0) * s;
    o.normal = vec4f(v.normal.xyz, 0.0) * s;
    o.clip = g.view * vec4f(o.at, 1.0);
    o.uv = v.uv + m.scroll * g.eye.w;
    o.colour = v.colour;
    o.seen = v.first >> 31u;
    return o;
}
fn model_colour(i: ModelOut, t: vec4f) -> vec4f {
    var c = t.rgb * m.tint.rgb * i.colour.rgb;
    if m.unlit == 0.0 {
        let n = normalize(i.normal);
        let v = normalize(g.eye.xyz - i.at);
        let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * max(n.y * 0.5 + 0.5, 0.0);
        let light = sky_light(n) + g.sun.rgb * max(-dot(n, g.direction.xyz), 0.0);
        c = c * mix(light, vec3f(1.0), m.self_light) + g.sky.rgb * rim * g.more.z;
    }
    if m.glow > 0.0 { c += textureSample(glow, picture_sampler, i.uv).rgb; }
    let a = t.a * m.tint.a;
    if i.seen < 1u { c = dark(c, i.at, a); }
    if m.blend == 0.0 { return vec4f(c * i.colour.a, i.colour.a); }
    return blended(c, a) * i.colour.a;
}
@fragment fn model_f(i: ModelOut) -> @location(0) vec4f {
    return model_colour(i, textureSample(picture, picture_sampler, i.uv));
}
@fragment fn model_cut_f(i: ModelOut) -> @location(0) vec4f {
    let t = textureSample(picture, picture_sampler, i.uv);
    let c = model_colour(i, t);
    if t.a * m.tint.a < m.cutoff { discard; }
    return c;
}
@vertex fn shadow_v(v: ModelIn) -> @builtin(position) vec4f {
    return g.shadow * vec4f(vec4f(v.at, 1.0) * skinned(v), 1.0);
}
@vertex fn depth_v(v: ModelIn) -> DepthOut {
    var o: DepthOut;
    let at = vec4f(v.at, 1.0) * skinned(v);
    o.clip = g.view * vec4f(at, 1.0);
    return o;
}
struct DepthOut {
    @invariant @builtin(position) clip: vec4f,
}
@fragment fn nothing_f() -> @location(0) vec4f {
    return vec4f(0.0);
}
struct EdgeOut {
    @builtin(position) clip: vec4f,
    @location(0) colour: vec3f,
}
// The outline: the model a little fatter, where the model itself is not.
@vertex fn edge_v(v: ModelIn) -> EdgeOut {
    let s = skinned(v);
    var o: EdgeOut;
    o.clip = g.view * vec4f(vec4f(v.at, 1.0) * s, 1.0);
    o.colour = v.edge.rgb;
    let n = (g.view * vec4f(vec4f(v.normal.xyz, 0.0) * s, 0.0)).xy * g.screen.xy;
    o.clip += vec4f(n / max(length(n), 1e-6) * v.edge.w * 2.0 / g.screen.xy * o.clip.w, 0.0, 0.0);
    return o;
}
@fragment fn edge_f(i: EdgeOut) -> @location(0) vec4f {
    return vec4f(i.colour, 1.0);
}

// ---------------------------------------------------------------------------------------------- plain shapes
struct ShapeOut {
    @builtin(position) clip: vec4f,
    @location(0) edge: vec2f,
    @location(1) colour: vec4f,
    // inner radius; 1: a glowing line instead of a flat shape, 2: a line with a glow inside; 1: adds light, 2 more: only where the ground is seen; how strong that glow is
    // The same at all corners, and never mixed: many graphics cards give 1.9999999 back for a mixed 2, in some pixels.
    @location(2) @interpolate(flat, either) kind: vec4f,
    @location(3) at: vec2f,
}
@vertex fn shape_v(@location(0) at: vec3f, @location(1) edge: vec2f, @location(2) colour: vec4f, @location(3) kind: vec4f) -> ShapeOut {
    var o: ShapeOut;
    o.clip = g.view * vec4f(at, 1.0);
    // the ground's grid is coarser than the ground: count as a bit nearer
    let near = g.view * vec4f(at - g.ahead.xyz * 60.0, 1.0);
    if kind.y != 1.0 { o.clip.z = near.z / near.w * o.clip.w; }
    o.edge = edge;
    o.colour = colour;
    o.kind = kind;
    o.at = at.xz;
    return o;
}
@fragment fn shape_f(i: ShapeOut) -> @location(0) vec4f {
    let e = abs(i.edge);
    let w = fwidth(i.edge);
    var a = i.colour.a;
    var c = i.colour.rgb;
    if i.kind.y < 0.5 {
        a *= smoothstep(0.0, 1.0, (1.0 - e.x) / max(w.x, 1e-5)) * smoothstep(0.0, 1.0, (1.0 - e.y) / max(w.y, 1e-5));
        if i.kind.x > 0.0 { a *= smoothstep(-1.0, 0.0, (e.x - i.kind.x) / max(w.x, 1e-5)); }
    } else if i.kind.y > 1.5 {
        let line = smoothstep(-1.0, 0.0, (e.x - i.kind.x) / max(w.x, 1e-5));
        let k = clamp(e.y, 0.0, 1.0);
        a *= smoothstep(0.0, 1.0, (1.0 - e.x) / max(w.x, 1e-5)) * max(line, i.kind.w * k * k);
    } else {
        let r = clamp(1.0 - length(i.edge), 0.0, 1.0);
        a *= r * r * (3.0 - 2.0 * r);
        c += vec3f(0.6) * r * r * r;
    }
    // (hundredths of it that go where the ground is not seen)
    let loses = floor((i.kind.z + 0.5) * 0.5);
    let glows = i.kind.z - 2.0 * loses;
    if loses > 0.5 {
        // (a shot shows a little beyond the edge: better than one that flickers there)
        let v = select(light(i.at), min(light(i.at) * 4.0, 1.0), abs(i.kind.y - 1.0) < 0.5);
        a *= mix(1.0, v, loses * 0.01);
    }
    return vec4f(c * a, a * (1.0 - glows));
}
