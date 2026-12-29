//! Offline tiled GPU renderer, PNG still export, frame export and FFmpeg video
//! export. Exports use their own wgpu device and can select an explicit adapter,
//! so an offline render can run on a second GPU without disturbing the UI.

use crate::gpu::{EffectiveRender, GpuUniforms, PostUniform, SHADER_SRC};
use crate::model::{evaluate_keys, apply_evaluated, CameraPose, ScenePreset};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const TILE_FINAL: u32 = 512;

// ---------------------------------------------------------------------------
// Adapter enumeration
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct AdapterSummary {
    pub index: u32,
    pub name: String,
    pub backend: String,
    pub device_type: String,
    pub driver: String,
    pub vram_hint_mb: Option<u64>,
}

fn adapter_sort_key(info: &wgpu::AdapterInfo) -> (u8, std::cmp::Reverse<String>) {
    let rank = match info.device_type {
        wgpu::DeviceType::DiscreteGpu => 0,
        wgpu::DeviceType::IntegratedGpu => 1,
        wgpu::DeviceType::VirtualGpu => 2,
        wgpu::DeviceType::Cpu => 4,
        wgpu::DeviceType::Other => 3,
    };
    // Larger model numbers sort first inside a tier (RTX 5060 Ti before RTX 3050).
    (rank, std::cmp::Reverse(info.name.to_lowercase()))
}

/// Primary backends only (Vulkan, Metal, D3D12). The OpenGL/EGL backend is
/// excluded: export uses compute pipelines with Rgba16Float storage textures
/// that GL cannot run everywhere, and khronos-egl can panic while destroying a
/// context on a worker thread at process exit.
fn export_instance() -> wgpu::Instance {
    wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::PRIMARY,
        ..Default::default()
    })
}

fn sorted_adapters(instance: &wgpu::Instance) -> Vec<wgpu::Adapter> {
    let mut adapters = instance.enumerate_adapters(wgpu::Backends::PRIMARY);
    adapters.sort_by_key(|a| adapter_sort_key(&a.get_info()));
    adapters
}

fn backend_name(b: wgpu::Backend) -> &'static str {
    match b {
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Metal => "Metal",
        wgpu::Backend::Dx12 => "Direct3D 12",
        wgpu::Backend::Gl => "OpenGL",
        wgpu::Backend::BrowserWebGpu => "WebGPU",
        _ => "Other",
    }
}

fn device_type_name(t: wgpu::DeviceType) -> &'static str {
    match t {
        wgpu::DeviceType::DiscreteGpu => "Discrete GPU",
        wgpu::DeviceType::IntegratedGpu => "Integrated GPU",
        wgpu::DeviceType::VirtualGpu => "Virtual GPU",
        wgpu::DeviceType::Cpu => "CPU fallback",
        wgpu::DeviceType::Other => "Other",
    }
}

/// Enumerate rendering adapters using the same sort order as export selection.
pub fn list_adapters() -> Vec<AdapterSummary> {
    let instance = export_instance();
    sorted_adapters(&instance)
        .into_iter()
        .enumerate()
        .map(|(i, a)| {
            let info = a.get_info();
            let vram_hint_mb = a
                .get_info()
                .name
                .to_lowercase()
                .contains("nvidia")
                .then(|| nvidia_smi_rows().into_iter().find_map(|r| (r.0 == info.name).then_some(r.1)))
                .flatten();
            AdapterSummary {
                index: i as u32,
                name: info.name,
                backend: backend_name(info.backend).into(),
                device_type: device_type_name(info.device_type).into(),
                driver: info.driver,
                vram_hint_mb,
            }
        })
        .collect()
}

/// NVIDIA telemetry from nvidia-smi, when available: (name, total MiB, used MiB, util %).
pub fn nvidia_smi_rows() -> Vec<(String, u64)> {
    let Ok(out) = Command::new("nvidia-smi")
        .args(["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut parts = line.split(',').map(|s| s.trim());
            let name = parts.next()?.to_string();
            let total = parts.next()?.parse::<u64>().ok()?;
            Some((name, total))
        })
        .collect()
}

