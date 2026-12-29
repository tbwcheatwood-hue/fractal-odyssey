//! Offline tiled GPU renderer, PNG still export, frame export and FFmpeg video
//! export. Exports use their own wgpu device and can select an explicit adapter,
//! so an offline render can run on a second GPU without disturbing the UI.

use crate::gpu::{EffectiveRender, GpuUniforms, PostUniform, SHADER_SRC};
use crate::model::{apply_evaluated, evaluate_keys, CameraPose, ScenePreset};
use crate::pipeline_contract::{
    DEFAULT_EXPORT_TILE, MAX_EXPORT_TILE, MAX_MOTION_BLUR_SUBFRAMES, MIN_EXPORT_TILE,
};
use crate::state::SceneDocument;
use std::collections::HashMap;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// PNG text chunk key used to embed a serialized `SceneDocument` in exports.
pub const PNG_SCENE_METADATA_KEY: &str = "fractal_odyssey_scene";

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
                .then(|| {
                    nvidia_smi_rows()
                        .into_iter()
                        .find_map(|r| (r.0 == info.name).then_some(r.1))
                })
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
        .args([
            "--query-gpu=name,memory.total",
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
            return Err(
                "No wgpu adapters found. Install a Vulkan driver (Linux) and retry.".into(),
            );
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
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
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
        let accum_textures = [
            make_accum("fo-export-accum-a"),
            make_accum("fo-export-accum-b"),
        ];
        let accum_views = [
            accum_textures[0].create_view(&wgpu::TextureViewDescriptor::default()),
            accum_textures[1].create_view(&wgpu::TextureViewDescriptor::default()),
        ];
        let compute_bgs = [0usize, 1].map(|i| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fo-export-compute-bg"),
                layout: &self.compute_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.compute_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&accum_views[1 - i]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&accum_views[i]),
                    },
                ],
            })
        });
        let output_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fo-export-output"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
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
    #[allow(clippy::too_many_arguments)]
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
            self.queue
                .write_buffer(&self.compute_uniform, 0, bytemuck::bytes_of(&u));
            let bg_index = if prev_is_one { 1 } else { 0 };
            let mut enc = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("fo-export-accum-encoder"),
                });
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("fo-export-accum-pass"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&self.compute_pipeline);
                pass.set_bind_group(
                    0,
                    &self.targets.as_ref().unwrap().compute_bgs[bg_index],
                    &[],
                );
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
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.post_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(
                            &self.targets.as_ref().unwrap().accum_views[0],
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(
                            &self.targets.as_ref().unwrap().output_view,
                        ),
                    },
                ],
            })
        } else {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fo-export-post-bg-alt"),
                layout: &self.post_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.post_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(
                            &self.targets.as_ref().unwrap().accum_views[1],
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(
                            &self.targets.as_ref().unwrap().output_view,
                        ),
                    },
                ],
            })
        };
        let post = PostUniform::build(
            scene,
            effective,
            [rw as f32, rh as f32, 0.0, 0.0],
            [rw, rh],
            time,
            pose,
        );
        self.queue
            .write_buffer(&self.post_uniform, 0, bytemuck::bytes_of(&post));
        let targets = self.targets.as_ref().unwrap();
        let padded = targets.readback_padded_row;
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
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
            wgpu::Extent3d {
                width: rw,
                height: rh,
                depth_or_array_layers: 1,
            },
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
    /// fraction in 0..1 and the current tile label. The tile size comes from
    /// `control.tile_size()` (default 512, clamped to the device limits), so
    /// high-resolution stills never submit one huge GPU workload.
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
        let device_max = self.device.limits().max_texture_dimension_2d.max(16);
        let requested = control.tile_size();
        // Keep a single tile's supersampled render inside the GPU texture limit.
        let tile_size = requested.min(device_max / ss.max(1)).max(16);
        let rects = tile_rects(width, height, tile_size);
        let total_tiles = rects.len() as u32;
        control.update(|p| {
            p.tile_total = total_tiles;
            p.tile_size = tile_size;
            p.tile_index = 0;
            p.motion_blur_subframes = control.motion_blur_subframes();
        });
        let mut out = image::RgbaImage::new(width, height);
        for (i, rect) in rects.iter().enumerate() {
            if control.is_cancelled() {
                return Err("Cancelled".into());
            }
            control.wait_if_paused();
            let [x0, y0, tw, th] = *rect;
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
            let done_tiles = i as u32 + 1;
            let frac = done_tiles as f32 / total_tiles as f32;
            control.update(|p| {
                p.tile_index = done_tiles;
                p.tile_total = total_tiles;
                p.tile_size = tile_size;
                p.fraction = p.fraction.max(frac);
            });
            report(
                frac,
                &format!(
                    "Tile {done_tiles}/{total_tiles}  ({tw}×{th} × {ss}² SSAA, {samples} samples)"
                ),
            );
        }
        Ok(out)
    }
}

