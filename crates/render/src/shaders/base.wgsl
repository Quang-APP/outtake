struct U {
    size: vec2f, time: f32, seed: f32,
    // Heights of 1080: an effect set for one size looks the same at every other.
    scale: f32, k: f32, mode: f32, aspect: f32,
    p: array<vec4f, 4>,
}
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var lin: sampler;
@group(0) @binding(2) var mir: sampler;
@group(0) @binding(3) var near: sampler;
@group(0) @binding(4) var a: texture_2d<f32>;
@group(0) @binding(5) var b: texture_2d<f32>;
@group(0) @binding(6) var cube: texture_3d<f32>;

@vertex fn whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0); }

const TAU = 6.2831853;
fn P(i: i32) -> f32 { return u.p[i / 4][i % 4]; }
fn A(q: vec2f) -> vec4f { return textureSampleLevel(a, lin, q, 0.0); }
fn M(q: vec2f) -> vec4f { return textureSampleLevel(a, mir, q, 0.0); }
fn B(q: vec2f) -> vec4f { return textureSampleLevel(b, lin, q, 0.0); }
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn hash1(p: f32) -> f32 { return hash(vec2f(p, p * 1.7 + 3.1)); }
fn hash2(p: vec2f) -> vec2f { return vec2f(hash(p), hash(p + 19.19)); }
fn noise(p: vec2f) -> f32 { let i = floor(p); let f = fract(p); let w = f * f * (3.0 - 2.0 * f); return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), w.x), mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), w.x), w.y); }
fn fbm(p: vec2f) -> f32 { return noise(p) * 0.5 + noise(p * 2.03 + 7.1) * 0.27 + noise(p * 4.1 + 1.7) * 0.15 + noise(p * 8.2 + 3.3) * 0.08; }
fn luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
// Colours are kept multiplied by how solid they are. Effects on colour need them bare.
fn bare(c: vec4f) -> vec3f { return c.rgb / max(c.a, 1e-4); }
fn dress(c: vec3f, k: f32) -> vec4f { return vec4f(c * k, k); }
fn rot(q: vec2f, r: f32) -> vec2f { let s = sin(r); let c = cos(r); return vec2f(c * q.x - s * q.y, s * q.x + c * q.y); }
fn rad(d: f32) -> f32 { return d * TAU / 360.0; }
fn inside(q: vec2f) -> f32 { return step(0.0, q.x) * step(q.x, 1.0) * step(0.0, q.y) * step(q.y, 1.0); }
fn hsv(c: vec3f) -> vec3f { let k = abs(fract(c.xxx + vec3f(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0); return c.z * mix(vec3f(1.0), clamp(k - 1.0, vec3f(0.0), vec3f(1.0)), c.y); }
