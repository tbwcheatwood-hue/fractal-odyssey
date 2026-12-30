//! GPU data contracts, uniform packing, live rendering callback resources,
//! and the offline tiled renderer used by still and video exports.

use crate::ai_fractal::probe::ProbePreview;
use crate::ai_fractal::{AiCameraHint, AiFractalMode, ProbeReport, ProbeVerdict};
use crate::model::{CameraPose, FormulaId, QualityPreset, ScenePreset};
use crate::navigation::camera_basis;
use crate::pipeline_contract::{PipelineEntry, PipelineKey, HDR_FORMAT};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Full combined shader (all built-in formulas plus the post pass). Kept as a
/// `&'static str` so `export.rs` and the fallback live pipeline can compile it
/// unchanged; the live renderer composes lean per-formula shaders instead.
pub const SHADER_SRC: &str = concat!(
    include_str!("shaders/common.wgsl"),
    "\n",
    include_str!("shaders/fractals_3d/bulb.wgsl"),
    "\n",
    include_str!("shaders/fractals_3d/box.wgsl"),
    "\n",
    include_str!("shaders/fractals_3d/menger.wgsl"),
    "\n",
    include_str!("shaders/fractals_3d/sierpinski.wgsl"),
    "\n",
    include_str!("shaders/fractals_3d/kifs.wgsl"),
    "\n",
    include_str!("shaders/fractals_3d/apollonian.wgsl"),
    "\n",
    include_str!("shaders/fractals_3d/organic.wgsl"),
    "\n",
    include_str!("shaders/fractals_3d/hybrid.wgsl"),
    "\n",
    include_str!("shaders/fractals_3d/field_full.wgsl"),
    "\n",
    include_str!("shaders/lighting.wgsl"),
    "\n",
    include_str!("shaders/fractals_2d/common2d.wgsl"),
    "\n",
    include_str!("shaders/fractals_2d/mandelbrot.wgsl"),
    "\n",
    include_str!("shaders/fractals_2d/julia.wgsl"),
    "\n",
    include_str!("shaders/fractals_2d/burning_ship.wgsl"),
    "\n",
    include_str!("shaders/fractals_2d/newton.wgsl"),
    "\n",
    include_str!("shaders/fractals_2d/full.wgsl"),
    "\n",
    include_str!("shaders/entry_full.wgsl"),
    "\n",
    include_str!("shaders/post.wgsl"),
);

pub const FLAG_REFLECTIONS: u32 = 1;
pub const FLAG_SOFT_SHADOWS: u32 = 2;
pub const FLAG_AO: u32 = 4;
pub const FLAG_VOLUMETRIC: u32 = 8;
pub const FLAG_BLOOM: u32 = 16;
pub const FLAG_REDUCED_FLASH: u32 = 32;
pub const FLAG_GHOST: u32 = 64;

/// Maximum estimated pixel × step/iteration work for one compute dispatch.
/// Larger dispatches lower their per-pixel budgets so a single submission
/// stays short enough to avoid a GPU timeout (TDR / device loss).
pub const MAX_DISPATCH_PIXEL_STEPS: u64 = 500_000_000;

/// Estimated pixel × step work for a dispatch of `render_size` pixels.
pub fn dispatch_pixel_steps(render_size: [u32; 2], steps: u32) -> u64 {
    (render_size[0].max(1) as u64)
        .saturating_mul(render_size[1].max(1) as u64)
        .saturating_mul(steps.max(1) as u64)
}

/// Effective render budgets for one dispatch. The app downgrades these while
/// the camera moves and restores them when the camera rests.
#[derive(Clone, Copy, Debug)]
pub struct EffectiveRender {
    pub iterations: u32,
    pub max_steps: u32,
    pub epsilon: f32,
    pub step_factor: f32,
    pub ao_steps: u32,
    pub shadow_steps: u32,
    pub fog_steps: u32,
    pub reflect_steps: u32,
    pub flags: u32,
    pub flash_limit: f32,
}

impl EffectiveRender {
    pub fn from_scene(scene: &ScenePreset, reduced_flash: bool, ghost: bool) -> Self {
        let r = &scene.render;
        let mut flags = 0u32;
        if r.reflections {
            flags |= FLAG_REFLECTIONS;
        }
        if r.soft_shadows {
            flags |= FLAG_SOFT_SHADOWS;
        }
        if r.ambient_occlusion {
            flags |= FLAG_AO;
        }
        if r.volumetric_fog {
            flags |= FLAG_VOLUMETRIC;
        }
        if r.bloom {
            flags |= FLAG_BLOOM;
        }
        if reduced_flash {
            flags |= FLAG_REDUCED_FLASH;
        }
        if ghost {
            flags |= FLAG_GHOST;
        }
        let mut flash_limit = scene.lighting.flash_limit;
        if reduced_flash {
            flash_limit = flash_limit.min(2.5);
        }
        Self {
            iterations: scene.fractal.iterations,
            max_steps: r.max_steps,
            epsilon: r.epsilon,
            step_factor: r.step_factor,
            ao_steps: r.ao_steps,
            shadow_steps: r.shadow_steps,
            fog_steps: r.fog_steps,
            reflect_steps: r.reflect_steps,
            flags,
            flash_limit,
        }
    }

    /// Lower budgets for moving frames. Never raises a budget above the scene.
    pub fn moving_variant(mut self, scale: f32) -> Self {
        let s = scale.clamp(0.35, 1.0);
        self.max_steps = ((self.max_steps as f32 * (0.55 + 0.45 * s)).round() as u32).max(24);
        if self.iterations > 6 && s < 0.92 {
            self.iterations = ((self.iterations as f32 * (0.72 + 0.28 * s)).round() as u32).max(4);
        }
        self.shadow_steps = ((self.shadow_steps as f32 * (0.5 + 0.5 * s)).round() as u32).max(4);
        self.fog_steps = ((self.fog_steps as f32 * (0.5 + 0.5 * s)).round() as u32).max(1);
        self.reflect_steps = ((self.reflect_steps as f32 * (0.5 + 0.5 * s)).round() as u32).max(8);
        self
    }