/// Partition a final-pixel image into tile rectangles `[x, y, width, height]`.
/// Row-major order; edge tiles are clipped to the image bounds. Pure math so
/// high-resolution tiling can be unit-tested without a GPU.
pub fn tile_rects(width: u32, height: u32, tile_size: u32) -> Vec<[u32; 4]> {
    let width = width.max(1);
    let height = height.max(1);
    let tile_size = tile_size.clamp(MIN_EXPORT_TILE, MAX_EXPORT_TILE);
    let tiles_x = width.div_ceil(tile_size);
    let tiles_y = height.div_ceil(tile_size);
    let mut out = Vec::with_capacity((tiles_x * tiles_y) as usize);
    for ty in 0..tiles_y {
        let y0 = ty * tile_size;
        let th = (height - y0).min(tile_size);
        for tx in 0..tiles_x {
            let x0 = tx * tile_size;
            let tw = (width - x0).min(tile_size);
            out.push([x0, y0, tw, th]);
        }
    }
    out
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
    /// Current tile (1-based) and total tile count for still/image work.
    pub tile_index: u32,
    pub tile_total: u32,
    pub tile_size: u32,
    /// Sub-frames accumulated per video frame for temporal motion blur.
    pub motion_blur_subframes: u32,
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
    tile_size: Arc<AtomicU32>,
    motion_blur_subframes: Arc<AtomicU32>,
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
            tile_size: Arc::new(AtomicU32::new(DEFAULT_EXPORT_TILE)),
            motion_blur_subframes: Arc::new(AtomicU32::new(1)),
        }
    }
    /// Tile size in final pixels for offscreen still/image rendering.
    /// Clamped to `MIN_EXPORT_TILE..=MAX_EXPORT_TILE`.
    pub fn tile_size(&self) -> u32 {
        self.tile_size
            .load(Ordering::SeqCst)
            .clamp(MIN_EXPORT_TILE, MAX_EXPORT_TILE)
    }
    pub fn set_tile_size(&self, size: u32) {
        self.tile_size.store(
            size.clamp(MIN_EXPORT_TILE, MAX_EXPORT_TILE),
            Ordering::SeqCst,
        );
    }
    /// Number of temporal sub-frames per video frame (1 = no motion blur).
    /// Clamped to `1..=MAX_MOTION_BLUR_SUBFRAMES`.
    pub fn motion_blur_subframes(&self) -> u32 {
        self.motion_blur_subframes
            .load(Ordering::SeqCst)
            .clamp(1, MAX_MOTION_BLUR_SUBFRAMES)
    }
    pub fn set_motion_blur_subframes(&self, subframes: u32) {
        self.motion_blur_subframes.store(
            subframes.clamp(1, MAX_MOTION_BLUR_SUBFRAMES),
            Ordering::SeqCst,
        );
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
pub fn run_export_job(
    device: &ExportDevice,
    request: ExportRequest,
    control: &ExportControl,
) -> Result<PathBuf, String> {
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
        p.tile_index = 0;
        p.tile_total = 0;
        p.tile_size = 0;
        p.motion_blur_subframes = control.motion_blur_subframes();
    });
    let result: Result<PathBuf, String> = match request {
        ExportRequest::Still {
            scene,
            effective,
            pose,
            time,
            width,
            height,
            samples,
            supersample,
            path,
        } => {
            let tile_size = control.tile_size();
            let tiles =
                tile_rects(width.clamp(16, 8192), height.clamp(16, 8192), tile_size).len() as u32;
            control.update(|p| {
                p.stage = "Still".into();
                p.output = path.display().to_string();
                p.total_frames = 1;
                p.actual_width = width;
                p.actual_height = height;
                p.tile_total = tiles;
                p.tile_index = 0;
                p.tile_size = tile_size;
                p.motion_blur_subframes = 1;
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
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
                }
            }
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("png")
                .to_ascii_lowercase();
            if ext == "jpg" || ext == "jpeg" {
                let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
                rgb.save(&path)
                    .map_err(|e| format!("Could not save {}: {e}", path.display()))?;
            } else {
                let mut doc = scene_document_for_still(&scene, &pose, time);
                let _ = doc.validate();
                write_png_with_scene(&path, &img, &doc)?;
            }
            Ok(path)
        }
        ExportRequest::Video {
            scene,
            effective,
            keys,
            duration,
            fps,
            width,
            height,
            samples,
            supersample,
            path,
            ffmpeg,
        } => {
            let version = check_ffmpeg(&ffmpeg)?;
            control.update(|p| {
                p.stage = "Video".into();
                p.detail = version;
                p.output = path.display().to_string();
            });
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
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
        ExportRequest::Frames {
            scene,
            effective,
            keys,
            duration,
            fps,
            width,
            height,
            samples,
            supersample,
            directory,
        } => {
            control.update(|p| {
                p.stage = "Frames".into();
                p.output = directory.display().to_string();
                p.detail = "Writing PNG frames".into();
            });
            std::fs::create_dir_all(&directory)
                .map_err(|e| format!("Cannot create {}: {e}", directory.display()))?;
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
                    .map(|rd| {
                        rd.filter_map(|e| e.ok())
                            .filter_map(|e| e.metadata().ok())
                            .map(|m| m.len())
                            .sum()
                    })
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

/// Parse the codec names reported by `ffmpeg -encoders` and return the H.264
/// hardware encoders we support, in preference order, followed by libx264.
pub fn parse_available_h264_encoders(encoders_listing: &str) -> Vec<&'static str> {
    let mut found: Vec<&'static str> = Vec::new();
    for cand in ["h264_nvenc", "h264_vaapi", "h264_videotoolbox", "libx264"] {
        let present = encoders_listing
            .lines()
            .any(|line| line.split_whitespace().any(|tok| tok == cand));
        if present {
            found.push(cand);
        }
    }
    found
}

/// Pick the first usable hardware H.264 encoder from a list, preferring
/// NVENC, VAAPI, VideoToolbox and finally libx264. Pure helper for tests.
pub fn preferred_h264_encoder(
    listed: &[&'static str],
    smoke_ok: impl Fn(&'static str) -> bool,
) -> &'static str {
    for cand in ["h264_nvenc", "h264_vaapi", "h264_videotoolbox"] {
        if listed.contains(&cand) && smoke_ok(cand) {
            return cand;
        }
    }
    "libx264"
}

fn ffmpeg_encoder_listing(ffmpeg: &str) -> Option<String> {
    let out = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn video_encoder_args(encoder: &str) -> Vec<&'static str> {
    match encoder {
        "h264_nvenc" => vec![
            "-vf",
            "pad=ceil(iw/2)*2:ceil(ih/2)*2",
            "-c:v",
            "h264_nvenc",
            "-preset",
            "p4",
            "-cq",
            "19",
            "-b:v",
            "0",
            "-pix_fmt",
            "yuv420p",
        ],
        "h264_vaapi" => vec![
            "-vf",
            "format=nv12,hwupload",
            "-c:v",
            "h264_vaapi",
            "-qp",
            "20",
        ],
        "h264_videotoolbox" => vec![
            "-vf",
            "pad=ceil(iw/2)*2:ceil(ih/2)*2",
            "-c:v",
            "h264_videotoolbox",
            "-b:v",
            "8M",
            "-pix_fmt",
            "yuv420p",
        ],
        _ => vec![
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
        ],
    }
}

/// Build the ffmpeg argument list for streaming raw RGBA frames on stdin.
/// `encoder` is one of `h264_nvenc`, `h264_vaapi`, `h264_videotoolbox` or
/// `libx264`. `test_sink` replaces the output file with `-f null -` for the
/// encoder smoke test.
fn ffmpeg_rawvideo_args(
    encoder: &str,
    width: u32,
    height: u32,
    fps: u32,
    output: &Path,
    test_sink: bool,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-y".into(),
    ];
    if encoder == "h264_vaapi" {
        args.push("-vaapi_device".into());
        args.push("/dev/dri/renderD128".into());
    }
    args.extend(
        [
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
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    args.extend(video_encoder_args(encoder).into_iter().map(String::from));
    if test_sink {
        args.extend(["-f".to_string(), "null".to_string(), "-".to_string()]);
    } else {
        args.extend(["-movflags".to_string(), "+faststart".to_string()]);
        args.push(output.display().to_string());
    }
    args
}

/// Run a tiny two-frame encode through `encoder` to verify it actually works
/// on this machine (listed encoders can still lack a driver or device).
fn encoder_smoke_test(ffmpeg: &str, encoder: &'static str) -> bool {
    if encoder == "h264_vaapi" && !Path::new("/dev/dri/renderD128").exists() {
        return false;
    }
    let args = ffmpeg_rawvideo_args(encoder, 64, 64, 12, Path::new("-"), true);
    let Ok(mut child) = Command::new(ffmpeg)
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let frame = vec![0u8; 64 * 64 * 4];
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&frame);
        let _ = stdin.write_all(&frame);
    }
    matches!(child.wait(), Ok(status) if status.success())
}

static ENCODER_CACHE: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();

/// Choose the best H.264 encoder for `ffmpeg`: hardware encoders when listed
/// and verified by a smoke test, otherwise `libx264`. The result is cached per
/// ffmpeg binary path.
pub fn choose_h264_encoder(ffmpeg: &str) -> &'static str {
    let cache = ENCODER_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(&enc) = map.get(ffmpeg) {
            return enc;
        }
    }
    let listed = ffmpeg_encoder_listing(ffmpeg)
        .map(|text| parse_available_h264_encoders(&text))
        .unwrap_or_default();
    let chosen = preferred_h264_encoder(&listed, |cand| encoder_smoke_test(ffmpeg, cand));
    if let Ok(mut map) = cache.lock() {
        map.insert(ffmpeg.to_string(), chosen);
    }
    chosen
}

