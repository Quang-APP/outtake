// Transitions: a is the picture that goes, b the one that comes, u.k how far it is.
fn soft(k: f32) -> f32 { return k * k * k * (k * (k * 6.0 - 15.0) + 10.0); }
fn side() -> vec2f { switch i32(P(0) + 0.5) { case 0: { return vec2f(1.0, 0.0); } case 1: { return vec2f(-1.0, 0.0); } case 2: { return vec2f(0.0, 1.0); } default: { return vec2f(0.0, -1.0); } } }
fn MB(q: vec2f) -> vec4f { return textureSampleLevel(b, mir, q, 0.0); }
//! fade
fn cut(q: vec2f) -> vec4f { return mix(A(q), B(q), u.k); }
//! dip
fn cut(q: vec2f) -> vec4f { let c = vec4f(P(0), P(1), P(2), 1.0); if u.k < 0.5 { return mix(A(q), c, smoothstep(0.0, 1.0, u.k * 2.0)); } return mix(c, B(q), smoothstep(0.0, 1.0, u.k * 2.0 - 1.0)); }
//! melt
fn cut(q: vec2f) -> vec4f { let n = fbm(q * vec2f(u.aspect, 1.0) * 4.0 + u.seed); let k = smoothstep(n - 0.12, n + 0.12, u.k * 1.3 - 0.15); let d = (n - 0.5) * 0.08; return mix(M(q + vec2f(d, d) * u.k), MB(q - vec2f(d, d) * (1.0 - u.k)), k); }
//! push
fn cut(q: vec2f) -> vec4f { let d = side() * soft(u.k); let p = q + d; if inside(p) > 0.5 { return A(p); } return B(p - side()); }
//! slide
fn cut(q: vec2f) -> vec4f { let k = 1.0 - pow(1.0 - u.k, 3.0); let p = q + side() * (k - 1.0); let e = dot(p - 0.5, side()) + 0.5; if inside(p) > 0.5 { return B(p); } let sh = smoothstep(-0.12, 0.0, e) * 0.5; return vec4f(A(q).rgb * (1.0 - sh), A(q).a); }
//! whip
fn cut(q: vec2f) -> vec4f { let k = soft(u.k); let s = side(); let w = 0.45 * sin(u.k * 3.14159); let j = hash(q * u.size + u.k); var o = vec4f(0.0); for (var i = 0; i < 20; i++) { let p = q + s * (k * 2.0 + w * ((f32(i) + j) / 20.0 - 0.5)); let e = dot(p - q, s); if e < 1.0 { o += M(p); } else { o += MB(p); } } return o / 20.0; }
//! zoom
fn cut(q: vec2f) -> vec4f { let j = hash(q * u.size + u.k); let bl = 0.35 * sin(u.k * 3.14159); let ka = 1.0 + u.k * u.k * 2.2; let kb = 1.0 - (1.0 - u.k) * (1.0 - u.k) * 0.65; var x = vec4f(0.0); var y = vec4f(0.0); for (var i = 0; i < 16; i++) { let s = 1.0 - bl * (f32(i) + j) / 16.0; x += M(0.5 + (q - 0.5) * s / ka); y += MB(0.5 + (q - 0.5) * s / kb); } return mix(x, y, smoothstep(0.38, 0.62, u.k)) / 16.0; }
//! spin
fn cut(q: vec2f) -> vec4f { let k = soft(u.k); let j = hash(q * u.size + u.k); let w = 0.7 * sin(u.k * 3.14159); var o = vec4f(0.0); let z = 1.0 - 0.45 * sin(u.k * 3.14159); for (var i = 0; i < 18; i++) { let g = (k + w * 0.2 * ((f32(i) + j) / 18.0 - 0.5)) * 3.14159; if k < 0.5 { o += M(0.5 + rot((q - 0.5) * vec2f(u.aspect, 1.0), -g) * z / vec2f(u.aspect, 1.0)); } else { o += MB(0.5 + rot((q - 0.5) * vec2f(u.aspect, 1.0), 3.14159 - g) * z / vec2f(u.aspect, 1.0)); } } return o / 18.0; }
//! iris
fn cut(q: vec2f) -> vec4f { let c = vec2f(P(0), P(1)); let d = length((q - c) * vec2f(u.aspect, 1.0)); let far = length(max(c, 1.0 - c) * vec2f(u.aspect, 1.0)); let e = 1.5 / u.size.y; let k = abs(u.k * 2.0 - 1.0); let r = far * k * k * (3.0 - 2.0 * k) - e; let m = smoothstep(r - e, r + e, d); let black = vec4f(0.0, 0.0, 0.0, 1.0); if u.k < 0.5 { return mix(A(q), black, m); } return mix(B(q), black, m); }
//! wipe
fn cut(q: vec2f) -> vec4f { let g = rad(P(0)); let d = vec2f(cos(g), sin(g)); let w = abs(d.x) + abs(d.y); let e = dot(q - 0.5, d) / w + 0.5; let s = max(P(1), 0.002); return mix(B(q), A(q), smoothstep(-s, s, e - mix(-s, 1.0 + s, u.k))); }
//! clock
fn cut(q: vec2f) -> vec4f { let d = (q - 0.5) * vec2f(u.aspect, 1.0); let g = fract(atan2(d.x, -d.y) / TAU + 1.0); let e = 1.0 / (TAU * max(length(d), 0.01) * u.size.y); return mix(B(q), A(q), smoothstep(-e, e, g - mix(-e, 1.0 + e, u.k))); }
//! blinds
fn cut(q: vec2f) -> vec4f { let n = floor(P(0)); let c = floor(q.x * n) / n; let k = clamp(u.k * 1.6 - c * 0.6, 0.0, 1.0); return select(A(q), B(q), fract(q.x * n) < soft(k)); }
//! glitchcut
fn cut(q: vec2f) -> vec4f { let t = floor(u.time * 24.0); let w = sin(u.k * 3.14159); let row = floor(q.y * 24.0); let h = hash(vec2f(row, t)); var p = q; p.x += (h - 0.5) * 0.4 * w * step(0.45, h); let cell = floor(q * vec2f(12.0, 8.0)); let s = step(hash(cell + t), smoothstep(0.2, 0.8, u.k)); let d = vec2f(0.03 * w * (hash1(t) - 0.5) * 2.0, 0.0); let x = mix(M(p + d), MB(p + d), s); let y = mix(M(p), MB(p), s); let z = mix(M(p - d), MB(p - d), s); return vec4f(x.r, y.g, z.b, max(x.a, max(y.a, z.a))); }
//! pixelcut
fn cut(q: vec2f) -> vec4f { let w = 1.0 - abs(u.k * 2.0 - 1.0); let n = exp2(floor(mix(0.0, 6.99, w))) * max(u.scale, 0.3); let g = u.size / max(n, 1.0); let c = (floor((q - 0.5) * g) + 0.5) / g + 0.5; if u.k < 0.5 { return M(c); } return MB(c); }
//! flashcut
fn cut(q: vec2f) -> vec4f { let f = exp(-pow((u.k - 0.42) * 5.5, 2.0)); let c = select(A(q), B(q), u.k > 0.42); return vec4f(c.rgb + vec3f(1.0, 0.97, 0.9) * f * 1.15, max(c.a, f)); }
//! burn
fn cut(q: vec2f) -> vec4f { let n = fbm(q * vec2f(u.aspect, 1.0) * 3.5 + u.seed) * 0.75 + length(q - 0.5) * 0.35; let e = u.k * 1.5 - 0.2 - n; if e > 0.0 { let g = exp(-e * 30.0); return vec4f(B(q).rgb * (1.0 - g * 0.5) + vec3f(1.0, 0.35, 0.06) * g, 1.0); } let c = exp(e * 14.0); return vec4f(A(q).rgb * (1.0 - c) + vec3f(1.0, 0.55, 0.12) * exp(e * 60.0), 1.0); }