    /// Cap per-pixel work so `render_size` × work stays inside
    /// [`MAX_DISPATCH_PIXEL_STEPS`]. Lower pixel counts keep their budgets.
    pub fn bounded_for_dispatch(mut self, render_size: [u32; 2], is_2d: bool) -> Self {
        let pixels = (render_size[0].max(1) as u64).saturating_mul(render_size[1].max(1) as u64);
        let budget = (MAX_DISPATCH_PIXEL_STEPS / pixels.max(1)).max(1) as u32;
        if is_2d {
            if self.iterations > budget {
                self.iterations = budget;
            }
        } else if self.max_steps > budget {
            let ratio = budget as f32 / self.max_steps.max(1) as f32;
            let scale = |v: u32| ((v as f32 * ratio).floor() as u32).max(1);
            self.max_steps = budget;
            self.shadow_steps = scale(self.shadow_steps);
            self.reflect_steps = scale(self.reflect_steps);
            self.fog_steps = scale(self.fog_steps);
            self.ao_steps = scale(self.ao_steps);
        }
        self
    }

    /// Estimated pixel × primary step work after budgeting.
    pub fn dispatch_work_units(&self, render_size: [u32; 2], is_2d: bool) -> u64 {
        dispatch_pixel_steps(
            render_size,
            if is_2d {
                self.iterations
            } else {
                self.max_steps
            },
        )
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuUniforms {
    pub resolution: [f32; 4],
    pub tile_offset: [f32; 4],
    pub target_resolution: [f32; 4],
    pub cam_pos: [f32; 4],
    pub cam_right: [f32; 4],
    pub cam_up: [f32; 4],
    pub cam_fwd: [f32; 4],
    pub params0: [f32; 4],
    pub params1: [f32; 4],
    pub params2: [f32; 4],
    pub params3: [f32; 4],
    pub animation: [f32; 4],
    pub anim2: [f32; 4],
    pub mat0: [f32; 4],
    pub mat1: [f32; 4],
    pub mat2: [f32; 4],
    pub mat3: [f32; 4],
    pub pal: [[f32; 4]; 6],
    pub key_dir: [f32; 4],
    pub key_col: [f32; 4],
    pub fill_dir: [f32; 4],
    pub fill_col: [f32; 4],
    pub rim_dir: [f32; 4],
    pub rim_col: [f32; 4],
    pub point_pos: [f32; 4],
    pub point_col: [f32; 4],
    pub ambient: [f32; 4],
    pub fog_col: [f32; 4],
    pub fog_params: [f32; 4],
    pub post0: [f32; 4],
    pub post1: [f32; 4],
    pub post2: [f32; 4],
    pub render0: [f32; 4],
    pub render1: [f32; 4],
    pub render2: [u32; 4],
    pub misc: [f32; 4],
    pub ai_p0: [f32; 4],
    pub ai_p1: [f32; 4],
    pub ai_meta: [f32; 4],
    pub ai_base: [f32; 4],
    pub ai_base2: [f32; 4],
    pub ai_steps: [[f32; 4]; 36],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct PostUniform {
    /// width, height, origin_x, origin_y in framebuffer pixels.
    pub view_size: [f32; 4],
    pub tex_size: [f32; 4],
    pub post0: [f32; 4],
    pub post1: [f32; 4],
    pub post2: [f32; 4],
    pub time_flags: [f32; 4],
    pub dof: [f32; 4],
}

fn dir_from_angles(azimuth_deg: f32, elevation_deg: f32) -> [f32; 3] {
    let az = azimuth_deg.to_radians();
    let el = elevation_deg.to_radians();
    let v = glam::Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos()).normalize_or_zero();
    [v.x, v.y, v.z]
}

impl GpuUniforms {
    /// Build the full uniform block for a render dispatch.
    ///
    /// `render_size` is the dispatch texture size. For tiled exports,
    /// `tile_offset` is the tile origin inside the full `target_size` image,
    /// both measured in render (supersampled) pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        scene: &ScenePreset,
        effective: &EffectiveRender,
        pose: &CameraPose,
        render_size: [u32; 2],
        tile_offset: [u32; 2],
        target_size: [u32; 2],
        sample_index: u32,
        sample_count: u32,
        time: f32,
    ) -> Self {
        let (pos, right, up, fwd, tan_half_fov) = camera_basis(pose);
        let is_2d = scene.formula.is_2d();
        let effective = (*effective).bounded_for_dispatch(render_size, is_2d);
        let f = &scene.fractal;
        let m = &scene.material;
        let l = &scene.lighting;
        let anim_on = scene.animation.auto_animate;
        let a = if anim_on {
            &scene.animation
        } else {
            static ZERO: crate::model::SceneAnimation = crate::model::SceneAnimation {
                auto_animate: false,
                fold_amp: 0.0,
                power_amp: 0.0,
                rotation_speed: 0.0,
                pulse_amp: 0.0,
                palette_speed: 0.0,
                fog_speed: 0.0,
            };
            &ZERO
        };
        let mut pal = [[0.0f32; 4]; 6];
        for (i, c) in scene.palette.iter().enumerate() {
            pal[i] = [c[0], c[1], c[2], 1.0];
        }
        let kd = dir_from_angles(l.key_azimuth, l.key_elevation);
        let fd = dir_from_angles(l.fill_azimuth, l.fill_elevation);
        let rd = dir_from_angles(l.rim_azimuth, l.rim_elevation);
        let iterations = if is_2d {
            effective.iterations.clamp(1, 512)
        } else {
            effective.iterations.clamp(2, 32)
        };
        let (c2x, c2y) = pose.center_2d();
        let (cam_x, cam_y, lo_x, lo_y) = if is_2d {
            (c2x.hi, c2y.hi, c2x.lo, c2y.lo)
        } else {
            (pos.x, pos.y, 0.0, 0.0)
        };
        // "Reduce bloom" / "Remove flashes" lowers bloom energy while keeping
        // the event flag in the flags word.
        let bloom_strength = if effective.flags & FLAG_REDUCED_FLASH != 0 {
            l.bloom_strength.min(0.10)
        } else {
            l.bloom_strength
        };
        let mut ai_p0 = [0.0f32; 4];
        let mut ai_p1 = [0.0f32; 4];
        let mut ai_meta = [0.0f32; 4];
        let mut ai_base = [0.0f32; 4];
        let mut ai_base2 = [0.0f32; 4];
        let mut ai_steps = [[0.0f32; 4]; 36];
        if let Some(spec) = &scene.ai_fractal {
            let (p0, p1) = spec.slider_pairs();
            ai_p0 = p0;
            ai_p1 = p1;
            ai_meta = [
                time,
                spec.mode.max_iter() as f32,
                spec.mode.step_fudge(),
                0.0,
            ];
            if let AiFractalMode::Genome(g) = &spec.mode {
                ai_steps = crate::ai_fractal::genome::pack_fold_steps(g);
                let (base, base2) = crate::ai_fractal::genome::pack_genome_base(g);
                ai_base = base;
                ai_base2 = base2;
                ai_meta[3] = g.orbit_trap_mode as f32;
            }
        }
        Self {
            resolution: [render_size[0] as f32, render_size[1] as f32, 0.0, 0.0],
            tile_offset: [tile_offset[0] as f32, tile_offset[1] as f32, 0.0, 0.0],
            target_resolution: [target_size[0] as f32, target_size[1] as f32, 0.0, 0.0],
            cam_pos: [cam_x, cam_y, pos.z, 0.0],
            cam_right: [right.x, right.y, right.z, 0.0],
            cam_up: [up.x, up.y, up.z, 0.0],
            cam_fwd: [fwd.x, fwd.y, fwd.z, tan_half_fov],
            params0: [f.power, f.scale, f.fold, f.bailout],
            params1: [f.offset[0], f.offset[1], f.offset[2], f.rotation[1]],
            params2: [f.twist, f.symmetry as f32, f.repeat, f.blend],
            params3: [f.rotation[0], f.rotation[2], f.zoom_2d, f.de_scale],
            animation: [time, a.fold_amp, a.power_amp, a.rotation_speed],
            anim2: [a.pulse_amp, a.palette_speed, a.fog_speed, 0.0],
            mat0: [m.albedo[0], m.albedo[1], m.albedo[2], m.metallic],
            mat1: [m.roughness, m.reflectance, m.glass, m.emission_strength],
            mat2: [m.emission[0], m.emission[1], m.emission[2], m.iridescence],
            mat3: [
                m.color_mode.gpu_id() as f32,
                m.pattern.gpu_id() as f32,
                m.pattern_strength,
                scene.palette_offset,
            ],
            pal,
            key_dir: [kd[0], kd[1], kd[2], l.key_intensity],
            key_col: [l.key_color[0], l.key_color[1], l.key_color[2], 1.0],
            fill_dir: [fd[0], fd[1], fd[2], l.fill_intensity],
            fill_col: [l.fill_color[0], l.fill_color[1], l.fill_color[2], 1.0],
            rim_dir: [rd[0], rd[1], rd[2], l.rim_intensity],
            rim_col: [l.rim_color[0], l.rim_color[1], l.rim_color[2], 1.0],
            point_pos: [
                l.point_pos[0],
                l.point_pos[1],
                l.point_pos[2],
                l.point_radius,
            ],
            point_col: [
                l.point_color[0],
                l.point_color[1],
                l.point_color[2],
                l.point_intensity,
            ],
            ambient: [
                l.ambient_color[0],
                l.ambient_color[1],
                l.ambient_color[2],
                l.ambient_intensity,
            ],
            fog_col: [
                l.fog_color[0],
                l.fog_color[1],
                l.fog_color[2],
                l.fog_density,
            ],
            fog_params: [l.fog_height, l.fog_falloff, l.volumetric_strength, 0.0],
            post0: [l.exposure, l.saturation, l.contrast, l.vignette],
            post1: [
                l.ao_strength,
                l.shadow_softness,
                l.bloom_threshold,
                bloom_strength,
            ],
            post2: [
                l.reflection_strength,
                effective.flash_limit,
                l.film_grain,
                0.0,
            ],
            render0: [
                sample_index as f32,
                sample_count.max(1) as f32,
                effective.ao_steps as f32,
                effective.shadow_steps as f32,
            ],
            render1: [
                effective.fog_steps as f32,
                effective.reflect_steps as f32,
                effective.epsilon,
                effective.step_factor,
            ],
            render2: [
                iterations,
                effective.max_steps,
                effective.flags,
                scene.formula.gpu_id(),
            ],
            // 2D complex-plane centre low parts; 3D ignores `misc`.
            misc: [lo_x, lo_y, 0.0, 0.0],
            ai_p0,
            ai_p1,
            ai_meta,
            ai_base,
            ai_base2,
            ai_steps,
        }
    }
}

impl PostUniform {
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        scene: &ScenePreset,
        effective: &EffectiveRender,
        view_size: [f32; 4],
        tex_size: [u32; 2],
        time: f32,
        pose: &CameraPose,
    ) -> Self {
        let l = &scene.lighting;
        let aperture = if scene.formula.is_2d() {
            0.0
        } else {
            scene.render.dof_aperture
        };
        let bloom_strength = if effective.flags & FLAG_REDUCED_FLASH != 0 {
            l.bloom_strength.min(0.10)
        } else {
            l.bloom_strength
        };
        Self {
            view_size,
            tex_size: [tex_size[0] as f32, tex_size[1] as f32, 0.0, 0.0],
            post0: [l.exposure, l.saturation, l.contrast, l.vignette],
            post1: [
                l.ao_strength,
                l.shadow_softness,
                l.bloom_threshold,
                bloom_strength,
            ],
            post2: [
                l.reflection_strength,
                effective.flash_limit,
                l.film_grain,
                0.0,
            ],
            time_flags: [time, effective.flags as f32, 0.0, 0.0],
            dof: [pose.focus_distance.max(0.05), aperture, 14.0, 0.0],
        }
    }
}

