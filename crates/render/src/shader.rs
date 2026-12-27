//! Somebody's own effects, written the way Godot writes them for flat pictures (canvas_item), or the way of Shadertoy.
//! The code is turned into plain GLSL, and its uniforms into sliders.
use crate::gpu::Gpu;
use wgpu::naga;

/// One uniform: something that people can set, and that can have keys.
#[derive(Clone, Debug, PartialEq)]
pub struct Knob { pub name: String, pub kind: Kind, pub min: f32, pub max: f32, pub def: Vec<f32>, /// Its first number among all.
    pub at: usize }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Num, Whole, Switch, Color, /// Two to four numbers.
    Many }
/// So many numbers fit.
pub const ROOM: usize = 16;

/// Takes out comments, but keeps the lines, so that an error names the right one.
fn bare(code: &str) -> String {
    let (mut o, mut c) = (String::with_capacity(code.len()), code.chars().peekable());
    while let Some(x) = c.next() {
        match (x, c.peek()) {
            ('/', Some('/')) => { for y in c.by_ref() { if y == '\n' { o.push('\n'); break; } } }
            ('/', Some('*')) => { c.next(); let mut was = ' '; for y in c.by_ref() { if y == '\n' { o.push('\n'); } if was == '*' && y == '/' { break; } was = y; } o.push(' '); }
            _ => o.push(x),
        }
    }
    o
}
fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' }
/// Every statement that starts with this word is handed over and replaced; its lines stay.
fn take(code: &str, start: &str, f: &mut dyn FnMut(&str) -> String) -> String {
    let (mut o, mut rest) = (String::new(), code);
    while let Some(i) = rest.find(start) {
        let ok = !rest[..i].chars().next_back().is_some_and(word) && !rest[i + start.len()..].chars().next().is_some_and(word);
        let end = rest[i..].find(';').map(|e| i + e + 1);
        if !ok || end.is_none() { o.push_str(&rest[..i + start.len()]); rest = &rest[i + start.len()..]; continue; }
        o.push_str(&rest[..i]);
        let s = &rest[i..end.unwrap()];
        o.push_str(&f(s));
        o.extend(s.chars().filter(|c| *c == '\n'));
        rest = &rest[end.unwrap()..];
    }
    o + rest
}
fn numbers(s: &str) -> Vec<f32> { s.split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | 'e' | '+'))).filter_map(|n| n.parse().ok()).collect() }
/// "strength_of_glow" as people write it.
fn nice(s: &str) -> String { let s = s.replace('_', " "); let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }

