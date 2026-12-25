// SPDX-License-Identifier: GPL-3.0-or-later
// Lucidra: what lies behind the glass, drawn again at reduced resolution into the glass's own
// content texture (iced's frame cannot be sampled). The stage colour, and the media (the photo's
// small backdrop copy, or the video frame) at the rectangle it is shown in, turned like the
// stage turns it. Drawn only inside the regions the glass samples (scissored by the caller).

struct U {
    dst: vec4f,   // the media's rectangle in the content texture's uv (x0, y0, x1, y1)
    stage: vec4f, // the stage colour, linear
    misc: vec4f,  // quarter turns clockwise, 1 = the source holds display-encoded values, the
                  // share of the source's width and height that is the picture
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var src: texture_2d<f32>;

struct Varyings {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
};

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Varyings {
    let xy = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Varyings;
    out.pos = vec4f(xy * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2f(xy.x, 1.0 - xy.y);
    return out;
}

fn to_linear(c: vec3f) -> vec3f {
    return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}

@fragment
fn fs_compose(v: Varyings) -> @location(0) vec4f {
    let size = u.dst.zw - u.dst.xy;
    let local = (v.uv - u.dst.xy) / max(size, vec2f(1e-6));
    if any(local < vec2f(0.0)) || any(local > vec2f(1.0)) {
        return vec4f(u.stage.rgb, 1.0);
    }
    // the stored image's uv for a point of the turned (shown) one
    let turns = u32(u.misc.x + 0.5) % 4u;
    var s = local;
    if turns == 1u {
        s = vec2f(local.y, 1.0 - local.x);
    } else if turns == 2u {
        s = vec2f(1.0 - local.x, 1.0 - local.y);
    } else if turns == 3u {
        s = vec2f(1.0 - local.y, local.x);
    }
    // (never the texels past the picture, which hold an older frame)
    let used = u.misc.zw;
    s = min(s * used, used - 0.5 / vec2f(textureDimensions(src)));
    var c = textureSampleLevel(src, samp, s, 0.0).rgb;
    if u.misc.y > 0.5 {
        c = to_linear(c);
    }
    return vec4f(c, 1.0);
}