// ---------------------------------------------------------------------------
// Live renderer resources stored inside egui-wgpu's CallbackResources
// ---------------------------------------------------------------------------

/// A cloneable request passed from the UI to the paint callback.
#[derive(Clone)]
pub struct ViewportRequest {
    pub uniforms: GpuUniforms,
    pub post: PostUniform,
    /// True when the scene, camera or resolution changed and accumulation must restart.
    pub reset_accum: bool,
}

struct Targets {
    size: [u32; 2],
    textures: [wgpu::Texture; 2],
    compute_bgs: [wgpu::BindGroup; 2],
    blit_bgs: [wgpu::BindGroup; 2],
}

pub struct LiveRenderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_info: wgpu::AdapterInfo,
    blit_pipeline: wgpu::RenderPipeline,
    compute_layout: wgpu::BindGroupLayout,
    compute_pl: wgpu::PipelineLayout,
    blit_layout: wgpu::BindGroupLayout,
    compute_uniform: wgpu::Buffer,
    post_uniform: wgpu::Buffer,
    targets: Option<Targets>,
    pub sample_index: u32,
    pub sample_count: u32,
    prev_is_one: bool,
    pub last_dispatch_ms: f32,
    /// Kept for API compatibility; disk cache persistence is disabled because
    /// persisted bytes are untrusted input to the unsafe cache constructor.
    pub pipeline_cache: Option<wgpu::PipelineCache>,
    /// Lean formula-specific compute pipelines, compiled on first use and
    /// reused while the formula/quality key stays the same.
    pipelines: HashMap<PipelineKey, wgpu::ComputePipeline>,
    /// Last key that was selected (for diagnostics/tests).
    pub active_pipeline_key: Option<PipelineKey>,
    /// A validated custom formula: (source hash, complete wrapped WGSL).
    custom_formula: Option<(u64, String)>,
    /// Set by the device-lost callback; stops further live dispatches.
    device_lost: Arc<AtomicBool>,
    /// Latest device-lost reason and message, collected by the app for a toast.
    device_lost_message: Arc<Mutex<Option<String>>>,
}