/// Live NVIDIA telemetry from nvidia-smi: per-GPU (name, total MiB, used MiB, util %, temp C).
pub fn nvidia_live() -> Vec<(String, u64, u64, u32, u32)> {
    let Ok(out) = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total,memory.used,utilization.gpu,temperature.gpu",
            "--format=csv,noheader,nounits",
        ])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let p: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
            if p.len() < 5 {
                return None;
            }
            Some((
                p[0].to_string(),
                p[1].parse().ok()?,
                p[2].parse().ok()?,
                p[3].parse().ok()?,
                p[4].parse().ok()?,
            ))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Export device and renderer
// ---------------------------------------------------------------------------

pub struct ExportDevice {
    pub index: u32,
    pub info: wgpu::AdapterInfo,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    instance: wgpu::Instance,
}

impl ExportDevice {
    /// Create a device for an explicit adapter index. Index 0 is the fastest
    /// discrete adapter after sorting. An out-of-range index falls back to the
    /// fastest discrete adapter and reports that in `index`.
    pub fn new(preferred_index: u32) -> Result<Self, String> {
        let instance = export_instance();
        let adapters = sorted_adapters(&instance);
        if adapters.is_empty() {
            return Err("No wgpu adapters found. Install a Vulkan driver (Linux) and retry.".into());
        }
        let mut chosen = preferred_index as usize;
        if chosen >= adapters.len() {
            chosen = 0;
        }
        // If the requested adapter is a software rasterizer but a hardware GPU
        // exists, keep the explicit choice: the user asked for that index.
        let adapter = &adapters[chosen];
        let info = adapter.get_info();
        let limits = wgpu::Limits::default().using_resolution(adapter.limits());
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("fractal-odyssey-export-device"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| format!("Could not create export device '{}': {e}", info.name))?;
        Ok(Self {
            index: chosen as u32,
            info,
            device,
            queue,
            instance,
        })
    }

    pub fn name(&self) -> String {
        format!("{} ({})", self.info.name, backend_name(self.info.backend))
    }

    pub fn _keep_instance(&self) -> &wgpu::Instance {
        &self.instance
    }
}

struct ExportTargets {
    size: [u32; 2],
    accum_views: [wgpu::TextureView; 2],
    compute_bgs: [wgpu::BindGroup; 2],
    output_texture: wgpu::Texture,
    output_view: wgpu::TextureView,
    readback: wgpu::Buffer,
    readback_padded_row: u32,
}

pub struct ExportRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    compute_pipeline: wgpu::ComputePipeline,
    post_pipeline: wgpu::ComputePipeline,
    compute_layout: wgpu::BindGroupLayout,
    post_layout: wgpu::BindGroupLayout,
    empty_bg: wgpu::BindGroup,
    compute_uniform: wgpu::Buffer,
    post_uniform: wgpu::Buffer,
    targets: Option<ExportTargets>,
}

impl ExportRenderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fo-export-shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER_SRC.into()),
        });
        let compute_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fo-export-compute-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });
        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fo-export-post-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });
        let empty_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fo-export-empty-layout"),
            entries: &[],
        });
        let empty_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fo-export-empty-bg"),
            layout: &empty_layout,
            entries: &[],
        });
        let compute_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fo-export-compute-pl"),
            bind_group_layouts: &[&compute_layout],
            push_constant_ranges: &[],
        });
        let post_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fo-export-post-pl"),
            bind_group_layouts: &[&empty_layout, &post_layout],
            push_constant_ranges: &[],
        });
        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("fo-export-compute-pipeline"),
            layout: Some(&compute_pl),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let post_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("fo-export-post-pipeline"),
            layout: Some(&post_pl),
            module: &shader,
            entry_point: Some("cs_post"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let compute_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fo-export-compute-uniform"),
            size: std::mem::size_of::<GpuUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let post_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fo-export-post-uniform"),
            size: std::mem::size_of::<PostUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            device: device.clone(),
            queue: queue.clone(),
            compute_pipeline,
            post_pipeline,
            compute_layout,
            post_layout,
            empty_bg,
            compute_uniform,
            post_uniform,
            targets: None,
        }
    }

    fn ensure_targets(&mut self, size: [u32; 2]) -> Result<(), String> {
        if let Some(t) = &self.targets {
            if t.size == size {
                return Ok(());
            }
        }
        let max_dim = self.device.limits().max_texture_dimension_2d;
        if size[0] > max_dim || size[1] > max_dim {
            return Err(format!(
                "Export tile {}×{} exceeds this GPU's texture limit of {max_dim}px. Reduce supersampling or resolution.",
                size[0], size[1]
            ));
        }
        let make_accum = |label: &str| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let accum_textures = [make_accum("fo-export-accum-a"), make_accum("fo-export-accum-b")];
        let accum_views = [
            accum_textures[0].create_view(&wgpu::TextureViewDescriptor::default()),
            accum_textures[1].create_view(&wgpu::TextureViewDescriptor::default()),
        ];
        let compute_bgs = [0usize, 1].map(|i| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fo-export-compute-bg"),
                layout: &self.compute_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.compute_uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&accum_views[1 - i]) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&accum_views[i]) },
                ],
            })
        });
        let output_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fo-export-output"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let output_view = output_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let readback_padded_row = (size[0] * 4).div_ceil(256) * 256;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fo-export-readback"),
            size: (readback_padded_row as u64) * (size[1] as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        self.targets = Some(ExportTargets {
            size,
            accum_views,
            compute_bgs,
            output_texture,
            output_view,
            readback,
            readback_padded_row,
        });
        Ok(())
    }
}

