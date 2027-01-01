// Sprites of effects. Colours are mixed as they lie in the files, as in shader.wgsl. Goes behind mixed.wgsl.
struct Globals {
    view: mat4x4f,
    shadow: mat4x4f,
    eye: vec4f,
    ahead: vec4f,
    sun: vec4f,
    direction: vec4f,
    sky: vec4f,
    horizon: vec4f,
    below: vec4f,
    fog: vec4f,
    more: vec4f,
    vision: vec4f,
}
@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(4) var seen: texture_2d<f32>;
@group(0) @binding(5) var smooth_clamp: sampler;
@group(1) @binding(0) var pictures: texture_2d_array<f32>;
@group(1) @binding(1) var smooth_repeat: sampler;
// `Dye` of ovr-scene: the numbers of the file.
@group(1) @binding(2) var<uniform> dye: array<vec4f, 6>;

// Where the picture begins, as in eye.rs.
const NEAR: f32 = 50.0;

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) second: vec2f,
    @location(2) colour: vec4f,
    @location(3) @interpolate(flat, either) what: vec4u,
    @location(4) more: vec2f,
    @location(5) at: vec2f,
}
@vertex fn effect_v(
    @location(0) at: vec3f, @location(1) uv: vec2f, @location(2) second: vec2f,
    @location(3) colour: vec4f, @location(4) what: vec4u, @location(5) more: vec4f,
) -> Out {
    var o: Out;
    o.clip = g.view * vec4f(at, 1.0);
    // It counts as nearer to the eye than it is. By how much is worked out for no less than half the way to the ground in the middle: a long beam has corners
    // behind the camera, and with a depth that means nothing there the ground hid what is seen of it, as with Lux's when seen from close by.
    let away = max(o.clip.w, 0.5 * g.eye.y / max(-g.ahead.y, 0.1));
    let by = min((more.z + more.w * 16.0) * 255.0, 0.8 * away);
    o.clip.z -= NEAR * by / (away - by);
    o.uv = uv;
    o.second = second;
    o.colour = colour;
    o.what = what;
    o.more = more.xy;
    o.at = at.xz;
    return o;
}
fn dyed(c: vec4f) -> vec4f {
    let more = c.g - c.r;
    if abs(more) <= dye[1].w { return c; }
    let row = select(3u, 0u, more > 0.0);
    let other = vec3f(dot(dye[row].xyz, c.rgb), dot(dye[row + 1u].xyz, c.rgb), dot(dye[row + 2u].xyz, c.rgb));
    // (more than all there is counts no further)
    return min(vec4f(other, c.a * dye[row].w), vec4f(1.0));
}
@fragment fn effect_f(i: Out) -> @location(0) vec4f {
    let bits = i.what.z;
    let uv = inside(i.uv, (bits & 16u) != 0u);
    let second = inside(i.second, (bits & 32u) != 0u);
    // (what is sharp: from its largest level alone)
    let sharp = (bits & 64u) == 0u && (i.what.w & 1u) != 0u;
    let t = textureSampleBias(pictures, smooth_repeat, uv, i32(i.what.x), select(0.0, -15.0, sharp));
    let s = textureSample(pictures, smooth_repeat, second, i32(i.what.y));
    let shines = (bits & 12u) == 12u;
    var c = mixed(t, s, i.colour, select(bits, bits & ~4u, shines), i.more);
    if shines {
        // (how much light there is at its edge, and its colour as `packed` in sprites.rs made one number of it)
        let light = vec3f((vec3u(u32(i.second.y + 0.5)) >> vec3u(12u, 6u, 0u)) & vec3u(63u)) / 63.0;
        c = vec4f(c.rgb + light * i.second.x * min(i.colour.rgb * FULL, vec3f(1.0)), c.a);
    }
    // (the colour of what glows counts whole, however thin its picture is)
    let glows = (bits & 3u) == 3u;
    let solid = (bits & 3u) == 2u;
    var whole = mixed(vec4f(t.rgb, 1.0), select(vec4f(s.rgb, 1.0), s, (bits & 4u) != 0u), i.colour, bits, i.more);
    if (i.what.w & 128u) != 0u {
        c = dyed(c);
        whole = dyed(whole);
    }
    if (bits & 64u) != 0u && g.vision.w > 0.0 {
        // an area of the other team, only where the ground is seen (`light` in shader.wgsl)
        var v = textureSampleLevel(seen, smooth_clamp, (i.at - g.vision.xy) * g.vision.z, 0.0).r;
        // (a shot shows a little beyond the edge, as in shader.wgsl)
        if (bits & 128u) != 0u { v = min(v * 4.0, 1.0); }
        v = mix(1.0, v, f32(i.what.w & 127u) / 127.0);
        if solid && v < 0.5 { discard; }
        c.a *= v;
        whole.a *= v;
    }
    if glows { return vec4f(whole.rgb * whole.a, c.a); }
    if solid {
        if t.a < 0.5 { discard; }
        let a = min(i.colour.a * FULL, 1.0);
        return vec4f(c.rgb * a, a);
    }
    return vec4f(c.rgb * c.a, select(c.a, 0.0, (bits & 1u) != 0u));
}