impl LiveRenderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        adapter_info: wgpu::AdapterInfo,
        target_format: wgpu::TextureFormat,
        _pipeline_cache_data: Option<&[u8]>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fractal-odyssey-shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER_SRC.into()),
        });

        let device_lost = Arc::new(AtomicBool::new(false));
        let device_lost_message = Arc::new(Mutex::new(None));
        let lost_flag = Arc::clone(&device_lost);
        let lost_message = Arc::clone(&device_lost_message);
        device.set_device_lost_callback(move |reason, message| {
            lost_flag.store(true, Ordering::SeqCst);
            if let Ok(mut slot) = lost_message.lock() {
                *slot = Some(if message.trim().is_empty() {
                    format!("{reason:?}")
                } else {
                    format!("{reason:?}: {message}")
                });
            }
        });

        let compute_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fo-compute-layout"),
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
                        format: HDR_FORMAT,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });

        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fo-post-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let compute_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fo-compute-pl"),
            bind_group_layouts: &[&compute_layout],
            push_constant_ranges: &[],
        });
        // The blit shader reads post resources from group 1. Group 0 is kept in
        // the layout (same post layout) because the egui-wgpu render pass has
        // its own group 0 bound, and the callback must replace it with a group
        // compatible with this pipeline before drawing.
        let blit_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fo-blit-pl"),
            bind_group_layouts: &[&post_layout, &post_layout],
            push_constant_ranges: &[],
        });

        // Disk pipeline-cache persistence is disabled: persisted bytes are
        // user-writable and must not reach the unsafe pipeline-cache
        // constructor. Lean pipelines are still cached in memory per variant.
        let pipeline_cache: Option<wgpu::PipelineCache> = None;

        let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fo-blit-pipeline"),
            layout: Some(&blit_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_blit"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_blit"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: pipeline_cache.as_ref(),
        });

        let compute_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fo-compute-uniform"),
            size: std::mem::size_of::<GpuUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let post_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fo-post-uniform"),
            size: std::mem::size_of::<PostUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            device: device.clone(),
            queue: queue.clone(),
            adapter_info,
            blit_pipeline,
            compute_layout,
            compute_pl,
            blit_layout: post_layout,
            compute_uniform,
            post_uniform,
            targets: None,
            sample_index: 0,
            sample_count: 1,
            prev_is_one: false,
            last_dispatch_ms: 0.0,
            pipeline_cache,
            pipelines: HashMap::new(),
            active_pipeline_key: None,
            custom_formula: None,
            device_lost,
            device_lost_message,
        }
    }

    /// Install (or clear) a validated custom formula. `wrapped` is the full
    /// WGSL module produced by `shaders::wrap_custom_formula`. Validation is
    /// repeated here as the last gate before the live pipeline; on failure the
    /// active formula is cleared and diagnostics are returned.
    pub fn set_custom_formula(
        &mut self,
        wrapped: Option<String>,
    ) -> Result<(), Vec<crate::shaders::WgslDiagnostic>> {
        match wrapped {
            Some(src) => match crate::shaders::validate_custom_formula_source(&src) {
                Ok(()) => {
                    self.custom_formula = Some((crate::shaders::hash_source(&src), src));
                    Ok(())
                }
                Err(diags) => {
                    self.custom_formula = None;
                    Err(diags)
                }
            },
            None => {
                self.custom_formula = None;
                Ok(())
            }
        }
    }

    /// Install an AI-composed shader after full-module naga validation. The
    /// generic custom-formula loop-cost gate rejects host loops, so the AI
    /// path validates and compiles the full assembled module instead. The
    /// active pipeline is only replaced by `prepare_frame` after this succeeds.
    pub fn set_ai_formula(
        &mut self,
        source: Option<String>,
    ) -> Result<(), Vec<crate::shaders::WgslDiagnostic>> {
        match source {
            Some(src) => match crate::shaders::validate_wgsl(&src) {
                Ok(()) => {
                    self.custom_formula = Some((crate::shaders::hash_source(&src), src));
                    Ok(())
                }
                Err(diags) => {
                    self.custom_formula = None;
                    Err(diags)
                }
            },
            None => {
                self.custom_formula = None;
                Ok(())
            }
        }
    }

    /// Take the latest device-lost reason, if the callback has fired.
    pub fn take_device_lost(&mut self) -> Option<String> {
        self.device_lost_message
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    /// Hash of the active custom formula source, if any. Used by the app to
    /// mirror `SceneDocument.custom_formula` into the live renderer.
    pub fn custom_formula_hash(&self) -> Option<u64> {
        self.custom_formula.as_ref().map(|(h, _)| *h)
    }

    /// Fraction of the current accumulation target already rendered (0..=1).
    pub fn accumulation_progress(&self) -> f32 {
        if self.sample_count == 0 {
            0.0
        } else {
            (self.sample_index as f32 / self.sample_count as f32).clamp(0.0, 1.0)
        }
    }

    fn key_for_uniforms(&self, u: &GpuUniforms) -> PipelineKey {
        let id = u.render2[3];
        let formula = match id {
            0 => FormulaId::Mandelbulb,
            1 => FormulaId::Mandelbox,
            2 => FormulaId::MengerSponge,
            3 => FormulaId::Sierpinski,
            4 => FormulaId::Kifs,
            5 => FormulaId::Julia3D,
            6 => FormulaId::Apollonian,
            7 => FormulaId::Hybrid,
            8 => FormulaId::Organic,
            9 => FormulaId::Mandelbrot2D,
            10 => FormulaId::Julia2D,
            11 => FormulaId::BurningShip2D,
            12 => FormulaId::Newton2D,
            _ => FormulaId::Mandelbulb,
        };
        let samples_per_pass = if u.render0[1] <= 1.5 { 1 } else { 2 };
        if let Some((hash, _)) = &self.custom_formula {
            return PipelineKey::custom(*hash, QualityPreset::Balanced, samples_per_pass);
        }
        if formula.is_2d() {
            PipelineKey::builtin_2d(formula, QualityPreset::Balanced, samples_per_pass)
        } else {
            PipelineKey::builtin_3d(formula, QualityPreset::Balanced, samples_per_pass)
        }
    }

    /// Compile and cache a compute pipeline for `key` when it is not present.
    /// The post/blit pipeline is shared by all keys because `post.wgsl` is
    /// identical across formulas.
    fn ensure_pipeline(&mut self, key: PipelineKey) {
        if self.pipelines.contains_key(&key) {
            return;
        }
        let source: String = match key.entry {
            PipelineEntry::Custom => match (&self.custom_formula, key.custom_hash) {
                (Some((hash, src)), Some(want)) if *hash == want => src.clone(),
                _ => {
                    crate::shaders::compose_3d_wgsl(FormulaId::Mandelbulb, QualityPreset::Balanced)
                }
            },
            PipelineEntry::Fractal2D => {
                crate::shaders::compose_2d_wgsl(key.formula, QualityPreset::Balanced)
            }
            PipelineEntry::Raymarch3D => {
                crate::shaders::compose_3d_wgsl(key.formula, QualityPreset::Balanced)
            }
        };
        let shader = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("fo-lean-pipeline-shader"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        let pipeline = self
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("fo-lean-compute-pipeline"),
                layout: Some(&self.compute_pl),
                module: &shader,
                entry_point: Some("cs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: self.pipeline_cache.as_ref(),
            });
        // Only the newest custom formula pipeline is kept; built-in variants
        // stay cached for the lifetime of the renderer.
        if key.entry == PipelineEntry::Custom {
            self.pipelines
                .retain(|existing, _| existing.entry != PipelineEntry::Custom || *existing == key);
        }
        self.pipelines.insert(key, pipeline);
    }

    fn ensure_targets(&mut self, size: [u32; 2]) {
        if let Some(t) = &self.targets {
            if t.size == size {
                return;
            }
        }
        let make_tex = |label: &str| {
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
                format: HDR_FORMAT,
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let textures = [make_tex("fo-accum-a"), make_tex("fo-accum-b")];
        let views = [
            textures[0].create_view(&wgpu::TextureViewDescriptor::default()),
            textures[1].create_view(&wgpu::TextureViewDescriptor::default()),
        ];
        let compute_bgs = [
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fo-compute-bg-0"),
                layout: &self.compute_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.compute_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&views[1]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&views[0]),
                    },
                ],
            }),
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fo-compute-bg-1"),
                layout: &self.compute_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.compute_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&views[0]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&views[1]),
                    },
                ],
            }),
        ];
        let blit_bgs = [0usize, 1].map(|i| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fo-blit-bg"),
                layout: &self.blit_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.post_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&views[i]),
                    },
                ],
            })
        });
        self.targets = Some(Targets {
            size,
            textures,
            compute_bgs,
            blit_bgs,
        });
        self.sample_index = 0;
        self.prev_is_one = false;
    }

    /// Prepare a frame. The returned texture view is the newest accumulated HDR
    /// result. Dispatch happens only while the accumulation target is not full.
    pub fn prepare_frame(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        req: &ViewportRequest,
    ) -> [u32; 2] {
        let size = [
            req.uniforms.resolution[0].round().max(1.0) as u32,
            req.uniforms.resolution[1].round().max(1.0) as u32,
        ];
        if self.device_lost.load(Ordering::SeqCst) {
            return size;
        }
        self.ensure_targets(size);
        let key = self.key_for_uniforms(&req.uniforms);
        let pipeline_changed = self.active_pipeline_key != Some(key);
        self.ensure_pipeline(key);
        self.active_pipeline_key = Some(key);
        let Some(targets) = self.targets.as_ref() else {
            return size;
        };
        let max_samples = req.uniforms.render0[1].round().max(1.0) as u32;
        let reset = req.reset_accum || max_samples != self.sample_count || pipeline_changed;
        if reset {
            self.sample_index = 0;
            self.prev_is_one = false;
            self.sample_count = max_samples;
        }
        if self.sample_index < max_samples {
            let start = std::time::Instant::now();
            let mut u = req.uniforms;
            u.render0[0] = self.sample_index as f32;
            u.render0[1] = max_samples as f32;
            self.queue
                .write_buffer(&self.compute_uniform, 0, bytemuck::bytes_of(&u));
            let bg_index = if self.prev_is_one { 1 } else { 0 };
            let Some(pipeline) = self.pipelines.get(&key) else {
                return size;
            };
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("fo-live-compute"),
                timestamp_writes: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &targets.compute_bgs[bg_index], &[]);
            pass.dispatch_workgroups(size[0].div_ceil(8), size[1].div_ceil(8), 1);
            drop(pass);
            self.prev_is_one = !self.prev_is_one;
            self.sample_index += 1;
            self.last_dispatch_ms = start.elapsed().as_secs_f32() * 1000.0;
        }
        // Make sure the post uniform is current even on frames without dispatch.
        self.queue
            .write_buffer(&self.post_uniform, 0, bytemuck::bytes_of(&req.post));
        let _ = &targets.textures;
        size
    }

    pub fn paint(&self, pass: &mut wgpu::RenderPass<'static>) {
        let Some(t) = &self.targets else {
            return;
        };
        let current = if self.prev_is_one { 0 } else { 1 };
        // fs_blit reads only group 1 (the post-composite bind group). Group 0
        // is declared by the shared pipeline layout but never referenced by
        // the blit shader, so it must NOT be bound here: binding the compute
        // group would mark the just-written accumulation texture as a storage
        // write inside the render pass that also samples it.
        pass.set_pipeline(&self.blit_pipeline);
        pass.set_bind_group(0, &t.blit_bgs[current], &[]);
        pass.set_bind_group(1, &t.blit_bgs[current], &[]);
        pass.draw(0..3, 0..1);
    }

    /// Compile an AI custom shader inside a wgpu validation error scope, run
    /// the 128x128 offscreen probe, try camera backoff if needed, and cache the
    /// candidate pipeline only when the probe passes. The currently active
    /// pipeline and formula are never replaced by a failed candidate.
    pub fn probe_ai_source(
        &mut self,
        source: &str,
        scene: &ScenePreset,
    ) -> Result<ProbeReport, String> {
        self.probe_ai_source_preview(source, scene)
            .map(|out| out.report)
    }

    /// Same as [`probe_ai_source`], and also return the 128x128 RGBA probe
    /// image that matches the accepted candidate and camera.
    pub fn probe_ai_source_preview(
        &mut self,
        source: &str,
        scene: &ScenePreset,
    ) -> Result<ProbeImageResult, String> {
        if self.device_lost.load(Ordering::SeqCst) {
            return Err("Graphics device is unavailable after a device loss.".into());
        }
        if let Err(diags) = crate::shaders::validate_wgsl(source) {
            let reason = diags
                .first()
                .map(|d| format!("line {}, column {}: {}", d.line, d.column, d.message))
                .unwrap_or_else(|| "WGSL validation failed.".into());
            return Err(format!("WGSL validation failed: {reason}"));
        }
        self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("fo-ai-probe-shader"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        let pipeline = self
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("fo-ai-probe-pipeline"),
                layout: Some(&self.compute_pl),
                module: &shader,
                entry_point: Some("cs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: self.pipeline_cache.as_ref(),
            });
        if let Some(err) = pollster::block_on(self.device.pop_error_scope()) {
            return Err(format!("GPU pipeline validation failed: {err}"));
        }

        let pass = self.run_probe_pass(&pipeline, scene)?;
        let mut report = crate::ai_fractal::probe::evaluate_probe(&pass.samples);
        let mut preview = pass.preview;
        if report.verdict == ProbeVerdict::CameraInside {
            let (pos, _, _, fwd, _) = camera_basis(&scene.camera);
            let hint = scene
                .ai_fractal
                .as_ref()
                .map(|s| s.camera.clone())
                .unwrap_or_else(|| AiCameraHint {
                    pos: pos.to_array(),
                    target: (pos + fwd * 2.0).to_array(),
                    fov_deg: scene.camera.fov_deg,
                });
            for candidate in crate::ai_fractal::probe::camera_backoff_candidates(&hint) {
                let mut test_scene = scene.clone();
                test_scene.camera = crate::navigation::look_at_pose(
                    glam::Vec3::from_array(candidate),
                    glam::Vec3::from_array(hint.target),
                    hint.fov_deg,
                    0.0,
                );
                test_scene.camera.sanitize();
                let test_pass = self.run_probe_pass(&pipeline, &test_scene)?;
                let mut test_report = crate::ai_fractal::probe::evaluate_probe(&test_pass.samples);
                if test_report.verdict == ProbeVerdict::Pass {
                    test_report.suggested_camera_pos = Some(candidate);
                    report = test_report;
                    preview = test_pass.preview;
                    break;
                }
            }
        }
        if report.verdict == ProbeVerdict::Pass {
            self.cache_probe_pipeline(source, pipeline);
        }
        Ok(ProbeImageResult { report, preview })
    }

    fn cache_probe_pipeline(&mut self, source: &str, pipeline: wgpu::ComputePipeline) {
        let key = PipelineKey::custom(
            crate::shaders::hash_source(source),
            QualityPreset::Balanced,
            1,
        );
        self.pipelines
            .retain(|existing, _| existing.entry != PipelineEntry::Custom || *existing == key);
        self.pipelines.insert(key, pipeline);
    }

    fn run_probe_pass(
        &self,
        pipeline: &wgpu::ComputePipeline,
        scene: &ScenePreset,
    ) -> Result<ProbePass, String> {
        const SIZE: u32 = 128;
        const ROW_BYTES: u32 = SIZE * 8; // Rgba16Float = 8 bytes per pixel.
        let effective = EffectiveRender::from_scene(scene, false, false);
        let uniforms = GpuUniforms::build(
            scene,
            &effective,
            &scene.camera,
            [SIZE, SIZE],
            [0, 0],
            [SIZE, SIZE],
            0,
            1,
            0.0,
        );
        self.queue
            .write_buffer(&self.compute_uniform, 0, bytemuck::bytes_of(&uniforms));

        let make_tex = |label: &str| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: SIZE,
                    height: SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HDR_FORMAT,
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let prev = make_tex("fo-ai-probe-prev");
        let curr = make_tex("fo-ai-probe-curr");
        let prev_view = prev.create_view(&wgpu::TextureViewDescriptor::default());
        let curr_view = curr.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fo-ai-probe-bg"),
            layout: &self.compute_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.compute_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&prev_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&curr_view),
                },
            ],
        });
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fo-ai-probe-readback"),
            size: (ROW_BYTES as u64) * (SIZE as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fo-ai-probe-encoder"),
            });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("fo-ai-probe-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(SIZE.div_ceil(8), SIZE.div_ceil(8), 1);
        }
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &curr,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ROW_BYTES),
                    rows_per_image: Some(SIZE),
                },
            },
            wgpu::Extent3d {
                width: SIZE,
                height: SIZE,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(enc.finish()));

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = self.device.poll(wgpu::Maintain::Wait);
        match rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(format!("Probe GPU readback failed: {e}")),
            Err(e) => return Err(format!("Probe GPU readback channel closed: {e}")),
        }
        let data = slice.get_mapped_range();
        let samples = decode_probe_samples(&data, SIZE, ROW_BYTES);
        let preview = decode_probe_preview(&data, SIZE, ROW_BYTES);
        drop(data);
        readback.unmap();
        Ok(ProbePass { samples, preview })
    }

    /// Disk cache persistence is disabled; callers get no bytes to write.
    pub fn cache_data(&self) -> Option<Vec<u8>> {
        None
    }
}

