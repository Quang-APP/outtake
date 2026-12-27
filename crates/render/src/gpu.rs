//! The graphics card: short ways to make what the renderer needs on it.
use outtake_core::diary;
use std::sync::Arc;
use wgpu::TextureFormat as F;

pub struct Gpu { /// The card was reset, for example by its driver: nothing can be drawn with it any more.
    pub gone: Arc<std::sync::atomic::AtomicBool>, pub device: wgpu::Device, pub queue: wgpu::Queue, pub nearest: wgpu::Sampler, pub linear: wgpu::Sampler, pub mirror: wgpu::Sampler, /// Sixteen bits a colour can be read as they come.
    pub deep: bool, pub name: String, pub soft: bool }
/// What pictures are laid over each other in: enough room for light above white and no steps in the dark.
pub const CANVAS: F = F::Rgba16Float;

pub fn features(a: &wgpu::Adapter) -> wgpu::Features { a.features() & wgpu::Features::TEXTURE_FORMAT_16BIT_NORM }
pub fn limits(a: &wgpu::Adapter) -> wgpu::Limits { let have = a.limits(); wgpu::Limits { max_texture_dimension_2d: have.max_texture_dimension_2d.min(16384), max_buffer_size: have.max_buffer_size.min(1 << 30), ..wgpu::Limits::default() } }
pub fn describe(a: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    wgpu::DeviceDescriptor { label: None, required_features: features(a), required_limits: limits(a), memory_hints: wgpu::MemoryHints::Manual { suballocated_device_memory_block_size: (1 << 20)..(32 << 20) }, ..Default::default() }
}
impl Gpu {
    pub fn on(device: wgpu::Device, queue: wgpu::Queue, info: &wgpu::AdapterInfo) -> Arc<Gpu> {
        use wgpu::{AddressMode::*, FilterMode::*};
        let gone = Arc::new(std::sync::atomic::AtomicBool::new(false));
        diary::fact("Graphics", format!("{} ({:?}, {} {})", info.name, info.backend, info.driver, info.driver_info));
        device.on_uncaptured_error(Arc::new(|e| diary::fault(&format!("graphics: {}", e.to_string().chars().take(900).collect::<String>()))));
        let g = gone.clone();
        device.set_device_lost_callback(move |why, s| if !matches!(why, wgpu::DeviceLostReason::Destroyed) { g.store(true, std::sync::atomic::Ordering::Relaxed); diary::fault(&format!("the graphics card went away: {s}")); });
        let sampler = |f, a| device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: f, min_filter: f, address_mode_u: a, address_mode_v: a, ..Default::default() });
        Arc::new(Gpu { gone, nearest: sampler(Nearest, ClampToEdge), linear: sampler(Linear, ClampToEdge), mirror: sampler(Linear, MirrorRepeat), deep: device.features().contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM), name: info.name.clone(), soft: info.device_type == wgpu::DeviceType::Cpu, device, queue })
    }
    /// Without a window: for writing films, for tests and tools.
    pub fn alone() -> Result<Arc<Gpu>, String> {
        let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
        d.backends = if cfg!(windows) { wgpu::Backends::DX12 | wgpu::Backends::VULKAN } else { wgpu::Backends::VULKAN };
        d.flags = if cfg!(debug_assertions) || std::env::var_os("OUTTAKE_VALIDATE").is_some() { wgpu::InstanceFlags::VALIDATION } else { wgpu::InstanceFlags::empty() };
        let i = wgpu::Instance::new(d);
        let pick = |soft| pollster::block_on(i.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, force_fallback_adapter: soft, compatible_surface: None, ..Default::default() }));
        let a = pick(false).or_else(|_| pick(true)).map_err(|e| e.to_string())?;
        let (device, queue) = pollster::block_on(a.request_device(&describe(&a))).map_err(|e| e.to_string())?;
        Ok(Gpu::on(device, queue, &a.get_info()))
    }
    pub fn texture(&self, w: u32, h: u32, format: F, usage: wgpu::TextureUsages) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[] })
    }
    pub fn fill(&self, t: &wgpu::Texture, data: &[u8], stride: u32) { self.fill_part(t, 0, 0, t.width(), t.height(), data, stride) }
    #[allow(clippy::too_many_arguments)]
    pub fn fill_part(&self, t: &wgpu::Texture, x: u32, y: u32, w: u32, h: u32, data: &[u8], stride: u32) {
        self.queue.write_texture(wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d { x, y, z: 0 }, aspect: wgpu::TextureAspect::All }, data, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None }, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
    }
    pub fn uniform<T: bytemuck::Pod>(&self, v: &T) -> wgpu::Buffer { use wgpu::util::DeviceExt; self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::bytes_of(v), usage: wgpu::BufferUsages::UNIFORM }) }
    pub fn shader(&self, name: &str, parts: &[&str]) -> wgpu::ShaderModule { self.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(name), source: wgpu::ShaderSource::Wgsl(parts.concat().into()) }) }
    pub fn group(&self, layout: &wgpu::BindGroupLayout, res: &[wgpu::BindingResource<'_>]) -> wgpu::BindGroup {
        let entries: Vec<_> = res.iter().enumerate().map(|(i, r)| wgpu::BindGroupEntry { binding: i as u32, resource: r.clone() }).collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
    }
    /// One triangle over everything, coloured by `fs`.
    pub fn pass(&self, layout: &wgpu::PipelineLayout, m: &wgpu::ShaderModule, fs: &str, format: F, blend: Option<wgpu::BlendState>) -> wgpu::RenderPipeline { self.pipeline(layout, m, "whole", fs, &[], format, blend) }
    #[allow(clippy::too_many_arguments)]
    pub fn pipeline(&self, layout: &wgpu::PipelineLayout, m: &wgpu::ShaderModule, vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout<'_>>], format: F, blend: Option<wgpu::BlendState>) -> wgpu::RenderPipeline {
        self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fs), layout: Some(layout),
            vertex: wgpu::VertexState { module: m, entry_point: Some(vs), buffers, compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState { module: m, entry_point: Some(fs), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })], compilation_options: Default::default() }),
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview_mask: None, cache: None,
        })
    }
    /// Reads a whole texture back and waits for it. For tests, stills and thumbnails.
    pub fn read(&self, t: &wgpu::Texture) -> Vec<u8> {
        let bpp = t.format().block_copy_size(None).unwrap();
        let row = t.width() * bpp;
        let pad = row.next_multiple_of(256);
        let b = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (pad * t.height()) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut e = self.device.create_command_encoder(&Default::default());
        e.copy_texture_to_buffer(t.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &b, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pad), rows_per_image: None } }, t.size());
        self.queue.submit([e.finish()]);
        b.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let m = b.slice(..).get_mapped_range().unwrap();
        m.chunks(pad as usize).flat_map(|r| &r[..row as usize]).copied().collect()
    }
}