struct Read { body: String, knobs: Vec<Knob>, head: String }
fn read(code: &str) -> Result<Read, String> {
    let mut s = bare(code);
    for w in ["shader_type", "render_mode", "group_uniforms", "stencil_mode"] { s = take(&s, w, &mut |_| String::new()); }
    for w in ["lowp", "mediump", "highp", "flat", "smooth"] { s = swap(&s, w, ""); }
    if has(&s, "varying") { return Err("“varying” needs a vertex function, and a film has no corners to move".into()); }
    let (mut knobs, mut head, mut at) = (vec![], String::new(), 0usize);
    let (mut looks, mut noises): (Vec<String>, Vec<String>) = (vec!["TEXTURE".into(), "SCREEN_TEXTURE".into(), "iChannel0".into()], vec!["iChannel1".into(), "iChannel2".into(), "iChannel3".into()]);
    s = take(&swap(&swap(&s, "instance", ""), "global", ""), "uniform", &mut |u| {
        let u = u.trim_start_matches("uniform").trim_end_matches(';');
        let (left, def) = u.split_once('=').map_or((u, ""), |(a, b)| (a, b));
        let (left, hint) = left.split_once(':').map_or((left, ""), |(a, b)| (a, b));
        // The value may stand before or after the hint.
        let mut w = left.split_whitespace();
        let (Some(kind), Some(name)) = (w.next(), w.next()) else { return String::new() };
        if kind.starts_with("sampler") { if hint.contains("screen_texture") || name.to_lowercase().contains("screen") { looks.push(name.into()); } else { noises.push(name.into()); } return String::new(); }
        let n = match kind { "float" | "int" | "uint" | "bool" => 1, "vec2" | "ivec2" => 2, "vec3" => 3, "vec4" => 4, _ => return format!("{kind} {name};") };
        let mut d = if kind == "bool" { vec![def.contains("true") as u8 as f32] } else { numbers(def.split_once('(').map_or(def, |x| x.1)) };
        if d.len() == 1 { d = vec![d[0]; n]; }
        d.resize(n, 0.0);
        let range = hint.find("hint_range").map(|i| numbers(&hint[i..])).filter(|r| r.len() >= 2);
        let color = hint.contains("color") && n >= 3;
        let (min, max) = range.map_or_else(|| { let m = d.iter().fold(0f32, |a, b| a.max(b.abs())); if color { (0.0, 1.0) } else { (if d.iter().any(|d| *d < 0.0) { -m * 4.0 } else { 0.0 }, if m == 0.0 { 1.0 } else { m * 4.0 }) } }, |r| (r[0], r[1]));
        let t = if at + n > ROOM { d.iter().map(|d| format!("{d:?}")).collect::<Vec<_>>() } else { (at..at + n).map(|i| format!("u.p[{}][{}]", i / 4, i % 4)).collect() };
        let v = match kind { "float" => t[0].clone(), "int" => format!("int(round({}))", t[0]), "uint" => format!("uint(round({}))", t[0]), "bool" => format!("({} > 0.5)", t[0]), k => format!("{k}({})", if k == "ivec2" { t.iter().map(|x| format!("int({x})")).collect::<Vec<_>>().join(", ") } else { t.join(", ") }) };
        // A value and not a variable, since numbers from outside can't start a variable everywhere.
        head += &format!("#define {name} {v}\n");
        if at + n <= ROOM {
            knobs.push(Knob { name: nice(name), kind: match kind { "bool" => Kind::Switch, "int" | "uint" => Kind::Whole, "float" => Kind::Num, _ if color && n == 3 || color => Kind::Color, _ => Kind::Many }, min, max, def: d, at });
            at += n;
        }
        String::new()
    });
    for l in &looks { s = samples(&s, l, "_look"); }
    for l in &noises { s = samples(&s, l, "_noise"); }
    Ok(Read { body: s, knobs, head })
}
fn has(s: &str, w: &str) -> bool { let mut r = s; while let Some(i) = r.find(w) { if !r[..i].chars().next_back().is_some_and(word) && !r[i + w.len()..].chars().next().is_some_and(word) { return true; } r = &r[i + w.len()..]; } false }
fn swap(s: &str, w: &str, by: &str) -> String {
    let (mut o, mut r) = (String::new(), s);
    while let Some(i) = r.find(w) { let ok = !r[..i].chars().next_back().is_some_and(word) && !r[i + w.len()..].chars().next().is_some_and(word); o.push_str(&r[..i]); o.push_str(if ok { by } else { w }); r = &r[i + w.len()..]; }
    o + r
}
/// texture(NAME, uv) and its relatives become a call of ours.
fn samples(s: &str, name: &str, to: &str) -> String {
    let mut s = s.to_string();
    for f in ["texture", "textureLod", "texture2D"] {
        let mut from = 0;
        while let Some(i) = s[from..].find(f).map(|i| i + from) {
            let after = &s[i + f.len()..];
            let open = after.trim_start();
            let ok = !s[..i].chars().next_back().is_some_and(word) && open.starts_with('(') && { let a = open[1..].trim_start(); a.starts_with(name) && !a[name.len()..].chars().next().is_some_and(word) };
            if !ok { from = i + f.len(); continue; }
            let comma = i + s[i..].find(',').unwrap_or(0);
            s.replace_range(i..comma + 1, &format!("{to}("));
            from = i + to.len();
        }
    }
    s
}
/// The sliders of a program, in the order of its numbers.
pub fn knobs(code: &str) -> Vec<Knob> { read(code).map(|r| r.knobs).unwrap_or_default() }