/// The egui-wgpu paint callback. It carries one cloned request.
pub struct FractalCallback {
    pub request: ViewportRequest,
}

impl egui_wgpu::CallbackTrait for FractalCallback {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        _queue: &wgpu::Queue,
        _screen_descriptor: &egui_wgpu::ScreenDescriptor,
        egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(renderer) = callback_resources.get_mut::<LiveRenderer>() {
            renderer.prepare_frame(egui_encoder, &self.request);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(renderer) = callback_resources.get::<LiveRenderer>() {
            renderer.paint(render_pass);
        }
    }
}

/// Result of one protected AI GPU probe, including the 128x128 preview image.
pub struct ProbeImageResult {
    pub report: ProbeReport,
    pub preview: ProbePreview,
}

struct ProbePass {
    samples: Vec<crate::ai_fractal::probe::ProbeSample>,
    preview: ProbePreview,
}

fn half_to_f32(bits: u16) -> f32 {
    let sign = if (bits & 0x8000) != 0 {
        -1.0f32
    } else {
        1.0f32
    };
    let exp = ((bits >> 10) & 0x1f) as i32;
    let frac = (bits & 0x03ff) as f32;
    if exp == 0 {
        if frac == 0.0 {
            sign * 0.0
        } else {
            sign * frac * 2.0f32.powi(-24)
        }
    } else if exp == 31 {
        if frac == 0.0 {
            sign * f32::INFINITY
        } else {
            f32::NAN
        }
    } else {
        sign * (1.0 + frac / 1024.0) * 2.0f32.powi(exp - 15)
    }
}

