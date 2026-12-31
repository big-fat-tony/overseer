
// ---------------------------------------------------------------------------------------------- layers of effects on a body
// Goes behind shader.wgsl and mixed.wgsl: a layer is the body once more, with the same bones, and as dark and as clear as the body is.
@group(2) @binding(0) var layers: texture_2d_array<f32>;
@group(2) @binding(1) var smooth_repeat: sampler;

struct CoatIn {
    @location(0) at: vec3f,
    @location(1) normal: vec4f,
    @location(2) uv: vec2f,
    @location(3) bones: vec4u,
    @location(4) weights: vec4f,
    @location(5) first: u32,
    // both places in the pictures: at the corner of the body's own, and how far they go along it and down
    @location(6) corner: vec4f,
    @location(7) along: vec4f,
    @location(8) down: vec4f,
    @location(9) colour: vec4f,
    @location(10) what: vec4u,
    @location(11) more: vec4f,
    @location(12) rim: vec4f,
    @location(13) grown: vec4f,
}
struct CoatOut {
    @invariant @builtin(position) clip: vec4f,
    @location(0) at: vec3f,
    @location(1) normal: vec3f,
    @location(2) own: vec2f,
    @location(3) uv: vec4f,
    @location(4) colour: vec4f,
    @location(5) @interpolate(flat, either) what: vec4u,
    @location(6) more: vec2f,
    @location(7) rim: vec4f,
}
@vertex fn coat_v(v: CoatIn) -> CoatOut {
    let s = skinned(ModelIn(v.at, v.normal, v.uv, v.bones, v.weights, v.first, v.colour, v.rim));
    var o: CoatOut;
    o.at = (vec4f(v.at, 1.0) * s) * v.grown.w + v.grown.xyz;
    o.normal = vec4f(v.normal.xyz, 0.0) * s;
    o.clip = g.view * vec4f(o.at, 1.0);
    o.own = v.uv + m.scroll * g.eye.w;
    o.uv = v.corner + v.along * v.uv.x + v.down * v.uv.y;
    o.colour = v.colour;
    o.what = vec4u(v.what.xyz, v.first >> 31u);
    o.more = v.more.xy;
    o.rim = v.rim;
    return o;
}
@fragment fn coat_f(i: CoatOut) -> @location(0) vec4f {
    let bits = i.what.z;
    let hole = textureSample(picture, picture_sampler, i.own).a * m.tint.a;
    let t = textureSample(layers, smooth_repeat, inside(i.uv.xy, (bits & 16u) != 0u), i32(i.what.x));
    let s = textureSample(layers, smooth_repeat, inside(i.uv.zw, (bits & 32u) != 0u), i32(i.what.y));
    if hole < m.cutoff { discard; }
    var c = mixed(t, s, i.colour, bits, i.more);
    if i.rim.w > 0.0 {
        let glancing = 1.0 - clamp(dot(normalize(i.normal), normalize(g.eye.xyz - i.at)), 0.0, 1.0);
        // (what the number of the files does is not known: of three widths this one looked nearest to the game on Olaf, whose number is 0.1; nobody has measured how bright it is)
        c = vec4f(c.rgb + i.rim.rgb * glancing, c.a);
    }
    let adds = (bits & 1u) != 0u;
    if i.what.w < 1u {
        // (light is only weaker in the dark: it brings none of the blue along)
        let none = select(vec3f(0.0), dark(vec3f(0.0), i.at, 1.0), adds);
        c = vec4f(dark(c.rgb, i.at, 1.0) - none, c.a);
    }
    return vec4f(c.rgb * c.a, select(c.a, 0.0, adds));
}
