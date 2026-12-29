//! GPU data contracts, uniform packing, live rendering callback resources,
//! and the offline tiled renderer used by still and video exports.

use crate::model::{CameraPose, FormulaId, QualityPreset, ScenePreset};
use crate::navigation::camera_basis;
use crate::pipeline_contract::{PipelineEntry, PipelineKey, HDR_FORMAT};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::sync::Arc;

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
        let iterations = if scene.formula.is_2d() {
            effective.iterations.clamp(8, 512)
        } else {
            effective.iterations.clamp(2, 32)
        };
        // "Reduce bloom" / "Remove flashes" lowers bloom energy while keeping
        // the event flag in the flags word.
        let bloom_strength = if effective.flags & FLAG_REDUCED_FLASH != 0 {
            l.bloom_strength.min(0.10)
        } else {
            l.bloom_strength
        };
        Self {
            resolution: [render_size[0] as f32, render_size[1] as f32, 0.0, 0.0],
            tile_offset: [tile_offset[0] as f32, tile_offset[1] as f32, 0.0, 0.0],
            target_resolution: [target_size[0] as f32, target_size[1] as f32, 0.0, 0.0],
            cam_pos: [pos.x, pos.y, pos.z, 0.0],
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
            misc: [0.0; 4],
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
    compute_pipeline: wgpu::ComputePipeline,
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
    pub pipeline_cache: Option<wgpu::PipelineCache>,
    /// Lean formula-specific compute pipelines, compiled on first use and
    /// reused while the formula/quality key stays the same.
    pipelines: HashMap<PipelineKey, wgpu::ComputePipeline>,
    /// Last key that was selected (for diagnostics/tests).
    pub active_pipeline_key: Option<PipelineKey>,
    /// A validated custom formula: (source hash, complete wrapped WGSL).
    custom_formula: Option<(u64, String)>,
}

impl LiveRenderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        adapter_info: wgpu::AdapterInfo,
        target_format: wgpu::TextureFormat,
        pipeline_cache_data: Option<&[u8]>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fractal-odyssey-shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER_SRC.into()),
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

        // Pipeline caches need the optional PIPELINE_CACHE feature. The egui
        // device does not always enable it, so fall back to ordinary shader
        // compilation without the cache on those devices.
        //
        // SAFETY: the cache data, when supplied, comes only from this same app's
        // previous PipelineCache::get_data() call. The pipeline cache is only used
        // here for in-process reuse by wgpu; no untrusted bytes are accepted.
        let pipeline_cache = if device.features().contains(wgpu::Features::PIPELINE_CACHE) {
            Some(unsafe {
                device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
                    label: Some("fo-pipeline-cache"),
                    data: pipeline_cache_data,
                    fallback: true,
                })
            })
        } else {
            None
        };

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("fo-compute-pipeline"),
            layout: Some(&compute_pl),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: pipeline_cache.as_ref(),
        });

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
            compute_pipeline,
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
        }
    }

    /// Install (or clear) a validated custom formula. `wrapped` is the full
    /// WGSL module produced by `shaders::wrap_custom_formula`; errors from
    /// `shaders::validate_wgsl` should be shown before calling this.
    pub fn set_custom_formula(&mut self, wrapped: Option<String>) {
        self.custom_formula = wrapped.map(|src| (crate::shaders::hash_source(&src), src));
    }

    /// True when a custom formula is active for the live pipeline.
    pub fn has_custom_formula(&self) -> bool {
        self.custom_formula.is_some()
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
        self.ensure_targets(size);
        let key = self.key_for_uniforms(&req.uniforms);
        let pipeline_changed = self.active_pipeline_key != Some(key);
        self.ensure_pipeline(key);
        self.active_pipeline_key = Some(key);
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
            let pipeline = self.pipelines.get(&key).unwrap_or(&self.compute_pipeline);
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("fo-live-compute"),
                timestamp_writes: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(
                0,
                &self.targets.as_ref().unwrap().compute_bgs[bg_index],
                &[],
            );
            pass.dispatch_workgroups(size[0].div_ceil(8), size[1].div_ceil(8), 1);
            drop(pass);
            self.prev_is_one = !self.prev_is_one;
            self.sample_index += 1;
            self.last_dispatch_ms = start.elapsed().as_secs_f32() * 1000.0;
        }
        // Make sure the post uniform is current even on frames without dispatch.
        self.queue
            .write_buffer(&self.post_uniform, 0, bytemuck::bytes_of(&req.post));
        let _ = &self.targets.as_ref().unwrap().textures;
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

    pub fn cache_data(&self) -> Option<Vec<u8>> {
        self.pipeline_cache.as_ref().and_then(|c| c.get_data())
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

pub type SharedLiveRenderer = Arc<std::sync::Mutex<LiveRenderer>>;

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
}
