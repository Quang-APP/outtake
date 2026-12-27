//! color
fn fx(q: vec2f) -> vec4f {
    let s = A(q); var c = bare(s);
    c *= pow(2.0, P(0) * 2.0);
    let y0 = luma(c);
    c += P(5) * 0.45 * smoothstep(0.4, 1.0, y0) * (1.0 - 0.4 * step(0.0, P(5)) * y0) * c;
    c += P(6) * 0.5 * (1.0 - smoothstep(0.0, 0.55, y0)) * (c + 0.12);
    let k = P(1);
    c = mix(vec3f(0.45), c, select(1.0 + k * 0.9, 1.0 + k * 1.1, k > 0.0));
    if k > 0.0 { let t = clamp(c, vec3f(0.0), vec3f(1.0)); c = mix(c, t * t * (3.0 - 2.0 * t), k * 0.5); }
    c *= vec3f(1.0 + P(3) * 0.22 + P(4) * 0.08, 1.0 - P(4) * 0.16 + P(3) * 0.02, 1.0 - P(3) * 0.26 + P(4) * 0.08);
    let y = luma(c); let m = max(max(c.r, c.g), c.b); let sat = (m - min(min(c.r, c.g), c.b)) / max(m, 1e-3);
    c = mix(vec3f(y), c, 1.0 + P(2) * select(1.0, 1.4, P(2) > 0.0) + P(7) * (1.0 - sat) * 1.2);
    c = mix(c, c * 0.82 + 0.1, max(P(8), 0.0)) + min(P(8), 0.0) * 0.12;
    return dress(max(c, vec3f(0.0)), s.a);
}
//! lut
fn fx(q: vec2f) -> vec4f { let s = A(q); let c = clamp(bare(s), vec3f(0.0), vec3f(1.0)); let n = f32(textureDimensions(cube).x); return dress(mix(c, textureSampleLevel(cube, lin, (c * (n - 1.0) + 0.5) / n, 0.0).rgb, P(0)), s.a); }
//! hue
fn fx(q: vec2f) -> vec4f { let s = A(q); let c = bare(s); let r = rad(P(0)); let k = vec3f(0.57735); return dress(clamp(c * cos(r) + cross(k, c) * sin(r) + k * dot(k, c) * (1.0 - cos(r)), vec3f(0.0), vec3f(1.0)), s.a); }
//! mono
fn fx(q: vec2f) -> vec4f { let s = A(q); let c = bare(s); let y = clamp((luma(c) - 0.5) * (1.0 + P(1)) + 0.5, 0.0, 1.0); return dress(mix(c, vec3f(y), P(0)), s.a); }
//! duo
fn fx(q: vec2f) -> vec4f { let s = A(q); let c = bare(s); let y = smoothstep(0.02, 0.95, luma(c)); return dress(mix(c, mix(vec3f(P(0), P(1), P(2)), vec3f(P(3), P(4), P(5)), y), P(6)), s.a); }
//! invert
fn fx(q: vec2f) -> vec4f { let s = A(q); let c = bare(s); return dress(mix(c, 1.0 - c, P(0)), s.a); }
//! poster
fn fx(q: vec2f) -> vec4f { let s = A(q); let n = floor(P(0)) - 1.0; return dress(floor(clamp(bare(s), vec3f(0.0), vec3f(1.0)) * n + 0.5) / n, s.a); }
//! blur
fn fx(q: vec2f) -> vec4f { return B(q); }
//! motion
fn fx(q: vec2f) -> vec4f { let d = vec2f(cos(rad(P(1))), sin(rad(P(1)))) * P(0) * u.scale / u.size; let j = hash(q * u.size) - 0.5; var o = vec4f(0.0); for (var i = 0; i < 24; i++) { o += M(q + d * ((f32(i) + 0.5 + j) / 24.0 - 0.5)); } return o / 24.0; }
//! rush
fn fx(q: vec2f) -> vec4f { let c = vec2f(P(1), P(2)); let j = hash(q * u.size); var o = vec4f(0.0); for (var i = 0; i < 24; i++) { o += M(c + (q - c) * (1.0 - P(0) * 0.6 * (f32(i) + j) / 24.0)); } return o / 24.0; }
//! tilt
fn fx(q: vec2f) -> vec4f { let k = smoothstep(P(2) * 0.5, P(2) * 0.5 + 0.28, abs(q.y - P(1))); var c = mix(A(q), B(q), k); let y = luma(c.rgb); return vec4f(mix(vec3f(y), c.rgb, 1.22), c.a); }
//! sharp
fn fx(q: vec2f) -> vec4f { let o = 1.0 / u.size; let c = A(q); let n = (A(q + vec2f(o.x, 0.0)) + A(q - vec2f(o.x, 0.0)) + A(q + vec2f(0.0, o.y)) + A(q - vec2f(0.0, o.y))) * 0.25; let d = (c.rgb - n.rgb) * P(0) * 1.6; return vec4f(max(c.rgb + clamp(d, vec3f(-0.25), vec3f(0.25)), vec3f(0.0)), c.a); }
//! glow
fn pre(q: vec2f) -> vec4f { let c = A(q); let y = max(max(c.r, c.g), c.b); return c * smoothstep(P(2) * 0.9, P(2) * 0.9 + 0.25, y); }
fn fx(q: vec2f) -> vec4f { let c = A(q); let g = B(q) * P(0) * 1.4; let o = c.rgb + g.rgb * (1.0 - clamp(c.rgb, vec3f(0.0), vec3f(1.0)) * 0.6); return vec4f(o, max(c.a, clamp(max(max(g.r, g.g), g.b), 0.0, 1.0))); }
//! vignette
fn fx(q: vec2f) -> vec4f { let c = A(q); let d = (q - 0.5) * vec2f(mix(1.0, u.aspect, 0.4), 1.0) * 1.35; let k = smoothstep(P(1), P(1) + 0.15 + P(2) * 0.7, length(d)); return vec4f(c.rgb * (1.0 - k * P(0)), c.a); }
//! leak
fn fx(q: vec2f) -> vec4f { let s = A(q); let t = u.time * P(1); let a1 = exp(-pow(length((q - vec2f(0.08 + 0.2 * sin(t * 0.7), 0.5 + 0.5 * sin(t * 0.43))) * vec2f(1.5, 0.8)), 2.0) * 5.0); let a2 = exp(-pow(length((q - vec2f(0.95 + 0.15 * sin(t * 0.51 + 2.0), 0.3 + 0.4 * cos(t * 0.37))) * vec2f(2.0, 0.9)), 2.0) * 6.0); let c = vec3f(P(2), P(3), P(4)); let l = (c * a1 + c.gbr * vec3f(1.0, 0.7, 0.5) * a2 * 0.8) * P(0) * (0.85 + 0.15 * noise(vec2f(t * 3.0, 0.0))); let b0 = s.rgb; return vec4f(b0 + l * s.a - b0 * l * 0.8, s.a); }
//! flash
fn fx(q: vec2f) -> vec4f { let s = A(q); var k = P(0); if P(1) > 0.0 { k *= step(fract(u.time * P(1)), 0.5); } return vec4f(mix(s.rgb, vec3f(P(2), P(3), P(4)) * s.a, k), s.a); }
//! wave
fn fx(q: vec2f) -> vec4f { let p = q * u.size / u.scale; let d = vec2f(sin(p.y / P(1) * TAU + u.time * P(2) * 2.0), sin(p.x / P(1) * TAU * 0.8 + u.time * P(2) * 1.7) * 0.5) * P(0) * u.scale / u.size; return M(q + d); }
//! bulge
fn fx(q: vec2f) -> vec4f { let c = vec2f(P(2), P(3)); let d = (q - c) * vec2f(u.aspect, 1.0); let r = max(P(1), 0.01); let l = length(d) / r; if l >= 1.0 { return A(q); } let k = P(0); let n = 1.0 - l * l; let g = select(1.0 + n * -k * 1.2, 1.0 - n * k * 0.75, k > 0.0); return M(c + d * g / vec2f(u.aspect, 1.0)); }
//! swirl
fn fx(q: vec2f) -> vec4f { let c = vec2f(P(2), P(3)); let d = (q - c) * vec2f(u.aspect, 1.0); let k = max(1.0 - length(d) / max(P(1), 0.01), 0.0); return M(c + rot(d, rad(P(0)) * k * k * 4.0) / vec2f(u.aspect, 1.0)); }
//! fisheye
fn fx(q: vec2f) -> vec4f { let d = (q - 0.5) * 2.0; let r2 = dot(d, d); let k = P(0); let g = select(1.0 / (1.0 - k * 0.3 * (1.0 - r2 * 0.5)), (1.0 + k * 0.45 * r2) / (1.0 + k * 0.9), k > 0.0); let p = 0.5 + d * 0.5 * g; return M(p); }
//! mirror
fn fx(q: vec2f) -> vec4f { var p = q; switch i32(P(0) + 0.5) { case 0: { p.x = 0.5 - abs(q.x - 0.5); } case 1: { p.x = 0.5 + abs(q.x - 0.5); } case 2: { p.y = 0.5 - abs(q.y - 0.5); } default: { p.y = 0.5 + abs(q.y - 0.5); } } return A(p); }
//! kaleido
fn fx(q: vec2f) -> vec4f { let d = (q - 0.5) * vec2f(u.aspect, 1.0); let w = TAU / max(floor(P(0)), 1.0); let r = length(d); var g = atan2(d.y, d.x) + rad(P(1)); g = abs(g - floor(g / w) * w - w * 0.5); return M(0.5 + vec2f(cos(g), sin(g)) * r / vec2f(u.aspect, 1.0)); }
//! tile
fn fx(q: vec2f) -> vec4f { let p = (q - 0.5) * P(0) + 0.5; if P(1) > 0.5 { return M(p); } return A(fract(p)); }
//! split
fn fx(q: vec2f) -> vec4f { let d = vec2f(cos(rad(P(1))), sin(rad(P(1)))) * P(0) * u.scale / u.size; let r = A(q + d); let g = A(q); let l = A(q - d); return vec4f(r.r, g.g, l.b, max(g.a, max(r.a, l.a))); }
//! glitch
fn fx(q: vec2f) -> vec4f {
    let t = floor(u.time * P(1)) + u.seed; let k = P(0); let on = step(1.0 - k * 0.9, hash1(t * 0.37)) * 0.7 + 0.3;
    var p = q; let row = floor(q.y * mix(6.0, 40.0, hash1(t))); let h = hash(vec2f(row, t));
    if h > 1.0 - k * 0.45 * on { p.x += (hash(vec2f(row, t + 5.0)) - 0.5) * 0.35 * k; }
    let cell = floor(q * vec2f(14.0, 9.0) * (0.6 + hash1(t + 2.0))); if hash(cell + t) > 1.0 - P(2) * k * 0.22 * on { p += (hash2(cell + t * 1.3) - 0.5) * vec2f(0.3, 0.12) * k; }
    let d = vec2f((hash1(t + 9.0) - 0.5) * 0.05 * k * on, 0.0);
    let r = M(p + d); let g = M(p); let l = M(p - d);
    var c = vec4f(r.r, g.g, l.b, max(g.a, max(r.a, l.a)));
    if h > 1.0 - k * 0.06 * on { c = vec4f(1.0 - c.rgb, 1.0) * c.a; }
    return c;
}
//! vhs
fn fx(q: vec2f) -> vec4f {
    let k = P(0); let t = u.time; let line = floor(q.y * 480.0);
    var p = q; p.x += (noise(vec2f(line * 0.31, t * 14.0)) - 0.5) * 0.006 * k + sin(q.y * 3.0 + t * 1.3) * 0.0015 * k;
    let roll = fract(t * 0.11); let bar = smoothstep(0.06, 0.0, abs(q.y - roll * 1.3 + 0.15)); p.x += bar * P(2) * (hash(vec2f(line, floor(t * 30.0))) - 0.2) * 0.12;
    let low = smoothstep(0.965, 1.0, q.y); p.x += low * P(2) * (hash(vec2f(line, floor(t * 24.0))) - 0.3) * 0.25;
    var y = vec3f(0.0); for (var i = 0; i < 4; i++) { y += M(p + vec2f((f32(i) - 1.5) * 0.0012 * k, 0.0)).rgb; } y *= 0.25;
    var c = vec3f(0.0); for (var i = 0; i < 6; i++) { c += M(p + vec2f(0.004 * k + (f32(i) - 2.5) * 0.0035 * k, 0.0)).rgb; } c /= 6.0;
    var o = luma(y) + (c - luma(c)) * (1.0 + 0.15 * k);
    o = mix(o, o * 0.92 + 0.05, k); o += (hash(vec2f(q.x * 700.0 + t * 91.0, line + t * 37.0)) - 0.5) * 0.28 * P(1) * (0.6 + bar * 2.0 + low * 3.0);
    if hash(vec2f(line, floor(t * 20.0))) > 1.0 - 0.012 * P(1) && hash(vec2f(floor(q.x * 60.0), line + floor(t * 20.0))) > 0.55 { o = mix(o, vec3f(0.95), 0.75); }
    o *= 1.0 - 0.10 * k * step(0.5, fract(q.y * u.size.y * 0.5 / max(u.scale * 1.5, 1.0)));
    return vec4f(max(o, vec3f(0.0)) , 1.0) * M(q).a;
}
//! crt
fn fx(q: vec2f) -> vec4f {
    var d = (q - 0.5) * 2.0; d *= 1.0 + P(1) * 0.12 * dot(d.yx, d.yx) * vec2f(1.0, 1.0); d /= 1.0 + P(1) * 0.05; let p = d * 0.5 + 0.5;
    let e = smoothstep(0.0, 0.012, min(min(p.x, 1.0 - p.x), min(p.y, 1.0 - p.y)));
    let s = A(p); var c = s.rgb; let rows = 270.0; let y = p.y * rows; let l = 0.5 + 0.5 * cos((fract(y) - 0.5) * TAU);
    c *= mix(1.0, 0.45 + 0.85 * l, P(0)); let x = i32(p.x * u.size.x / max(u.scale * 1.4, 1.0)) % 3; var m = vec3f(0.55); if x == 0 { m.r = 1.45; } else if x == 1 { m.g = 1.45; } else { m.b = 1.45; }
    c *= mix(vec3f(1.0), m, P(2) * 0.8); c *= 1.12; let v = 1.0 - 0.35 * P(1) * dot(d, d) * 0.5;
    return vec4f(c * v * e, max(s.a, 1.0 - e));
}
//! grain
fn fx(q: vec2f) -> vec4f { let s = A(q); let p = floor(q * u.size / (P(1) * u.scale)); let f = floor(u.time * 24.0); let n = hash(p + f * 17.3) + hash(p * 1.3 + f * 7.7) - 1.0; let y = luma(s.rgb); return vec4f(max(s.rgb + n * P(0) * 0.32 * (1.0 - y * 0.6) * s.a, vec3f(0.0)), s.a); }
//! pixel
fn fx(q: vec2f) -> vec4f { let g = u.size / max(P(0) * u.scale, 1.0); let c = (floor((q - 0.5) * g) + 0.5) / g + 0.5; let o = 0.25 / g; return (A(c + o) + A(c - o) + A(c + vec2f(o.x, -o.y)) + A(c + vec2f(-o.x, o.y))) * 0.25; }
//! handheld
fn pal(i: i32, n: i32) -> vec3f { switch i32(P(1) + 0.5) { case 0: { return array(vec3f(0.06, 0.22, 0.06), vec3f(0.19, 0.38, 0.19), vec3f(0.55, 0.67, 0.06), vec3f(0.61, 0.74, 0.06))[i]; } case 1: { return array(vec3f(0.08), vec3f(0.33, 0.33, 0.34), vec3f(0.66, 0.66, 0.64), vec3f(0.93, 0.92, 0.88))[i]; } case 2: { return array(vec3f(0.13, 0.06, 0.2), vec3f(0.55, 0.2, 0.36), vec3f(0.94, 0.55, 0.36), vec3f(1.0, 0.91, 0.72))[i]; } default: { return array(vec3f(0.05, 0.1, 0.24), vec3f(0.15, 0.36, 0.55), vec3f(0.46, 0.76, 0.83), vec3f(0.93, 0.98, 0.95))[i]; } } }
fn fx(q: vec2f) -> vec4f { let g = u.size / max(P(0) * u.scale, 1.0); let cell = floor(q * g); let s = A((cell + 0.5) / g); let m = vec2i(cell) & vec2i(3); let bay = array(0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0)[m.y * 4 + m.x] / 16.0 - 0.47; let y = pow(clamp(luma(bare(s)), 0.0, 1.0), 0.85); let i = clamp(i32(floor(y * 3.0 + 0.5 + bay * P(2))), 0, 3); return dress(pal(i, 0), s.a); }
//! halftone
fn fx(q: vec2f) -> vec4f { let s = A(q); let p = rot((q - 0.5) * u.size, rad(P(1))) / max(P(0) * u.scale, 2.0); let c = floor(p) + 0.5; let w = rot(c * max(P(0) * u.scale, 2.0), -rad(P(1))) / u.size + 0.5; let t = A(w); let y = luma(bare(t)); let r = sqrt(1.0 - y) * 0.78; let k = smoothstep(r + 0.09, r - 0.09, length(p - c)); let col = mix(bare(s) * 1.25 + 0.08, bare(t) * 0.28, k); return dress(mix(bare(s), col, P(2)), s.a); }
//! ink
fn L(q: vec2f) -> f32 { return luma(A(q).rgb); }
fn fx(q: vec2f) -> vec4f { let o = P(1) * u.scale / u.size; let s = A(q); let x = L(q + vec2f(o.x, -o.y)) + 2.0 * L(q + vec2f(o.x, 0.0)) + L(q + o) - L(q - o) - 2.0 * L(q - vec2f(o.x, 0.0)) - L(q + vec2f(-o.x, o.y)); let y = L(q + vec2f(-o.x, o.y)) + 2.0 * L(q + vec2f(0.0, o.y)) + L(q + o) - L(q - o) - 2.0 * L(q - vec2f(0.0, o.y)) - L(q + vec2f(o.x, -o.y)); let e = smoothstep(0.22, 0.65, length(vec2f(x, y))); let n = floor(P(2)); let c = bare(s); let l = max(luma(c), 1e-3); let t = (floor(l * n) + 0.5) / n; return dress(mix(c, c * t / l, 0.8) * (1.0 - e * P(0)), s.a); }
//! manga
fn fx(q: vec2f) -> vec4f { let s = A(q); let d = (q - vec2f(P(3), P(4))) * vec2f(u.aspect, 1.0); let g = atan2(d.y, d.x) / TAU + 0.5; let t = floor(u.time * P(2)); var k = 0.0; for (var i = 0; i < 2; i++) { let n = 90.0 + f32(i) * 70.0; let c = floor(g * n); let h = hash(vec2f(c, t + f32(i) * 11.0)); let e = P(1) * (0.75 + h * 0.8); let w = abs(fract(g * n) - 0.5); k = max(k, step(0.45, h) * smoothstep(e, e + 0.35, length(d)) * smoothstep(0.5 * h, 0.5 * h - 0.18, w)); } return vec4f(mix(s.rgb, vec3f(P(5), P(6), P(7)), k * P(0)), max(s.a, k * P(0))); }
//! outline
fn fx(q: vec2f) -> vec4f { let s = A(q); let w = P(0) * u.scale / u.size; var k = 0.0; for (var i = 0; i < 28; i++) { let g = f32(i) / 28.0 * TAU; let d = vec2f(cos(g), sin(g)); k = max(k, max(A(q + d * w).a, A(q + d * w * 0.55).a)); } k = smoothstep(0.35, 0.65, k); return vec4f(s.rgb + vec3f(P(1), P(2), P(3)) * k * (1.0 - s.a), max(s.a, k)); }
//! shadow
fn fx(q: vec2f) -> vec4f { let s = A(q); let d = vec2f(cos(rad(P(1))), sin(rad(P(1)))) * P(0) * u.scale / u.size; let k = B(q - d).a * P(3) * (1.0 - s.a); return vec4f(s.rgb + vec3f(P(4), P(5), P(6)) * k, s.a + k); }
//! spot
fn fx(q: vec2f) -> vec4f { let s = A(q); let d = length((q - vec2f(P(0), P(1))) * vec2f(u.aspect, 1.0)); let k = smoothstep(P(2), P(2) + 0.004 + P(3) * 0.4, d); return vec4f(s.rgb * (1.0 - k * P(4)), s.a); }
//! censor
fn fx(q: vec2f) -> vec4f { let d = (q - vec2f(P(0), P(1))) / (vec2f(P(2), P(3)) * 0.5); let hit = select(step(max(abs(d.x), abs(d.y)), 1.0), step(length(d), 1.0), P(5) > 0.5); if hit < 0.5 { return A(q); } let g = u.size / max(P(4) * u.scale, 1.0); let c = (floor(q * g) + 0.5) / g; let o = 0.25 / g; return (A(c + o) + A(c - o) + A(c + vec2f(o.x, -o.y)) + A(c + vec2f(-o.x, o.y))) * 0.25; }
//! green
fn cc(c: vec3f) -> vec2f { let y = luma(c); return vec2f((c.b - y) / 1.8556, (c.r - y) / 1.5748); }
fn key(q: vec2f) -> f32 { let k = cc(vec3f(P(0), P(1), P(2))); let c = cc(bare(A(q))); return smoothstep(P(3) * 0.5, P(3) * 0.5 + 0.02 + P(4) * 0.4, length(c - k)); }
fn fx(q: vec2f) -> vec4f { let s = A(q); let o = 1.0 / u.size; var m = key(q); let n = (key(q + vec2f(o.x, 0.0)) + key(q - vec2f(o.x, 0.0)) + key(q + vec2f(0.0, o.y)) + key(q - vec2f(0.0, o.y))) * 0.25; m = mix(m, min(m, n), 0.6); var c = bare(s); let g = vec3f(P(0), P(1), P(2)); let top = max(max(g.r, g.g), g.b);
    // What the screen threw onto hair and edges is taken back out.
    if g.g >= top { c.g = min(c.g, mix(c.g, max(c.r, c.b), P(5))); } else if g.b >= top { c.b = min(c.b, mix(c.b, max(c.r, c.g), P(5))); } else { c.r = min(c.r, mix(c.r, max(c.g, c.b), P(5))); }
    return dress(c, s.a * m); }
//! luma
fn fx(q: vec2f) -> vec4f { let s = A(q); let y = luma(bare(s)); var k = smoothstep(P(0) - P(1) * 0.5, P(0) + P(1) * 0.5 + 1e-3, y); if P(2) > 0.5 { k = 1.0 - k; } return s * k; }