fn remember_encoder(ffmpeg: &str, encoder: &'static str) {
    let cache = ENCODER_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut map) = cache.lock() {
        map.insert(ffmpeg.to_string(), encoder);
    }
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
    // Raw RGBA frames are streamed straight into FFmpeg stdin. Pick the best
    // H.264 encoder (hardware preferred, libx264 fallback) and retry with
    // libx264 if a hardware encoder fails at runtime.
    let encoder = choose_h264_encoder(ffmpeg);
    match export_video_with_encoder(
        renderer,
        scene,
        effective,
        keys,
        duration,
        fps,
        width,
        height,
        samples,
        supersample,
        path,
        ffmpeg,
        encoder,
        control,
    ) {
        Ok(()) => Ok(()),
        Err(e) if e != "Cancelled" && encoder != "libx264" => {
            remember_encoder(ffmpeg, "libx264");
            control.update(|p| {
                p.frame = 0;
                p.fraction = 0.0;
                p.detail = format!("{encoder} failed ({e}); retrying with libx264");
            });
            export_video_with_encoder(
                renderer,
                scene,
                effective,
                keys,
                duration,
                fps,
                width,
                height,
                samples,
                supersample,
                path,
                ffmpeg,
                "libx264",
                control,
            )
            .map_err(|e2| format!("{e} (libx264 fallback also failed: {e2})"))
        }
        Err(e) => Err(e),
    }
}

