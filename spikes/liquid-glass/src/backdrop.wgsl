// Procedural backdrops for the glass spike (Lucidra's own code, GPL-3.0-or-later).
// Scenes stand in for real media: 0 alpine (high-key, bright snow under the toolbar),
// 1 night city (low-key, lights), 2 beach "video" frame (animated by time),
// 3 slowly moving gradient (the demo's video stand-in).
// Colours are computed sRGB-encoded and written to an sRGB texture (decoded on store).

struct Bg {
    size: vec4f,   // width px, height px, scale (px per pt), time s
    opts: vec4f,   // scene, scrim (0/1), unused, unused
};
@group(0) @binding(0) var<uniform> bg: Bg;

struct V { @builtin(position) pos: vec4f };

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> V {
    let xy = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    var o: V;
    o.pos = vec4f(xy * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

fn hash_u(x: u32) -> u32 {
    var h = x;
    h = (h ^ 61u) ^ (h >> 16u);
    h = h * 9u;
    h = h ^ (h >> 4u);
    h = h * 0x27d4eb2du;
    h = h ^ (h >> 15u);
    return h;
}

fn hash2(p: vec2i) -> f32 {
    return f32(hash_u(u32(p.x) * 1597334677u ^ hash_u(u32(p.y) + 0x9e3779b9u))) / 4294967295.0;
}

fn noise(p: vec2f) -> f32 {
    let i = vec2i(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2i(1, 0));
    let c = hash2(i + vec2i(0, 1));
    let d = hash2(i + vec2i(1, 1));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p0: vec2f) -> f32 {
    var p = p0;
    var a = 0.5;
    var s = 0.0;
    for (var i = 0; i < 6; i++) {
        s += a * noise(p);
        p = p * 2.03 + vec2f(17.1, 9.3);
        a *= 0.5;
    }
    return s;
}

fn ridge(x: f32, seed: f32) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var f = 1.0;
    for (var i = 0; i < 5; i++) {
        let n = noise(vec2f(x * f, seed + f32(i) * 7.0));
        s += a * (1.0 - abs(n * 2.0 - 1.0));
        f *= 2.1;
        a *= 0.5;
    }
    return s;
}

// Two octaves only: the large-scale shape of a ridge, for its lighting (the full ridge's
// derivative is dominated by the finest octave and reads as vertical stripes).
fn ridge_lo(x: f32, seed: f32) -> f32 {
    let a = 0.5 * (1.0 - abs(noise(vec2f(x, seed)) * 2.0 - 1.0));
    let b = 0.25 * (1.0 - abs(noise(vec2f(x * 2.1, seed + 7.0)) * 2.0 - 1.0));
    return a + b;
}

fn to_linear(c: vec3f) -> vec3f {
    let cc = clamp(c, vec3f(0.0), vec3f(1.0));
    return select(pow((cc + 0.055) / 1.055, vec3f(2.4)), cc / 12.92, cc <= vec3f(0.04045));
}

// x in [0, aspect], y in [0, 1] (down).
fn alpine(x: f32, y: f32, aspect: f32) -> vec3f {
    // Sky.
    var c = mix(vec3f(0.20, 0.42, 0.80), vec3f(0.80, 0.89, 0.98), smoothstep(0.0, 0.5, y));
    let sun = vec2f(0.32 * aspect, 0.16);
    let ds = length(vec2f(x, y) - sun);
    c += vec3f(1.0, 0.93, 0.80) * (0.55 * exp(-ds * 6.0) + smoothstep(0.035, 0.028, ds));
    let cl = fbm(vec2f(x * 2.2 + 3.0, y * 7.0));
    let cloud = smoothstep(0.52, 0.78, cl) * (1.0 - smoothstep(0.08, 0.42, y));
    c = mix(c, vec3f(0.98, 0.98, 1.0) - vec3f(0.12) * smoothstep(0.6, 0.9, fbm(vec2f(x * 5.0, y * 12.0))), cloud);
    // Mountain ranges, lit from the sun's side (left): faces whose ridge rises to the right
    // face the sun.
    for (var r = 0; r < 2; r++) {
        let fr = f32(r);
        let fx = x * (1.3 + 1.1 * fr) + 2.0 + 7.0 * fr;
        let h = 0.47 + 0.13 * fr - (0.20 - 0.03 * fr) * ridge(fx, 1.0 + 4.0 * fr);
        if y > h {
                        // Relief from a 2-D field, lit from the left: d/dx of the height gives the shading.
            let q = vec2f(x * (5.0 + 3.0 * fr) + 11.0 * fr, y * (7.0 + 4.0 * fr));
            let rel = fbm(q);
            let rel_dx = fbm(q + vec2f(0.04, 0.0)) - rel;
            let tex = fbm(vec2f(x * (40.0 + 20.0 * fr), y * (40.0 + 20.0 * fr)));
            let lit = clamp(0.55 - 9.0 * rel_dx + 0.15 * (tex - 0.5), 0.0, 1.0);
            let below = y - h;
            let rock = mix(vec3f(0.22, 0.25, 0.32), vec3f(0.50, 0.53, 0.60), lit) - vec3f(0.06) * fr;
            let line = 0.06 + 0.05 * fbm(vec2f(x * 8.0, fr * 3.0)) + 0.04 * (tex - 0.5);
            let snow_amt = smoothstep(line + 0.015, line - 0.01, below) * (1.0 - 0.35 * fr);
            let snow = mix(vec3f(0.62, 0.70, 0.86), vec3f(0.99, 0.99, 1.0), lit);
            var m = mix(rock, snow, snow_amt);
            // Aerial haze: the far range fades toward the sky colour.
            m = mix(m, vec3f(0.72, 0.82, 0.95), 0.28 * (1.0 - fr) * (1.0 - smoothstep(0.0, 0.25, below)));
            c = m;
        }
    }
    // Forest line with spiky tree tops.
    let spikes = abs(fract(x * 90.0 + noise(vec2f(x * 9.0, 2.0))) - 0.5) * 0.035;
    let h3 = 0.66 + 0.02 * noise(vec2f(x * 6.0, 1.0)) + spikes;
    if y > h3 {
        c = mix(vec3f(0.05, 0.11, 0.09), vec3f(0.10, 0.18, 0.14), noise(vec2f(x * 120.0, y * 40.0)));
    }
    // Snowfield.
    let h4 = 0.72 + 0.015 * sin(x * 3.0);
    if y > h4 {
        let n = fbm(vec2f(x * 4.0, y * 10.0));
        c = mix(vec3f(0.97, 0.98, 1.0), vec3f(0.78, 0.84, 0.94), smoothstep(0.45, 0.75, n) * 0.7);
        // Sparkle.
        c += vec3f(step(0.995, hash2(vec2i(vec2f(x, y) * 900.0)))) * 0.3;
        // Ski tracks: two thin curved lines.
        let tx = x - (0.55 * aspect + 0.25 * (y - 0.72) * 3.0);
        let track = smoothstep(0.004, 0.0015, abs(abs(tx) - 0.012));
        c = mix(c, vec3f(0.70, 0.78, 0.90), track * 0.8);
        // Fence: posts and two rails, crossing under the toolbar.
        let fy = 0.95 + 0.06 * (x / aspect);
        let post_x = fract(x * 14.0);
        let post = smoothstep(0.06, 0.045, abs(post_x - 0.5)) * step(fy - 0.07, y) * step(y, fy + 0.01);
        let rail = smoothstep(0.0035, 0.0015, abs(y - (fy - 0.055))) + smoothstep(0.0035, 0.0015, abs(y - (fy - 0.02)));
        c = mix(c, vec3f(0.30, 0.20, 0.12), clamp(post + rail * step(fy - 0.07, y), 0.0, 1.0));
        // Small pines.
        let cell = floor(x * 9.0);
        let r = hash2(vec2i(i32(cell), 77));
        if r > 0.45 {
            let cx = (cell + 0.2 + 0.6 * hash2(vec2i(i32(cell), 13))) / 9.0;
            let base = 0.80 + 0.12 * hash2(vec2i(i32(cell), 5));
            let hgt = 0.08 + 0.06 * r;
            let t = (base - y) / hgt;
            let half_w = (1.0 - t) * 0.035 * (1.0 + 0.15 * sin(t * 40.0));
            if t > 0.0 && t < 1.0 && abs(x - cx) < half_w {
                c = mix(vec3f(0.04, 0.16, 0.10), vec3f(0.10, 0.26, 0.17), step(cx, x));
            }
        }
    }
    return c;
}

fn night(x: f32, y: f32, aspect: f32) -> vec3f {
    var c = mix(vec3f(0.02, 0.03, 0.09), vec3f(0.16, 0.08, 0.20), smoothstep(0.1, 0.62, y));
    c += vec3f(step(0.9985, hash2(vec2i(vec2f(x, y) * 700.0)))) * 0.8 * (1.0 - smoothstep(0.2, 0.5, y));
    // Moon.
    let dm = length(vec2f(x, y) - vec2f(0.22 * aspect, 0.17));
    c = mix(c, vec3f(0.95, 0.93, 0.85), smoothstep(0.034, 0.03, dm));
    c += vec3f(0.25, 0.25, 0.35) * exp(-dm * 9.0);
    let horizon = 0.66;
    var yy = y;
    var refl = false;
    if y > horizon {
        // Water: mirror with ripples.
        yy = 2.0 * horizon - y + 0.006 * sin(y * 260.0 + 3.0 * noise(vec2f(x * 30.0, y * 90.0)));
        refl = true;
    }
    // Buildings: three depth layers.
    for (var layer = 0; layer < 3; layer++) {
        let fl = f32(layer);
        let w = 0.035 + 0.02 * fl;
        let cell = floor(x / w);
        let r = hash2(vec2i(i32(cell), layer * 31 + 1));
        let top = horizon - (0.08 + 0.26 * r * r) * (1.0 - 0.25 * fl);
        if yy > top && yy < horizon {
            var bcol = mix(vec3f(0.05, 0.06, 0.12), vec3f(0.02, 0.02, 0.05), fl / 2.0);
            let wx = fract(x / w * 6.0);
            let wy = fract((yy - top) * 160.0 / (1.0 + fl * 0.3));
            let id = vec2i(i32(floor(x / w * 6.0)), i32(floor((yy - top) * 160.0)));
            let lit = step(0.55, hash2(id + vec2i(layer * 1000, 7)));
            let win = step(0.25, wx) * step(wx, 0.75) * step(0.3, wy) * step(wy, 0.75);
            let warm = mix(vec3f(1.0, 0.78, 0.45), vec3f(0.55, 0.80, 1.0), step(0.8, hash2(id + vec2i(3, layer))));
            bcol = mix(bcol, warm * (0.6 + 0.4 * hash2(id)), win * lit);
            c = bcol;
        }
    }
    if refl {
        c = c * 0.55 + vec3f(0.01, 0.02, 0.05);
        c += vec3f(0.6, 0.5, 0.4) * step(0.997, hash2(vec2i(vec2f(x * 400.0, y * 2000.0))));
    }
    // Out-of-focus lights (bokeh) in the foreground.
    for (var i = 0; i < 18; i++) {
        let p = vec2f(hash2(vec2i(i, 91)) * aspect, 0.55 + 0.45 * hash2(vec2i(i, 92)));
        let rad = 0.02 + 0.05 * hash2(vec2i(i, 93));
        let d = length(vec2f(x, y) - p);
        let col = mix(vec3f(1.0, 0.55, 0.25), vec3f(0.35, 0.6, 1.0), hash2(vec2i(i, 94)));
        c += col * 0.22 * smoothstep(rad, rad - 0.004, d) * (0.7 + 0.3 * smoothstep(rad - 0.012, rad, d));
    }
    return c;
}

fn beach(x: f32, y: f32, aspect: f32, t: f32) -> vec3f {
    var c = mix(vec3f(0.26, 0.55, 0.93), vec3f(0.84, 0.92, 0.99), smoothstep(0.0, 0.42, y));
    let cl = fbm(vec2f(x * 1.8 + t * 0.02, y * 6.0));
    c = mix(c, vec3f(0.98), smoothstep(0.55, 0.8, cl) * (1.0 - smoothstep(0.2, 0.44, y)));
    let horizon = 0.45;
    if y > horizon {
        let depth = (y - horizon) / 0.25;
        c = mix(vec3f(0.04, 0.32, 0.58), vec3f(0.12, 0.72, 0.78), smoothstep(0.0, 1.0, depth));
        let sp = noise(vec2f(x * 80.0 / (0.3 + depth), y * 400.0 / (0.3 + depth) + t * 2.0));
        c += vec3f(0.7, 0.9, 1.0) * smoothstep(0.82, 0.95, sp) * 0.7;
    }
    let shore = 0.69 + 0.025 * sin(x * 4.0 + 0.6 * sin(t * 0.7)) + 0.01 * noise(vec2f(x * 10.0, t * 0.3));
    if y > shore - 0.012 && y < shore {
        c = mix(c, vec3f(0.96, 0.98, 1.0), 0.85);
    }
    if y > shore {
        let g = noise(vec2f(x * 600.0, y * 600.0));
        c = mix(vec3f(0.88, 0.80, 0.64), vec3f(0.74, 0.64, 0.48), smoothstep(0.0, 1.0, (y - shore) * 2.5)) + (g - 0.5) * 0.06;
        c = mix(c, c * 0.82, smoothstep(0.004, 0.0, abs(y - shore - 0.02 - 0.01 * sin(x * 7.0))));
    }
    return c;
}

fn gradient(x: f32, y: f32, aspect: f32, t: f32) -> vec3f {
    var c = vec3f(0.05, 0.05, 0.10);
    let p = vec2f(x, y);
    let a = vec2f(0.5 * aspect + 0.35 * aspect * sin(t * 0.21), 0.45 + 0.30 * cos(t * 0.17));
    let b = vec2f(0.5 * aspect + 0.40 * aspect * cos(t * 0.13 + 1.0), 0.55 + 0.35 * sin(t * 0.23 + 2.0));
    let d = vec2f(0.5 * aspect + 0.30 * aspect * sin(t * 0.11 + 4.0), 0.50 + 0.40 * sin(t * 0.19 + 0.5));
    c += vec3f(0.95, 0.35, 0.55) * exp(-dot(p - a, p - a) * 5.0);
    c += vec3f(0.20, 0.55, 1.00) * exp(-dot(p - b, p - b) * 4.0);
    c += vec3f(1.00, 0.80, 0.30) * exp(-dot(p - d, p - d) * 7.0);
    // A few soft diagonal bands so motion under the glass is visible.
    c += vec3f(0.06) * sin((x + y) * 18.0 + t * 0.8);
    return c;
}

@fragment
fn fs_bg(v: V) -> @location(0) vec4f {
    let px = v.pos.xy;
    let x = px.x / bg.size.y;
    let y = px.y / bg.size.y;
    let aspect = bg.size.x / bg.size.y;
    let scene = u32(bg.opts.x);
    var c: vec3f;
    switch scene {
        case 0u: { c = alpine(x, y, aspect); }
        case 1u: { c = night(x, y, aspect); }
        case 2u: { c = beach(x, y, aspect, bg.size.w); }
        default: { c = gradient(x, y, aspect, bg.size.w); }
    }
    // Lucidra media::SCRIM_BOTTOM: 0 -> 0.45 black over the bottom 176 pt.
    if bg.opts.y > 0.5 {
        let from_bottom = (bg.size.y - px.y) / bg.size.z;
        c *= 1.0 - 0.45 * clamp(1.0 - from_bottom / 176.0, 0.0, 1.0);
    }
    return vec4f(to_linear(c), 1.0);
}