const HEAD: &str = r#"#version 450
layout(set = 0, binding = 0) uniform Ublock { vec2 size; float time; float seed; float scale; float k; float mode; float aspect; vec4 p[4]; } u;
layout(set = 0, binding = 1) uniform sampler _lin;
layout(set = 0, binding = 4) uniform texture2D _a;
layout(location = 0) out vec4 _out;
#define TIME u.time
#define iTime u.time
#define iResolution vec3(u.size, 1.0)
#define iMouse vec4(0.0)
#define iFrame int(u.time * 60.0)
#define PI 3.14159265
#define TAU 6.28318531
#define E 2.71828183
#define UV _uv
#define SCREEN_UV _uv
#define FRAGCOORD vec4(_uv * u.size, 0.0, 1.0)
#define TEXTURE_PIXEL_SIZE (1.0 / u.size)
#define SCREEN_PIXEL_SIZE (1.0 / u.size)
#define MODULATE vec4(1.0)
vec2 _uv;
vec4 COLOR;
vec4 _look(vec2 q) { vec4 c = textureLod(sampler2D(_a, _lin), _FLIP(q), 0.0); return vec4(c.rgb / max(c.a, 0.0001), c.a); }
vec4 _look(vec2 q, float l) { return _look(q); }
float _hash(vec2 p) { vec3 q = fract(vec3(p.x, p.y, p.x) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float _soft(vec2 p) { p = mod(p, 256.0); vec2 i = floor(p); vec2 f = fract(p); vec2 w = f * f * (3.0 - 2.0 * f); return mix(mix(_hash(i), _hash(i + vec2(1.0, 0.0)), w.x), mix(_hash(i + vec2(0.0, 1.0)), _hash(i + vec2(1.0, 1.0)), w.x), w.y); }
vec4 _noise(vec2 q) { q *= 8.0; return vec4(_soft(q) * 0.55 + _soft(q * 2.0 + 5.0) * 0.3 + _soft(q * 4.0 + 9.0) * 0.15, _soft(q + 31.0), _soft(q + 67.0), 1.0); }
vec4 _noise(vec2 q, float l) { return _noise(q); }
"#;
/// Plain GLSL, and how many lines stand before the person's own first line.
fn glsl(code: &str) -> Result<(String, usize), String> {
    let r = read(code)?;
    let toy = has(&r.body, "mainImage");
    if !toy && !has(&r.body, "fragment") { return Err("There is no “void fragment()” in it".into()); }
    // Shadertoy counts from the lower left.
    let head = HEAD.replace("_FLIP(q)", if toy { "vec2(q.x, 1.0 - q.y)" } else { "q" }) + &r.head;
    let tail = if toy { "\nvoid main() { _uv = gl_FragCoord.xy / u.size; vec4 c = vec4(0.0); mainImage(c, vec2(gl_FragCoord.x, u.size.y - gl_FragCoord.y)); float k = texture(sampler2D(_a, _lin), _uv).a; _out = vec4(c.rgb * k, k); }\n" }
        else { "\nvoid main() { _uv = gl_FragCoord.xy / u.size; COLOR = _look(_uv); fragment(); COLOR.a = clamp(COLOR.a, 0.0, 1.0); _out = vec4(COLOR.rgb * COLOR.a, COLOR.a); }\n" };
    Ok((head.clone() + &r.body + tail, head.lines().count()))
}
/// Compiles it, or says in one line what is wrong and where.
pub fn check(code: &str) -> Result<naga::Module, String> {
    let (s, before) = glsl(code)?;
    let at = |span: naga::Span| { let l = span.location(&s).line_number as usize; if l > before && l <= before + code.lines().count() { format!("Line {}: ", l - before) } else { String::new() } };
    let m = naga::front::glsl::Frontend::default().parse(&naga::front::glsl::Options::from(naga::ShaderStage::Fragment), &s).map_err(|e| e.errors.first().map_or("It can't be read".into(), |e| at(e.meta) + &e.kind.to_string()))?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&m).map_err(|e| { let span = e.spans().next().map(|s| s.0); let mut t = e.to_string(); let mut x: &dyn std::error::Error = e.as_inner(); while let Some(n) = x.source() { x = n; t = n.to_string(); } span.map_or(String::new(), at) + &t })?;
    Ok(m)
}
pub fn build(g: &Gpu, l: &wgpu::PipelineLayout, base: &str, code: &str) -> Result<wgpu::RenderPipeline, String> {
    let m = check(code)?;
    let corners = g.shader("own corners", &[base]);
    let f = g.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("own"), source: wgpu::ShaderSource::Naga(std::borrow::Cow::Owned(m)) });
    Ok(g.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor { label: Some("own"), layout: Some(l), vertex: wgpu::VertexState { module: &corners, entry_point: Some("whole"), compilation_options: Default::default(), buffers: &[] }, primitive: Default::default(), depth_stencil: None, multisample: Default::default(), fragment: Some(wgpu::FragmentState { module: &f, entry_point: Some("main"), compilation_options: Default::default(), targets: &[Some(crate::gpu::CANVAS.into())] }), multiview_mask: None, cache: None }))
}
#[cfg(test)]
mod tests {
    use super::*;
    use outtake_core::fx::{OWN as FIRST, OWN_SET};
    #[test]
    fn godot_shaders_are_understood() {
        check(FIRST).unwrap();
        let k = knobs(FIRST);
        assert_eq!(k.iter().flat_map(|k| k.def.clone()).collect::<Vec<_>>(), OWN_SET);
        assert_eq!((k.len(), k[0].name.as_str(), k[0].max, k[0].def[0], k[1].kind, k[1].at), (2, "Strength", 1.0, 0.4, Kind::Color, 1));
        // From the Godot manual and the kind of thing that people share.
        for s in ["shader_type canvas_item;\nrender_mode unshaded;\nuniform sampler2D screen_texture : hint_screen_texture, repeat_disable, filter_nearest;\nuniform int amount : hint_range(1, 64) = 8;\nuniform bool on = true;\nvoid fragment() {\n vec2 g = floor(SCREEN_UV / SCREEN_PIXEL_SIZE / float(amount)) * float(amount) * SCREEN_PIXEL_SIZE;\n if (on) { COLOR = texture(screen_texture, g); }\n}",
            "shader_type canvas_item;\nuniform sampler2D noise_tex : repeat_enable;\nuniform float cut : hint_range(0,1) = 0.5;\nuniform vec4 edge : hint_color = vec4(1.0, 0.5, 0.0, 1.0);\nfloat lum(vec3 c) { return dot(c, vec3(0.3, 0.6, 0.1)); }\nvoid fragment() {\n float n = texture(noise_tex, UV + vec2(TIME * 0.1, 0.0)).r;\n vec4 t = texture(TEXTURE, UV);\n t.a *= step(cut, n);\n t.rgb = mix(t.rgb, edge.rgb, smoothstep(cut + 0.05, cut, n)) + lum(t.rgb) * 0.0;\n COLOR = t;\n}",
            "void mainImage(out vec4 fragColor, in vec2 fragCoord) { vec2 uv = fragCoord / iResolution.xy; fragColor = vec4(texture(iChannel0, uv).rgb * (0.5 + 0.5 * cos(iTime + uv.xyx)), 1.0); }"] { check(s).unwrap_or_else(|e| panic!("{e}\n{s}\n{}", glsl(s).unwrap().0)); }
    }
    #[test]
    fn mistakes_name_their_line() {
        let e = check("shader_type canvas_item;\nvoid fragment() {\n\tCOLOR = nothing;\n}").unwrap_err();
        assert!(e.starts_with("Line 3"), "{e}");
        assert!(check("shader_type canvas_item;").is_err());
        assert!(check("void fragment() { COLOR = vec4(1.0) }").is_err());
    }
}