#[allow(clippy::too_many_arguments)]
fn export_video_with_encoder(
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
    encoder: &'static str,
    control: &ExportControl,
) -> Result<(), String> {
    let fps = fps.clamp(1, 60);
    let duration = duration.max(0.2);
    let total_frames = ((duration * fps as f32).round() as u32).max(1);
    let width = width.clamp(16, 8192);
    let height = height.clamp(16, 8192);
    let subframes = control.motion_blur_subframes();
    if keys.is_empty() {
        return Err(
            "No camera keys to play. Record a journey or use Guided Exploration first.".into(),
        );
    }
    control.update(|p| {
        p.total_frames = total_frames;
        p.actual_width = width;
        p.actual_height = height;
        p.motion_blur_subframes = subframes;
        p.detail = format!("{encoder} · {subframes} sub-frame(s)/frame");
    });
    let args = ffmpeg_rawvideo_args(encoder, width, height, fps, path, false);
    let mut child = Command::new(ffmpeg)
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start FFmpeg ('{ffmpeg}'): {e}"))?;
    let mut stdin = child.stdin.take().ok_or("Could not open FFmpeg stdin.")?;
    let start = Instant::now();
    // Half-frame shutter interval for temporal accumulation.
    let shutter_s = 0.5 / fps as f32;
    for frame in 0..total_frames {
        if control.is_cancelled() {
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(path);
            return Err("Cancelled".into());
        }
        let base_t = frame as f32 / fps as f32;
        let mut accumulator: Vec<u32> = Vec::new();
        let mut single: Option<image::RgbaImage> = None;
        for sub in 0..subframes {
            if control.is_cancelled() {
                drop(stdin);
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(path);
                return Err("Cancelled".into());
            }
            let t = if subframes <= 1 {
                base_t
            } else {
                let offset = ((sub as f32 + 0.5) / subframes as f32 - 0.5) * shutter_s;
                (base_t + offset).clamp(0.0, duration)
            };
            let eval = evaluate_keys(keys, t).ok_or("Timeline has no keys.")?;
            let mut frame_scene = scene.clone();
            apply_evaluated(&mut frame_scene, &eval);
            frame_scene.validate();
            let anim_time = if frame_scene.animation.auto_animate {
                t
            } else {
                0.0
            };
            let img = renderer.render_image(
                &frame_scene,
                effective,
                &eval.pose,
                anim_time,
                width,
                height,
                samples,
                supersample,
                control,
                &mut |frac, detail| {
                    let elapsed = start.elapsed().as_secs_f32();
                    let done = frame as f32 + (sub as f32 + frac) / subframes as f32;
                    let rate = if elapsed > 0.05 { done / elapsed } else { 0.0 };
                    control.update(|p| {
                        p.frame = frame + 1;
                        p.fraction = done / total_frames as f32;
                        p.fps_rate = rate;
                        p.detail = if subframes > 1 {
                            format!(
                                "Frame {}/{total_frames} · sub-frame {}/{subframes} · {encoder} · {detail}",
                                frame + 1,
                                sub + 1
                            )
                        } else {
                            format!("Frame {}/{total_frames} · {encoder} · {detail}", frame + 1)
                        };
                    });
                },
            )?;
            if subframes <= 1 {
                single = Some(img);
            } else {
                let raw = img.as_raw();
                if accumulator.is_empty() {
                    accumulator = vec![0u32; raw.len()];
                }
                for (acc, &b) in accumulator.iter_mut().zip(raw.iter()) {
                    *acc += b as u32;
                }
            }
        }
        if let Some(img) = single {
            stdin
                .write_all(img.as_raw())
                .map_err(|e| format!("FFmpeg closed its input early: {e}"))?;
        } else {
            let n = subframes;
            let rounded: Vec<u8> = accumulator
                .iter()
                .map(|&a| ((a + n / 2) / n).min(255) as u8)
                .collect();
            stdin
                .write_all(&rounded)
                .map_err(|e| format!("FFmpeg closed its input early: {e}"))?;
        }
        control.update(|p| p.frame = frame + 1);
    }
    drop(stdin);
    let out = child
        .wait_with_output()
        .map_err(|e| format!("FFmpeg wait failed: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "FFmpeg failed ({}, {encoder}): {}",
            out.status,
            err.trim()
        ));
    }
    if !path.is_file() {
        return Err(format!(
            "FFmpeg reported success but {} was not written.",
            path.display()
        ));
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
        return Err(
            "No camera keys to play. Record a journey or use Guided Exploration first.".into(),
        );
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
        let time = if frame_scene.animation.auto_animate {
            t
        } else {
            0.0
        };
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
        img.save(&path)
            .map_err(|e| format!("Could not save {}: {e}", path.display()))?;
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
    renderer.render_image(
        scene,
        effective,
        pose,
        time,
        width,
        height,
        samples,
        supersample,
        control,
        &mut |_, _| {},
    )
}