fn tonemap_probe_channel(v: f32) -> u8 {
    if !v.is_finite() || v <= 0.0 {
        0
    } else {
        let mapped = v / (1.0 + v);
        (mapped.powf(1.0 / 2.2) * 255.0).clamp(0.0, 255.0) as u8
    }
}

/// Turn the 128x128 HDR readback into an RGBA preview image. Invalid pixels
/// become magenta so NaN or Inf output is easy to see.
fn decode_probe_preview(data: &[u8], size: u32, row_bytes: u32) -> ProbePreview {
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    let row_bytes = row_bytes as usize;
    for y in 0..size as usize {
        let row = y * row_bytes;
        for x in 0..size as usize {
            let off = row + x * 8;
            if off + 8 > data.len() {
                rgba.extend_from_slice(&[0, 0, 0, 255]);
                continue;
            }
            let r = half_to_f32(u16::from_le_bytes([data[off], data[off + 1]]));
            let g = half_to_f32(u16::from_le_bytes([data[off + 2], data[off + 3]]));
            let b = half_to_f32(u16::from_le_bytes([data[off + 4], data[off + 5]]));
            let finite = r.is_finite() && g.is_finite() && b.is_finite();
            if finite {
                rgba.extend_from_slice(&[
                    tonemap_probe_channel(r),
                    tonemap_probe_channel(g),
                    tonemap_probe_channel(b),
                    255,
                ]);
            } else {
                rgba.extend_from_slice(&[255, 0, 255, 255]);
            }
        }
    }
    ProbePreview {
        width: size,
        height: size,
        rgba,
    }
}

