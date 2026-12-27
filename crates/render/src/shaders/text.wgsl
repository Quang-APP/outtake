// Letters: every one is a small square with its own place, turn and colours.
struct T { size: vec2f, off: vec2f, mode: f32, pad: f32, atlas: vec2f }
@group(0) @binding(0) var<uniform> t: T;
@group(0) @binding(1) var lin: sampler;
@group(0) @binding(2) var mir: sampler;
@group(0) @binding(3) var near: sampler;
@group(0) @binding(4) var a: texture_2d<f32>;
@group(0) @binding(5) var b: texture_2d<f32>;
@group(0) @binding(6) var cube: texture_3d<f32>;
struct I { @location(0) mid: vec4f, @location(1) axes: vec4f, @location(2) uv: vec4f, @location(3) fill: vec4f, @location(4) fill2: vec4f, @location(5) edge: vec4f, @location(6) shade: vec4f, @location(7) more: vec4f }
struct O { @builtin(position) at: vec4f, @location(0) uv: vec2f, @location(1) c: vec4f, @location(2) c2: vec4f, @location(3) v: vec4f, @location(4) q: vec4f }
// mid: middle x, y, half width, half height; axes: x axis, y axis; more: gradient from and to (over the square), kind, seen
@vertex fn letter(@builtin(vertex_index) n: u32, i: I) -> O {
    let k = vec2f(f32(n & 1u), f32((n >> 1u) & 1u)) * 2.0 - 1.0;
    let p = i.mid.xy + i.axes.xy * k.x * i.mid.z + i.axes.zw * k.y * i.mid.w + select(vec2f(0.0), t.off, t.mode == 1.0);
    var o: O;
    o.at = vec4f(p.x / t.size.x * 2.0 - 1.0, 1.0 - p.y / t.size.y * 2.0, 0.0, 1.0);
    o.uv = mix(i.uv.xy, i.uv.zw, k * 0.5 + 0.5);
    o.c = i.fill; o.c2 = i.fill2;
    if t.mode == 1.0 { o.c = i.shade; } else if t.mode == 2.0 { o.c = i.edge; }
    o.v = vec4f(mix(i.more.x, i.more.y, k.y * 0.5 + 0.5), i.more.z, i.more.w, 0.0);
    o.q = vec4f(k * i.mid.zw, i.mid.zw);
    return o;
}
@fragment fn ink(o: O) -> @location(0) vec4f {
    // Kind 2 is a box with round corners behind the words, its roundness in the first corner of uv.
    if o.v.y > 1.5 { if t.mode != 0.0 { discard; } let r = o.uv.x; let e = abs(o.q.xy) - o.q.zw + r; let d = length(max(e, vec2f(0.0))) + min(max(e.x, e.y), 0.0) - r; return vec4f(o.c.rgb, 1.0) * o.c.a * clamp(0.5 - d, 0.0, 1.0) * o.v.z; }
    if t.mode == 0.0 { discard; }
    let m = textureSampleLevel(a, lin, o.uv, 0.0);
    // Kind 1 is a picture letter with colours of its own.
    if o.v.y > 0.5 { if t.mode == 3.0 { return m * o.v.z; } if t.mode == 1.0 { return vec4f(o.c.rgb, 1.0) * o.c.a * m.a * o.v.z; } discard; }
    if t.mode == 1.0 { return vec4f(o.c.rgb, 1.0) * o.c.a * m.b * o.v.z; }
    if t.mode == 2.0 { return vec4f(o.c.rgb, 1.0) * o.c.a * m.g * o.v.z; }
    let c = mix(o.c, o.c2, clamp(o.v.x, 0.0, 1.0));
    return vec4f(c.rgb, 1.0) * c.a * m.r * o.v.z;
}