pub fn write_png(path: &Path, img: &image::RgbaImage) -> Result<u64, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
        }
    }
    let is_jpeg = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"))
        .unwrap_or(false);
    if is_jpeg {
        // The JPEG encoder does not accept RGBA; drop alpha explicitly.
        let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
        rgb.save(path)
            .map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    } else {
        img.save(path)
            .map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    }
    Ok(std::fs::metadata(path).map(|m| m.len()).unwrap_or(0))
}

/// Build the serializable document stored inside an exported still. The
/// current pose is written into the scene camera so a reloaded PNG restores
/// the exact view.
fn scene_document_for_still(scene: &ScenePreset, pose: &CameraPose, _time: f32) -> SceneDocument {
    let mut scene = scene.clone();
    scene.camera = pose.clone();
    scene.camera.sanitize();
    SceneDocument::from_scene(scene)
}

/// Escape every non-ASCII character as a JSON `\uXXXX` (or surrogate pair)
/// sequence. PNG `tEXt` chunks are Latin-1, so this keeps UTF-8 scene names and
/// descriptions intact when decoded back into a Rust `String`.
fn json_ascii_safe(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii() {
            out.push(ch);
        } else {
            let cp = ch as u32;
            if cp <= 0xFFFF {
                out.push_str(&format!("\\u{cp:04x}"));
            } else {
                let v = cp - 0x1_0000;
                let hi = 0xD800 + (v >> 10);
                let lo = 0xDC00 + (v & 0x3FF);
                out.push_str(&format!("\\u{hi:04x}\\u{lo:04x}"));
            }
        }
    }
    out
}

