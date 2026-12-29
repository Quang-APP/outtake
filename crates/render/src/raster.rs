//! Shapes and drawings made of lines, drawn on the processor once and kept until they change.
use outtake_core::{Figure, Shape};
use tiny_skia as sk;

pub struct Image { pub w: u32, pub h: u32, /// Colours multiplied by how solid they are.
    pub data: Vec<u8>, /// How large it is meant to be shown, in pixels of the canvas. The picture may be larger for its edges.
    pub shown: (f32, f32) }

pub fn path(f: Figure, w: f32, h: f32, round: f32) -> Option<sk::Path> {
    let mut b = sk::PathBuilder::new();
    let ring = |b: &mut sk::PathBuilder, pts: &[(f32, f32)]| { for (i, p) in pts.iter().enumerate() { if i == 0 { b.move_to(p.0, p.1) } else { b.line_to(p.0, p.1) } } b.close(); };
    let rounded = |b: &mut sk::PathBuilder, x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        let r = r.min((x1 - x0) * 0.5).min((y1 - y0) * 0.5); let k = r * 0.4477;
        b.move_to(x0 + r, y0); b.line_to(x1 - r, y0); b.cubic_to(x1 - k, y0, x1, y0 + k, x1, y0 + r); b.line_to(x1, y1 - r); b.cubic_to(x1, y1 - k, x1 - k, y1, x1 - r, y1); b.line_to(x0 + r, y1); b.cubic_to(x0 + k, y1, x0, y1 - k, x0, y1 - r); b.line_to(x0, y0 + r); b.cubic_to(x0, y0 + k, x0 + k, y0, x0 + r, y0); b.close();
    };
    match f {
        Figure::Box => rounded(&mut b, 0.0, 0.0, w, h, round * w.min(h) * 0.5),
        Figure::Oval | Figure::Ring => b.push_oval(sk::Rect::from_xywh(0.0, 0.0, w, h)?),
        Figure::Line => rounded(&mut b, 0.0, 0.0, w, h, h * 0.5),
        Figure::Triangle => ring(&mut b, &[(w * 0.5, 0.0), (w, h), (0.0, h)]),
        Figure::Star | Figure::Burst => {
            let (n, k) = if f == Figure::Star { (5, 0.42) } else { (12, 0.74) };
            let pts: Vec<_> = (0..n * 2).map(|i| { let a = i as f32 / n as f32 * std::f32::consts::PI - std::f32::consts::FRAC_PI_2; let r = if i % 2 == 0 { if f == Figure::Burst { 1.0 - 0.13 * ((i * 7 % 5) as f32 / 4.0) } else { 1.0 } } else { k }; (w * 0.5 * (1.0 + a.cos() * r), h * 0.5 * (1.0 + a.sin() * r)) }).collect();
            ring(&mut b, &pts);
        }
        Figure::Heart => { let q = |x: f32, y: f32| (x * w, y * h); let (a, c, d) = (q(0.5, 0.28), q(0.0, 0.3), q(0.5, 1.0)); b.move_to(a.0, a.1); let (p, r) = (q(0.42, -0.06), q(0.0, -0.06)); b.cubic_to(p.0, p.1, r.0, r.1, c.0, c.1); let (p, r) = (q(0.0, 0.6), q(0.34, 0.8)); b.cubic_to(p.0, p.1, r.0, r.1, d.0, d.1); let (p, r, e) = (q(0.66, 0.8), q(1.0, 0.6), q(1.0, 0.3)); b.cubic_to(p.0, p.1, r.0, r.1, e.0, e.1); let (p, r) = (q(1.0, -0.06), q(0.58, -0.06)); b.cubic_to(p.0, p.1, r.0, r.1, a.0, a.1); b.close(); }
        Figure::Arrow => { let (s, k) = (h * 0.21, (w - h * 0.62).max(w * 0.35)); ring(&mut b, &[(0.0, h * 0.5 - s), (k, h * 0.5 - s), (k, 0.0), (w, h * 0.5), (k, h), (k, h * 0.5 + s), (0.0, h * 0.5 + s)]); }
        Figure::Bubble => { let e = h * 0.8; rounded(&mut b, 0.0, 0.0, w, e, round.max(0.05) * w.min(e) * 0.5 + 0.5); b.move_to(w * 0.2, e - 1.0); b.line_to(w * 0.17, h); b.line_to(w * 0.36, e - 1.0); b.close(); }
    }
    b.finish()
}
fn color(c: [f32; 4]) -> sk::Color { sk::Color::from_rgba(c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0), c[3].clamp(0.0, 1.0)).unwrap() }
/// `px` is the height of the canvas.
pub fn shape(s: &Shape, w: f32, h: f32, px: f32) -> Option<Image> {
    let (w, h) = ((w * px).max(1.0), (h * px).max(1.0));
    // Never larger than any card can hold.
    let k = (4096.0 / w.max(h)).min(1.0);
    let edge = s.edge * px;
    let pad = (edge * 0.5 + 2.0).ceil();
    let (iw, ih) = (((w + pad * 2.0) * k).ceil() as u32, ((h + pad * 2.0) * k).ceil() as u32);
    let mut m = sk::Pixmap::new(iw, ih)?;
    let p = path(s.figure, w, h, s.round)?;
    let t = sk::Transform::from_translate(pad, pad).post_scale(k, k);
    let mut paint = sk::Paint { anti_alias: true, ..Default::default() };
    if s.figure != Figure::Ring && s.fill[3] > 0.0 {
        match s.fill2 { Some(c) => if let Some(g) = sk::LinearGradient::new(sk::Point::from_xy(0.0, 0.0), sk::Point::from_xy(0.0, h), vec![sk::GradientStop::new(0.0, color(s.fill)), sk::GradientStop::new(1.0, color(c))], sk::SpreadMode::Pad, sk::Transform::identity()) { paint.shader = g }, None => paint.set_color(color(s.fill)) }
        if edge > 0.0 { let mut e = sk::Paint { anti_alias: true, ..Default::default() }; e.set_color(color(s.edge_color)); m.stroke_path(&p, &e, &sk::Stroke { width: edge, line_join: sk::LineJoin::Round, ..Default::default() }, t, None); }
        m.fill_path(&p, &paint, sk::FillRule::Winding, t, None);
    } else { paint.set_color(color(s.fill)); m.stroke_path(&p, &paint, &sk::Stroke { width: edge.max(1.0), line_join: sk::LineJoin::Round, ..Default::default() }, t, None); }
    Some(Image { w: iw, h: ih, data: m.take(), shown: (iw as f32 / k, ih as f32 / k) })
}
/// A free outline as a grey picture of the canvas' size, for masks.
pub fn outline(points: &[[f32; 2]], w: u32, h: u32) -> Option<Vec<u8>> {
    if points.len() < 3 { return None; }
    let mut m = sk::Mask::new(w, h)?;
    let mut b = sk::PathBuilder::new();
    let n = points.len();
    let at = |i: usize| { let p = points[i % n]; (w as f32 * 0.5 + p[0] * h as f32, h as f32 * 0.5 + p[1] * h as f32) };
    // A soft line through all points.
    b.move_to(at(0).0, at(0).1);
    for i in 0..n { let (p0, p1, p2, p3) = (at(i + n - 1), at(i), at(i + 1), at(i + 2)); b.cubic_to(p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0, p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0, p2.0, p2.1); }
    b.close();
    m.fill_path(&b.finish()?, sk::FillRule::Winding, true, sk::Transform::identity());
    Some(m.data().to_vec())
}
/// A drawing from an SVG file, `long` pixels on its longer side.
pub fn vector(data: &[u8], long: f32) -> Option<Image> {
    use resvg::{tiny_skia as rs, usvg};
    // The fonts of the computer are looked up only when a drawing has words in it.
    static FONTS: std::sync::LazyLock<usvg::FontdbResolver> = std::sync::LazyLock::new(usvg::FontdbResolver::system);
    let o = usvg::Options::default();
    let mut r = usvg::Resolvers::default();
    r.font = &*FONTS;
    if std::env::var_os("OUTTAKE_MCP_LOCAL_ONLY").is_some() { r.image_href.resolve_string = Box::new(|_, _, _| None); }
    let t = usvg::Tree::from_data(data, &o, &r).ok()?;
    let s = t.size();
    let k = long / s.width().max(s.height());
    let (w, h) = (((s.width() * k).round() as u32).clamp(1, 8192), ((s.height() * k).round() as u32).clamp(1, 8192));
    let mut m = rs::Pixmap::new(w, h)?;
    resvg::render(&t, rs::Transform::from_scale(w as f32 / s.width(), h as f32 / s.height()), &mut m.as_mut());
    Some(Image { w, h, data: m.take(), shown: (s.width(), s.height()) })
}
pub fn vector_size(data: &[u8]) -> Option<(u32, u32)> { let mut r = resvg::usvg::Resolvers::default(); if std::env::var_os("OUTTAKE_MCP_LOCAL_ONLY").is_some() { r.image_href.resolve_string = Box::new(|_, _, _| None); } let t = resvg::usvg::Tree::from_data(data, &Default::default(), &r).ok()?; Some((t.size().width().ceil() as u32, t.size().height().ceil() as u32)) }
