//! Shared CPU <-> GPU contract for the live renderer and the export engine.
//!
//! # Uniform layout (bytemuck rules)
//! - `gpu::GpuUniforms` is `#[repr(C)]` + `Pod` + `Zeroable`; every field is
//!   an array, scalar or 16-byte-aligned vector/matrix. WGSL `uniform` structs
//!   in `src/shaders/common.wgsl` must mirror the Rust field order exactly.
//! - `vec3<f32>` fields are stored with an explicit pad (`[f32; 4]` on the Rust
//!   side, `vec4<f32>` in WGSL) so alignment is never implicit.
//! - Array elements inside uniform buffers are rounded up to 16 bytes
//!   (WGSL uniform layout); keep palette blocks as `[f32; 4]` rows.
//! - Sizes are tested in `gpu::tests::uniform_sizes_are_aligned`; do not add
//!   implicit padding or `bool` to a uniform struct.
//!
//! # Pipeline cache key
//! Lean pipelines are cached by `PipelineKey`: formula stage (3D, 2D or a
//! custom WGSL snippet identified by its source hash), entry point, quality
//! tier and samples-per-pass. Camera, lighting, material and palette are
//! uniforms, never part of the key, so look-dev changes reuse pipelines.

use crate::model::{FormulaId, QualityPreset};

/// Format of the offscreen HDR accumulation targets (live viewport + export).
pub const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Default offscreen accumulation target size for the live viewport, and the
/// default tile size for tiled export (keeps each GPU submission short).
pub const DEFAULT_EXPORT_TILE: u32 = 512;
pub const MIN_EXPORT_TILE: u32 = 64;
pub const MAX_EXPORT_TILE: u32 = 2048;

/// Hard cap on accumulated samples for live or exported stills.
pub const MAX_SAMPLES: u32 = 128;

/// Cap on accumulated sub-frames per video frame for temporal motion blur.
pub const MAX_MOTION_BLUR_SUBFRAMES: u32 = 16;

/// Which WGSL entry module drives the accumulation pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PipelineEntry {
    /// 3D distance-estimator raymarcher (`entry_3d.wgsl`).
    Raymarch3D,
    /// 2D complex-plane iterator (`entry_2d.wgsl`).
    Fractal2D,
    /// User-supplied DE/color snippet wrapped by the standard template.
    Custom,
}

/// Identifies one compiled WGSL pipeline variant. Only fields that change the
/// generated WGSL participate; uniform-only parameters stay out of the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PipelineKey {
    /// Built-in formula, or `FormulaId::Mandelbulb` as the base for `Custom`.
    pub formula: FormulaId,
    /// Source hash for custom WGSL; `None` for built-ins.
    pub custom_hash: Option<u64>,
    pub entry: PipelineEntry,
    /// Quality tier that affects compile-time loop budgets.
    pub quality: QualityPreset,
    /// 1 for moving frames, higher for accumulated stills.
    pub samples_per_pass: u8,
}

impl PipelineKey {
    pub fn builtin_3d(formula: FormulaId, quality: QualityPreset, samples_per_pass: u8) -> Self {
        Self {
            formula,
            custom_hash: None,
            entry: PipelineEntry::Raymarch3D,
            quality,
            samples_per_pass: samples_per_pass.max(1),
        }
    }

    pub fn builtin_2d(formula: FormulaId, quality: QualityPreset, samples_per_pass: u8) -> Self {
        Self {
            formula,
            custom_hash: None,
            entry: PipelineEntry::Fractal2D,
            quality,
            samples_per_pass: samples_per_pass.max(1),
        }
    }

    pub fn custom(hash: u64, quality: QualityPreset, samples_per_pass: u8) -> Self {
        Self {
            formula: FormulaId::Mandelbulb,
            custom_hash: Some(hash),
            entry: PipelineEntry::Custom,
            quality,
            samples_per_pass: samples_per_pass.max(1),
        }
    }
}
