// Sprites of effects. Colours are mixed as they lie in the files, as in shader.wgsl.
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
    let near = g.view * vec4f(at - g.ahead.xyz * (more.z + more.w * 16.0) * 255.0, 1.0);
    o.clip.z = near.z / near.w * o.clip.w;
    o.uv = uv;
    o.second = second;
    o.colour = colour;
    o.what = what;
    o.more = more.xy;
    o.at = at.xz;
    return o;
}
@fragment fn effect_f(i: Out) -> @location(0) vec4f {
    let bits = i.what.z;
    var uv = i.uv;
    if (bits & 16u) != 0u { uv = clamp(uv, vec2f(0.004), vec2f(0.996)); }
    var second = i.second;
    if (bits & 32u) != 0u { second = clamp(second, vec2f(0.004), vec2f(0.996)); }
    let t = textureSample(pictures, smooth_repeat, uv, i32(i.what.x));
    let s = textureSample(pictures, smooth_repeat, second, i32(i.what.y));
    var c = t * i.colour;
    if (bits & 4u) != 0u {
        c.a *= clamp((s.a - i.more.x * (1.0 + i.more.y)) / max(i.more.y, 0.001) + 1.0, 0.0, 1.0);
    } else if (bits & 8u) == 0u {
        c *= s;
    }
    if (bits & 64u) != 0u && g.vision.w > 0.0 {
        // an area of the other team, only where the ground is seen (`light` in shader.wgsl)
        var v = textureSampleLevel(seen, smooth_clamp, (i.at - g.vision.xy) * g.vision.z, 0.0).r;
        // (a shot shows a little beyond the edge, as in shader.wgsl)
        if (bits & 128u) != 0u { v = min(v * 4.0, 1.0); }
        v = mix(1.0, v, f32(i.what.w) / 255.0);
        if (bits & 2u) != 0u && v < 0.5 { discard; }
        c.a *= v;
    }
    if (bits & 2u) != 0u {
        if t.a < 0.5 { discard; }
        return vec4f(c.rgb * i.colour.a, i.colour.a);
    }
    return vec4f(c.rgb * c.a, select(c.a, 0.0, (bits & 1u) != 0u));
}
