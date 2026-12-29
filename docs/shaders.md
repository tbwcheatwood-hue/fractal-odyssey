# Shaders and rendering

FRACTAL ODYSSEY renders geometry with original WGSL compute shaders. The GPU shader is the visible renderer; a matching CPU reference (`src/fractal.rs`) is used for validation, picking and conservative distance probing. The old monolithic `src/shader.wgsl` was removed in Wave 4; the live and export paths compile the modular sources under `src/shaders/` (export uses the full composed `SHADER_SRC`).

## Module layout

```text
src/shaders/
├── mod.rs                    # composition, naga validation, custom wrapping, hashing
├── common.wgsl               # uniform structs/bindings, Field, math, noise, domain, palette, env, patterns
├── lighting.wgsl             # normals, material colour, soft/hard shadows, AO, reflections, fog, 3D raymarch
├── entry_3d.wgsl             # 3D accumulation entry (cs_main) with Halton jitter + running average
├── entry_2d.wgsl             # 2D accumulation entry (cs_main)
├── entry_full.wgsl           # full-shader entry linking every formula (exports / fallback)
├── fractals_3d/
│   ├── bulb.wgsl             # Mandelbulb + 3D Julia (julia flag)
│   ├── box.wgsl              # Mandelbox
│   ├── menger.wgsl           # Menger Sponge
│   ├── sierpinski.wgsl       # Sierpinski tetrahedron
│   ├── kifs.wgsl             # KIFS kaleidoscope
│   ├── apollonian.wgsl       # Apollonian packing
│   ├── organic.wgsl          # Organic rotating inversions
│   ├── hybrid.wgsl           # Hybrid bulb ↔ box
│   └── field_full.wgsl       # dispatch switch over all 3D DEs (full build only)
├── fractals_2d/
│   ├── common2d.wgsl         # double-float (double-single) arithmetic helpers
│   ├── mandelbrot.wgsl
│   ├── julia.wgsl
│   ├── burning_ship.wgsl
│   ├── newton.wgsl
│   └── full.wgsl             # dispatch switch for the full build
└── post.wgsl                 # separate post pass: cs_post, vs_blit, fs_blit
```

### Composition API (`src/shaders/mod.rs`)

| Function | Purpose |
|---|---|
| `compose_3d_wgsl(formula, quality) -> String` | Lean 3D shader: common + only that formula's DE module + lighting + `entry_3d` + post. |
| `compose_2d_wgsl(formula, quality) -> String` | Lean 2D shader: common + double-float helpers + only that formula module + `entry_2d` + post. |
| `compose_full_wgsl() -> String` | All 3D and 2D modules linked through `entry_full`, used as the export/live fallback (`gpu::SHADER_SRC` is built with `concat!`). |
| `wrap_custom_formula(snippet) -> String` | Prepends a user snippet to the standard 3D template (`custom_de(p)` → lighting → `entry_3d` → post). |
| `validate_wgsl(source) -> Result<(), Vec<WgslDiagnostic>>` | naga 24 WGSL parse + validation; diagnostics carry `line`, `column`, `message`. Never panics. |
| `hash_source(source) -> u64` | Stable FNV-1a 64-bit hash used in the custom pipeline cache key. |

Quality is part of the pipeline-key stability contract; loop/step budgets are uniforms in this engine, not WGSL compile-time constants. That is why the cache key currently uses `QualityPreset::Balanced` for live pipelines.

## CPU ↔ GPU contract

- `gpu::GpuUniforms` and `gpu::PostUniform` are `#[repr(C)]` + `bytemuck::Pod` + `Zeroable`; every field is an array, scalar or 16-byte-aligned vector/matrix. WGSL uniform structs in `common.wgsl` mirror the Rust field order exactly.
- `vec3<f32>` values are carried as `[f32; 4]` / `vec4<f32>` with explicit padding. Never add implicit padding or booleans to a uniform struct. WGSL uniform arrays round elements to 16 bytes; palettes are stored as `[f32; 4]` rows.
- `gpu::GpuUniforms::build` accepts render size, target size and tile offset, so tiled export and live viewport share one uniform layout.
- `src/pipeline_contract.rs` is the shared specification:
  - `HDR_FORMAT = wgpu::TextureFormat::Rgba16Float`
  - `DEFAULT_EXPORT_TILE = 512`, `MIN_EXPORT_TILE = 64`, `MAX_EXPORT_TILE = 2048`, `MAX_SAMPLES = 128`, `MAX_MOTION_BLUR_SUBFRAMES = 16`
  - `PipelineKey { formula, custom_hash, entry: Raymarch3D | Fractal2D | Custom, quality, samples_per_pass }`
- **Pipeline cache key:** camera, lighting, material, palette and exposure remain uniforms and never enter the key. Switching formula, 2D/3D stage or custom source hash selects/compiles the matching lean compute pipeline; look-dev changes reuse the compiled pipeline.
- `gpu::tests::uniform_sizes_are_aligned` and shader/CPU bailout agreement tests keep the layout honest.