/// Write a PNG still with the serialized `SceneDocument` embedded in a `tEXt`
/// chunk (`fractal_odyssey_scene`). The image is encoded with the `png` crate
/// so the metadata chunk is standards-compliant and readable by other tools.
pub fn write_png_with_scene(
    path: &Path,
    img: &image::RgbaImage,
    doc: &SceneDocument,
) -> Result<u64, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
        }
    }
    let json = crate::storage::scene_document_to_json(doc)?;
    let ascii = json_ascii_safe(&json);
    let file = std::fs::File::create(path)
        .map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), img.width(), img.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .add_text_chunk(PNG_SCENE_METADATA_KEY.to_string(), ascii)
        .map_err(|e| format!("Could not add PNG scene metadata: {e}"))?;
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("Could not write PNG header to {}: {e}", path.display()))?;
    writer
        .write_image_data(img.as_raw())
        .map_err(|e| format!("Could not write PNG pixels to {}: {e}", path.display()))?;
    writer
        .finish()
        .map_err(|e| format!("Could not finish PNG {}: {e}", path.display()))?;
    Ok(std::fs::metadata(path).map(|m| m.len()).unwrap_or(0))
}

/// Read the raw scene-metadata text from a PNG `tEXt`, `zTXt` or `iTXt` chunk.
fn read_scene_metadata_text(path: &Path) -> Result<String, String> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let reader = decoder
        .read_info()
        .map_err(|e| format!("Not a readable PNG ({}): {e}", path.display()))?;
    let info = reader.info();
    if let Some(c) = info
        .uncompressed_latin1_text
        .iter()
        .find(|c| c.keyword == PNG_SCENE_METADATA_KEY)
    {
        return Ok(c.text.clone());
    }
    if let Some(c) = info
        .compressed_latin1_text
        .iter()
        .find(|c| c.keyword == PNG_SCENE_METADATA_KEY)
    {
        return c.get_text().map_err(|e| {
            format!(
                "Could not decompress PNG scene metadata in {}: {e}",
                path.display()
            )
        });
    }
    if let Some(c) = info
        .utf8_text
        .iter()
        .find(|c| c.keyword == PNG_SCENE_METADATA_KEY)
    {
        return c.get_text().map_err(|e| {
            format!(
                "Could not decode PNG scene metadata in {}: {e}",
                path.display()
            )
        });
    }
    Err(format!(
        "No FRACTAL ODYSSEY scene metadata ('{PNG_SCENE_METADATA_KEY}') found in {}. Only PNG stills exported by FRACTAL ODYSSEY carry scene data.",
        path.display()
    ))
}

