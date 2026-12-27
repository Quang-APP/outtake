// Putting layers together, masks, soft blur, and the way out to the screen and to a film.
fn at(p: vec4f) -> vec2f { return p.xy / u.size; }
@fragment fn copy(@builtin(position) p: vec4f) -> @location(0) vec4f { return A(at(p)) * u.k; }

fn soft1(b: f32, s: f32) -> f32 { if s <= 0.5 { return b - (1.0 - 2.0 * s) * b * (1.0 - b); } let d = select(sqrt(b), ((16.0 * b - 12.0) * b + 4.0) * b, b <= 0.25); return b + (2.0 * s - 1.0) * (d - b); }
fn over1(b: f32, s: f32) -> f32 { return select(1.0 - 2.0 * (1.0 - b) * (1.0 - s), 2.0 * b * s, b <= 0.5); }
// a is the layer, b what lies below.
@fragment fn blend(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let q = at(p); let s = A(q) * u.k; let d = B(q);
    let cs = bare(s); let cd = bare(d);
    var m = cs;
    switch i32(u.mode) {
        case 1: { m = cs + cd - cs * cd; }
        case 2: { m = cs + cd; }
        case 3: { m = cs * cd; }
        case 4: { m = vec3f(over1(cd.r, cs.r), over1(cd.g, cs.g), over1(cd.b, cs.b)); }
        case 5: { m = vec3f(soft1(cd.r, cs.r), soft1(cd.g, cs.g), soft1(cd.b, cs.b)); }
        case 6: { m = max(cs, cd); }
        case 7: { m = min(cs, cd); }
        case 8: { m = abs(cs - cd); }
        default: {}
    }
    return vec4f(s.a * (1.0 - d.a) * cs + s.a * d.a * m + (1.0 - s.a) * d.rgb, s.a + d.a * (1.0 - s.a));
}
// An adjustment: the changed picture (a) over the one before (b), as strongly as k says and only where c is solid.
@fragment fn adjust(@builtin(position) p: vec4f) -> @location(0) vec4f { let q = at(p); return mix(B(q), A(q), u.k); }

// p0: middle x, y, half width, half height in pixels; p1: turn, softness in pixels, roundness, kind; p2.x: turned round
@fragment fn mask(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let c = A(at(p));
    let h = max(u.p[0].zw, vec2f(0.01)); let s = max(u.p[1].y, 0.75); let q = rot(p.xy - u.p[0].xy, -u.p[1].x);
    var d = 0.0;
    switch i32(u.p[1].w) {
        case 0: { let r = u.p[1].z * min(h.x, h.y); let e = abs(q) - h + r; d = length(max(e, vec2f(0.0))) + min(max(e.x, e.y), 0.0) - r; }
        case 1: { let k0 = length(q / h); let k1 = length(q / (h * h)); d = select(k0 * (k0 - 1.0) / k1, -min(h.x, h.y), k0 < 1e-4); }
        case 2: { d = q.y; }
        default: { d = (0.5 - B(at(p)).r) * 1.0e4; if u.p[1].y > 0.75 { d = (0.5 - B(at(p)).r) * s; } }
    }
    var k = smoothstep(0.0, 1.0, 0.5 - d / s);
    if u.p[2].x > 0.5 { k = 1.0 - k; }
    return c * k;
}

// What of a is not in b.
@fragment fn less(@builtin(position) p: vec4f) -> @location(0) vec4f { let q = at(p); return max(A(q) - B(q), vec4f(0.0)); }

@fragment fn down(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let q = at(p); let o = 0.5 / u.size;
    return (textureSampleLevel(a, lin, q + vec2f(-o.x, -o.y), 0.0) + textureSampleLevel(a, lin, q + vec2f(o.x, -o.y), 0.0) + textureSampleLevel(a, lin, q + vec2f(-o.x, o.y), 0.0) + textureSampleLevel(a, lin, q + o, 0.0)) * 0.25;
}
// p0: direction in texture units for one pixel, then the width of the bell in pixels
@fragment fn bell(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let q = at(p); let d = u.p[0].xy; let s = max(u.p[0].z, 0.3);
    var o = A(q); var w = 1.0;
    // Two pixels with one look, at the place between them that weighs both right.
    for (var i = 1.0; i <= s * 2.6 + 1.0; i += 2.0) {
        let g1 = exp(-i * i / (2.0 * s * s)); let g2 = exp(-(i + 1.0) * (i + 1.0) / (2.0 * s * s)); let g = g1 + g2;
        if g < 1e-5 { break; }
        let k = (i * g1 + (i + 1.0) * g2) / g;
        o += (A(q + d * k) + A(q - d * k)) * g; w += 2.0 * g;
    }
    return o / w;
}

@fragment fn show(@builtin(position) p: vec4f) -> @location(0) vec4f { let c = A(at(p)); return vec4f(clamp(c.rgb, vec3f(0.0), vec3f(1.0)) , 1.0); }
@fragment fn show_clear(@builtin(position) p: vec4f) -> @location(0) vec4f { let c = A(at(p)); return vec4f(clamp(bare(c), vec3f(0.0), vec3f(1.0)), clamp(c.a, 0.0, 1.0)); }
// A little noise, less than one step, hides the steps in skies and shadows.
fn grain(p: vec2f) -> f32 { return (hash(p + u.time * 61.0) - 0.5) / 255.0; }
@fragment fn luma_out(@builtin(position) p: vec4f) -> @location(0) vec4f { let c = clamp(A(at(p)).rgb, vec3f(0.0), vec3f(1.0)); return vec4f((16.0 + 219.0 * luma(c)) / 255.0 + grain(p.xy) * 0.9); }
@fragment fn chroma_out(@builtin(position) p: vec4f) -> @location(0) vec4f {
    let o = vec2f(0.25 / u.size.x, 0.0); let q = at(p) - o;
    let c = clamp((A(q - o).rgb + A(q + o).rgb) * 0.5, vec3f(0.0), vec3f(1.0)); let y = luma(c);
    return vec4f((128.0 + 224.0 * (c.b - y) / 1.8556) / 255.0, (128.0 + 224.0 * (c.r - y) / 1.5748) / 255.0, 0.0, 1.0);
}