impl ExportRenderer {
    /// Render one tile into an RGBA8 image buffer.
    fn render_tile(
        &mut self,
        scene: &ScenePreset,
        effective: &EffectiveRender,
        pose: &CameraPose,
        time: f32,
        target_final: [u32; 2],
        tile_final: [u32; 2],
        tile_origin_final: [u32; 2],
        samples: u32,
        supersample: u32,
        control: &ExportControl,
    ) -> Result<image::RgbaImage, String> {
        let ss = supersample.clamp(1, 3);
        let rw = tile_final[0] * ss;
        let rh = tile_final[1] * ss;
        self.ensure_targets([rw, rh])?;
        let samples = samples.clamp(1, 128);
        let mut prev_is_one = false;
        for s in 0..samples {
            if control.is_cancelled() {
                return Err("Cancelled".into());
            }
            control.wait_if_paused();
            let u = GpuUniforms::build(
                scene,
                effective,
                pose,
                [rw, rh],
                [tile_origin_final[0] * ss, tile_origin_final[1] * ss],
                [target_final[0] * ss, target_final[1] * ss],
                s,
                samples,
                time,
            );
            self.queue.write_buffer(&self.compute_uniform, 0, bytemuck::bytes_of(&u));
            let bg_index = if prev_is_one { 1 } else { 0 };
            let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fo-export-accum-encoder"),
            });
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("fo-export-accum-pass"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&self.compute_pipeline);
                pass.set_bind_group(0, &self.targets.as_ref().unwrap().compute_bgs[bg_index], &[]);
                pass.dispatch_workgroups(rw.div_ceil(8), rh.div_ceil(8), 1);
            }
            self.queue.submit(Some(enc.finish()));
            prev_is_one = !prev_is_one;
        }
        // The last sample was written into the target selected by prev_is_one.
        let result_index = if prev_is_one { 0 } else { 1 };
        // Post-process pass: always read accum slot 0. Rebuild a post bind group
        // if the result landed in slot 1.
        let post_bg = if result_index == 0 {
            // Safe: the bind group holds refs to the same resources.
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fo-export-post-bg-live"),
                layout: &self.post_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.post_uniform.as_entire_binding() },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.targets.as_ref().unwrap().accum_views[0]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&self.targets.as_ref().unwrap().output_view),
                    },
                ],
            })
        } else {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fo-export-post-bg-alt"),
                layout: &self.post_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.post_uniform.as_entire_binding() },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.targets.as_ref().unwrap().accum_views[1]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&self.targets.as_ref().unwrap().output_view),
                    },
                ],
            })
        };
        let post = PostUniform::build(scene, effective, [rw as f32, rh as f32, 0.0, 0.0], [rw, rh], time, pose);
        self.queue.write_buffer(&self.post_uniform, 0, bytemuck::bytes_of(&post));
        let targets = self.targets.as_ref().unwrap();
        let padded = targets.readback_padded_row;
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("fo-export-post-encoder"),
        });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("fo-export-post-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.post_pipeline);
            pass.set_bind_group(0, &self.empty_bg, &[]);
            pass.set_bind_group(1, &post_bg, &[]);
            pass.dispatch_workgroups(rw.div_ceil(8), rh.div_ceil(8), 1);
        }
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &targets.output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &targets.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(rh),
                },
            },
            wgpu::Extent3d { width: rw, height: rh, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));

        let slice = targets.readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::Maintain::Wait);
        match rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(format!("GPU readback failed: {e}")),
            Err(e) => return Err(format!("GPU readback channel closed: {e}")),
        }
        let out = {
            let data = slice.get_mapped_range();
            let mut img = image::RgbaImage::new(tile_final[0], tile_final[1]);
            for fy in 0..tile_final[1] {
                for fx in 0..tile_final[0] {
                    let mut sums = [0u32; 4];
                    for sy in 0..ss {
                        for sx in 0..ss {
                            let px = fx * ss + sx;
                            let py = fy * ss + sy;
                            let off = (py * padded + px * 4) as usize;
                            let p = &data[off..off + 4];
                            sums[0] += p[0] as u32;
                            sums[1] += p[1] as u32;
                            sums[2] += p[2] as u32;
                            sums[3] += p[3] as u32;
                        }
                    }
                    let n = ss * ss;
                    img.put_pixel(
                        fx,
                        fy,
                        image::Rgba([
                            ((sums[0] + n / 2) / n) as u8,
                            ((sums[1] + n / 2) / n) as u8,
                            ((sums[2] + n / 2) / n) as u8,
                            255,
                        ]),
                    );
                }
            }
            img
        };
        self.targets.as_ref().unwrap().readback.unmap();
        Ok(out)
    }

    /// Render a full image by tiling in final-pixel space. `report` receives a
    /// fraction in 0..1 and the current tile label.
    #[allow(clippy::too_many_arguments)]
    pub fn render_image(
        &mut self,
        scene: &ScenePreset,
        effective: &EffectiveRender,
        pose: &CameraPose,
        time: f32,
        width: u32,
        height: u32,
        samples: u32,
        supersample: u32,
        control: &ExportControl,
        report: &mut dyn FnMut(f32, &str),
    ) -> Result<image::RgbaImage, String> {
        let width = width.clamp(16, 8192);
        let height = height.clamp(16, 8192);
        let ss = supersample.clamp(1, 3);
        let tile_size = TILE_FINAL;
        let tiles_x = width.div_ceil(tile_size);
        let tiles_y = height.div_ceil(tile_size);
        let total_tiles = tiles_x * tiles_y;
        let mut out = image::RgbaImage::new(width, height);
        let mut done_tiles = 0u32;
        for ty in 0..tiles_y {
            for tx in 0..tiles_x {
                if control.is_cancelled() {
                    return Err("Cancelled".into());
                }
                let x0 = tx * tile_size;
                let y0 = ty * tile_size;
                let tw = (width - x0).min(tile_size);
                let th = (height - y0).min(tile_size);
                let tile = self.render_tile(
                    scene,
                    effective,
                    pose,
                    time,
                    [width, height],
                    [tw, th],
                    [x0, y0],
                    samples,
                    ss,
                    control,
                )?;
                image::imageops::replace(&mut out, &tile, x0 as i64, y0 as i64);
                done_tiles += 1;
                let frac = done_tiles as f32 / total_tiles as f32;
                report(frac, &format!("Tile {done_tiles}/{total_tiles}  ({tw}×{th} × {ss}² SSAA, {samples} samples)"));
            }
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Export control, progress and jobs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct ExportProgress {
    pub active: bool,
    pub done: bool,
    pub cancelled: bool,
    pub stage: String,
    pub detail: String,
    pub fraction: f32,
    pub frame: u32,
    pub total_frames: u32,
    pub output: String,
    pub file_size: u64,
    pub error: Option<String>,
    pub started: Option<Instant>,
    pub finished: Option<Instant>,
    pub fps_rate: f32,
    pub actual_width: u32,
    pub actual_height: u32,
}

impl ExportProgress {
    pub fn elapsed_s(&self) -> f32 {
        match (self.started, self.finished) {
            (Some(s), Some(f)) => f.duration_since(s).as_secs_f32(),
            (Some(s), None) => s.elapsed().as_secs_f32(),
            _ => 0.0,
        }
    }
    pub fn eta_s(&self) -> Option<f32> {
        if self.done || self.fraction <= 0.01 {
            return None;
        }
        let elapsed = self.elapsed_s();
        let total = elapsed / self.fraction;
        Some((total - elapsed).max(0.0))
    }
}

#[derive(Clone)]
pub struct ExportControl {
    pub cancel: Arc<AtomicBool>,
    pub pause: Arc<AtomicBool>,
    pub progress: Arc<Mutex<ExportProgress>>,
}

impl Default for ExportControl {
    fn default() -> Self {
        Self::new()
    }
}

impl ExportControl {
    pub fn new() -> Self {
        Self {
            cancel: Arc::new(AtomicBool::new(false)),
            pause: Arc::new(AtomicBool::new(false)),
            progress: Arc::new(Mutex::new(ExportProgress::default())),
        }
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
    pub fn set_paused(&self, paused: bool) {
        self.pause.store(paused, Ordering::SeqCst);
    }
    pub fn is_paused(&self) -> bool {
        self.pause.load(Ordering::SeqCst)
    }
    fn wait_if_paused(&self) {
        while self.is_paused() && !self.is_cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    pub fn snapshot(&self) -> ExportProgress {
        self.progress.lock().map(|p| p.clone()).unwrap_or_default()
    }
    fn update(&self, f: impl FnOnce(&mut ExportProgress)) {
        if let Ok(mut p) = self.progress.lock() {
            f(&mut p);
        }
    }
    fn fail(&self, err: &str) {
        self.update(|p| {
            p.active = false;
            p.done = true;
            p.error = Some(err.to_string());
            p.finished = Some(Instant::now());
        });
    }
    fn succeed(&self, output: &str, size: u64) {
        self.update(|p| {
            p.active = false;
            p.done = true;
            p.fraction = 1.0;
            p.output = output.to_string();
            p.file_size = size;
            p.stage = "Complete".into();
            p.finished = Some(Instant::now());
        });
    }
}

pub fn ffmpeg_binary() -> String {
    std::env::var("FRACTAL_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_string())
}

/// Check that FFmpeg can start and reports a version. Returns the version line.
pub fn check_ffmpeg(bin: &str) -> Result<String, String> {
    let out = Command::new(bin)
        .arg("-version")
        .output()
        .map_err(|e| format!("FFmpeg was not found ('{bin}'): {e}. Install FFmpeg or set FRACTAL_FFMPEG to its path."))?;
    if !out.status.success() {
        return Err(format!("'{bin} -version' failed with {}.", out.status));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text.lines().next().unwrap_or("ffmpeg").to_string())
}

pub enum ExportRequest {
    Still {
        scene: ScenePreset,
        effective: EffectiveRender,
        pose: CameraPose,
        time: f32,
        width: u32,
        height: u32,
        samples: u32,
        supersample: u32,
        path: PathBuf,
    },
    Video {
        scene: ScenePreset,
        effective: EffectiveRender,
        keys: Vec<crate::model::CameraKey>,
        duration: f32,
        fps: u32,
        width: u32,
        height: u32,
        samples: u32,
        supersample: u32,
        path: PathBuf,
        ffmpeg: String,
    },
    Frames {
        scene: ScenePreset,
        effective: EffectiveRender,
        keys: Vec<crate::model::CameraKey>,
        duration: f32,
        fps: u32,
        width: u32,
        height: u32,
        samples: u32,
        supersample: u32,
        directory: PathBuf,
    },
}

/// Run an export job on the calling thread. Used by background worker threads
/// and by the headless CLI. Returns the main output path.
pub fn run_export_job(device: &ExportDevice, request: ExportRequest, control: &ExportControl) -> Result<PathBuf, String> {
    let mut renderer = ExportRenderer::new(&device.device, &device.queue);
    control.update(|p| {
        p.active = true;
        p.done = false;
        p.error = None;
        p.started = Some(Instant::now());
        p.finished = None;
        p.cancelled = false;
        p.stage = "Starting".into();
        p.detail = format!("Rendering on {}", device.name());
        p.fraction = 0.0;
        p.file_size = 0;
    });
    let result: Result<PathBuf, String> = match request {
        ExportRequest::Still { scene, effective, pose, time, width, height, samples, supersample, path } => {
            control.update(|p| {
                p.stage = "Still".into();
                p.output = path.display().to_string();
                p.total_frames = 1;
                p.actual_width = width;
                p.actual_height = height;
            });
            let img = renderer.render_image(
                &scene,
                &effective,
                &pose,
                time,
                width,
                height,
                samples,
                supersample,
                control,
                &mut |frac, detail| {
                    control.update(|p| {
                        p.fraction = frac;
                        p.detail = detail.to_string();
                    });
                },
            )?;
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
                }
            }
            let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("png").to_ascii_lowercase();
            if ext == "jpg" || ext == "jpeg" {
                let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
                rgb.save(&path).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
            } else {
                img.save(&path).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
            }
            Ok(path)
        }
        ExportRequest::Video { scene, effective, keys, duration, fps, width, height, samples, supersample, path, ffmpeg } => {
            let version = check_ffmpeg(&ffmpeg)?;
            control.update(|p| {
                p.stage = "Video".into();
                p.detail = version;
                p.output = path.display().to_string();
            });
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
                }
            }
            export_video(
                &mut renderer,
                &scene,
                &effective,
                &keys,
                duration,
                fps,
                width,
                height,
                samples,
                supersample,
                &path,
                &ffmpeg,
                control,
            )?;
            Ok(path)
        }
        ExportRequest::Frames { scene, effective, keys, duration, fps, width, height, samples, supersample, directory } => {
            control.update(|p| {
                p.stage = "Frames".into();
                p.output = directory.display().to_string();
                p.detail = "Writing PNG frames".into();
            });
            std::fs::create_dir_all(&directory).map_err(|e| format!("Cannot create {}: {e}", directory.display()))?;
            export_frames(
                &mut renderer,
                &scene,
                &effective,
                &keys,
                duration,
                fps,
                width,
                height,
                samples,
                supersample,
                &directory,
                control,
            )?;
            Ok(directory)
        }
    };
    match &result {
        Ok(path) => {
            let size = if path.is_file() {
                std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
            } else {
                // Directory: sum of exported frame sizes.
                std::fs::read_dir(path)
                    .map(|rd| rd.filter_map(|e| e.ok()).filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum())
                    .unwrap_or(0)
            };
            control.succeed(&path.display().to_string(), size);
        }
        Err(e) => {
            if e == "Cancelled" {
                control.update(|p| {
                    p.active = false;
                    p.done = true;
                    p.cancelled = true;
                    p.finished = Some(Instant::now());
                    p.stage = "Cancelled".into();
                    p.detail = "The export was stopped. Partial files may remain.".into();
                });
            } else {
                control.fail(e);
            }
        }
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn export_video(
    renderer: &mut ExportRenderer,
    scene: &ScenePreset,
    effective: &EffectiveRender,
    keys: &[crate::model::CameraKey],
    duration: f32,
    fps: u32,
    width: u32,
    height: u32,
    samples: u32,
    supersample: u32,
    path: &Path,
    ffmpeg: &str,
    control: &ExportControl,
) -> Result<(), String> {
    let fps = fps.clamp(1, 60);
    let total_frames = ((duration.max(0.2) * fps as f32).round() as u32).max(1);
    let width = width.clamp(16, 8192);
    let height = height.clamp(16, 8192);
    if keys.is_empty() {
        return Err("No camera keys to play. Record a journey or use Guided Exploration first.".into());
    }
    control.update(|p| {
        p.total_frames = total_frames;
        p.actual_width = width;
        p.actual_height = height;
    });
    let mut child = Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
            &format!("{width}x{height}"),
            "-framerate",
            &fps.to_string(),
            "-i",
            "-",
            "-an",
            "-vf",
            "pad=ceil(iw/2)*2:ceil(ih/2)*2",
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            "16",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start FFmpeg ('{ffmpeg}'): {e}"))?;
    let mut stdin = child.stdin.take().ok_or("Could not open FFmpeg stdin.")?;
    let start = Instant::now();
    for frame in 0..total_frames {
        if control.is_cancelled() {
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(path);
            return Err("Cancelled".into());
        }
        let t = frame as f32 / fps as f32;
        let eval = evaluate_keys(keys, t).ok_or("Timeline has no keys.")?;
        let mut frame_scene = scene.clone();
        apply_evaluated(&mut frame_scene, &eval);
        frame_scene.validate();
        let time = if frame_scene.animation.auto_animate { t } else { 0.0 };
        let img = renderer.render_image(
            &frame_scene,
            effective,
            &eval.pose,
            time,
            width,
            height,
            samples,
            supersample,
            control,
            &mut |frac, detail| {
                let elapsed = start.elapsed().as_secs_f32();
                let done = frame as f32 + frac;
                let rate = if elapsed > 0.05 { done / elapsed } else { 0.0 };
                control.update(|p| {
                    p.frame = frame + 1;
                    p.fraction = done / total_frames as f32;
                    p.fps_rate = rate;
                    p.detail = format!("Frame {}/{total_frames} · {detail}", frame + 1, total_frames = total_frames);
                });
            },
        )?;
        stdin
            .write_all(img.as_raw())
            .map_err(|e| format!("FFmpeg closed its input early: {e}"))?;
        control.update(|p| p.frame = frame + 1);
    }
    drop(stdin);
    let out = child.wait_with_output().map_err(|e| format!("FFmpeg wait failed: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("FFmpeg failed ({}): {}", out.status, err.trim()));
    }
    if !path.is_file() {
        return Err(format!("FFmpeg reported success but {} was not written.", path.display()));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn export_frames(
    renderer: &mut ExportRenderer,
    scene: &ScenePreset,
    effective: &EffectiveRender,
    keys: &[crate::model::CameraKey],
    duration: f32,
    fps: u32,
    width: u32,
    height: u32,
    samples: u32,
    supersample: u32,
    directory: &Path,
    control: &ExportControl,
) -> Result<(), String> {
    let fps = fps.clamp(1, 60);
    let total_frames = ((duration.max(0.2) * fps as f32).round() as u32).max(1);
    let width = width.clamp(16, 8192);
    let height = height.clamp(16, 8192);
    if keys.is_empty() {
        return Err("No camera keys to play. Record a journey or use Guided Exploration first.".into());
    }
    control.update(|p| {
        p.total_frames = total_frames;
        p.actual_width = width;
        p.actual_height = height;
    });
    let start = Instant::now();
    for frame in 0..total_frames {
        if control.is_cancelled() {
            return Err("Cancelled".into());
        }
        let t = frame as f32 / fps as f32;
        let eval = evaluate_keys(keys, t).ok_or("Timeline has no keys.")?;
        let mut frame_scene = scene.clone();
        apply_evaluated(&mut frame_scene, &eval);
        frame_scene.validate();
        let time = if frame_scene.animation.auto_animate { t } else { 0.0 };
        let img = renderer.render_image(
            &frame_scene,
            effective,
            &eval.pose,
            time,
            width,
            height,
            samples,
            supersample,
            control,
            &mut |frac, detail| {
                let elapsed = start.elapsed().as_secs_f32();
                let done = frame as f32 + frac;
                control.update(|p| {
                    p.frame = frame + 1;
                    p.fraction = done / total_frames as f32;
                    p.fps_rate = if elapsed > 0.05 { done / elapsed } else { 0.0 };
                    p.detail = format!("Frame {}/{} · {detail}", frame + 1, total_frames);
                });
            },
        )?;
        let path = directory.join(format!("frame_{frame:05}.png"));
        img.save(&path).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
        control.update(|p| p.frame = frame + 1);
    }
    Ok(())
}

/// Convenience for the headless CLI and tests: render one still synchronously.
#[allow(clippy::too_many_arguments)]
pub fn render_still_sync(
    device: &ExportDevice,
    scene: &ScenePreset,
    effective: &EffectiveRender,
    pose: &CameraPose,
    time: f32,
    width: u32,
    height: u32,
    samples: u32,
    supersample: u32,
    control: &ExportControl,
) -> Result<image::RgbaImage, String> {
    let mut renderer = ExportRenderer::new(&device.device, &device.queue);
    renderer.render_image(scene, effective, pose, time, width, height, samples, supersample, control, &mut |_, _| {})
}

pub fn write_png(path: &Path, img: &image::RgbaImage) -> Result<u64, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
        }
    }
    img.save(path).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    Ok(std::fs::metadata(path).map(|m| m.len()).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_version_probe_has_clear_error_or_version() {
        match check_ffmpeg(&ffmpeg_binary()) {
            Ok(v) => assert!(v.to_lowercase().contains("ffmpeg"), "{v}"),
            Err(e) => assert!(e.contains("FFmpeg")),
        }
    }

    #[test]
    fn export_control_cancel_and_pause_flags_work() {
        let c = ExportControl::new();
        assert!(!c.is_cancelled());
        c.set_paused(true);
        assert!(c.is_paused());
        c.cancel();
        assert!(c.is_cancelled());
    }
}