## Live accumulation and post-processing

- The viewport dispatches a compute pass into ping-pong `Rgba16Float` accumulation targets. Each sample uses a Halton-jittered sub-pixel ray; entry points blend with `1 / (sample + 1)`.
- Progressive accumulation stops at the quality profile's sample target. It resets when the camera, scene parameters, target size or pipeline key changes.
- While moving or editing (`edit-while-flying`), a fast path runs a low-resolution single-sample variant with reduced step budgets (`EffectiveRender::moving_variant`). When stationary, resolution returns toward full scale and samples converge for anti-aliasing and soft shadows.
- `LiveRenderer::accumulation_progress()` exposes convergence (0..1) for the HUD badge; the HUD shows sample progress and the converged/moving state.
- **Post-processing is decoupled** into `post.wgsl` (`cs_post` in compute mode, `vs_blit`/`fs_blit` for the egui viewport blit) reading the accumulated HDR target and `PostUniform`. It performs ACES filmic tone mapping, exposure/contrast/saturation/grading, depth of field (aperture/focus from accumulated depth), screen-space bloom (two soft rings), vignette, film grain and flash limiting. These are post-process approximations, not path tracing.
- **Not implemented** in the post pass: AgX tone mapping, chromatic aberration. Do not expect those controls in the UI.
- Shader pipelines are cached in memory per formula/quality key; custom pipelines keep only the latest formula. Persisted pipeline-cache bytes are not loaded or written. Per-dispatch workloads are bounded by `EffectiveRender::bounded_for_dispatch` (pixel × step budget) before uniforms are sent.

### Formula limits (validated and clamped)

| Formula | Family | Limits |
|---|---|---|
| Mandelbulb | 3D escape-time | power 2–16 · domain scale 0.6–2.5 · iterations 4–32 |
| Mandelbox | 3D folding | scale 1.3–3.5 · fold 0.5–1.5 · min radius 0.2–0.9 · iterations 4–24 |
| Menger Sponge | recursive carving | domain scale 0.6–2.0 · iterations 2–10 |
| Sierpinski | IFS tetrahedron | domain scale 0.6–2.0 · iterations 3–14 |
| KIFS / Kaleidoscopic | folding IFS | fold 1.5–3.0 · domain scale 0.6–2.0 · twist −2–2 · iterations 3–16 |
| 3D Julia | escape-time | power 2–16 · offset xyz −1.6–1.6 · iterations 4–32 |
| Apollonian | sphere inversion packing | fold 0.8–1.5 · iterations 4–12 |
| Hybrid | bulb ↔ box blend | scale 1.5–3.0 · power 2–12 · blend 0–1 · iterations 3–14 |
| Organic | rotating inversions | fold 1.8–3.0 · twist −2–2 · iterations 4–16 |
| Mandelbrot 2D | 2D escape-time | iterations 32–512 · zoom 2^x, x −2–32 |
| Julia 2D | 2D escape-time | iterations 32–512 · offset xy −1.5–1.5 · zoom x −2–32 |
| Burning Ship 2D | 2D escape-time | iterations 32–512 · zoom x −2–32 |
| Newton 2D | 2D root finding | iterations 8–128 · zoom x −2–32 |

Global clamps: power 2–16 · scale 0.5–4.0 · fold 0.05–3.0 · bailout 1.5–64 · offset −2–2 · rotation −180–180° · twist −2–2 · symmetry 0–12 · repeat −6–6 (under 0.05 snaps to 0) · blend 0–1 · DE scale 0.3–2.5 · iterations 2–32 (3D) / 8–512 (2D). Every numeric field passes finite checks (`NaN`/`inf` replaced by safe defaults). The Inspector shows each formula's current limits.

## 2D deep zoom

`fractals_2d/common2d.wgsl` implements emulated double-float ("double-single") arithmetic with two `f32` components (`hi + lo`) for complex-plane addition/multiplication and iteration. The 2D shader path supports `zoom_2d` up to 32; the float32 precision warning was relaxed accordingly.

CPU reference helpers (`fractal::DoubleFloat`, `fractal::eval_mandelbrot_deep`) and unit tests verify double-float accuracy past single-precision limits against `f64` for known Mandelbrot points.

The camera now carries the 2D centre as a double-float (`CameraPose.position` high part plus `position_lo` low residual). 2D drag pan and keyboard pan update both parts with double-float arithmetic, and `GpuUniforms::build` writes the high part to `cam_pos.xy` and the low part to `misc.xy`. Tests cover accumulated sub-f32 pan offsets and uniform wiring.

## Custom WGSL formulas

A user snippet is validated before any GPU pipeline swap:

