// A colour as `Corner` of sprites.rs carries it, as it is in the files: it may be more than 1.
const FULL: f32 = 65535.0 / 8191.0;
// How the two pictures of an effect and its colour are mixed; what is more than 1 is so only until here. `bits`, `more`: as in `Corner` of sprites.rs.
fn mixed(t: vec4f, s: vec4f, colour: vec4f, bits: u32, more: vec2f) -> vec4f {
    var c = t * colour * FULL;
    if (bits & 4u) != 0u {
        c.a *= clamp((s.a - more.x * (1.0 + more.y)) / max(more.y, 0.001) + 1.0, 0.0, 1.0);
    } else if (bits & 8u) == 0u {
        c *= s;
    }
    return clamp(c, vec4f(0.0), vec4f(1.0));
}
// The place in a picture that ends at its edge, if `ends`.
fn inside(uv: vec2f, ends: bool) -> vec2f {
    return select(uv, clamp(uv, vec2f(0.004), vec2f(0.996)), ends);
}