fn decode_probe_samples(
    data: &[u8],
    size: u32,
    row_bytes: u32,
) -> Vec<crate::ai_fractal::probe::ProbeSample> {
    let mut samples = Vec::with_capacity((size * size) as usize);
    let row_bytes = row_bytes as usize;
    for y in 0..size as usize {
        let row = y * row_bytes;
        for x in 0..size as usize {
            let off = row + x * 8;
            if off + 8 > data.len() {
                break;
            }
            let r = half_to_f32(u16::from_le_bytes([data[off], data[off + 1]]));
            let g = half_to_f32(u16::from_le_bytes([data[off + 2], data[off + 3]]));
            let b = half_to_f32(u16::from_le_bytes([data[off + 4], data[off + 5]]));
            let a = half_to_f32(u16::from_le_bytes([data[off + 6], data[off + 7]]));
            let finite = r.is_finite() && g.is_finite() && b.is_finite() && a.is_finite();
            let luma = if finite {
                0.2126 * r + 0.7152 * g + 0.0722 * b
            } else {
                f32::NAN
            };
            samples.push(crate::ai_fractal::probe::ProbeSample {
                hit: finite && a > 0.0 && a < 40.0,
                ray_dist: if finite { a } else { 0.0 },
                step_count: 0.0,
                luma,
                nan: !finite,
            });
        }
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_sizes_are_aligned() {
        assert_eq!(std::mem::size_of::<GpuUniforms>() % 16, 0);
        assert_eq!(std::mem::size_of::<PostUniform>() % 16, 0);
        // 41 vec4 slots in the shader-side U struct (36 named + array padding is
        // counted by Rust's array field itself), so keep the block compact.
        assert!(std::mem::size_of::<GpuUniforms>() >= 600);
    }

    #[test]
    fn full_shader_source_validates_with_naga() {
        if let Err(d) = crate::shaders::validate_wgsl(SHADER_SRC) {
            panic!("SHADER_SRC failed naga validation: {d:?}");
        }
    }

    #[test]
    fn dispatch_budget_lowers_work_for_large_targets() {
        let mut scene = ScenePreset::default();
        scene.render.max_steps = 400;
        scene.render.shadow_steps = 64;
        scene.render.reflect_steps = 128;
        scene.render.fog_steps = 48;
        scene.render.ao_steps = 12;
        scene.fractal.iterations = 512;
        scene.formula = FormulaId::Mandelbrot2D;
        let eff = EffectiveRender::from_scene(&scene, false, false);
        let pose = CameraPose::default();

        let small = GpuUniforms::build(
            &scene,
            &eff,
            &pose,
            [512, 512],
            [0, 0],
            [512, 512],
            0,
            1,
            0.0,
        );
        assert_eq!(small.render2[0], 512);
        assert!(dispatch_pixel_steps([512, 512], small.render2[0]) <= MAX_DISPATCH_PIXEL_STEPS);

        let big = GpuUniforms::build(
            &scene,
            &eff,
            &pose,
            [8192, 8192],
            [0, 0],
            [8192, 8192],
            0,
            1,
            0.0,
        );
        assert!(big.render2[0] < 512);
        assert!(dispatch_pixel_steps([8192, 8192], big.render2[0]) <= MAX_DISPATCH_PIXEL_STEPS);

        scene.formula = FormulaId::Mandelbulb;
        let eff3 = EffectiveRender::from_scene(&scene, false, false);
        let small3 = eff3.bounded_for_dispatch([512, 512], false);
        assert_eq!(small3.max_steps, 400);
        let big3 = GpuUniforms::build(
            &scene,
            &eff3,
            &pose,
            [8192, 8192],
            [0, 0],
            [8192, 8192],
            0,
            1,
            0.0,
        );
        assert!(big3.render2[1] < 400);
        assert!(dispatch_pixel_steps([8192, 8192], big3.render2[1]) <= MAX_DISPATCH_PIXEL_STEPS);
        assert!(
            eff3.bounded_for_dispatch([8192, 8192], false)
                .dispatch_work_units([8192, 8192], false)
                <= MAX_DISPATCH_PIXEL_STEPS
        );
    }

    #[test]
    fn uniforms_carry_2d_center_low_parts() {
        let scene = ScenePreset {
            formula: FormulaId::Mandelbrot2D,
            ..ScenePreset::default()
        };
        let mut pose = CameraPose::default();
        pose.set_center_2d_f64(-0.743643887037151, 0.131825904205330);
        let before = pose.clone();
        pose.pan_2d(1.0e-10, -2.0e-10);
        assert_eq!(
            pose.position[0], before.position[0],
            "offset is below one f32 ulp"
        );
        assert!(
            ((pose.center_2d().0.to_f64() - before.center_2d().0.to_f64()) - 1.0e-10).abs()
                < 1.0e-15
        );
        let eff = EffectiveRender::from_scene(&scene, false, false);
        let u = GpuUniforms::build(&scene, &eff, &pose, [64, 64], [0, 0], [64, 64], 0, 1, 0.0);
        assert_eq!(u.cam_pos[0], pose.position[0]);
        assert_eq!(u.cam_pos[1], pose.position[1]);
        assert_eq!(u.misc[0], pose.position_lo[0]);
        assert_eq!(u.misc[1], pose.position_lo[1]);
        assert!(u.misc[0] != 0.0 || u.misc[1] != 0.0);
    }

    #[test]
    fn pipeline_keys_separate_formulas_entries_and_custom_sources() {
        let a = PipelineKey::builtin_3d(FormulaId::Mandelbulb, QualityPreset::Balanced, 1);
        let b = PipelineKey::builtin_3d(FormulaId::Mandelbox, QualityPreset::Balanced, 1);
        let c = PipelineKey::builtin_2d(FormulaId::Mandelbrot2D, QualityPreset::Balanced, 1);
        let d = PipelineKey::custom(42, QualityPreset::Balanced, 1);
        let e = PipelineKey::custom(43, QualityPreset::Balanced, 1);
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_ne!(d, e);
        assert_ne!(c, d);
        assert_eq!(
            a,
            PipelineKey::builtin_3d(FormulaId::Mandelbulb, QualityPreset::Balanced, 1)
        );
    }
    #[test]
    fn ai_uniform_tail_packs_sliders_and_limits() {
        use crate::ai_fractal::{AiFractalMode, AiFractalSpec, DynamicSliderSpec, WgslDeSpec};
        let mut scene = ScenePreset::default();
        let spec = AiFractalSpec {
            mode: AiFractalMode::CustomWgsl(WgslDeSpec {
                max_iter: 17,
                step_fudge: 0.72,
                sliders: vec![
                    DynamicSliderSpec {
                        slot: 0,
                        name: "Warp".into(),
                        min: -2.0,
                        max: 2.0,
                        default: 0.5,
                        value: 1.25,
                    },
                    DynamicSliderSpec {
                        slot: 5,
                        name: "Glow".into(),
                        min: 0.0,
                        max: 4.0,
                        default: 1.0,
                        value: 2.5,
                    },
                ],
                ..WgslDeSpec::default()
            }),
            ..AiFractalSpec::default()
        };
        scene.ai_fractal = Some(spec);
        let eff = EffectiveRender::from_scene(&scene, false, false);
        let pose = CameraPose::default();
        let u = GpuUniforms::build(
            &scene,
            &eff,
            &pose,
            [128, 128],
            [0, 0],
            [128, 128],
            0,
            1,
            1.5,
        );
        assert!((u.ai_p0[0] - 1.25).abs() < 1.0e-6);
        assert!((u.ai_p1[1] - 2.5).abs() < 1.0e-6);
        assert!((u.ai_meta[0] - 1.5).abs() < 1.0e-6);
        assert!((u.ai_meta[1] - 17.0).abs() < 1.0e-6);
        assert!((u.ai_meta[2] - 0.72).abs() < 1.0e-6);
        assert!(u.ai_steps.iter().flatten().all(|v| *v == 0.0));
        let plain = GpuUniforms::build(
            &ScenePreset::default(),
            &eff,
            &pose,
            [128, 128],
            [0, 0],
            [128, 128],
            0,
            1,
            0.0,
        );
        assert_eq!(plain.ai_meta, [0.0; 4]);
    }

    #[test]
    fn half_float_probe_decode_handles_nan_and_values() {
        assert_eq!(half_to_f32(0x0000), 0.0);
        assert_eq!(half_to_f32(0x3c00), 1.0);
        assert_eq!(half_to_f32(0xbc00), -1.0);
        assert!(half_to_f32(0x7c00).is_infinite());
        assert!(half_to_f32(0x7e00).is_nan());
        // First row: pixel 0 is a normal hit, pixel 1 is NaN.
        let mut row = vec![0u8; 128 * 128 * 8];
        let mut put = |px: usize, r: u16, g: u16, b: u16, a: u16| {
            let off = px * 8;
            for (j, v) in [r, g, b, a].iter().enumerate() {
                row[off + j * 2..off + j * 2 + 2].copy_from_slice(&v.to_le_bytes());
            }
        };
        put(0, 0x3c00, 0x3800, 0x3400, 0x4000); // 1.0, 0.5, 0.25, depth 2.0
        put(1, 0x7e00, 0x3c00, 0x3c00, 0x3c00);
        let samples = decode_probe_samples(&row, 128, 128 * 8);
        assert_eq!(samples.len(), 128 * 128);
        assert!(samples[0].hit);
        assert!(!samples[0].nan);
        assert!((samples[0].ray_dist - 2.0).abs() < 1.0e-6);
        assert!(samples[1].nan);
        assert!(!samples[1].hit);

        let preview = decode_probe_preview(&row, 128, 128 * 8);
        assert_eq!(preview.width, 128);
        assert_eq!(preview.height, 128);
        assert_eq!(preview.rgba.len(), 128 * 128 * 4);
        // Pixel 0 is a finite color with full alpha; pixel 1 is magenta.
        assert_eq!(preview.rgba[3], 255);
        assert!(preview.rgba[0] > 0);
        assert_eq!(&preview.rgba[4..8], &[255, 0, 255, 255]);
    }
}
