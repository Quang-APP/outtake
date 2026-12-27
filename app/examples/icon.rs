//! Draws the app's icon in every size:  cargo run --profile fast --example icon
fn main() {
    let d = std::fs::read("assets/icon.svg").unwrap();
    for n in [16, 24, 32, 48, 64, 128, 256, 512] {
        let i = outtake_render::raster::vector(&d, n as f32).unwrap();
        let px: Vec<u8> = i.data.chunks_exact(4).flat_map(|p| { let a = p[3].max(1) as u32; [(p[0] as u32 * 255 / a).min(255) as u8, (p[1] as u32 * 255 / a).min(255) as u8, (p[2] as u32 * 255 / a).min(255) as u8, p[3]] }).collect();
        outtake_engine::export::picture(format!("assets/icon-{n}.png").as_ref(), i.w, i.h, &px).unwrap();
    }
}