1. The snippet must define:

   ```wgsl
   fn custom_de(p: vec3<f32>) -> Field { ... }
   ```

   `Field` is declared in `common.wgsl` as `{ d: f32, trap: f32, trap2: f32, iter: f32, aux: f32 }`; `d` is the distance estimate, `trap`/`trap2`/`iter`/`aux` drive the shared palette-shaded material. `domain(p)`, `length`, noise, palette and env helpers from `common.wgsl` are available. (Optional `custom_color` is not implemented in the template.)

2. `shaders::wrap_custom_formula` prepends the snippet to the standard 3D template. Because the snippet is first, naga diagnostic line numbers map directly to the user's snippet.
3. `shaders::validate_wgsl` runs naga parsing and validation and returns `WgslDiagnostic { line, column, message }`; `worlds::validate_custom_formula` wraps this into `CustomFormulaError`, rejects empty snippets, maps line numbers and returns `Err(Vec<...>)` without panicking.
4. `worlds::ValidatedCustomFormula { name, wrapped_source, hash }` is produced on success. `LiveRenderer::set_custom_formula(Some(wrapped_source))` selects `PipelineEntry::Custom` with the source hash in the cache key; a syntax/semantic error never reaches the GPU and never tears down the active pipeline.
5. The editor (**More → Custom WGSL Formula…**) stores the wrapped source in `FractalOdysseyApp::custom_formula` via `AppCommand::SetCustomFormula`; it is saved in `SceneDocument` and PNG metadata and restored on import.

**Verification status:** naga validation of a valid snippet, broken syntax (missing semicolon), unknown symbol, wrong return type, empty snippet and direct broken WGSL are covered by unit and integration tests. The editor UI and live pipeline swap compile, but the viewport custom-pipeline wiring and editor window were not exercised in a running GUI during this refactor; the editor's "Applied to the live renderer" message should be re-checked after the live wiring is confirmed (see [Architecture](architecture.md#verification-and-known-limits)).

## GPU, quality and performance

- Primary viewport uses the egui-wgpu adapter (discrete GPUs ranked first by `export::list_adapters`; reference machine adapter 0 = RTX 5060 Ti, adapter 1 = RTX 3050). There is no primary-GPU dropdown.
- Export GPU is selectable in Capture Studio/Settings and uses its own device + worker thread. Export enumerates only primary backends (Vulkan/Metal/DX12): on the reference machine 4 adapters — RTX 5060 Ti, RTX 3050, AMD RADV iGPU, llvmpipe CPU Vulkan. OpenGL/EGL is intentionally excluded (no compute/RGBA16F storage support; avoids a khronos-egl teardown panic).
- Adaptive resolution reacts to smoothed frame time while moving and recovers toward 1.0 when idle.

| Preset | Live scale | Samples (idle target) | Iterations | Max steps | Key features |
|---|---|---|---|---|---|
| Eco | 0.55 | 4 | 0.7×, cap 8 | 72 | No traced reflections/shadows; fast integrated-GPU profile |
| Balanced | 0.78 | 12 | 1.0×, cap 12 | 110 | Soft shadows, AO, fog, bloom; no traced reflection |
| Ultra | 0.90 | 32 | 1.15×, cap 16 | 150 | Adds one traced reflection bounce and deeper budgets |
| Cinematic | 1.0 | 96 | 1.3×, cap 20 | 200 | Highest budgets, 24 fog steps, 28 shadow steps, 80 reflection steps |

HUD frame times and CLI/export timings are measured values. GPU timestamp queries are not implemented; `nvidia-smi` telemetry is optional and unavailable on the reference machine.

## Headless shader validation

`tests/shader_validation.rs` iterates:

- all 9 `FormulaId::ALL_3D` formulas via `compose_3d_wgsl(formula, Balanced)`,
- all 4 `FormulaId::ALL_2D` formulas via `compose_2d_wgsl(formula, Balanced)`,
- every quality tier for representative 3D and 2D formulas,
- `compose_full_wgsl()` and `gpu::SHADER_SRC`,
- a valid wrapped custom snippet and intentionally broken custom snippets (structured errors, no panic).

Each composed module must contain `fn cs_main` and `fn cs_post` and pass `shaders::validate_wgsl`. The crate's own `shaders::tests` and `worlds::tests` mirror this coverage. Run with `cargo test --test shader_validation` (no GPU required).

## Adding a formula

1. Add the WGSL DE module under `src/shaders/fractals_3d/` (or `fractals_2d/`), returning `Field` (or `vec4<f32>` for 2D as the existing modules do).
2. Add the matching CPU reference in `src/fractal.rs` and a test for finite/non-negative distances.
3. Add the `FormulaId` variant and clamp rules in `src/state/fractal.rs`, wire the module/call in `compose_3d_wgsl`/`compose_2d_wgsl`, add it to `field_full.wgsl`/`full.wgsl`, and include it in `FormulaId::ALL_3D`/`ALL_2D`.
4. Extend the shader-validation test; no test should be marked hardware-only.
5. Add/update a data-driven world under `assets/worlds/` if it should be a curated world.
