// Lays one picture onto the canvas: turned, stretched, cropped, with round corners, blurred by its own movement.
struct L {
    m0: vec4f, m1: vec4f, t: vec4f, crop: vec4f,
    size: vec2f, canvas: vec2f,
    see: f32, round: f32, kind: u32, flags: u32,
    matrix: u32, curve: u32, turn: u32, taps: u32,
}
@group(0) @binding(0) var<uniform> l: L;
@group(0) @binding(1) var lin: sampler;
@group(0) @binding(2) var mir: sampler;
@group(0) @binding(3) var near: sampler;
@group(0) @binding(4) var a: texture_2d<f32>;
@group(0) @binding(5) var b: texture_2d<f32>;
@group(0) @binding(6) var cube: texture_3d<f32>;
@vertex fn whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0); }

fn stored(q: vec2f) -> vec2f { switch l.turn { case 1u: { return vec2f(q.y, 1.0 - q.x); } case 2u: { return 1.0 - q; } case 3u: { return vec2f(1.0 - q.y, q.x); } default: { return q; } } }
fn pq(x: vec3f) -> vec3f { let e = pow(max(x, vec3f(0.0)), vec3f(1.0 / 78.84375)); return pow(max(e - 0.8359375, vec3f(0.0)) / (18.8515625 - 18.6875 * e), vec3f(1.0 / 0.1593017578125)) * 10000.0; }
fn hlg(x: vec3f) -> vec3f { let lo = x * x / 3.0; let hi = (exp((x - 0.55991073) / 0.17883277) + 0.28466892) / 12.0; let s = select(hi, lo, x <= vec3f(0.5)); let y = dot(s, vec3f(0.2627, 0.678, 0.0593)); return s * pow(max(y, 1e-6), 0.2) * 1000.0; }
fn calm(c: vec3f) -> vec3f {
    // From light as bright as the sun to what a usual screen shows.
    let x = (mat3x3f(1.6605, -0.1246, -0.0182, -0.5876, 1.1329, -0.1006, -0.0728, -0.0083, 1.1187) * c) / 203.0;
    let m = max(max(x.r, x.g), max(x.b, 1e-4));
    let t = select(m, 0.75 + (m - 0.75) / (1.0 + (m - 0.75) * 3.2) , m > 0.75);
    return pow(clamp(x * (t / m), vec3f(0.0), vec3f(1.0)), vec3f(1.0 / 2.2));
}
fn colors(y: f32, c: vec2f) -> vec3f {
    let full = (l.flags & 1u) != 0u;
    let Y = select((y * 255.0 - 16.0) / 219.0, y, full);
    let C = select((c * 255.0 - 128.0) / 224.0, c - 128.0 / 255.0, full);
    var kr = 0.2126; var kb = 0.0722;
    if l.matrix == 601u { kr = 0.299; kb = 0.114; } else if l.matrix == 2020u { kr = 0.2627; kb = 0.0593; }
    let r = Y + 2.0 * (1.0 - kr) * C.y;
    let bl = Y + 2.0 * (1.0 - kb) * C.x;
    var o = vec3f(r, (Y - kr * r - kb * bl) / (1.0 - kr - kb), bl);
    if l.curve == 1u { o = calm(pq(o)); } else if l.curve == 2u { o = calm(hlg(o)); }
    return clamp(o, vec3f(0.0), vec3f(1.0));
}
// Sharper than the card's own way when something is shown larger than it is.
fn crisp(q: vec2f, s: vec2f) -> vec4f {
    let p = q * s; let c = floor(p - 0.5) + 0.5; let f = p - c;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f)); let w1 = 1.0 + f * f * (-2.5 + 1.5 * f); let w2 = f * (0.5 + f * (2.0 - 1.5 * f)); let w3 = f * f * (-0.5 + 0.5 * f);
    let w = w1 + w2; let t0 = (c - 1.0) / s; let t1 = (c + w2 / w) / s; let t3 = (c + 2.0) / s;
    var o = textureSampleLevel(a, lin, vec2f(t1.x, t0.y), 0.0) * w.x * w0.y + textureSampleLevel(a, lin, vec2f(t0.x, t1.y), 0.0) * w0.x * w.y + textureSampleLevel(a, lin, t1, 0.0) * w.x * w.y + textureSampleLevel(a, lin, vec2f(t3.x, t1.y), 0.0) * w3.x * w.y + textureSampleLevel(a, lin, vec2f(t1.x, t3.y), 0.0) * w.x * w3.y;
    let k = w.x * w0.y + w0.x * w.y + w.x * w.y + w3.x * w.y + w.x * w3.y;
    return max(o / k, vec4f(0.0));
}
fn one(q: vec2f, large: bool) -> vec4f {
    let s = stored(q);
    let d = vec2f(textureDimensions(a));
    let hard = (l.flags & 2u) != 0u;
    if l.kind <= 1u {
        var y = 0.0;
        if hard { y = textureSampleLevel(a, near, s, 0.0).r; } else if large { y = crisp(s, d).r; } else { y = textureSampleLevel(a, lin, s, 0.0).r; }
        var c = vec2f(0.0);
        // Colour is stored for the left one of every two pixels.
        let s2 = s + vec2f(0.25 / f32(textureDimensions(b).x), 0.0);
        if hard { c = textureSampleLevel(b, near, s2, 0.0).rg; } else { c = textureSampleLevel(b, lin, s2, 0.0).rg; }
        return vec4f(colors(y, c), 1.0);
    }
    if l.kind == 3u { if hard { return textureSampleLevel(a, near, s, 0.0); } return textureSampleLevel(a, lin, s, 0.0); }
    // Bare colours must be multiplied before they are mixed, or edges get a dark or bright line.
    let p = s * d - 0.5; let i = vec2i(floor(p)); let f = select(fract(p), step(vec2f(0.5), fract(p)), hard); let m = vec2i(d) - 1;
    let c00 = textureLoad(a, clamp(i, vec2i(0), m), 0); let c10 = textureLoad(a, clamp(i + vec2i(1, 0), vec2i(0), m), 0); let c01 = textureLoad(a, clamp(i + vec2i(0, 1), vec2i(0), m), 0); let c11 = textureLoad(a, clamp(i + vec2i(1, 1), vec2i(0), m), 0);
    return mix(mix(vec4f(c00.rgb * c00.a, c00.a), vec4f(c10.rgb * c10.a, c10.a), f.x), mix(vec4f(c01.rgb * c01.a, c01.a), vec4f(c11.rgb * c11.a, c11.a), f.x), f.y);
}
fn look(px: vec2f, m: vec4f, t: vec2f) -> vec4f {
    let q = vec2f(dot(m.xy, px), dot(m.zw, px)) + t;
    // How much of the source one pixel of the canvas covers.
    let foot = vec2f(length(m.xy), length(m.zw));
    let mid = (l.crop.xy + l.crop.zw) * 0.5; let half = (l.crop.zw - l.crop.xy) * 0.5 * l.size;
    let r = l.round * min(half.x, half.y);
    let e = abs(q - mid) * l.size - half + r;
    let d = length(max(e, vec2f(0.0))) + min(max(e.x, e.y), 0.0) - r;
    let step_ = max(foot.x * l.size.x, foot.y * l.size.y);
    var cover = clamp(0.5 - d / max(step_, 1e-5), 0.0, 1.0);
    var c = clamp(q, l.crop.xy, l.crop.zw);
    // Shaken over its own edge: the picture goes on mirrored.
    if (l.flags & 4u) != 0u { cover = 1.0; c = 1.0 - abs(1.0 - fract(q * 0.5) * 2.0); }
    if cover <= 0.0 { return vec4f(0.0); }
    let f = foot * vec2f(textureDimensions(a));
    let g = max(f.x, f.y);
    if g <= 1.3 || (l.flags & 2u) != 0u { return one(c, g < 0.9) * cover; }
    let n = i32(clamp(ceil(g * 0.75), 2.0, 5.0));
    var o = vec4f(0.0);
    for (var y = 0; y < n; y++) { for (var x = 0; x < n; x++) { let s = (vec2f(f32(x), f32(y)) + 0.5) / f32(n) - 0.5; o += one(clamp(c + vec2f(dot(m.xy, s), dot(m.zw, s)), l.crop.xy, l.crop.zw), false); } }
    return o / f32(n * n) * cover;
}
@fragment fn place(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let n = l.taps;
    if n <= 1u { return look(at.xy, l.m0, l.t.xy) * l.see; }
    let j = fract(52.9829189 * fract(dot(at.xy, vec2f(0.06711056, 0.00583715))));
    var o = vec4f(0.0);
    for (var i = 0u; i < n; i++) { let k = (f32(i) + j) / f32(n); o += look(at.xy, mix(l.m0, l.m1, k), mix(l.t.xy, l.t.zw, k)); }
    return o / f32(n) * l.see;
}