/// Read FRACTAL ODYSSEY scene metadata embedded in a PNG (tEXt/zTXt/iTXt).
/// Accepts current `SceneDocument` metadata and legacy `SceneFile`/bare
/// `ScenePreset` JSON, migrating forward and validating before returning.
pub fn read_scene_document_from_png(path: &Path) -> Result<SceneDocument, String> {
    let text = read_scene_metadata_text(path)?;
    let mut doc = crate::storage::parse_scene_document(&text)
        .map_err(|e| format!("Invalid scene metadata in {}: {e}", path.display()))?;
    let _ = doc.validate();
    Ok(doc)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::field_reassign_with_default)]
    use super::*;

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "fo_export_test_{tag}_{}_{nanos}.png",
            std::process::id()
        ))
    }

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

    #[test]
    fn export_control_tile_size_and_motion_blur_clamp() {
        let c = ExportControl::new();
        assert_eq!(c.tile_size(), DEFAULT_EXPORT_TILE);
        assert_eq!(c.motion_blur_subframes(), 1);
        c.set_tile_size(1);
        assert_eq!(c.tile_size(), MIN_EXPORT_TILE);
        c.set_tile_size(100_000);
        assert_eq!(c.tile_size(), MAX_EXPORT_TILE);
        c.set_tile_size(1024);
        assert_eq!(c.tile_size(), 1024);
        c.set_motion_blur_subframes(0);
        assert_eq!(c.motion_blur_subframes(), 1);
        c.set_motion_blur_subframes(999);
        assert_eq!(c.motion_blur_subframes(), MAX_MOTION_BLUR_SUBFRAMES);
        c.set_motion_blur_subframes(4);
        assert_eq!(c.motion_blur_subframes(), 4);
    }

    #[test]
    fn tile_rects_partition_exact_and_uneven_images() {
        // Single tile.
        assert_eq!(tile_rects(512, 512, 512), vec![[0, 0, 512, 512]]);
        // Exact 2x2 grid.
        assert_eq!(
            tile_rects(1024, 1024, 512),
            vec![
                [0, 0, 512, 512],
                [512, 0, 512, 512],
                [0, 512, 512, 512],
                [512, 512, 512, 512]
            ]
        );
        // Uneven 4K image: 3840x2160 with 512 tiles -> 8x5 grid, clipped edges.
        let r = tile_rects(3840, 2160, 512);
        assert_eq!(r.len(), 40);
        assert_eq!(r[0], [0, 0, 512, 512]);
        assert_eq!(r[7], [3584, 0, 256, 512]);
        assert_eq!(r[32], [0, 2048, 512, 112]);
        assert_eq!(*r.last().unwrap(), [3584, 2048, 256, 112]);
        // Every pixel is covered exactly once.
        let mut mask = vec![0u8; 3840 * 2160];
        for [x, y, w, h] in &r {
            for yy in *y..(*y + *h) {
                for xx in *x..(*x + *w) {
                    mask[(yy * 3840 + xx) as usize] += 1;
                }
            }
        }
        assert!(mask.iter().all(|&v| v == 1));
        // 8K with 1024 tiles.
        let r8 = tile_rects(7680, 4320, 1024);
        assert_eq!(r8.len(), 8 * 5);
        assert_eq!(*r8.last().unwrap(), [7168, 4096, 512, 224]);
        // Degenerate sizes stay valid.
        assert_eq!(tile_rects(0, 0, 512), vec![[0, 0, 1, 1]]);
    }

    #[test]
    fn png_scene_metadata_round_trips_with_non_ascii_name() {
        let mut scene = ScenePreset::default();
        scene.name = "Cathédrale ✨ — Thé".into();
        scene.description = "Accents, emoji and symbols: é ü 漢字 🚀".into();
        scene.formula = crate::model::FormulaId::Mandelbox;
        scene.camera.yaw_deg = 12.5;
        let doc = SceneDocument::from_scene(scene.clone());
        let mut img = image::RgbaImage::new(37, 23);
        for (x, y, p) in img.enumerate_pixels_mut() {
            *p = image::Rgba([(x * 7) as u8, (y * 11) as u8, (x + y) as u8, 255]);
        }
        let path = temp_path("roundtrip");
        let bytes = write_png_with_scene(&path, &img, &doc).unwrap();
        assert!(bytes > 0);
        let back = read_scene_document_from_png(&path).unwrap();
        assert_eq!(
            back.schema_version,
            crate::state::SCENE_DOCUMENT_SCHEMA_VERSION
        );
        assert_eq!(back.scene.name, scene.name);
        assert_eq!(back.scene.description, scene.description);
        assert_eq!(back.scene.formula, crate::model::FormulaId::Mandelbox);
        assert!((back.scene.camera.yaw_deg - 12.5).abs() < 1e-4);
        // Pixels are unchanged by the metadata chunk.
        let decoded = image::open(&path).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (37, 23));
        assert_eq!(decoded.as_raw(), img.as_raw());
        // Metadata chunk is present in the PNG as a tEXt chunk with the key.
        let raw = std::fs::read(&path).unwrap();
        assert!(raw
            .windows(PNG_SCENE_METADATA_KEY.len())
            .any(|w| w == PNG_SCENE_METADATA_KEY.as_bytes()));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn png_scene_metadata_reports_missing_and_corrupt_metadata() {
        let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255]));
        let plain = temp_path("plain");
        write_png(&plain, &img).unwrap();
        let err = read_scene_document_from_png(&plain).unwrap_err();
        assert!(err.contains("No FRACTAL ODYSSEY scene metadata"), "{err}");
        let _ = std::fs::remove_file(&plain);

        let corrupt = temp_path("corrupt");
        let file = std::fs::File::create(&corrupt).unwrap();
        let mut enc = png::Encoder::new(BufWriter::new(file), 8, 8);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.add_text_chunk(
            PNG_SCENE_METADATA_KEY.to_string(),
            "{not valid json".to_string(),
        )
        .unwrap();
        let mut w = enc.write_header().unwrap();
        w.write_image_data(img.as_raw()).unwrap();
        w.finish().unwrap();
        let err = read_scene_document_from_png(&corrupt).unwrap_err();
        assert!(err.contains("Invalid scene metadata"), "{err}");
        let _ = std::fs::remove_file(&corrupt);

        let not_png = temp_path("notpng");
        std::fs::write(&not_png, b"not a png at all").unwrap();
        assert!(read_scene_document_from_png(&not_png).is_err());
        let _ = std::fs::remove_file(&not_png);
    }

    #[test]
    fn png_scene_metadata_migrates_legacy_scene_preset() {
        // Legacy bare ScenePreset JSON embedded in tEXt must load via migration.
        let legacy = serde_json::to_string(&ScenePreset::default()).unwrap();
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([9, 8, 7, 255]));
        let path = temp_path("legacy");
        let file = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(BufWriter::new(file), 4, 4);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.add_text_chunk(PNG_SCENE_METADATA_KEY.to_string(), json_ascii_safe(&legacy))
            .unwrap();
        let mut w = enc.write_header().unwrap();
        w.write_image_data(img.as_raw()).unwrap();
        w.finish().unwrap();
        let doc = read_scene_document_from_png(&path).unwrap();
        assert_eq!(
            doc.schema_version,
            crate::state::SCENE_DOCUMENT_SCHEMA_VERSION
        );
        assert_eq!(doc.scene.id, "scene");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn encoder_listing_parsing_and_preference_order() {
        let listing = " V....D h264_nvenc          NVIDIA NVENC H.264 encoder\n \
                       V....D h264_vaapi          VAAPI H.264 encoder\n \
                       V....D libx264             libx264 H.264 encoder\n";
        let listed = parse_available_h264_encoders(listing);
        assert_eq!(listed, vec!["h264_nvenc", "h264_vaapi", "libx264"]);
        assert_eq!(preferred_h264_encoder(&listed, |_| true), "h264_nvenc");
        // NVENC fails smoke test -> VAAPI is next.
        assert_eq!(
            preferred_h264_encoder(&listed, |c| c == "h264_vaapi"),
            "h264_vaapi"
        );
        // All hardware fails -> software fallback.
        assert_eq!(preferred_h264_encoder(&listed, |_| false), "libx264");
        // Only VT listed.
        let vt = parse_available_h264_encoders(
            " V....D h264_videotoolbox  VideoToolbox\n V....D libx264 x\n",
        );
        assert_eq!(vt, vec!["h264_videotoolbox", "libx264"]);
        assert_eq!(preferred_h264_encoder(&vt, |_| true), "h264_videotoolbox");
        // Empty listing.
        assert!(parse_available_h264_encoders("").is_empty());
        assert_eq!(preferred_h264_encoder(&[], |_| true), "libx264");
    }

    #[test]
    fn ffmpeg_rawvideo_args_stream_rgba_and_respect_encoder() {
        let args = ffmpeg_rawvideo_args("libx264", 640, 360, 12, Path::new("/tmp/out.mp4"), false);
        let joined = args.join(" ");
        assert!(joined
            .contains("-f rawvideo -pixel_format rgba -video_size 640x360 -framerate 12 -i -"));
        assert!(joined.contains("-c:v libx264"));
        assert!(joined.contains("-crf 16"));
        assert!(joined.contains("-pix_fmt yuv420p"));
        assert!(joined.ends_with("/tmp/out.mp4"));
        let test_args = ffmpeg_rawvideo_args("h264_nvenc", 64, 64, 12, Path::new("-"), true);
        let jt = test_args.join(" ");
        assert!(jt.contains("-c:v h264_nvenc"));
        assert!(jt.contains("-f null -"));
        assert!(!jt.contains("+faststart"));
        let va = ffmpeg_rawvideo_args("h264_vaapi", 64, 64, 12, Path::new("-"), true).join(" ");
        assert!(va.starts_with("-hide_banner -loglevel error -y -vaapi_device /dev/dri/renderD128"));
        assert!(va.contains("-vf format=nv12,hwupload -c:v h264_vaapi"));
    }

    #[test]
    fn ffmpeg_rawvideo_pipeline_encodes_real_mp4() {
        let ffmpeg = ffmpeg_binary();
        if check_ffmpeg(&ffmpeg).is_err() {
            return; // optional dependency
        }
        let path = temp_path("ffmpeg").with_extension("mp4");
        let args = ffmpeg_rawvideo_args("libx264", 64, 64, 12, &path, false);
        let mut child = Command::new(&ffmpeg)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn ffmpeg");
        let frame = [10u8, 20, 30, 255].repeat(64 * 64);
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(&frame).unwrap();
            stdin.write_all(&frame).unwrap();
            stdin.write_all(&frame).unwrap();
            stdin.write_all(&frame).unwrap();
        }
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "ffmpeg failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        assert!(bytes > 100, "mp4 too small: {bytes}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn chosen_h264_encoder_is_supported_when_ffmpeg_present() {
        let ffmpeg = ffmpeg_binary();
        if check_ffmpeg(&ffmpeg).is_err() {
            return;
        }
        let enc = choose_h264_encoder(&ffmpeg);
        assert!(
            ["h264_nvenc", "h264_vaapi", "h264_videotoolbox", "libx264"].contains(&enc),
            "unexpected encoder {enc}"
        );
        // Cached result is stable.
        assert_eq!(choose_h264_encoder(&ffmpeg), enc);
    }
}
